use crate::bench;
use crate::console::ConsoleManager;
use crate::crash::{self, Finding};
use crate::diagnostics::{self, ExitDiagnosis};
use crate::hardware::GpuVendor;
use crate::library::{split_arguments, unix_time, GameEntry, Profile, SessionRecord};
use crate::monitor::MonitorManager;
use crate::process::run_hidden;
use crate::saves;
use crate::state::{RunningGame, StateManager};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const gpu_preference_key: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const compatibility_layers_key: &str =
    r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
const fullscreen_flag: &str = "DISABLEDXMAXIMIZEDWINDOWEDMODE";
const high_dpi_flag: &str = "HIGHDPIAWARE";
const session_history_limit: usize = 20;
/// Windows `CREATE_NO_WINDOW`: the runtime's output goes to the launcher's console instead.
const no_window: u32 = 0x0800_0000;

#[derive(Serialize, Clone)]
pub struct ExitReport {
    pub entry_id: String,
    pub game_name: String,
    pub diagnosis: ExitDiagnosis,
    pub session: SessionRecord,
    pub backup_note: Option<String>,
    /// Causes and fixes found in the runtime's output and crash report.
    pub findings: Vec<Finding>,
    /// Name of the session log in `logs\`.
    pub log: String,
    /// Name of the session's bench record in `bench\`, when it was saved.
    pub bench: Option<String>,
}

/// What ran, for the analysis at the end of the session.
struct Target {
    executable: String,
    adapter: Option<&'static str>,
    /// The layer and its version, e.g. `VODKA 0.7.6`.
    label: Option<String>,
    crash_log: Option<PathBuf>,
    log: String,
    environment: Vec<crate::bench::Setting>,
}

/// The end of `crashes.log` when the runtime wrote it during this session.
fn crash_report(path: &Path, started_at: u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    if modified + 2 < started_at {
        return None;
    }
    file.seek(SeekFrom::Start(meta.len().saturating_sub(16 << 10)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let tail = &lines[lines.len().saturating_sub(60)..];
    let report = tail.join("\n");
    (!report.trim().is_empty()).then_some(report)
}

fn vendor_name(vendor: GpuVendor) -> &'static str {
    match vendor {
        GpuVendor::Nvidia => "nvidia",
        GpuVendor::Amd => "amd",
        GpuVendor::Intel => "intel",
        GpuVendor::Other => "other",
    }
}

fn quoted(argument: &str) -> String {
    if argument.contains(' ') {
        format!("\"{argument}\"")
    } else {
        argument.to_string()
    }
}

fn apply_gpu_preference(executable: &str, preference: &str) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(gpu_preference_key)
        .map_err(|error| error.to_string())?;
    let data = match preference {
        "high_performance" => "GpuPreference=2;",
        "power_saving" => "GpuPreference=1;",
        _ => {
            let _ = key.delete_value(executable);
            return Ok(());
        }
    };
    key.set_value(executable, &data)
        .map_err(|error| error.to_string())
}

fn apply_compatibility_flags(executable: &str, profile: &Profile) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(compatibility_layers_key)
        .map_err(|error| error.to_string())?;
    let current: String = key.get_value(executable).unwrap_or_default();
    let mut flags: Vec<String> = current
        .split_whitespace()
        .filter(|flag| *flag != "~" && *flag != fullscreen_flag && *flag != high_dpi_flag)
        .map(str::to_string)
        .collect();
    if profile.disable_fullscreen_optimizations {
        flags.push(fullscreen_flag.to_string());
    }
    if profile.high_dpi_aware {
        flags.push(high_dpi_flag.to_string());
    }
    if flags.is_empty() {
        let _ = key.delete_value(executable);
        return Ok(());
    }
    key.set_value(executable, &format!("~ {}", flags.join(" ")))
        .map_err(|error| error.to_string())
}

fn priority_flag(priority: &str) -> u32 {
    match priority {
        "high" => 0x0000_0080,
        "above_normal" => 0x0000_8000,
        _ => 0x0000_0020,
    }
}

fn spawn(
    entry: &GameEntry,
    profile: &Profile,
    config: Option<std::path::PathBuf>,
    plan: Option<&crate::adapters::LaunchPlan>,
) -> Result<Child, String> {
    let mut command = match plan {
        // A compatibility runtime starts the title itself; title arguments are part of the plan.
        Some(plan) => {
            let mut command = Command::new(&plan.program);
            command.args(&plan.args).current_dir(&plan.cwd);
            for (name, value) in &plan.env {
                command.env(name, value);
            }
            command
        }
        None => {
            let mut command = Command::new(&entry.executable);
            command.args(split_arguments(&profile.arguments));
            if !entry.working_directory.is_empty() {
                command.current_dir(&entry.working_directory);
            }
            command
        }
    };
    // Output goes to the launcher's console; a runtime gets no console window of its own.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let window = if plan.is_some() { no_window } else { 0 };
    command.creation_flags(priority_flag(&profile.priority) | window);
    // Profile variables come last so a user override wins over the runtime defaults.
    for variable in &profile.environment {
        command.env(&variable.name, &variable.value);
    }
    if let Some(file) = config {
        command.env("DXVK_CONFIG_FILE", file);
    }
    crate::frames::clean_env(&mut command);
    command.spawn().map_err(|error| match error.raw_os_error() {
        Some(740) => "Este executável exige privilégios de administrador. Abra o H-Unit Launcher como administrador para iniciá-lo.".to_string(),
        Some(2) | Some(3) => "Executável não encontrado. Confira o caminho na biblioteca.".to_string(),
        Some(193) => "O arquivo não é um executável válido para este Windows.".to_string(),
        _ => format!("Não foi possível iniciar o jogo: {error}"),
    })
}

#[allow(clippy::too_many_arguments)]
fn finish_session(
    app: &AppHandle,
    entry: &GameEntry,
    profile_name: &str,
    started_at: u64,
    exit_code: i64,
    capture: Result<Option<crate::frames::Capture>, String>,
    config_id: Option<String>,
    target: &Target,
) {
    let state = app.state::<StateManager>();
    let stats = app.state::<MonitorManager>().end_session();
    let (frames, frame_note) = crate::frames::finish(capture);
    let session = SessionRecord {
        frames,
        frame_note,
        config_id,
        started_at,
        duration_seconds: unix_time().saturating_sub(started_at),
        exit_code,
        profile_name: profile_name.to_string(),
        average_cpu_percent: stats.average_cpu_percent(),
        average_gpu_percent: stats.average_gpu_percent(),
        peak_memory_mb: stats.peak_memory_mb,
        peak_vram_mb: stats.peak_vram_mb,
    };

    let backup_note =
        (entry.automatic_backup && !entry.save_directories.is_empty()).then(
            || match saves::create(
                state.base_directory(),
                entry,
                "Automático, fim de sessão",
                true,
            ) {
                Ok(backup) => format!("Backup automático criado ({} arquivos).", backup.files),
                Err(error) => format!("Backup automático falhou: {error}"),
            },
        );

    let stored_session = session.clone();
    let _ = state.update(|launcher_state| {
        let Some(game) = launcher_state
            .games
            .iter_mut()
            .find(|game| game.id == entry.id)
        else {
            return Ok(());
        };
        game.last_played = Some(started_at);
        game.play_seconds += stored_session.duration_seconds;
        game.sessions.insert(0, stored_session);
        game.sessions.truncate(session_history_limit);
        Ok(())
    });
    state.set_running(None);

    let stopped = state.take_stop_request();
    let diagnosis = if stopped {
        diagnostics::forced_stop(exit_code)
    } else {
        diagnostics::explain_exit(exit_code, Path::new(&target.executable), started_at)
    };

    // The pipes close with the process; give the readers a moment to hand in the last lines.
    let console = app.state::<ConsoleManager>();
    console.wait_readers(Duration::from_secs(3));
    let report = target
        .crash_log
        .as_deref()
        .and_then(|path| crash_report(path, started_at));
    let hardware = state.hardware();
    let mut findings = if stopped {
        Vec::new()
    } else {
        let lines = console.runtime_lines();
        let vendor = hardware
            .primary_gpu
            .as_ref()
            .map(|gpu| vendor_name(gpu.vendor));
        crash::analyze(&crash::Context {
            code: exit_code,
            adapter: target.adapter,
            lines: &lines,
            crash_report: report.as_deref(),
            game_folder: Path::new(&entry.executable).parent(),
            vendor,
        })
    };
    // The whole log, not only the lines still in memory: hitches from the start count too.
    console.flush();
    let layer = bench::LayerLog::from_log(state.base_directory(), &target.log);
    let summary = bench::Summary::of(&stats.timeline);
    findings.extend(bench::findings(
        &layer,
        &summary,
        &bench::Context {
            adapter: target.adapter,
            logical_cores: hardware.cpu.logical_cores,
            environment: &target.environment,
        },
    ));
    console.finish(exit_code, &diagnosis.title, findings.clone(), report);

    let record = bench::Record {
        format: 1,
        name: bench::name_of(&target.log),
        log: target.log.clone(),
        launcher_version: env!("CARGO_PKG_VERSION").to_string(),
        entry_id: entry.id.clone(),
        game_name: entry.name.clone(),
        profile_name: profile_name.to_string(),
        runtime: target.label.clone(),
        adapter: target.adapter.map(str::to_string),
        started_at,
        duration_seconds: session.duration_seconds,
        exit_code,
        exit_title: diagnosis.title.clone(),
        crashed: diagnosis.crashed,
        forced_stop: stopped,
        machine: bench::Machine::of(&hardware),
        environment: target.environment.clone(),
        interval_seconds: stats.timeline.interval_seconds(),
        summary,
        layer,
        findings: findings.iter().map(bench::Note::from).collect(),
        frames: session.frames.clone(),
    };
    let saved = match bench::save(state.base_directory(), &record, &stats.timeline.samples) {
        Ok(()) => Some(record.name),
        Err(error) => {
            console.push(
                "launcher",
                &format!("Bench da sessão não foi gravado: {error}"),
            );
            None
        }
    };

    let _ = app.emit(
        "game_exited",
        ExitReport {
            entry_id: entry.id.clone(),
            game_name: entry.name.clone(),
            diagnosis,
            session,
            backup_note,
            findings,
            log: target.log.clone(),
            bench: saved,
        },
    );
}

pub fn launch(app: &AppHandle, entry_id: &str) -> Result<RunningGame, String> {
    let state = app.state::<StateManager>();
    let _guard = state
        .operations
        .try_lock()
        .map_err(|_| "Outra operação em andamento.")?;
    if state.running().is_some() {
        return Err("Já existe um jogo em execução.".to_string());
    }

    let entry = state.game(entry_id)?;
    let profile = entry
        .profiles
        .iter()
        .find(|profile| profile.id == entry.active_profile)
        .cloned()
        .ok_or("O perfil ativo não existe.")?;
    crate::library::validate_profile(&profile)?;
    let plan = crate::adapters::plan(&state, &entry, &profile)?;
    let config = if plan.is_none() {
        crate::studio::prepare(&state, &entry)?
    } else {
        None
    };
    let executable = plan
        .as_ref()
        .map(|p| p.program.display().to_string())
        .unwrap_or_else(|| entry.executable.clone());
    apply_gpu_preference(&executable, &profile.gpu_preference)?;
    apply_compatibility_flags(&executable, &profile)?;

    state.take_stop_request();
    let config_id = match &plan {
        Some(plan) => Some(plan.label.clone()),
        None => config
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|v| v.to_string_lossy().into_owned()),
    };

    let started_at = unix_time();
    let console = app.state::<ConsoleManager>().inner().clone();
    let log = console.begin(
        state.base_directory(),
        &entry.id,
        &entry.name,
        plan.as_ref().map(|p| p.label.clone()),
        started_at,
    );
    match &plan {
        Some(plan) => {
            console.push(
                "launcher",
                &format!(
                    "Comando: {} {}",
                    quoted(&plan.program.display().to_string()),
                    plan.args
                        .iter()
                        .map(|a| quoted(a))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            );
            console.push("launcher", &format!("Pasta: {}", plan.cwd.display()));
            for (name, value) in &plan.env {
                console.push("launcher", &format!("Variável: {name}={value}"));
            }
        }
        None => console.push("launcher", &format!("Executável: {}", entry.executable)),
    }
    // Profile variables are the user's own: only their names are shown.
    for variable in &profile.environment {
        console.push(
            "launcher",
            &format!("Variável do perfil: {}", variable.name),
        );
    }
    let mut child = match spawn(&entry, &profile, config, plan.as_ref()) {
        Ok(child) => child,
        Err(error) => {
            console.push("launcher", &error);
            console.finish(-1, "Não iniciou", Vec::new(), None);
            return Err(error);
        }
    };
    console.capture(&mut child);
    console.stream(app.clone());
    let target = Target {
        executable,
        adapter: plan.as_ref().map(|p| p.adapter),
        label: plan.as_ref().map(|p| p.label.clone()),
        crash_log: plan.as_ref().and_then(|p| p.crash_log.clone()),
        log,
        environment: profile
            .environment
            .iter()
            .map(|v| crate::bench::Setting::from_profile(&v.name, &v.value))
            .collect(),
    };
    let running = RunningGame {
        entry_id: entry.id.clone(),
        process_id: child.id(),
        started_at,
    };
    state.set_running(Some(running.clone()));
    app.state::<MonitorManager>()
        .begin_session(running.process_id);
    let _ = app.emit("game_started", &running);

    let capture = crate::frames::start(&state, app.clone(), running.process_id);
    let thread_app = app.clone();
    thread::spawn(move || {
        let exit_code = child
            .wait()
            .ok()
            .and_then(|status| status.code())
            .map(i64::from)
            .unwrap_or(-1);
        finish_session(
            &thread_app,
            &entry,
            &profile.name,
            started_at,
            exit_code,
            capture,
            config_id,
            &target,
        );
    });
    Ok(running)
}

pub fn stop(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<StateManager>();
    let running = state.running().ok_or("Nenhum jogo em execução.")?;
    state.request_stop();
    let output = run_hidden(
        "taskkill.exe",
        &["/PID", &running.process_id.to_string(), "/T", "/F"],
    )?;
    if !output.success {
        state.take_stop_request();
        return Err(format!(
            "Não foi possível encerrar o processo: {}",
            output.stderr
        ));
    }
    Ok(())
}
