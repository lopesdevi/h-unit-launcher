use crate::{diagnostics, library::GameEntry, state::StateManager};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tauri::State;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Build {
    path: String,
    directory: String,
    sha256: String,
    architecture: String,
    added: u64,
}

fn digest(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn file_hash(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let count = file.read(&mut buf).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&buf[..count]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl Build {
    fn inspect(path: String, directory: String) -> Result<Self, String> {
        let p = Path::new(&path);
        if !p.is_absolute() || !path.to_lowercase().ends_with(".exe") || !p.is_file() {
            return Err("Selecione um executável Windows.".into());
        }
        let report = diagnostics::inspect_executable(p);
        if !report.readable {
            return Err("Executável inválido ou ilegível.".into());
        }
        Ok(Self {
            sha256: file_hash(p)?,
            architecture: report.architecture,
            path,
            directory,
            added: crate::library::unix_time(),
        })
    }
    fn verify(&self) -> Result<(), String> {
        if file_hash(Path::new(&self.path))? != self.sha256 {
            return Err(
                "A build mudou. Confira sua procedência antes de importá-la novamente.".into(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub fps: u16,
    pub sync: i8,
    pub latency: u8,
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !(24..=360).contains(&self.fps) || !(-1..=1).contains(&self.sync) || self.latency > 3 {
            return Err("Preset fora dos limites.".into());
        }
        Ok(())
    }
    fn apply(&self, input: &str) -> Result<String, String> {
        self.validate()?;
        let mut result = input.to_owned();
        if input.lines().any(|line| line.trim().starts_with('[')) {
            return Err("Configuração por seções exige edição manual.".into());
        }
        for (key, value) in [
            ("dxgi.maxFrameRate", self.fps.to_string()),
            ("dxgi.syncInterval", self.sync.to_string()),
            ("dxgi.maxFrameLatency", self.latency.to_string()),
        ] {
            let mut found = false;
            let mut out = String::new();
            for line in result.split_inclusive('\n') {
                if line.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
                    if found {
                        return Err(format!("Parâmetro duplicado: {key}"));
                    }
                    found = true;
                    out.push_str(&format!("{key} = {value}\n"));
                } else {
                    out.push_str(line);
                }
            }
            if !found {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&format!("{key} = {value}\n"));
            }
            result = out;
        }
        Ok(result)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Studio {
    builds: Vec<Build>,
    profiles: std::collections::BTreeMap<String, Vec<Revision>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Revision {
    sha256: String,
    settings: Settings,
    created: u64,
}

fn config(base: &Path, hash: &str) -> Result<PathBuf, String> {
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Hash inválido.".into());
    }
    Ok(base.join("graphics").join(format!("{hash}.conf")))
}

fn source(game: &GameEntry) -> PathBuf {
    let directory = if game.working_directory.is_empty() {
        Path::new(&game.executable)
            .parent()
            .unwrap_or(Path::new(""))
    } else {
        Path::new(&game.working_directory)
    };
    directory.join("dxvk.conf")
}

// Turing publishes source only. Register a user-selected build as a standalone
// library entry. Never download, compile or execute third-party setup scripts.
#[tauri::command(async)]
pub fn register_turing(
    state: State<StateManager>,
    program: String,
    title: String,
) -> Result<GameEntry, String> {
    let hw = state.hardware();
    let gpu = hw.primary_gpu.as_ref().ok_or("GPU não detectada.")?;
    if gpu.vendor != crate::hardware::GpuVendor::Nvidia || gpu.integrated {
        return Err("Este perfil é destinado a uma GPU NVIDIA dedicada.".into());
    }
    let mut entry = crate::library::entry_from_executable(&program)?;
    let build = Build::inspect(program.clone(), entry.working_directory.clone())?;
    if !Path::new(&program)
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("victory.exe"))
        || build.architecture != "x64"
    {
        return Err("Selecione victory.exe x64 compilado a partir do VIctory-Turing.".into());
    }
    if !Path::new(&title).is_absolute()
        || !Path::new(&title).is_file()
        || !title.to_lowercase().ends_with(".exe")
        || title.eq_ignore_ascii_case(&program)
        || title.contains('"')
    {
        return Err("Escolha um executável de jogo diferente do runtime.".into());
    }
    let runtime = crate::advisor::analyze_locally(&hw, &[]);
    entry.name = "VIctory-Turing · Local".into();
    let profile = &mut entry.profiles[0];
    profile.name = format!("Turing · {}", runtime.console_profile);
    profile.arguments = turing_args(&title, &runtime.console_profile);
    if gpu.vram_mb <= 6144 && hw.memory.total_mb <= 24576 {
        for (name, value) in [
            ("VICTORY_TEXTURE_BUDGET_MB", "1500"),
            ("VICTORY_WINDOW_KB", "64"),
            ("VICTORY_CARD_BUFFERS_MB", "1400"),
        ] {
            profile
                .environment
                .push(crate::library::EnvironmentVariable {
                    name: name.into(),
                    value: value.into(),
                });
        }
    }
    crate::library::validate_entry(&entry)?;
    state.update(|db| {
        if db
            .games
            .iter()
            .any(|g| g.executable.eq_ignore_ascii_case(&program))
        {
            return Err("Este executável já está na biblioteca.".into());
        }
        db.studios
            .entry(entry.id.clone())
            .or_default()
            .builds
            .push(build);
        db.games.push(entry.clone());
        Ok(entry)
    })
}
fn turing_args(title: &str, console: &str) -> String {
    format!("run \"{title}\" --console {console} --execute")
}

#[test]
fn turing_title_is_one_argument() {
    let title = r"C:\Games with spaces\title.exe";
    assert_eq!(
        crate::library::split_arguments(&turing_args(title, "series-s")),
        ["run", title, "--console", "series-s", "--execute"]
    );
}

pub fn prepare(state: &StateManager, game: &GameEntry) -> Result<Option<PathBuf>, String> {
    let snapshot = state.snapshot();
    let Some(studio) = snapshot.studios.get(&game.id) else {
        return Ok(None);
    };
    if let Some(build) = studio
        .builds
        .iter()
        .find(|b| b.path.eq_ignore_ascii_case(&game.executable))
    {
        build.verify()?;
    }
    let Some(current) = studio
        .profiles
        .get(&game.active_profile)
        .and_then(|v| v.last())
    else {
        return Ok(None);
    };
    let file = config(state.base_directory(), &current.sha256)?;
    if file_hash(&file)? != current.sha256 {
        return Err("Preset alterado. Reverta antes de jogar.".into());
    }
    Ok(Some(file))
}

#[tauri::command(async)]
pub fn studio_action(
    state: State<StateManager>,
    entry_id: String,
    action: String,
    path: Option<String>,
    settings: Option<Settings>,
) -> Result<Studio, String> {
    change(&state, entry_id, action, path, settings)
}
pub(crate) fn change(
    state: &StateManager,
    entry_id: String,
    action: String,
    path: Option<String>,
    settings: Option<Settings>,
) -> Result<Studio, String> {
    if action != "list" && state.running().is_some() {
        return Err("Feche o jogo antes de editar.".into());
    }
    let game = state.game(&entry_id)?;
    let mut studio = state
        .snapshot()
        .studios
        .get(&entry_id)
        .cloned()
        .unwrap_or_default();
    let previous = serde_json::to_value(&studio).unwrap();
    let path = path.unwrap_or_default();
    let mut replacement = None;
    match action.as_str() {
        "list" => return Ok(studio),
        "import" => {
            let directory = Path::new(&path)
                .parent()
                .ok_or("Pasta inválida.")?
                .to_string_lossy()
                .into_owned();
            if studio.builds.len() >= 32
                || studio
                    .builds
                    .iter()
                    .any(|b| b.path.eq_ignore_ascii_case(&path))
            {
                return Err("Build repetida ou limite atingido.".into());
            }
            if !studio
                .builds
                .iter()
                .any(|b| b.path.eq_ignore_ascii_case(&game.executable))
                && !game.executable.eq_ignore_ascii_case(&path)
            {
                studio.builds.push(Build::inspect(
                    game.executable.clone(),
                    game.working_directory.clone(),
                )?);
            }
            studio.builds.push(Build::inspect(path, directory)?);
        }
        "activate" | "verify" | "remove" => {
            let build = studio
                .builds
                .iter()
                .find(|b| b.path == path)
                .ok_or("Build desconhecida.")?;
            if action == "remove" {
                if game.executable.eq_ignore_ascii_case(&path) {
                    return Err("Selecione outra build antes de remover.".into());
                }
                studio.builds.retain(|b| b.path != path);
            } else {
                build.verify()?;
                if action == "verify" {
                    return Ok(studio);
                }
                replacement = Some((path, build.directory.clone()));
            }
        }
        "apply" | "rollback" | "disable" => {
            let history = studio
                .profiles
                .entry(game.active_profile.clone())
                .or_default();
            if action == "apply" {
                let settings = settings.ok_or("Preset ausente.")?;
                let original = source(&game);
                let text = if original.try_exists().map_err(|e| e.to_string())? {
                    if original.metadata().map_err(|e| e.to_string())?.len() > 262144 {
                        return Err("dxvk.conf grande demais.".into());
                    }
                    fs::read_to_string(original).map_err(|e| e.to_string())?
                } else {
                    String::new()
                };
                let output = settings.apply(&text)?;
                let sha256 = digest(output.as_bytes());
                let target = config(state.base_directory(), &sha256)?;
                fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
                if !target.exists() {
                    use std::io::Write;
                    fs::File::create_new(&target)
                        .and_then(|mut f| f.write_all(output.as_bytes()))
                        .map_err(|e| e.to_string())?;
                }
                if file_hash(&target)? != sha256 {
                    return Err("Falha ao verificar preset.".into());
                }
                history.push(Revision {
                    sha256,
                    settings,
                    created: crate::library::unix_time(),
                });
                if history.len() > 20 {
                    history.remove(0);
                }
            } else if action == "rollback" {
                history.pop();
            } else {
                history.clear();
            }
        }
        _ => return Err("Ação inválida.".into()),
    }
    state.update(|data| {
        let current = data.studios.entry(entry_id.clone()).or_default();
        let stored = data
            .games
            .iter_mut()
            .find(|g| g.id == entry_id)
            .ok_or("Jogo removido.")?;
        if serde_json::to_value(&*current).unwrap() != previous
            || stored.active_profile != game.active_profile
            || stored.executable != game.executable
        {
            return Err("Dados alterados. Reabra a página.".into());
        }
        if let Some((exe, dir)) = replacement {
            stored.executable = exe;
            stored.working_directory = dir;
        }
        *current = studio.clone();
        Ok(studio)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_preserves_unknown_and_rejects_ambiguity() {
        let mut s = Settings {
            fps: 60,
            sync: -1,
            latency: 1,
        };
        let value = s
            .apply("# keep\r\nother = 2\r\ndxgi.maxFrameRate = 30")
            .unwrap();
        assert!(value.starts_with("# keep\r\nother = 2\r\ndxgi.maxFrameRate = 60\n"));
        assert_eq!(value, s.apply(&value).unwrap());
        assert!(s.apply("[game.exe]\n").is_err());
        assert!(s
            .apply("dxgi.maxFrameRate=60\ndxgi.maxFrameRate=90")
            .is_err());
        s.fps = 0;
        assert!(s.apply("").is_err());
    }
    #[test]
    fn profile_roundtrip() {
        let base = std::env::temp_dir().join(crate::library::new_identifier());
        fs::create_dir(&base).unwrap();
        let state = StateManager::new(base.clone());
        let mut game = crate::library::entry_from_executable(
            std::env::current_exe().unwrap().to_str().unwrap(),
        )
        .unwrap();
        game.working_directory = base.display().to_string();
        let input = base.join("dxvk.conf");
        fs::write(&input, b"custom = True").unwrap();
        state
            .update(|db| {
                db.games.push(game.clone());
                Ok(())
            })
            .unwrap();
        let apply = |fps| {
            change(
                &state,
                game.id.clone(),
                "apply".into(),
                None,
                Some(Settings {
                    fps,
                    sync: -1,
                    latency: 1,
                }),
            )
            .unwrap()
        };
        apply(60);
        let first = prepare(&state, &game).unwrap().unwrap();
        assert!(fs::read_to_string(&first)
            .unwrap()
            .contains("custom = True"));
        apply(120);
        assert_ne!(prepare(&state, &game).unwrap().unwrap(), first);
        change(&state, game.id.clone(), "rollback".into(), None, None).unwrap();
        assert_eq!(
            prepare(&StateManager::new(base.clone()), &game)
                .unwrap()
                .unwrap(),
            first
        );
        assert_eq!(fs::read(&input).unwrap(), b"custom = True");
        change(&state, game.id.clone(), "disable".into(), None, None).unwrap();
        assert!(prepare(&state, &game).unwrap().is_none());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn verify_current_build() {
        let b = Build::inspect(
            std::env::current_exe().unwrap().display().to_string(),
            String::new(),
        )
        .unwrap();
        b.verify().unwrap();
        assert!(Build {
            sha256: String::new(),
            ..b
        }
        .verify()
        .is_err());
    }
}
