use crate::archive::{copy_directory, create_archive, extract_archive};
use crate::library::{new_identifier, unix_time, GameEntry};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const automatic_backup_limit: usize = 5;
const manifest_name: &str = "backup.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BackupInfo {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub automatic: bool,
    pub files: u64,
    pub bytes: u64,
    pub sources: Vec<String>,
    #[serde(default)]
    pub checksum: String,
    #[serde(default)]
    pub imported: bool,
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub details: SaveDetails,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SaveDetails {
    pub author: String,
    pub description: String,
    pub version: String,
    pub progress: Option<u8>,
    pub source: String,
    pub license: String,
    pub game_sha256: Option<String>,
}
fn validate_details(d: &SaveDetails) -> Result<(), String> {
    if d.progress.is_some_and(|v| v > 8)
        || d.author.len() > 128
        || d.description.len() > 512
        || d.version.len() > 128
        || d.source.len() > 512
        || d.license.len() > 128
    {
        return Err("Dados do save fora dos limites.".into());
    }
    Ok(())
}

pub fn create_named(
    base: &Path,
    entry: &GameEntry,
    name: &str,
    mut details: SaveDetails,
) -> Result<BackupInfo, String> {
    validate_details(&details)?;
    details.source = "Local".into();
    details.license = "Uso local".into();
    details.game_sha256 = None;
    let mut info = create(base, entry, name, false)?;
    info.details = details;
    write_manifest(&backup_directory(base, &entry.id, &info.id)?, &info)?;
    Ok(info)
}

pub fn import_catalog(
    base: &Path,
    entry: &GameEntry,
    path: &Path,
    pack: &crate::packages::Package,
) -> Result<(), String> {
    let mut info = import(base, entry, path)?;
    info.name = pack.name.clone();
    info.details = SaveDetails {
        author: pack.author.clone(),
        description: pack.description.clone(),
        version: pack.version.clone(),
        progress: pack.progress,
        source: pack.url.clone(),
        license: pack.license.clone(),
        game_sha256: pack.game_sha256.clone(),
    };
    write_manifest(&backup_directory(base, &entry.id, &info.id)?, &info)
}

fn checksum(root: &Path, count: usize) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    fn visit(path: &Path, hash: &mut Sha256) -> std::io::Result<()> {
        use std::os::windows::fs::MetadataExt;
        let meta = fs::symlink_metadata(path)?;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(std::io::Error::other("Link em backup"));
        }
        hash.update(path.file_name().unwrap().as_encoded_bytes());
        hash.update([0, meta.is_dir() as u8]);
        if meta.is_dir() {
            let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
            entries.sort_by_key(|e| e.file_name());
            hash.update((entries.len() as u64).to_le_bytes());
            for child in entries {
                visit(&child.path(), hash)?;
            }
        } else {
            hash.update(meta.len().to_le_bytes());
            let mut file = fs::File::open(path)?;
            let mut buffer = [0; 32768];
            loop {
                use std::io::Read;
                let n = file.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
            }
        }
        Ok(())
    }
    let mut hash = Sha256::new();
    for index in 0..count {
        visit(&root.join(index.to_string()), &mut hash).map_err(|e| e.to_string())?;
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn ensure_identifier(identifier: &str) -> Result<(), String> {
    if !identifier.is_empty()
        && identifier.len() <= 64
        && identifier
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Ok(());
    }
    Err("Identificador inválido.".to_string())
}

pub(crate) fn game_directory(base_directory: &Path, entry_id: &str) -> Result<PathBuf, String> {
    ensure_identifier(entry_id)?;
    Ok(base_directory.join("saves").join(entry_id))
}

fn backup_directory(
    base_directory: &Path,
    entry_id: &str,
    backup_id: &str,
) -> Result<PathBuf, String> {
    ensure_identifier(backup_id)?;
    Ok(game_directory(base_directory, entry_id)?.join(backup_id))
}

fn read_manifest(directory: &Path) -> Option<BackupInfo> {
    serde_json::from_str(&fs::read_to_string(directory.join(manifest_name)).ok()?).ok()
}

fn write_manifest(directory: &Path, info: &BackupInfo) -> Result<(), String> {
    let text = serde_json::to_string_pretty(info).map_err(|error| error.to_string())?;
    fs::write(directory.join(manifest_name), text).map_err(|error| error.to_string())
}

pub fn list(base_directory: &Path, entry_id: &str) -> Result<Vec<BackupInfo>, String> {
    let directory = game_directory(base_directory, entry_id)?;
    let Ok(entries) = fs::read_dir(&directory) else {
        return Ok(Vec::new());
    };
    let mut backups: Vec<BackupInfo> = entries
        .flatten()
        .filter_map(|entry| read_manifest(&entry.path()))
        .collect();
    backups.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then(right.id.cmp(&left.id))
    });
    Ok(backups)
}

fn prune_automatic(base_directory: &Path, entry_id: &str) -> Result<(), String> {
    let automatic: Vec<BackupInfo> = list(base_directory, entry_id)?
        .into_iter()
        .filter(|backup| backup.automatic)
        .collect();
    for stale in automatic.iter().skip(automatic_backup_limit) {
        let _ = fs::remove_dir_all(backup_directory(base_directory, entry_id, &stale.id)?);
    }
    Ok(())
}

pub fn create(
    base_directory: &Path,
    entry: &GameEntry,
    name: &str,
    automatic: bool,
) -> Result<BackupInfo, String> {
    if entry.save_directories.is_empty() {
        return Err("Defina ao menos uma pasta de save para este jogo.".to_string());
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("O nome do backup precisa ter entre 1 e 60 caracteres.".to_string());
    }

    let mut info = BackupInfo {
        id: new_identifier(),
        name: name.to_string(),
        created_at: unix_time(),
        automatic,
        details: SaveDetails {
            source: "Local".into(),
            license: "Uso local".into(),
            ..Default::default()
        },
        imported: false,
        profile: entry.active_profile.clone(),
        checksum: String::new(),
        files: 0,
        bytes: 0,
        sources: entry.save_directories.clone(),
    };
    let directory = backup_directory(base_directory, &entry.id, &info.id)?;

    fs::create_dir_all(base_directory).map_err(|e| e.to_string())?;
    let mut roots: Vec<PathBuf> = Vec::new();
    for (index, source) in entry.save_directories.iter().enumerate() {
        let canonical = fs::canonicalize(source).map_err(|e| e.to_string())?;
        if canonical.parent().is_none()
            || roots
                .iter()
                .any(|p| canonical.starts_with(p) || p.starts_with(&canonical))
            || fs::canonicalize(&entry.executable).is_ok_and(|exe| exe.starts_with(&canonical))
        {
            return Err("Use pastas de saves independentes, separadas do executável.".into());
        }
        roots.push(canonical.clone());
        if fs::canonicalize(base_directory)
            .is_ok_and(|base| base.starts_with(&canonical) || canonical.starts_with(base))
        {
            return Err("A pasta de saves não pode se sobrepor aos dados do launcher.".into());
        }
        let copied = copy_directory(Path::new(source), &directory.join(index.to_string()))
            .inspect_err(|_| {
                let _ = fs::remove_dir_all(&directory);
            })?;
        info.files += copied.files;
        info.bytes += copied.bytes;
    }

    info.checksum = checksum(&directory, info.sources.len())?;
    write_manifest(&directory, &info)?;
    if automatic {
        prune_automatic(base_directory, &entry.id)?;
    }
    Ok(info)
}

/// Copies existing folders (for example `saves` and `storage` of another runtime) into a new
/// backup, one folder per configured save directory, without touching the originals.
pub fn import_directories(
    base_directory: &Path,
    entry: &GameEntry,
    sources: &[PathBuf],
    name: &str,
) -> Result<BackupInfo, String> {
    if entry.save_directories.len() != sources.len() {
        return Err(
            "Use as pastas de save do componente (saves e storage) antes de importar.".into(),
        );
    }
    if let Some(missing) = sources.iter().find(|s| !s.is_dir()) {
        return Err(format!(
            "Pasta ausente: {}. saves e storage precisam ser copiadas juntas.",
            missing.display()
        ));
    }
    let mut info = BackupInfo {
        id: new_identifier(),
        name: name.chars().take(60).collect(),
        created_at: unix_time(),
        automatic: false,
        files: 0,
        bytes: 0,
        sources: entry.save_directories.clone(),
        checksum: String::new(),
        imported: true,
        profile: entry.active_profile.clone(),
        details: SaveDetails {
            source: "Pasta local".into(),
            license: "Uso local".into(),
            ..Default::default()
        },
    };
    let directory = backup_directory(base_directory, &entry.id, &info.id)?;
    let result = (|| {
        for (index, source) in sources.iter().enumerate() {
            let copied = copy_directory(source, &directory.join(index.to_string()))?;
            info.files += copied.files;
            info.bytes += copied.bytes;
        }
        if info.files == 0 {
            return Err("Nenhum arquivo de save encontrado nessa pasta.".to_string());
        }
        info.checksum = checksum(&directory, sources.len())?;
        write_manifest(&directory, &info)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&directory);
    }
    result.map(|_| info)
}

pub fn discover(entry: &GameEntry) -> Vec<String> {
    use std::os::windows::fs::MetadataExt;
    let mut paths = Vec::new();
    let mut bases = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let root = PathBuf::from(home);
        bases.push((root.join("Saved Games"), ""));
        bases.push((root.join("Documents/My Games"), ""));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        bases.push((PathBuf::from(local), "Saved/SaveGames"));
    }
    for name in [
        entry.name.as_str(),
        Path::new(&entry.executable)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(""),
    ] {
        if name.trim().len() < 3 || name.contains(['/', '\\', ':']) || name.ends_with(['.', ' ']) {
            continue;
        }
        for (base, suffix) in &bases {
            let candidate = base.join(name).join(suffix);
            if !candidate.is_dir()
                || fs::symlink_metadata(&candidate)
                    .map_or(true, |m| m.file_attributes() & 0x400 != 0)
            {
                continue;
            }
            let Ok(root) = base.canonicalize() else {
                continue;
            };
            if !candidate.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
                continue;
            }
            let text = candidate.display().to_string();
            if !entry.save_directories.contains(&text) && !paths.contains(&text) {
                paths.push(text);
            }
        }
    }
    paths
}

// Stage every directory on its destination volume before changing any live save.
fn replace_all(source: &Path, targets: &[String]) -> Result<(), String> {
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
    let result = (|| {
        for (i, dest) in targets.iter().enumerate() {
            let target = PathBuf::from(dest);
            let parent = target.parent().ok_or("Pasta de destino inválida.")?;
            let tmp = parent.join(format!(".hunit-new-{}", new_identifier()));
            let old = parent.join(format!(".hunit-old-{}", new_identifier()));
            fs::create_dir(&tmp).map_err(|e| e.to_string())?;
            staged.push((target, tmp.clone(), old));
            copy_directory(&source.join(i.to_string()), &tmp)?;
        }
        for (target, tmp, old) in &staged {
            fs::rename(target, old)
                .and_then(|_| fs::rename(tmp, target))
                .map_err(|e| format!("Não foi possível substituir os saves: {e}"))?;
        }
        Ok(())
    })();
    for (target, tmp, old) in staged.into_iter().rev() {
        if old.exists() {
            if result.is_ok() {
                let _ = fs::remove_dir_all(old);
            } else {
                if target.exists() && fs::rename(&target, &tmp).is_err() {
                    continue;
                }
                if fs::rename(&old, &target).is_err() {
                    continue;
                }
            }
        }
        if tmp.exists() {
            let _ = fs::remove_dir_all(tmp);
        }
    }
    result
}

pub fn restore(
    base_directory: &Path,
    entry: &GameEntry,
    backup_id: &str,
) -> Result<BackupInfo, String> {
    let directory = backup_directory(base_directory, &entry.id, backup_id)?;
    let backup = read_manifest(&directory).ok_or("Backup não encontrado.")?;
    if backup.sources.len() != entry.save_directories.len() {
        return Err("As pastas de save deste jogo mudaram desde o backup. Ajuste a lista de pastas para a mesma quantidade antes de restaurar.".to_string());
    }

    if let Some(hash) = &backup.details.game_sha256 {
        if crate::studio::file_hash(Path::new(&entry.executable))? != *hash {
            return Err("Esta build não corresponde à versão do save.".into());
        }
    }
    if backup.files == 0 || backup.sources != entry.save_directories {
        return Err("Backup vazio ou pastas alteradas. Verifique a origem.".into());
    }
    if !backup.checksum.is_empty() && backup.checksum != checksum(&directory, backup.sources.len())?
    {
        return Err("O conteúdo do backup foi alterado.".into());
    }
    let safety = create(
        base_directory,
        entry,
        &format!(
            "Antes de restaurar \"{}\"",
            backup.name.chars().take(30).collect::<String>()
        ),
        false,
    )?;
    replace_all(&directory, &entry.save_directories)
        .map_err(|e| format!("{e} Cópia de segurança: {}", safety.name))?;
    Ok(safety)
}

pub fn delete(base_directory: &Path, entry_id: &str, backup_id: &str) -> Result<(), String> {
    let directory = backup_directory(base_directory, entry_id, backup_id)?;
    if !directory.join(manifest_name).exists() {
        return Err("Backup não encontrado.".to_string());
    }
    fs::remove_dir_all(&directory).map_err(|error| error.to_string())
}

pub fn export(
    base_directory: &Path,
    entry_id: &str,
    backup_id: &str,
    destination: &Path,
) -> Result<(), String> {
    let directory = backup_directory(base_directory, entry_id, backup_id)?;
    if !directory.join(manifest_name).exists() {
        return Err("Backup não encontrado.".to_string());
    }
    let mut info = read_manifest(&directory).ok_or("Manifesto inválido.")?;
    info.sources = (0..info.sources.len()).map(|i| i.to_string()).collect();
    info.profile.clear();
    create_archive(
        &directory,
        destination,
        &serde_json::to_vec(&info).map_err(|e| e.to_string())?,
    )
}

fn directory_stats(directory: &Path) -> (u64, u64) {
    let Ok(entries) = fs::read_dir(directory) else {
        return (0, 0);
    };
    entries.flatten().fold((0, 0), |(files, bytes), entry| {
        let path = entry.path();
        if path.is_dir() {
            let (nested_files, nested_bytes) = directory_stats(&path);
            return (files + nested_files, bytes + nested_bytes);
        }
        (
            files + 1,
            bytes + entry.metadata().map(|metadata| metadata.len()).unwrap_or(0),
        )
    })
}

pub fn import(
    base_directory: &Path,
    entry: &GameEntry,
    archive_path: &Path,
) -> Result<BackupInfo, String> {
    if entry.save_directories.is_empty() {
        return Err("Defina ao menos uma pasta de save antes de importar.".to_string());
    }
    let identifier = new_identifier();
    let directory = backup_directory(base_directory, &entry.id, &identifier)?;
    let staging = directory.with_extension("importando");
    extract_archive(archive_path, &staging).inspect_err(|_| {
        let _ = fs::remove_dir_all(&staging);
    })?;

    let packaged = read_manifest(&staging);
    let mut details = packaged
        .as_ref()
        .map(|m| m.details.clone())
        .unwrap_or_default();
    details.source = "ZIP local".into();
    details.license = "Não verificada".into();
    if validate_details(&details).is_err() {
        let _ = fs::remove_dir_all(&staging);
        return Err("Metadados inválidos.".into());
    }
    let layout_matches = packaged
        .as_ref()
        .is_some_and(|manifest| manifest.sources.len() == entry.save_directories.len());
    if packaged.is_none()
        && (entry.save_directories.len() != 1 || staging.join(manifest_name).exists())
        || packaged.is_some()
            && (!layout_matches
                || (0..entry.save_directories.len()).any(|n| !staging.join(n.to_string()).is_dir()))
    {
        let _ = fs::remove_dir_all(&staging);
        return Err("Este backup foi criado com outra quantidade de pastas de save.".to_string());
    }

    if let Some(manifest) = &packaged {
        if !manifest.checksum.is_empty()
            && checksum(&staging, manifest.sources.len())? != manifest.checksum
        {
            let _ = fs::remove_dir_all(&staging);
            return Err("Checksum divergente.".into());
        }
        fs::remove_file(staging.join(manifest_name)).map_err(|e| e.to_string())?;
        fs::rename(&staging, &directory).map_err(|error| error.to_string())?;
    } else {
        fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        fs::rename(&staging, directory.join("0")).map_err(|error| error.to_string())?;
        for index in 1..entry.save_directories.len() {
            fs::create_dir_all(directory.join(index.to_string()))
                .map_err(|error| error.to_string())?;
        }
    }

    let (files, bytes) = directory_stats(&directory);
    let digest = checksum(&directory, entry.save_directories.len())?;
    let archive_name = archive_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default();
    let info = BackupInfo {
        id: identifier,
        name: packaged.map(|manifest| manifest.name).unwrap_or_else(|| {
            format!(
                "Importado: {}",
                archive_name.chars().take(40).collect::<String>()
            )
        }),
        created_at: unix_time(),
        automatic: false,
        details,
        files,
        imported: true,
        checksum: digest,
        profile: entry.active_profile.clone(),
        bytes,
        sources: entry.save_directories.clone(),
    };
    write_manifest(&directory, &info)?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{default_profile, Requirements};

    fn sample_entry(root: &Path) -> GameEntry {
        let save_directory = root.join("jogo").join("saves");
        fs::create_dir_all(save_directory.join("slot")).unwrap();
        fs::write(save_directory.join("slot").join("a.sav"), b"primeiro").unwrap();
        let profile = default_profile();
        GameEntry {
            id: "abc123".to_string(),
            name: "Teste".to_string(),
            executable: String::new(),
            working_directory: String::new(),
            save_directories: vec![save_directory.to_string_lossy().to_string()],
            active_profile: profile.id.clone(),
            profiles: vec![profile],
            requirements: Requirements::default(),
            automatic_backup: false,
            added_at: 0,
            last_played: None,
            play_seconds: 0,
            sessions: Vec::new(),
            cover: None,
        }
    }

    #[test]
    fn catalog_save_build_guard() {
        use crate::{catalog, packages, studio::file_hash};
        let root = std::env::temp_dir().join(new_identifier());
        let base = root.join("base");
        let mut entry = sample_entry(&root);
        let exe = root.join("game.exe");
        fs::write(&exe, b"build-A").unwrap();
        entry.executable = exe.display().to_string();
        let local = create(&base, &entry, "QA", false).unwrap();
        let archive = root.join("save-qa.zip");
        export(&base, &entry.id, &local.id, &archive).unwrap();
        let mut p = catalog::cached(&base).unwrap().packages[0].clone();
        p.id = "save-qa".into();
        p.kind = "save".into();
        p.author = "QA".into();
        p.url = "https://github.com/lopesdevi/h-unit-launcher/releases/download/saves/save-qa.zip"
            .into();
        p.license = "CC0-1.0".into();
        p.game_sha256 = Some(file_hash(&exe).unwrap());
        p.sha256 = file_hash(&archive).unwrap();
        p.bytes = archive.metadata().unwrap().len();
        p.progress = Some(3);
        packages::validate(std::slice::from_ref(&p)).unwrap();
        import_catalog(&base, &entry, &archive, &p).unwrap();
        let backup = list(&base, &entry.id)
            .unwrap()
            .into_iter()
            .find(|b| b.details.source == p.url)
            .unwrap();
        assert_eq!(backup.details.progress, p.progress);
        let slot = Path::new(&entry.save_directories[0]).join("slot/a.sav");
        fs::write(&slot, b"atual").unwrap();
        fs::write(&exe, b"build-B").unwrap();
        assert!(restore(&base, &entry, &backup.id).is_err());
        assert_eq!(fs::read(&slot).unwrap(), b"atual");
        fs::write(&exe, b"build-A").unwrap();
        restore(&base, &entry, &backup.id).unwrap();
        assert_eq!(fs::read(&slot).unwrap(), b"primeiro");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn multi_directory_preflight() {
        let root = std::env::temp_dir().join(new_identifier());
        let entry = sample_entry(&root);
        let source = root.join("backup");
        fs::create_dir_all(source.join("0")).unwrap();
        let mut targets = entry.save_directories.clone();
        targets.push(root.join("other").display().to_string());
        assert!(replace_all(&source, &targets).is_err());
        assert_eq!(
            fs::read(Path::new(&targets[0]).join("slot/a.sav")).unwrap(),
            b"primeiro"
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn backup_restore_and_archive_roundtrip() {
        let root = std::env::temp_dir().join(format!("hunit-saves-{}", new_identifier()));
        let base_directory = root.join("base");
        let entry = sample_entry(&root);
        let save_file = Path::new(&entry.save_directories[0])
            .join("slot")
            .join("a.sav");

        let backup = create_named(
            &base_directory,
            &entry,
            "Inicial",
            SaveDetails {
                author: "QA".into(),
                progress: Some(4),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(backup.files, 1);

        fs::write(&save_file, b"alterado").unwrap();
        restore(&base_directory, &entry, &backup.id).unwrap();
        assert_eq!(fs::read(&save_file).unwrap(), b"primeiro");
        assert_eq!(list(&base_directory, &entry.id).unwrap().len(), 2);

        let archive_path = root.join("exportado.zip");
        export(&base_directory, &entry.id, &backup.id, &archive_path).unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(&archive_path).unwrap()).unwrap();
        let shared: BackupInfo =
            serde_json::from_reader(zip.by_name("backup.json").unwrap()).unwrap();
        assert_eq!(shared.sources, vec!["0"]);
        drop(zip);
        let imported = import(&base_directory, &entry, &archive_path).unwrap();
        assert_eq!(imported.name, "Inicial");
        assert_eq!(imported.details.progress, Some(4));
        assert_eq!(imported.details.author, "QA");
        assert_eq!(imported.files, 1);
        assert_eq!(backup.checksum, imported.checksum);
        fs::write(
            backup_directory(&base_directory, &entry.id, &imported.id)
                .unwrap()
                .join("0/slot/a.sav"),
            b"broken",
        )
        .unwrap();
        assert!(restore(&base_directory, &entry, &imported.id).is_err());

        assert!(delete(&base_directory, &entry.id, "../x").is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
