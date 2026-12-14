use crate::{
    catalog,
    library::{new_identifier, unix_time},
    saves,
    state::StateManager,
    studio::file_hash,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{Emitter, State};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub license: String,
    pub sha256: String,
    pub bytes: u64,
    pub url: String,
    pub description: String,
    pub requirements: String,
    pub known_issues: String,
    pub updated: String,
    pub stability: String,
    pub changelog: String,
    #[serde(default)]
    pub game_sha256: Option<String>,
    #[serde(default)]
    pub progress: Option<u8>,
}
fn hash_ok(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
pub fn validate(items: &[Package]) -> Result<(), String> {
    let mut ids = std::collections::HashSet::new();
    if items.len() > 80 {
        return Err("Catálogo excedeu o limite.".into());
    }
    for p in items {
        let valid_id = (1..=64).contains(&p.id.len())
            && p.id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b));
        if !valid_id
            || !ids.insert(&p.id)
            || !hash_ok(&p.sha256)
            || p.bytes == 0
            || [
                &p.name,
                &p.author,
                &p.version,
                &p.license,
                &p.description,
                &p.updated,
                &p.stability,
                &p.requirements,
            ]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 512)
        {
            return Err("Metadados inválidos ou repetidos.".into());
        }
        match p.kind.as_str(){
            "presentmon" if p.version.split('.').count()==3 && p.version.split('.').all(|v|v.parse::<u16>().is_ok() && v.bytes().all(|b|b.is_ascii_digit())) &&
             p.id==format!("presentmon-{}",p.version) && p.author=="Intel" && p.license=="MIT" && p.bytes<=16*1024*1024 &&
             p.url==format!("https://github.com/GameTechDev/PresentMon/releases/download/v{0}/PresentMon-{0}-x64.exe",p.version)=>{},
            "save" if p.id.starts_with("save-") && p.game_sha256.as_deref().is_some_and(hash_ok) && p.progress.is_some_and(|v|v<=8) &&
              matches!(p.license.as_str(),"CC0-1.0"|"CC-BY-4.0") && p.bytes<=128*1024*1024 &&
              p.url==format!("https://github.com/lopesdevi/h-unit-launcher/releases/download/saves/{}.zip",p.id)=>{},
            _=>return Err("Pacote ou origem não autorizada.".into())
        }
    }
    Ok(())
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Tools {
    pub active: Option<String>,
    history: Vec<String>,
}
#[derive(Serialize)]
pub struct Inventory {
    tools: Tools,
    installed: Vec<String>,
}

fn target(base: &Path, p: &Package) -> PathBuf {
    base.join("components").join(format!("{}.exe", p.sha256))
}

pub fn verified(base: &Path, p: &Package) -> Result<PathBuf, String> {
    let path = target(base, p);
    if p.kind != "presentmon"
        || fs::metadata(&path)
            .map_err(|_| "Componente ausente.")?
            .len()
            != p.bytes
        || file_hash(&path)? != p.sha256
    {
        return Err("Componente alterado. Reinstale a versão oficial.".into());
    }
    Ok(path)
}

async fn download(p: &Package, mut report: impl FnMut(u64)) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let u = attempt.url();
            if attempt.previous().len() <= 3
                && u.scheme() == "https"
                && u.port().is_none()
                && matches!(
                    u.host_str(),
                    Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(&p.url)
        .send()
        .await
        .map_err(|_| "Falha na conexão com GitHub.")?;
    if !resp.status().is_success() || resp.content_length().is_some_and(|n| n != p.bytes) {
        return Err(format!(
            "Pacote indisponível ou tamanho divergente ({}).",
            resp.status()
        ));
    }
    let mut data = Vec::with_capacity(p.bytes as usize);
    let mut percent = 0;
    while let Some(chunk) = resp.chunk().await.map_err(|_| "Download interrompido.")? {
        if data.len() + chunk.len() > p.bytes as usize {
            return Err("Tamanho excedido.".into());
        }
        data.extend_from_slice(&chunk);
        let next = data.len() as u64 * 100 / p.bytes;
        if next > percent {
            report(next);
            percent = next;
        }
    }
    Ok(data)
}

fn install(
    state: &StateManager,
    p: &Package,
    bytes: &[u8],
    entry: Option<&str>,
) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    if bytes.len() as u64 != p.bytes
        || Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            != p.sha256
    {
        return Err("Falha de integridade SHA-256.".into());
    }
    let base = state.base_directory();
    let folder = base.join("components");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let tmp = folder.join(format!("{}.part", new_identifier()));
    let mut file = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        if file_hash(&tmp)? != p.sha256 {
            return Err("Falha de verificação no disco.".into());
        }
        if p.kind == "save" {
            let game = state.game(entry.ok_or("Selecione um jogo.")?)?;
            if p.game_sha256.as_deref() != Some(file_hash(Path::new(&game.executable))?.as_str()) {
                return Err("Save incompatível com esta build.".into());
            }
            saves::import_catalog(base, &game, &tmp, p)?;
        } else {
            if !goblin::pe::PE::parse(bytes)
                .is_ok_and(|pe| !pe.is_lib && pe.header.coff_header.machine == 0x8664)
            {
                return Err("Executável x64 inválido.".into());
            }
            fs::rename(&tmp, target(base, p)).map_err(|e| e.to_string())?;
            verified(base, p)?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn record(state: &StateManager, p: &Package, action: &str) -> Result<(), String> {
    state.update(|db| {
        if action == "activate" {
            db.tools.active = Some(p.sha256.clone());
        }
        if action == "disable"
            || (action == "remove" && db.tools.active.as_ref() == Some(&p.sha256))
        {
            db.tools.active = None;
        }
        db.tools
            .history
            .insert(0, format!("{} · {} · {}", unix_time(), action, p.id));
        db.tools.history.truncate(30);
        Ok(())
    })
}
#[tauri::command]
pub async fn package_action(
    app: tauri::AppHandle,
    state: State<'_, StateManager>,
    id: String,
    action: String,
    entry_id: Option<String>,
    path: Option<String>,
) -> Result<Inventory, String> {
    let base = state.base_directory();
    let list = catalog::load(base, false).await?.packages;
    if action != "list" {
        if state.running().is_some() {
            return Err("Feche o jogo antes de alterar os componentes.".into());
        }
        let p = list
            .iter()
            .find(|p| p.id == id)
            .ok_or("Pacote desconhecido.")?;
        match action.as_str() {
            "download" | "import" => {
                let data = if action == "import" && p.kind == "presentmon" {
                    let path = PathBuf::from(path.ok_or("Selecione um arquivo.")?);
                    if !path.is_file()
                        || path.metadata().map_err(|e| e.to_string())?.len() != p.bytes
                    {
                        return Err("Arquivo não corresponde à versão.".into());
                    }
                    fs::read(path).map_err(|e| e.to_string())?
                } else if action == "download" {
                    download(p, |v| {
                        let _ = app.emit("package-progress", v);
                    })
                    .await?
                } else {
                    return Err("Importação inválida.".into());
                };
                if state.running().is_some() {
                    return Err("Jogo em execução.".into());
                }
                install(&state, p, &data, entry_id.as_deref())?;
            }
            "verify" | "activate" => {
                verified(base, p)?;
            }
            "disable" if p.kind == "presentmon" => {}
            "remove" if p.kind == "presentmon" => {
                fs::remove_file(target(base, p)).map_err(|e| e.to_string())?;
            }
            _ => return Err("Operação inválida.".into()),
        }
        record(&state, p, &action)?;
    }
    Ok(Inventory {
        tools: state.snapshot().tools,
        installed: list
            .iter()
            .filter(|p| p.kind == "presentmon" && target(base, p).is_file())
            .map(|p| p.id.clone())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deny_untrusted() {
        let mut p = catalog::cached(Path::new(".")).unwrap().packages[0].clone();
        p.url.push_str("?redirect=1");
        assert!(validate(&[p]).is_err());
    }
    #[test]
    #[ignore = "requires GitHub release assets"]
    fn official_install_update_rollback() {
        let base = std::env::temp_dir().join(new_identifier());
        fs::create_dir(&base).unwrap();
        let state = StateManager::new(base.clone());
        let list = catalog::cached(&base).unwrap().packages;
        let (new, old) = (&list[0], &list[1]);
        for p in [old, new] {
            let bytes = tauri::async_runtime::block_on(download(p, |_| {})).unwrap();
            install(&state, p, &bytes, None).unwrap();
            record(&state, p, "activate").unwrap();
            assert_eq!(state.snapshot().tools.active, Some(p.sha256.clone()));
            verified(&base, p).unwrap();
        }
        record(&state, old, "activate").unwrap();
        assert_eq!(
            StateManager::new(base.clone()).snapshot().tools.active,
            Some(old.sha256.clone())
        );
        fs::write(target(&base, new), b"changed").unwrap();
        assert!(verified(&base, new).is_err());
        fs::remove_file(target(&base, new)).unwrap();
        assert!(verified(&base, old).is_ok());
        fs::remove_dir_all(base).unwrap();
    }
}
