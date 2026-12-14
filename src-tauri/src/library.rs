use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const priorities: &[&str] = &["normal", "above_normal", "high"];
pub const gpu_preferences: &[&str] = &["default", "high_performance", "power_saving"];

static identifier_counter: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EnvironmentVariable {
    pub name: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub arguments: String,
    pub environment: Vec<EnvironmentVariable>,
    pub priority: String,
    pub gpu_preference: String,
    pub disable_fullscreen_optimizations: bool,
    pub high_dpi_aware: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Requirements {
    pub min_vram_gb: u32,
    pub min_ram_gb: u32,
    pub needs_ray_tracing: bool,
    pub needs_mesh_shaders: bool,
    pub needs_avx2: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SessionRecord {
    pub started_at: u64,
    pub duration_seconds: u64,
    pub exit_code: i64,
    pub profile_name: String,
    pub average_cpu_percent: f32,
    pub average_gpu_percent: Option<f32>,
    pub peak_memory_mb: u64,
    pub peak_vram_mb: Option<u64>,
    #[serde(default)]
    pub frames: Option<crate::frames::Metrics>,
    #[serde(default)]
    pub frame_note: Option<String>,
    #[serde(default)]
    pub config_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GameEntry {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub working_directory: String,
    pub save_directories: Vec<String>,
    pub profiles: Vec<Profile>,
    pub active_profile: String,
    pub requirements: Requirements,
    pub automatic_backup: bool,
    pub added_at: u64,
    pub last_played: Option<u64>,
    pub play_seconds: u64,
    pub sessions: Vec<SessionRecord>,
    #[serde(default)]
    pub cover: Option<String>,
}

pub fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub fn new_identifier() -> String {
    let nanoseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!(
        "{:x}{:02x}",
        nanoseconds,
        identifier_counter.fetch_add(1, Ordering::Relaxed) % 256
    )
}

pub fn default_profile() -> Profile {
    Profile {
        id: new_identifier(),
        name: "Padrão".to_string(),
        arguments: String::new(),
        environment: Vec::new(),
        priority: "normal".to_string(),
        gpu_preference: "high_performance".to_string(),
        disable_fullscreen_optimizations: false,
        high_dpi_aware: false,
    }
}

/// The GDK manifest beside a game build, when present and reasonably small.
fn game_config(folder: &Path) -> Option<String> {
    let file = folder.join("MicrosoftGame.config");
    if std::fs::metadata(&file).ok()?.len() > 1 << 20 {
        return None;
    }
    std::fs::read_to_string(file).ok()
}

/// Values of `attribute` on every `<element ...>` tag, matching whole attribute names only.
fn attribute_values<'a>(text: &'a str, element: &str, attribute: &str) -> Vec<&'a str> {
    let open = format!("<{element}");
    let needle = format!("{attribute}=\"");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let end = after.find('>').unwrap_or(after.len());
        let tag = &after[..end];
        if tag.starts_with(char::is_whitespace) {
            let value = tag
                .match_indices(&needle)
                .find(|(i, _)| tag[..*i].ends_with(char::is_whitespace))
                .map(|(i, _)| &tag[i + needle.len()..])
                .and_then(|value| value.find('"').map(|close| &value[..close]));
            out.extend(value);
        }
        rest = &after[end..];
    }
    out
}

fn is_exe(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
}

/// Finds the game executable in a build folder: the `<Executable Name>` listed by the GDK
/// manifest, or the only .exe in the folder.
pub fn locate_executable(folder: &Path) -> Result<std::path::PathBuf, String> {
    if !folder.is_dir() {
        return Err("Pasta não encontrada.".into());
    }
    if let Some(text) = game_config(folder) {
        for name in attribute_values(&text, "Executable", "Name") {
            let relative = Path::new(name);
            let safe = !name.is_empty()
                && name.len() <= 260
                && relative.is_relative()
                && relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)));
            if safe && is_exe(&folder.join(relative)) {
                return Ok(folder.join(relative));
            }
        }
    }
    let executables: Vec<std::path::PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| is_exe(path))
        .collect();
    match executables.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err("Nenhum executável nesta pasta. Escolha a pasta onde está o .exe do jogo.".into()),
        _ => Err("Esta pasta tem mais de um executável e nenhum MicrosoftGame.config indicando qual é o jogo. Escolha o arquivo .exe.".into()),
    }
}

/// Display name from the GDK manifest, when it is plain text and not a resource reference.
fn display_name(folder: &Path) -> Option<String> {
    let text = game_config(folder)?;
    attribute_values(&text, "ShellVisuals", "DefaultDisplayName")
        .into_iter()
        .map(str::trim)
        .find(|name| {
            !name.is_empty()
                && name.len() <= 64
                && !name.starts_with("ms-resource:")
                && !name.chars().any(char::is_control)
        })
        .map(String::from)
}

pub fn entry_from_executable(executable: &str) -> Result<GameEntry, String> {
    let path = Path::new(executable);
    if !is_exe(path) {
        return Err("Selecione um arquivo .exe existente.".to_string());
    }
    let profile = default_profile();
    Ok(GameEntry {
        id: new_identifier(),
        name: path
            .parent()
            .and_then(display_name)
            .or_else(|| {
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| "Jogo".to_string()),
        executable: executable.to_string(),
        working_directory: path
            .parent()
            .map(|parent| parent.to_string_lossy().to_string())
            .unwrap_or_default(),
        save_directories: Vec::new(),
        active_profile: profile.id.clone(),
        profiles: vec![profile],
        requirements: Requirements::default(),
        automatic_backup: false,
        added_at: unix_time(),
        last_played: None,
        play_seconds: 0,
        sessions: Vec::new(),
        cover: None,
    })
}

fn is_valid_variable_name(name: &str) -> bool {
    let mut characters = name.chars();
    let starts_well = characters
        .next()
        .is_some_and(|character| character.is_ascii_alphabetic() || character == '_');
    starts_well
        && name.len() <= 64
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub fn validate_profile(profile: &Profile) -> Result<(), String> {
    if profile.name.trim().is_empty() || profile.name.chars().count() > 40 {
        return Err("O nome do perfil precisa ter entre 1 e 40 caracteres.".to_string());
    }
    if !priorities.contains(&profile.priority.as_str()) {
        return Err(format!("Prioridade inválida: {}", profile.priority));
    }
    if !gpu_preferences.contains(&profile.gpu_preference.as_str()) {
        return Err(format!(
            "Preferência de GPU inválida: {}",
            profile.gpu_preference
        ));
    }
    if profile.arguments.len() > 2048 || profile.arguments.contains(['\r', '\n', '\0']) {
        return Err("Argumentos de inicialização inválidos.".to_string());
    }
    if profile.environment.len() > 48 {
        return Err("No máximo 48 variáveis de ambiente por perfil.".to_string());
    }
    for variable in &profile.environment {
        if !is_valid_variable_name(&variable.name) {
            return Err(format!("Nome de variável inválido: {}", variable.name));
        }
        if variable.value.len() > 1024 || variable.value.contains('\0') {
            return Err(format!("Valor inválido na variável {}.", variable.name));
        }
    }
    Ok(())
}

pub fn validate_entry(entry: &GameEntry) -> Result<(), String> {
    if entry.name.trim().is_empty() || entry.name.chars().count() > 80 {
        return Err("O nome precisa ter entre 1 e 80 caracteres.".to_string());
    }
    if !Path::new(&entry.executable).is_file() {
        return Err("O executável não existe mais neste caminho.".to_string());
    }
    if !entry.working_directory.is_empty() && !Path::new(&entry.working_directory).is_dir() {
        return Err("A pasta de trabalho não existe.".to_string());
    }
    if entry.profiles.is_empty() || entry.profiles.len() > 16 {
        return Err("Cada jogo precisa de 1 a 16 perfis.".to_string());
    }
    if !entry
        .profiles
        .iter()
        .any(|profile| profile.id == entry.active_profile)
    {
        return Err("O perfil ativo não existe.".to_string());
    }
    if entry.save_directories.len() > 8 {
        return Err("No máximo 8 pastas de save por jogo.".to_string());
    }
    if let Some(missing) = entry
        .save_directories
        .iter()
        .find(|directory| !Path::new(directory).is_dir())
    {
        return Err(format!("Pasta de save inexistente: {missing}"));
    }
    entry.profiles.iter().try_for_each(validate_profile)
}

pub fn split_arguments(text: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut pending = false;

    for character in text.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                pending = true;
            }
            character if character.is_whitespace() && !quoted => {
                if pending {
                    arguments.push(std::mem::take(&mut current));
                    pending = false;
                }
            }
            character => {
                current.push(character);
                pending = true;
            }
        }
    }
    if pending {
        arguments.push(current);
    }
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(
            split_arguments(r#"-windowed  -res "1920 1080" --name="a b" """#),
            vec!["-windowed", "-res", "1920 1080", "--name=a b", ""]
        );
        assert!(split_arguments("   ").is_empty());
    }

    #[test]
    fn rejects_bad_variable_names() {
        let mut profile = default_profile();
        profile.environment.push(EnvironmentVariable {
            name: "1BAD".to_string(),
            value: "x".to_string(),
        });
        assert!(validate_profile(&profile).is_err());
        profile.environment[0].name = "GOOD_NAME".to_string();
        assert!(validate_profile(&profile).is_ok());
    }

    #[test]
    fn locates_the_game_in_a_build_folder() {
        let base = std::env::temp_dir().join(new_identifier());
        std::fs::create_dir_all(base.join("tools")).unwrap();
        std::fs::write(base.join("helper.exe"), b"MZ").unwrap();
        std::fs::write(base.join("game_scarlett_master.exe"), b"MZ").unwrap();
        assert!(
            locate_executable(&base).is_err(),
            "two executables and no manifest"
        );
        std::fs::write(
            base.join("MicrosoftGame.config"),
            r#"<Game><ExecutableList><Executable OverrideDisplayName="x" Name="..\evil.exe"/><Executable Name="game_scarlett_master.exe" Id="Game"/></ExecutableList><ShellVisuals DefaultDisplayName="Título de teste" /></Game>"#,
        )
        .unwrap();
        let found = locate_executable(&base).unwrap();
        assert_eq!(found, base.join("game_scarlett_master.exe"));
        let entry = entry_from_executable(&found.display().to_string()).unwrap();
        assert_eq!(entry.name, "Título de teste");
        std::fs::remove_file(base.join("helper.exe")).unwrap();
        std::fs::remove_file(base.join("MicrosoftGame.config")).unwrap();
        assert_eq!(
            locate_executable(&base).unwrap(),
            base.join("game_scarlett_master.exe"),
            "single executable"
        );
        assert!(locate_executable(&base.join("missing")).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }
}
