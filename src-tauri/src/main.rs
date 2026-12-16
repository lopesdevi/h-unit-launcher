#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(non_upper_case_globals)]

mod adapters;
mod advisor;
mod archive;
mod bench;
mod catalog;
mod components;
mod console;
mod covers;
mod crash;
mod device;
mod diagnostics;
mod frames;
mod hardware;
mod launcher;
mod library;
mod monitor;
mod optimizer;
mod packages;
mod presets;
mod process;
mod saves;
mod state;
mod studio;
mod updater;

use advisor::Analysis;
use diagnostics::{Check, ExecutableReport};
use hardware::HardwareProfile;
use library::GameEntry;
use monitor::MonitorManager;
use optimizer::{OptimizerContext, TweakStatus};
use saves::BackupInfo;
use serde::Serialize;
use state::{RunningGame, StateManager};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use updater::UpdateStatus;

#[derive(Serialize)]
struct Overview {
    version: String,
    hardware: HardwareProfile,
    games: Vec<GameEntry>,
    running: Option<RunningGame>,
    proxy_configured: bool,
    update_configured: bool,
}

#[derive(Serialize)]
struct Inspection {
    storage: Option<String>,
    free_mb: u64,
    report: ExecutableReport,
    checks: Vec<Check>,
}

fn optimizer_context(state: &StateManager) -> OptimizerContext {
    OptimizerContext {
        snapshot_path: state.base_directory().join("optimizer.json"),
        executables: state.executables(),
        hardware: state.hardware(),
    }
}

#[tauri::command]
fn overview(app: AppHandle, state: State<StateManager>) -> Overview {
    Overview {
        version: app.package_info().version.to_string(),
        hardware: state.hardware(),
        games: state.snapshot().games,
        running: state.running(),
        proxy_configured: advisor::proxy_url().is_some(),
        update_configured: updater::is_configured(&app),
    }
}

#[tauri::command(async)]
fn refresh_hardware(state: State<StateManager>) -> HardwareProfile {
    state.refresh_hardware()
}

/// Executable of the game build inside a folder the user picked.
#[tauri::command(async)]
fn locate_game(folder: String) -> Result<String, String> {
    library::locate_executable(std::path::Path::new(&folder)).map(|p| p.display().to_string())
}

#[tauri::command]
fn add_game(state: State<StateManager>, executable: String) -> Result<GameEntry, String> {
    let entry = library::entry_from_executable(&executable)?;
    state.update(|launcher_state| {
        if launcher_state
            .games
            .iter()
            .any(|game| game.executable.eq_ignore_ascii_case(&executable))
        {
            return Err("Este executável já está na biblioteca.".to_string());
        }
        launcher_state.games.push(entry.clone());
        Ok(entry)
    })
}

#[tauri::command]
fn save_game(state: State<StateManager>, entry: GameEntry) -> Result<GameEntry, String> {
    library::validate_entry(&entry)?;
    state.update(|launcher_state| {
        let stored = launcher_state
            .games
            .iter_mut()
            .find(|game| game.id == entry.id)
            .ok_or("Jogo não encontrado na biblioteca.")?;
        stored.name = entry.name.trim().to_string();
        stored.executable = entry.executable;
        stored.working_directory = entry.working_directory;
        stored.save_directories = entry.save_directories;
        stored.profiles = entry.profiles;
        stored.active_profile = entry.active_profile;
        stored.requirements = entry.requirements;
        stored.automatic_backup = entry.automatic_backup;
        Ok(stored.clone())
    })
}

#[tauri::command]
fn remove_game(state: State<StateManager>, entry_id: String) -> Result<(), String> {
    if state
        .running()
        .is_some_and(|running| running.entry_id == entry_id)
    {
        return Err("Feche o jogo antes de removê-lo da biblioteca.".to_string());
    }
    let cover = state.game(&entry_id).ok().and_then(|game| game.cover);
    state.update(|launcher_state| {
        launcher_state.studios.remove(&entry_id);
        launcher_state.games.retain(|game| game.id != entry_id);
        Ok(())
    })?;
    if let Some(cover) = cover {
        covers::remove(state.base_directory(), &cover);
    }
    Ok(())
}

#[tauri::command(async)]
fn set_cover(
    state: State<StateManager>,
    entry_id: String,
    image: String,
) -> Result<GameEntry, String> {
    let previous = state.game(&entry_id)?.cover;
    let file_name = covers::store(state.base_directory(), &entry_id, Path::new(&image))?;
    if let Some(previous) = previous.filter(|previous| *previous != file_name) {
        covers::remove(state.base_directory(), &previous);
    }
    state.update(|launcher_state| {
        let stored = launcher_state
            .games
            .iter_mut()
            .find(|game| game.id == entry_id)
            .ok_or("Jogo não encontrado na biblioteca.")?;
        stored.cover = Some(file_name);
        Ok(stored.clone())
    })
}

#[tauri::command(async)]
fn clear_cover(state: State<StateManager>, entry_id: String) -> Result<GameEntry, String> {
    if let Some(cover) = state.game(&entry_id)?.cover {
        covers::remove(state.base_directory(), &cover);
    }
    state.update(|launcher_state| {
        let stored = launcher_state
            .games
            .iter_mut()
            .find(|game| game.id == entry_id)
            .ok_or("Jogo não encontrado na biblioteca.")?;
        stored.cover = None;
        Ok(stored.clone())
    })
}

#[tauri::command(async)]
fn game_covers(state: State<StateManager>) -> BTreeMap<String, String> {
    let entries: Vec<(String, Option<String>)> = state
        .snapshot()
        .games
        .into_iter()
        .map(|game| (game.id, game.cover))
        .collect();
    covers::load(state.base_directory(), &entries)
}

#[tauri::command(async)]
fn inspect_game(state: State<StateManager>, entry_id: String) -> Result<Inspection, String> {
    let entry = state.game(&entry_id)?;
    let report = diagnostics::inspect_executable(Path::new(&entry.executable));
    let checks = diagnostics::compatibility(&entry, &report, &state.hardware());
    let path = Path::new(&entry.executable)
        .parent()
        .ok_or("Diretório inválido.")?;
    Ok(Inspection {
        report,
        checks,
        storage: hardware::storage(path),
        free_mb: hardware::free_space_mb(path),
    })
}

#[tauri::command]
fn launch_game(app: AppHandle, entry_id: String) -> Result<RunningGame, String> {
    launcher::launch(&app, &entry_id)
}

#[tauri::command(async)]
fn stop_game(app: AppHandle) -> Result<(), String> {
    launcher::stop(&app)
}

#[tauri::command(async)]
fn list_tweaks(state: State<StateManager>) -> Vec<TweakStatus> {
    optimizer::list(&optimizer_context(&state))
}

#[tauri::command(async)]
fn apply_tweak(state: State<StateManager>, id: String) -> Result<Vec<TweakStatus>, String> {
    let _guard = state
        .operations
        .try_lock()
        .map_err(|_| "Outra operação em andamento.")?;
    let context = optimizer_context(&state);
    optimizer::apply(&context, &id)?;
    Ok(optimizer::list(&context))
}

#[tauri::command(async)]
fn revert_tweak(state: State<StateManager>, id: String) -> Result<Vec<TweakStatus>, String> {
    let _guard = state
        .operations
        .try_lock()
        .map_err(|_| "Outra operação em andamento.")?;
    let context = optimizer_context(&state);
    optimizer::revert(&context, &id)?;
    Ok(optimizer::list(&context))
}

#[tauri::command(async)]
fn applied_tweaks(state: State<StateManager>) -> Vec<String> {
    optimizer::applied_by_launcher(&optimizer_context(&state))
}

#[tauri::command(async)]
fn system_checks(state: State<StateManager>) -> Vec<Check> {
    let system_drive =
        PathBuf::from(std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string()) + "\\");
    diagnostics::system_checks(
        &state.hardware(),
        &state.executables(),
        hardware::free_space_mb(&system_drive),
    )
}

#[tauri::command(async)]
fn discover_saves(state: State<StateManager>, entry_id: String) -> Result<Vec<String>, String> {
    Ok(saves::discover(&state.game(&entry_id)?))
}

#[tauri::command(async)]
fn list_backups(state: State<StateManager>, entry_id: String) -> Result<Vec<BackupInfo>, String> {
    saves::list(state.base_directory(), &entry_id)
}

#[tauri::command(async)]
fn create_backup(
    state: State<StateManager>,
    entry_id: String,
    name: String,
    details: Option<saves::SaveDetails>,
) -> Result<BackupInfo, String> {
    saves::create_named(
        state.base_directory(),
        &state.game(&entry_id)?,
        &name,
        details.unwrap_or_default(),
    )
}

#[tauri::command(async)]
fn restore_backup(
    state: State<StateManager>,
    entry_id: String,
    backup_id: String,
) -> Result<BackupInfo, String> {
    if state
        .running()
        .is_some_and(|running| running.entry_id == entry_id)
    {
        return Err("Feche o jogo antes de restaurar um backup.".to_string());
    }
    let _guard = state
        .operations
        .try_lock()
        .map_err(|_| "Outra operação em andamento.")?;
    if state.running().is_some() {
        return Err("Feche o jogo antes de restaurar.".into());
    }
    saves::restore(state.base_directory(), &state.game(&entry_id)?, &backup_id)
}

#[tauri::command(async)]
fn delete_backup(
    state: State<StateManager>,
    entry_id: String,
    backup_id: String,
) -> Result<(), String> {
    saves::delete(state.base_directory(), &entry_id, &backup_id)
}

#[tauri::command(async)]
fn export_backup(
    state: State<StateManager>,
    entry_id: String,
    backup_id: String,
    destination: String,
) -> Result<(), String> {
    saves::export(
        state.base_directory(),
        &entry_id,
        &backup_id,
        Path::new(&destination),
    )
}

#[tauri::command(async)]
fn import_backup(
    state: State<StateManager>,
    entry_id: String,
    archive: String,
) -> Result<BackupInfo, String> {
    saves::import(
        state.base_directory(),
        &state.game(&entry_id)?,
        Path::new(&archive),
    )
}

#[tauri::command]
async fn analyze_hardware(
    state: State<'_, StateManager>,
    use_assistant: bool,
) -> Result<Analysis, String> {
    let hardware = state.hardware();
    let catalog = catalog::load(state.base_directory(), false).await?;
    let ranking = components::ranking(&catalog.components, &hardware);
    let local = advisor::current_analysis(state.base_directory(), &hardware, &ranking);
    if !use_assistant || local.reused {
        return Ok(local);
    }
    match advisor::analyze_with_proxy(&hardware, &ranking, state.base_directory()).await {
        Ok(analysis) => Ok(analysis),
        Err(error) => Ok(Analysis {
            note: error,
            ..local
        }),
    }
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<UpdateStatus, String> {
    updater::check(&app).await
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, StateManager>,
    version: String,
) -> Result<(), String> {
    if state.running().is_some() {
        return Err("Feche o jogo antes de atualizar o launcher.".to_string());
    }
    updater::install(&app, &version).await
}

#[tauri::command]
fn open_link(key: String) -> Result<(), String> {
    let (_, url) = diagnostics::links
        .iter()
        .find(|(name, _)| *name == key)
        .ok_or("Link desconhecido.")?;
    process::run_hidden("rundll32.exe", &["url.dll,FileProtocolHandler", url]).map(|_| ())
}

#[tauri::command]
fn open_mod_source(repository: String) -> Result<(), String> {
    let url = mod_source_url(&repository)?;
    process::run_hidden("rundll32.exe", &["url.dll,FileProtocolHandler", &url]).map(|_| ())
}

fn mod_source_url(repository: &str) -> Result<String, String> {
    let repository = repository
        .strip_prefix("https://github.com/")
        .unwrap_or(repository)
        .trim_end_matches(".git");
    let mut parts = repository.split('/');
    let (Some(owner), Some(repo), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err("Use um endereço de repositório GitHub com autor e projeto.".into());
    };
    let valid = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
    };
    if !valid(owner) || !valid(repo) {
        return Err("Endereço de repositório inválido.".into());
    }
    Ok(format!("https://github.com/{owner}/{repo}"))
}

#[tauri::command]
fn open_backup_folder(state: State<StateManager>, entry_id: String) -> Result<(), String> {
    let game = state.game(&entry_id)?;
    let folder = saves::game_directory(state.base_directory(), &game.id)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_directory(state: State<StateManager>, path: String) -> Result<(), String> {
    let games = state.snapshot().games;
    let known = games
        .iter()
        .any(|game| game.working_directory == path || game.save_directories.contains(&path))
        || Path::new(&path) == state.base_directory();
    if !known || !Path::new(&path).is_dir() {
        return Err("Pasta fora da biblioteca.".to_string());
    }
    std::process::Command::new("explorer.exe")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn data_directory(state: State<StateManager>) -> String {
    state.base_directory().to_string_lossy().to_string()
}

#[tauri::command(async)]
fn background_processes() -> Vec<optimizer::ProcessLoad> {
    optimizer::background_load(10)
}

/// Technical report without user names, paths, game names or file contents.
#[tauri::command(async)]
fn export_diagnostics(state: State<StateManager>) -> Result<String, String> {
    let hw = state.refresh_hardware();
    let snapshot = state.snapshot();
    let catalog = catalog::cached(state.base_directory())?;
    let system_drive =
        PathBuf::from(std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string()) + "\\");
    let data = serde_json::json!({
        "version":env!("CARGO_PKG_VERSION"),"windows_build":hw.system.os_build,
        "virtual_machine":hw.system.virtual_machine,"cloud_instance":hw.system.cloud_instance,
        "display":hw.display,"memory":hw.memory,"cpu_threads":hw.cpu.logical_cores,"x86_64_v3":hw.cpu.x86_64_v3,
        "adapters":hw.gpus.iter().map(|g|serde_json::json!({"vendor":g.vendor,"device":g.device_id,"segment":g.segment,
            "driver":g.driver_version,"vram_mb":g.vram_mb,"caps":g.caps,"upscalers":g.upscalers})).collect::<Vec<_>>(),
        "catalog_version":catalog.version,
        "runtimes":snapshot.runtimes.active,
        "compatibility":components::ranking(&catalog.components,&hw).iter().map(|c|serde_json::json!({"component":c.component,"status":c.status})).collect::<Vec<_>>(),
        "checks":diagnostics::system_checks(&hw,&state.executables(),hardware::free_space_mb(&system_drive)).iter().map(|c|serde_json::json!({"level":c.level,"title":c.title})).collect::<Vec<_>>(),
        "sessions":snapshot.games.iter().flat_map(|g|g.sessions.iter().take(5)).map(|s|serde_json::json!({
            "duration_seconds":s.duration_seconds,"exit_code":format!("0x{:08X}",s.exit_code as u32),"runtime":s.config_id,
            "peak_memory_mb":s.peak_memory_mb,"peak_vram_mb":s.peak_vram_mb,"fps":s.frames.as_ref().map(|f|f.fps)})).collect::<Vec<_>>(),
    });
    let file = format!("diagnostico-{}.json", library::new_identifier());
    std::fs::write(
        state.base_directory().join(&file),
        serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(file)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(Some(screen)) = window.current_monitor() {
                    let area = screen.work_area();
                    let size = area.size.to_logical::<f64>(screen.scale_factor());
                    if size.width < 1240. || size.height < 800. {
                        let _ = window.set_size(tauri::LogicalSize::new(
                            size.width.min(1240.),
                            size.height.min(800.),
                        ));
                        let _ = window.center();
                    }
                }
            }
            let base_directory = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&base_directory)?;
            let state = StateManager::new(base_directory);
            let primary_gpu = state.hardware().primary_gpu;
            app.manage(state);
            app.manage(MonitorManager::new());
            app.manage(console::ConsoleManager::new());
            monitor::start(app.handle().clone(), primary_gpu);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            export_diagnostics,
            background_processes,
            studio::studio_action,
            studio::register_turing,
            packages::package_action,
            catalog::catalog,
            components::components,
            components::component_action,
            components::component_verify,
            components::open_component_link,
            adapters::graphics_state,
            console::console_snapshot,
            console::console_history,
            console::console_load,
            console::console_report,
            console::console_reveal,
            bench::bench_list,
            bench::bench_load,
            bench::bench_summary,
            bench::bench_export,
            bench::bench_reveal,
            adapters::graphics_action,
            refresh_hardware,
            locate_game,
            add_game,
            save_game,
            remove_game,
            set_cover,
            clear_cover,
            game_covers,
            inspect_game,
            launch_game,
            stop_game,
            list_tweaks,
            apply_tweak,
            revert_tweak,
            applied_tweaks,
            system_checks,
            discover_saves,
            list_backups,
            create_backup,
            restore_backup,
            delete_backup,
            export_backup,
            import_backup,
            analyze_hardware,
            check_update,
            install_update,
            open_link,
            open_mod_source,
            open_backup_folder,
            reveal_directory,
            data_directory,
        ])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o H-Unit Launcher");
}

#[test]
#[ignore = "exports local hardware for the isolated visual test"]
fn visual_snapshot() {
    let dir = PathBuf::from(std::env::var_os("HUNIT_VISUAL_DIR").unwrap());
    let base = dir.join(library::new_identifier());
    std::fs::create_dir(&base).unwrap();
    std::fs::create_dir(base.join("data")).unwrap();
    let state = StateManager::new(base.join("data"));
    let hw = state.hardware();
    assert!(hw.memory.total_mb > 0);
    let exe = std::env::current_exe().unwrap();
    let mut entry = library::entry_from_executable(exe.to_str().unwrap()).unwrap();
    entry.name = "H-Unit • Validação de compatibilidade e restauração de progresso".into();
    let slot = base.join("slot");
    std::fs::create_dir(&slot).unwrap();
    std::fs::write(slot.join("sample.sav"), b"test").unwrap();
    entry.save_directories.push(slot.display().to_string());
    state
        .update(|db| {
            db.games.push(entry.clone());
            Ok(())
        })
        .unwrap();
    let save = saves::create(state.base_directory(), &entry, "Sessão de teste", false).unwrap();
    let inventory = tauri::async_runtime::block_on(components::inventory(&state)).unwrap();
    let recommended = serde_json::to_value(&inventory).unwrap()["recommended"].clone();
    state
        .update(|db| {
            db.graphics.entry(entry.id.clone()).or_default().component =
                recommended.as_str().map(str::to_string);
            Ok(())
        })
        .unwrap();
    let graphics_view = adapters::view(&state, &entry.id).unwrap();
    let report = diagnostics::inspect_executable(&exe);
    assert!(report.readable);
    let inspection = Inspection {
        checks: diagnostics::compatibility(&entry, &report, &hw),
        report,
        storage: hardware::storage(&base),
        free_mb: hardware::free_space_mb(&base),
    };
    let snapshot = serde_json::json!({
        "game":entry,
        "inspect_game":inspection,
        "list_backups":[save],
        "studio_action":studio::change(&state,entry.id.clone(),"list".into(),None,None).unwrap(),
        "samples":monitor::live_samples(hw.primary_gpu.clone()),
        "overview": Overview{version:env!("CARGO_PKG_VERSION").into(),hardware:hw.clone(),games:vec![],running:None,proxy_configured:false,update_configured:true},
        "analyze_hardware":advisor::analyze_locally(&hw, &components::ranking(&catalog::embedded().unwrap().components, &hw)),
        "system_checks":diagnostics::system_checks(&hw,&[],hardware::free_space_mb(&dir)),
        "list_tweaks":optimizer::list(&optimizer_context(&state)),
        "applied_tweaks":[], "game_covers":{}, "package_action":{"installed":[],"tools":{}},
        "catalog":catalog::cached(&dir).unwrap(),
        "components":inventory,
        "graphics_state":graphics_view,
        "background_processes":optimizer::background_load(8)
    });
    std::fs::remove_dir_all(&base).unwrap();
    std::fs::write(
        dir.join("snapshot.json"),
        serde_json::to_vec(&snapshot).unwrap(),
    )
    .unwrap();
}

#[cfg(test)]
mod mod_source_tests {
    use super::mod_source_url;

    #[test]
    fn mod_source_links_are_limited_to_github_repository_paths() {
        assert_eq!(
            mod_source_url("https://github.com/example/project.git").unwrap(),
            "https://github.com/example/project"
        );
        assert!(mod_source_url("https://example.com/a/b").is_err());
        assert!(mod_source_url("example/../project").is_err());
        assert!(mod_source_url("example/project?download=1").is_err());
        assert!(mod_source_url("example/project/subpath").is_err());
    }
}
