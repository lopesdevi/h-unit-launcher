use base64::Engine;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const largest_cover_bytes: u64 = 4 * 1024 * 1024;
const formats: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
];

fn directory(base_directory: &Path) -> PathBuf {
    base_directory.join("covers")
}

fn media_type(file_name: &str) -> Option<&'static str> {
    let extension = Path::new(file_name)
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase();
    formats
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, media)| *media)
}

fn is_safe_file_name(file_name: &str) -> bool {
    !file_name.is_empty()
        && file_name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '.')
}

pub fn remove(base_directory: &Path, file_name: &str) {
    if is_safe_file_name(file_name) {
        let _ = fs::remove_file(directory(base_directory).join(file_name));
    }
}

pub fn store(base_directory: &Path, entry_id: &str, image: &Path) -> Result<String, String> {
    if !entry_id
        .chars()
        .all(|character| character.is_ascii_hexdigit())
        || entry_id.is_empty()
    {
        return Err("Identificador inválido.".to_string());
    }
    let extension = image
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !formats.iter().any(|(known, _)| *known == extension) {
        return Err("Use uma imagem PNG, JPG ou WebP.".to_string());
    }
    let size = fs::metadata(image)
        .map_err(|error| error.to_string())?
        .len();
    if size == 0 || size > largest_cover_bytes {
        return Err("A capa precisa ter no máximo 4 MB.".to_string());
    }

    let covers = directory(base_directory);
    fs::create_dir_all(&covers).map_err(|error| error.to_string())?;
    let file_name = format!("{entry_id}.{extension}");
    fs::copy(image, covers.join(&file_name)).map_err(|error| error.to_string())?;
    Ok(file_name)
}

pub fn load(
    base_directory: &Path,
    entries: &[(String, Option<String>)],
) -> BTreeMap<String, String> {
    let covers = directory(base_directory);
    let mut loaded = BTreeMap::new();
    for (entry_id, file_name) in entries {
        let Some(file_name) = file_name
            .as_deref()
            .filter(|file_name| is_safe_file_name(file_name))
        else {
            continue;
        };
        let (Some(media), Ok(bytes)) = (media_type(file_name), fs::read(covers.join(file_name)))
        else {
            continue;
        };
        loaded.insert(
            entry_id.clone(),
            format!(
                "data:{media};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ),
        );
    }
    loaded
}
