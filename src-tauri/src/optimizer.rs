use crate::hardware::{GpuFamily, HardwareProfile};
use crate::process::{run_elevated, run_hidden};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const high_performance_scheme: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const ultimate_performance_scheme: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
const game_bar_key: &str = r"Software\Microsoft\GameBar";
const game_config_key: &str = r"System\GameConfigStore";
const game_dvr_key: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
const gpu_preference_key: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const graphics_drivers_key: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const visual_runtime_key: &str = r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64";

#[derive(Serialize, Clone, Default)]
pub struct TweakStatus {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub group: &'static str,
    pub requires_admin: bool,
    pub requires_restart: bool,
    pub recommended: bool,
    pub applied: bool,
    pub available: bool,
    pub note: String,
    pub current: String,
    pub proposed: &'static str,
    pub benefit: &'static str,
    pub side_effects: &'static str,
}

pub struct OptimizerContext {
    pub snapshot_path: PathBuf,
    pub executables: Vec<PathBuf>,
    pub hardware: HardwareProfile,
}

fn load_snapshot(path: &Path) -> Map<String, Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn store_snapshot(path: &Path, snapshot: &Map<String, Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(snapshot).map_err(|error| error.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|error| error.to_string())
}

fn read_user_dword(key_path: &str, name: &str) -> Option<u32> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(key_path)
        .ok()?
        .get_value::<u32, _>(name)
        .ok()
}

fn write_user_dword(key_path: &str, name: &str, value: u32) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(key_path)
        .map_err(|error| error.to_string())?;
    key.set_value(name, &value)
        .map_err(|error| error.to_string())
}

fn restore_user_dword(key_path: &str, name: &str, previous: &Value) -> Result<(), String> {
    if let Some(value) = previous.as_u64() {
        return write_user_dword(key_path, name, value as u32);
    }
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(key_path, winreg::enums::KEY_SET_VALUE)
    else {
        return Ok(());
    };
    let _ = key.delete_value(name);
    Ok(())
}

fn read_user_string(key_path: &str, name: &str) -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(key_path)
        .ok()?
        .get_value::<String, _>(name)
        .ok()
}

fn dword_snapshot(value: Option<u32>) -> Value {
    value.map(|value| json!(value)).unwrap_or(Value::Null)
}

fn extract_scheme_guid(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|token| {
            token.len() == 36
                && token.matches('-').count() == 4
                && token
                    .chars()
                    .all(|character| character.is_ascii_hexdigit() || character == '-')
        })
        .map(|token| token.to_ascii_lowercase())
}

fn active_power_scheme() -> Option<String> {
    extract_scheme_guid(
        &run_hidden("powercfg.exe", &["/getactivescheme"])
            .ok()?
            .stdout,
    )
}

fn power_scheme_exists(scheme: &str) -> bool {
    run_hidden("powercfg.exe", &["/list"])
        .map(|output| output.stdout.to_ascii_lowercase().contains(scheme))
        .unwrap_or(false)
}

fn hardware_scheduling_mode() -> Option<u32> {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(graphics_drivers_key)
        .ok()?
        .get_value::<u32, _>("HwSchMode")
        .ok()
}

fn gpu_preference_applied(executables: &[PathBuf]) -> bool {
    !executables.is_empty()
        && executables.iter().all(|executable| {
            read_user_string(gpu_preference_key, &executable.to_string_lossy())
                .is_some_and(|value| value.contains("GpuPreference=2"))
        })
}

fn active_scheme_name() -> String {
    run_hidden("powercfg.exe", &["/getactivescheme"])
        .ok()
        .and_then(|output| {
            let text = output.stdout;
            let start = text.rfind('(')? + 1;
            let end = text.rfind(')')?;
            (start < end).then(|| text[start..end].trim().chars().take(60).collect())
        })
        .unwrap_or_else(|| "desconhecido".into())
}

fn on_off(value: Option<u32>, on: u32, default: &str) -> String {
    match value {
        Some(v) if v == on => "Ativado".into(),
        Some(_) => "Desativado".into(),
        None => format!("Padrão do Windows ({default})"),
    }
}

pub fn list(context: &OptimizerContext) -> Vec<TweakStatus> {
    let active_scheme = active_power_scheme().unwrap_or_default();
    let family = context.hardware.primary_gpu.as_ref().map(|gpu| gpu.family);
    let frame_generation_gpu = matches!(
        family,
        Some(GpuFamily::NvidiaRtx40) | Some(GpuFamily::NvidiaRtx50)
    );
    let marked = context
        .executables
        .iter()
        .filter(|executable| {
            read_user_string(gpu_preference_key, &executable.to_string_lossy())
                .is_some_and(|value| value.contains("GpuPreference=2"))
        })
        .count();
    let explain = [
        (
            active_scheme_name(),
            "Alto desempenho",
            "A CPU deixa de reduzir a frequência entre quadros, o que diminui engasgos em jogos pesados.",
            "Mais consumo e calor; em notebook, a bateria dura menos.",
        ),
        (
            on_off(read_user_dword(game_bar_key, "AutoGameModeEnabled"), 1, "ativado"),
            "Ativado",
            "O Windows prioriza o jogo e adia tarefas de manutenção enquanto ele roda.",
            "Atualizações e algumas notificações podem esperar até o fim da sessão.",
        ),
        (
            match (
                read_user_dword(game_config_key, "GameDVR_Enabled"),
                read_user_dword(game_dvr_key, "AppCaptureEnabled"),
            ) {
                (Some(0), Some(0)) => "Gravação desligada".to_string(),
                (None, None) => "Padrão do Windows".to_string(),
                _ => "Gravação ligada".to_string(),
            },
            "Gravação em segundo plano desligada",
            "Libera GPU, VRAM e disco usados pela captura contínua da Xbox Game Bar.",
            "O atalho para gravar o que acabou de acontecer deixa de funcionar.",
        ),
        (
            format!("{marked} de {} executáveis marcados", context.executables.len()),
            "Alto desempenho para todos os executáveis da biblioteca",
            "Em PCs com duas GPUs, o jogo abre na placa dedicada.",
            "Em notebooks, mais consumo de energia enquanto o jogo roda.",
        ),
        (
            match hardware_scheduling_mode() {
                Some(2) => "Ativado (HwSchMode=2)".to_string(),
                Some(mode) => format!("Desativado (HwSchMode={mode})"),
                None => "Padrão do driver".to_string(),
            },
            "Ativado (HwSchMode=2)",
            "Exigido pelo DLSS Frame Generation; pode reduzir latência.",
            "Pede administrador e reinício; drivers antigos podem ficar instáveis.",
        ),
    ];

    let mut list = vec![
        TweakStatus {
            id: "power_plan",
            title: "Plano de energia Alto desempenho",
            description: "Impede a CPU de reduzir a frequência durante o jogo. O plano anterior é guardado e restaurado ao reverter.",
            group: "Windows",
            requires_admin: false,
            requires_restart: false,
            recommended: true,
            applied: active_scheme == high_performance_scheme || active_scheme == ultimate_performance_scheme,
            available: power_scheme_exists(high_performance_scheme),
            note: if context.hardware.system.on_battery {
                "Notebook na bateria: conecte o carregador para desempenho total.".to_string()
            } else {
                String::new()
            },
            ..Default::default()
        },
        TweakStatus {
            id: "game_mode",
            title: "Modo de Jogo do Windows",
            description: "Prioriza o jogo e segura atualizações e notificações do Windows enquanto ele roda.",
            group: "Windows",
            requires_admin: false,
            requires_restart: false,
            recommended: true,
            applied: read_user_dword(game_bar_key, "AutoGameModeEnabled") != Some(0),
            available: true,
            note: String::new(),
            ..Default::default()
        },
        TweakStatus {
            id: "background_recording",
            title: "Desligar gravação em segundo plano",
            description: "Desativa a captura contínua da Xbox Game Bar, que consome GPU e VRAM o tempo todo.",
            group: "Windows",
            requires_admin: false,
            requires_restart: false,
            recommended: true,
            applied: read_user_dword(game_config_key, "GameDVR_Enabled") == Some(0) && read_user_dword(game_dvr_key, "AppCaptureEnabled") == Some(0),
            available: true,
            note: String::new(),
            ..Default::default()
        },
        TweakStatus {
            id: "gpu_preference",
            title: "Forçar a GPU dedicada",
            description: "Marca todos os jogos da biblioteca como Alto desempenho nas configurações de gráficos do Windows. Essencial em notebooks com duas GPUs.",
            group: "GPU",
            requires_admin: false,
            requires_restart: false,
            recommended: context.hardware.system.hybrid_graphics,
            applied: gpu_preference_applied(&context.executables),
            available: !context.executables.is_empty(),
            note: if context.executables.is_empty() {
                "Adicione um jogo à biblioteca primeiro.".to_string()
            } else {
                String::new()
            },
            ..Default::default()
        },
        TweakStatus {
            id: "hardware_scheduling",
            title: "Agendamento de GPU acelerado por hardware",
            description: "Necessário para o DLSS Frame Generation. Altera uma chave do sistema e só vale depois de reiniciar.",
            group: "GPU",
            requires_admin: true,
            requires_restart: true,
            recommended: frame_generation_gpu,
            applied: hardware_scheduling_mode() == Some(2),
            available: context.hardware.system.os_build >= 19041,
            note: String::new(),
            ..Default::default()
        },
    ];
    for (tweak, (current, proposed, benefit, side_effects)) in list.iter_mut().zip(explain) {
        tweak.current = current;
        tweak.proposed = proposed;
        tweak.benefit = benefit;
        tweak.side_effects = side_effects;
    }
    list
}

#[derive(Serialize, Clone)]
pub struct ProcessLoad {
    pub name: String,
    pub memory_mb: u64,
}

/// Largest processes by working set, names only, to explain memory pressure.
/// Processes the launcher cannot open (other users, protected) are skipped.
pub fn background_load(limit: usize) -> Vec<ProcessLoad> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        K32EnumProcesses, K32GetModuleBaseNameW, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };
    let mut ids = vec![0u32; 4096];
    let mut needed = 0u32;
    if !unsafe {
        K32EnumProcesses(
            ids.as_mut_ptr(),
            (ids.len() * std::mem::size_of::<u32>()) as u32,
            &mut needed,
        )
    }
    .as_bool()
    {
        return Vec::new();
    }
    ids.truncate((needed as usize / std::mem::size_of::<u32>()).min(ids.len()));
    let mut totals: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for id in ids.into_iter().filter(|id| *id > 4) {
        let Ok(handle) = (unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                false,
                id,
            )
        }) else {
            continue;
        };
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let mut name = [0u16; 260];
        let length = unsafe { K32GetModuleBaseNameW(handle, None, &mut name) } as usize;
        let read = unsafe { K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) }.as_bool();
        unsafe {
            let _ = CloseHandle(handle);
        }
        if length == 0 || !read {
            continue;
        }
        let name = String::from_utf16_lossy(&name[..length.min(name.len())]);
        *totals.entry(name).or_default() += counters.WorkingSetSize as u64 / (1024 * 1024);
    }
    let mut list: Vec<ProcessLoad> = totals
        .into_iter()
        .map(|(name, memory_mb)| ProcessLoad { name, memory_mb })
        .collect();
    list.sort_by_key(|item| std::cmp::Reverse(item.memory_mb));
    list.truncate(limit);
    list
}

fn remember(snapshot: &mut Map<String, Value>, id: &str, previous: Value) {
    if !snapshot.contains_key(id) {
        snapshot.insert(id.to_string(), previous);
    }
}

fn set_hardware_scheduling(mode: u32) -> Result<(), String> {
    let arguments = [
        "add",
        r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
        "/v",
        "HwSchMode",
        "/t",
        "REG_DWORD",
        "/d",
        &mode.to_string(),
        "/f",
    ]
    .map(str::to_string);
    match run_elevated("reg.exe", &arguments, None)? {
        0 => Ok(()),
        code => Err(format!("reg.exe terminou com código {code}.")),
    }
}

pub fn apply(context: &OptimizerContext, id: &str) -> Result<(), String> {
    let mut snapshot = load_snapshot(&context.snapshot_path);

    match id {
        "power_plan" => {
            let previous =
                active_power_scheme().ok_or("Não foi possível ler o plano de energia atual.")?;
            remember(&mut snapshot, id, json!(previous));
            store_snapshot(&context.snapshot_path, &snapshot)?;
            let output = run_hidden("powercfg.exe", &["/setactive", high_performance_scheme])?;
            if !output.success {
                return Err(format!("powercfg recusou a troca: {}", output.stderr));
            }
        }
        "game_mode" => {
            let previous = dword_snapshot(read_user_dword(game_bar_key, "AutoGameModeEnabled"));
            remember(&mut snapshot, id, previous);
            store_snapshot(&context.snapshot_path, &snapshot)?;
            write_user_dword(game_bar_key, "AutoGameModeEnabled", 1)?;
        }
        "background_recording" => {
            let previous = json!({ "game_dvr": dword_snapshot(read_user_dword(game_config_key, "GameDVR_Enabled")), "app_capture": dword_snapshot(read_user_dword(game_dvr_key, "AppCaptureEnabled")) });
            remember(&mut snapshot, id, previous);
            store_snapshot(&context.snapshot_path, &snapshot)?;
            write_user_dword(game_config_key, "GameDVR_Enabled", 0)?;
            write_user_dword(game_dvr_key, "AppCaptureEnabled", 0)?;
        }
        "gpu_preference" => {
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(gpu_preference_key)
                .map_err(|error| error.to_string())?;
            let mut previous = snapshot
                .get(id)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for executable in &context.executables {
                let name = executable.to_string_lossy().to_string();
                if !previous.contains_key(&name) {
                    previous.insert(
                        name.clone(),
                        read_user_string(gpu_preference_key, &name)
                            .map(Value::String)
                            .unwrap_or(Value::Null),
                    );
                }
            }
            snapshot.insert(id.to_string(), Value::Object(previous.clone()));
            store_snapshot(&context.snapshot_path, &snapshot)?;
            for executable in &context.executables {
                key.set_value(executable.as_os_str(), &"GpuPreference=2;")
                    .map_err(|error| error.to_string())?;
            }
            snapshot.insert(id.to_string(), Value::Object(previous));
        }
        "hardware_scheduling" => {
            let previous = dword_snapshot(hardware_scheduling_mode());
            remember(&mut snapshot, id, previous);
            store_snapshot(&context.snapshot_path, &snapshot)?;
            set_hardware_scheduling(2)?;
        }
        _ => return Err(format!("Ajuste desconhecido: {id}")),
    }

    store_snapshot(&context.snapshot_path, &snapshot)
}

pub fn revert(context: &OptimizerContext, id: &str) -> Result<(), String> {
    let mut snapshot = load_snapshot(&context.snapshot_path);
    let Some(previous) = snapshot.get(id).cloned() else {
        return Err("Este ajuste não foi aplicado pelo launcher; nada para reverter.".to_string());
    };

    match id {
        "power_plan" => {
            let scheme = previous
                .as_str()
                .unwrap_or("381b4222-f694-41f0-9685-ff5bb260df2e");
            let output = run_hidden("powercfg.exe", &["/setactive", scheme])?;
            if !output.success {
                return Err(format!("powercfg recusou a troca: {}", output.stderr));
            }
        }
        "game_mode" => restore_user_dword(game_bar_key, "AutoGameModeEnabled", &previous)?,
        "background_recording" => {
            restore_user_dword(game_config_key, "GameDVR_Enabled", &previous["game_dvr"])?;
            restore_user_dword(game_dvr_key, "AppCaptureEnabled", &previous["app_capture"])?;
        }
        "gpu_preference" => {
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(gpu_preference_key)
                .map_err(|error| error.to_string())?;
            for (name, value) in previous.as_object().cloned().unwrap_or_default() {
                match value.as_str() {
                    Some(text) => key
                        .set_value(&name, &text)
                        .map_err(|error| error.to_string())?,
                    None => {
                        let _ = key.delete_value(&name);
                    }
                }
            }
        }
        "hardware_scheduling" => set_hardware_scheduling(previous.as_u64().unwrap_or(1) as u32)?,
        _ => return Err(format!("Ajuste desconhecido: {id}")),
    }

    snapshot.remove(id);
    store_snapshot(&context.snapshot_path, &snapshot)
}

pub fn applied_by_launcher(context: &OptimizerContext) -> Vec<String> {
    load_snapshot(&context.snapshot_path)
        .keys()
        .cloned()
        .collect()
}

#[test]
fn remembers_original_value() {
    let path = std::env::temp_dir().join(format!("{}.json", crate::library::new_identifier()));
    let mut map = Map::new();
    remember(&mut map, "game_mode", json!(0));
    remember(&mut map, "game_mode", json!(1));
    store_snapshot(&path, &map).unwrap();
    assert_eq!(load_snapshot(&path)["game_mode"], json!(0));
    fs::remove_file(path).unwrap();
}

pub fn visual_runtime_installed() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(visual_runtime_key)
        .and_then(|key| key.get_value::<u32, _>("Installed"))
        .unwrap_or(0)
        == 1
}

pub fn gpu_preference_pending(context: &OptimizerContext) -> bool {
    context.hardware.system.hybrid_graphics
        && !context.executables.is_empty()
        && !gpu_preference_applied(&context.executables)
}
