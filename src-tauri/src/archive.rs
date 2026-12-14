use std::fs;
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;

fn regular(path: &Path) -> Result<(), String> {
    if fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .file_attributes()
        & 0x400
        != 0
    {
        return Err("Links e junções não são aceitos em saves.".into());
    }
    Ok(())
}
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

pub struct DirectoryStats {
    pub files: u64,
    pub bytes: u64,
}

pub fn copy_directory(source: &Path, destination: &Path) -> Result<DirectoryStats, String> {
    regular(source)?;
    fs::create_dir_all(destination)
        .map_err(|error| format!("{}: {error}", destination.display()))?;
    let mut stats = DirectoryStats { files: 0, bytes: 0 };

    for entry in fs::read_dir(source).map_err(|error| format!("{}: {error}", source.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let source_path = entry.path();
        regular(&source_path)?;
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            let nested = copy_directory(&source_path, &destination_path)?;
            stats.files += nested.files;
            stats.bytes += nested.bytes;
            continue;
        }
        stats.bytes += fs::copy(&source_path, &destination_path)
            .map_err(|error| format!("{}: {error}", source_path.display()))?;
        stats.files += 1;
    }
    Ok(stats)
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in
        fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        regular(&path)?;
        if path.is_dir() {
            files.push(
                path.strip_prefix(root)
                    .map_err(|e| e.to_string())?
                    .to_path_buf(),
            );
            collect_files(root, &path, files)?;
            continue;
        }
        files.push(
            path.strip_prefix(root)
                .map_err(|error| error.to_string())?
                .to_path_buf(),
        );
    }
    Ok(())
}

pub fn create_archive(source: &Path, archive_path: &Path, manifest: &[u8]) -> Result<(), String> {
    let mut files = Vec::new();
    collect_files(source, source, &mut files)?;

    if !archive_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err("Selecione uma extensão .zip.".into());
    }
    let output = fs::File::create_new(archive_path)
        .map_err(|error| format!("Escolha um novo arquivo ZIP: {error}"))?;
    let mut writer = zip::ZipWriter::new(output);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    for relative_path in files {
        let entry_name = relative_path.to_string_lossy().replace('\\', "/");
        if source.join(&relative_path).is_dir() {
            writer
                .add_directory(entry_name, options)
                .map_err(|e| e.to_string())?;
            continue;
        }
        if entry_name == "backup.json" {
            use std::io::Write;
            writer
                .start_file(entry_name, options)
                .map_err(|e| e.to_string())?;
            writer.write_all(manifest).map_err(|e| e.to_string())?;
            continue;
        }
        writer
            .start_file(entry_name, options)
            .map_err(|error| error.to_string())?;
        let mut file = fs::File::open(source.join(&relative_path)).map_err(|e| e.to_string())?;
        io::copy(&mut file, &mut writer).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|error| error.to_string())?;
    Ok(())
}

/// Rejects names Windows would resolve somewhere other than a plain relative file.
pub fn unsafe_entry_name(name: &str) -> bool {
    name.len() > 240
        || name.split('/').count() > 32
        || name.split('/').any(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_uppercase();
            part.is_empty()
                || part == ".."
                || part.ends_with([' ', '.'])
                || part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                || part.chars().any(char::is_control)
                || matches!(
                    stem.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
                || (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4
        })
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct FileRecord {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

pub struct ExtractLimits {
    pub entries: usize,
    pub total_bytes: u64,
    pub file_bytes: u64,
}

/// Extracts a component archive into a fresh directory, hashing every file as it is written.
/// `progress` receives the number of bytes written so far.
pub fn extract_component(
    archive_path: &Path,
    destination: &Path,
    limits: &ExtractLimits,
    mut progress: impl FnMut(u64),
) -> Result<Vec<FileRecord>, String> {
    use sha2::{Digest, Sha256};
    let file = fs::File::open(archive_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP inválido: {e}"))?;
    if archive.is_empty() || archive.len() > limits.entries {
        return Err("Quantidade de entradas fora do limite do catálogo.".into());
    }
    fs::create_dir(destination).map_err(|e| e.to_string())?;
    let mut written: u64 = 0;
    let mut records = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let raw = entry.name().map_err(|e| e.to_string())?.to_string();
        let name = raw.trim_end_matches('/');
        let Some(relative) = entry.enclosed_name() else {
            return Err(format!("Entrada insegura no ZIP: {raw}"));
        };
        if entry.is_symlink() || unsafe_entry_name(name) {
            return Err(format!("Nome inválido no ZIP: {raw}"));
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(format!("Entrada repetida no ZIP: {raw}"));
        }
        let output_path = destination.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&output_path).map_err(|e| e.to_string())?;
            continue;
        }
        let size = entry.size();
        if size > limits.file_bytes || written + size > limits.total_bytes {
            return Err("Tamanho descompactado acima do limite do catálogo.".into());
        }
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut output = fs::File::create_new(&output_path)
            .map_err(|e| format!("{}: {e}", output_path.display()))?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0u8; 1 << 16];
        let mut copied: u64 = 0;
        let mut reader = entry.by_ref().take(size + 1);
        loop {
            let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            copied += count as u64;
            if copied > size {
                return Err("Tamanho divergente no ZIP.".into());
            }
            hash.update(&buffer[..count]);
            io::Write::write_all(&mut output, &buffer[..count]).map_err(|e| e.to_string())?;
            progress(written + copied);
        }
        if copied != size {
            return Err("Tamanho divergente no ZIP.".into());
        }
        output.sync_all().map_err(|e| e.to_string())?;
        written += size;
        records.push(FileRecord {
            path: name.to_string(),
            bytes: size,
            sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        });
    }
    Ok(records)
}

pub fn extract_archive(archive_path: &Path, destination: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path)
        .map_err(|error| format!("{}: {error}", archive_path.display()))?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 512 << 20 || destination.exists() {
        return Err("ZIP acima de 512 MiB ou destino ocupado.".into());
    }
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("Arquivo zip inválido: {error}"))?;
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;

    if archive.is_empty() || archive.len() > 10000 {
        return Err("Quantidade inválida de entradas.".into());
    }
    let mut remaining: u64 = 1024 << 20;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let Some(relative_path) = entry.enclosed_name() else {
            return Err("Entrada insegura no zip.".into());
        };
        let raw_name = entry.name().map_err(|e| e.to_string())?;
        let name = raw_name.trim_end_matches('/');
        if entry.is_symlink() || unsafe_entry_name(name) {
            return Err("Nome inválido no ZIP.".into());
        }
        let limit = if name.eq_ignore_ascii_case("backup.json") {
            65536
        } else {
            256 << 20
        };
        let size = entry.size();
        if size > remaining.min(limit) {
            return Err("Limite de extração excedido.".into());
        }
        remaining -= size;
        let output_path = destination.join(relative_path);

        if entry.is_dir() {
            fs::create_dir_all(&output_path).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut output = fs::File::create_new(&output_path)
            .map_err(|error| format!("{}: {error}", output_path.display()))?;
        if io::copy(&mut entry.by_ref().take(size + 1), &mut output)
            .map_err(|error| error.to_string())?
            != size
        {
            return Err("Tamanho divergente.".into());
        }
    }
    Ok(())
}
#[test]
fn zip_rejects_unsafe_paths() {
    let root = std::env::temp_dir().join(crate::library::new_identifier());
    fs::create_dir(&root).unwrap();
    for (i, name) in [
        "../escape",
        "dir/CON.txt",
        "slot:stream",
        "dir./save",
        "C:/file",
    ]
    .iter()
    .enumerate()
    {
        let path = root.join("test.zip");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.finish().unwrap();
        assert!(extract_archive(&path, &root.join(i.to_string())).is_err());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn component_extraction_hashes_and_limits() {
    let root = std::env::temp_dir().join(crate::library::new_identifier());
    fs::create_dir(&root).unwrap();
    let path = root.join("c.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    writer
        .start_file("bin/tool.exe", SimpleFileOptions::default())
        .unwrap();
    io::Write::write_all(&mut writer, b"abc").unwrap();
    writer
        .add_directory("data/", SimpleFileOptions::default())
        .unwrap();
    writer.finish().unwrap();
    let limits = ExtractLimits {
        entries: 10,
        total_bytes: 1024,
        file_bytes: 1024,
    };
    let records = extract_component(&path, &root.join("out"), &limits, |_| {}).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(root.join("out/data").is_dir());
    let tight = ExtractLimits {
        total_bytes: 2,
        ..limits
    };
    assert!(extract_component(&path, &root.join("out2"), &tight, |_| {}).is_err());
    fs::remove_dir_all(root).unwrap();
}
