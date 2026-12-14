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

pub fn entry_from_executable(executable: &str) -> Result<GameEntry, String> {
    let path = Path::new(executable);
    if !path.is_file()
        || !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err("Selecione um arquivo .exe existente.".to_string());
    }
    let profile = default_profile();
    Ok(GameEntry {
        id: new_identifier(),
        name: path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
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
}
