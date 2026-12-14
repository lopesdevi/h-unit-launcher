use crate::{state::StateManager, studio::Settings};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{fs, time::Duration};
use tauri::State;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    art: String,
    description: String,
    settings: Settings,
}
pub const schema_version: u32 = 3;
const largest_remote_catalog: usize = 512 * 1024;
const catalog_url: &str =
    "https://raw.githubusercontent.com/lopesdevi/h-unit-launcher/catalog/catalog.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: u32,
    pub version: u32,
    pub published: String,
    entries: Vec<Entry>,
    #[serde(default)]
    pub packages: Vec<crate::packages::Package>,
    #[serde(default)]
    pub components: Vec<crate::components::Component>,
    #[serde(default)]
    pub dependencies: Vec<crate::components::Dependency>,
    #[serde(default)]
    pub graphics: Vec<crate::presets::GraphicsPreset>,
    #[serde(skip_deserializing)]
    pub origin: String,
    #[serde(skip_deserializing)]
    pub note: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}

fn parse(bytes: &[u8], origin: &str) -> Result<Catalog, String> {
    let mut data: Catalog = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if data.schema != schema_version
        || data.version == 0
        || !(1..=64).contains(&data.entries.len())
        || data.published.len() != 10
    {
        return Err("Catálogo inválido ou de outro esquema.".into());
    }
    // A layer added after this build has an adapter it does not know: leave that component
    // out instead of refusing the whole catalog, so older launchers keep receiving updates.
    data.components
        .retain(|c| crate::adapters::ids.contains(&c.adapter.as_str()));
    crate::components::validate(&data.components, &data.dependencies)?;
    crate::presets::validate(&data.graphics)?;
    let mut names = std::collections::HashSet::new();
    for item in &data.entries {
        item.settings.validate()?;
        if item.name.trim().is_empty()
            || item.name.len() > 48
            || !names.insert(&item.name)
            || item.description.len() > 240
            || !matches!(
                item.art.as_str(),
                "engine" | "station" | "summit" | "city" | "archive" | "memory" | "gpu"
            )
        {
            return Err("Entrada inválida.".into());
        }
    }
    crate::packages::validate(&data.packages)?;
    data.origin = origin.into();
    Ok(data)
}

fn verify(bytes: &[u8], key: &str) -> Result<Catalog, String> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let decode = |s: &str| STANDARD.decode(s).map_err(|e| e.to_string());
    let data = decode(&envelope.payload)?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, decode(key)?)
        .verify(&data, &decode(&envelope.signature)?)
        .map_err(|_| "Assinatura inválida.")?;
    parse(&data, "Assinatura verificada")
}

async fn download() -> Result<Vec<u8>, String> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = http
        .get(catalog_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if data.len() + chunk.len() > largest_remote_catalog {
            return Err("Catálogo grande demais.".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

#[tauri::command]
pub async fn catalog(state: State<'_, StateManager>, refresh: bool) -> Result<Catalog, String> {
    load(state.base_directory(), refresh).await
}

pub fn embedded() -> Result<Catalog, String> {
    parse(include_bytes!("../../catalog/catalog.json"), "Integrado")
}

fn signing_key() -> Option<&'static str> {
    option_env!("HUNIT_CATALOG_KEY").filter(|k| !k.is_empty())
}

/// Newest valid catalog available offline: the embedded copy or the last verified download.
pub fn cached(base: &std::path::Path) -> Result<Catalog, String> {
    let mut best = embedded()?;
    let Some(key) = signing_key() else {
        best.note = "Atualização remota desativada nesta compilação (sem chave pública).".into();
        return Ok(best);
    };
    let path = base.join("catalog.json");
    if let Ok(bytes) = fs::read(&path) {
        match verify(&bytes, key) {
            Ok(cached) if cached.version >= best.version => best = cached,
            Ok(_) => {}
            Err(_) => best.note = "Cópia local inválida ignorada.".into(),
        }
    }
    Ok(best)
}

/// With `refresh`, fetches the signed remote catalog. Any download or verification failure
/// keeps the last valid catalog and reports why in `note`.
pub async fn load(base: &std::path::Path, refresh: bool) -> Result<Catalog, String> {
    let mut best = cached(base)?;
    let Some(key) = signing_key() else {
        return Ok(best);
    };
    if !refresh {
        return Ok(best);
    }
    let path = base.join("catalog.json");
    match download().await {
        Err(_) => {
            best.note = format!(
                "Sem conexão com o catálogo. Mantida a versão {}.",
                best.version
            )
        }
        Ok(bytes) => match verify(&bytes, key) {
            Err(error) => {
                best.note = format!(
                    "Catálogo remoto rejeitado ({error}). Mantida a versão {}.",
                    best.version
                )
            }
            Ok(newer) if newer.version > best.version => {
                let tmp = path.with_extension("tmp");
                fs::write(&tmp, &bytes)
                    .and_then(|_| fs::rename(&tmp, &path))
                    .map_err(|e| e.to_string())?;
                best = newer;
                best.note = format!("Atualizado para a versão {}.", best.version);
            }
            Ok(_) => best.note = format!("Versão {} já é a mais recente.", best.version),
        },
    }
    Ok(best)
}

/// Cross-checks an envelope produced by scripts/catalog.mjs --sign with the client verifier.
#[test]
#[ignore = "requires HUNIT_QA_ENVELOPE and HUNIT_QA_CATALOG_KEY"]
fn verify_published_envelope() {
    let bytes = fs::read(std::env::var("HUNIT_QA_ENVELOPE").unwrap()).unwrap();
    let key = std::env::var("HUNIT_QA_CATALOG_KEY").unwrap();
    let catalog = verify(&bytes, &key).unwrap();
    assert_eq!(catalog.origin, "Assinatura verificada");
    assert!(!catalog.components.is_empty());
    let mut tampered: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let mut payload = STANDARD
        .decode(tampered["payload"].as_str().unwrap())
        .unwrap();
    payload[10] ^= 1;
    tampered["payload"] = STANDARD.encode(payload).into();
    assert!(verify(tampered.to_string().as_bytes(), &key).is_err());
}

#[test]
fn catalog_validation() {
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let bytes = include_bytes!("../../catalog/catalog.json");
    let pair = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(pair.as_ref()).unwrap();
    let key = STANDARD.encode(pair.public_key());
    let mut signed = serde_json::json!({"payload":STANDARD.encode(bytes),"signature":STANDARD.encode(pair.sign(bytes))});
    assert!(verify(signed.to_string().as_bytes(), &key).is_ok());
    signed["payload"] = STANDARD.encode("changed").into();
    assert!(verify(signed.to_string().as_bytes(), &key).is_err());
    assert!(parse(br#"{"version":1,"entries":[]}"#, "").is_err());
    let mut older: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    older["schema"] = 2.into();
    assert!(parse(older.to_string().as_bytes(), "").is_err());

    // A layer from a newer catalog is left out; the rest of the catalog still loads.
    let mut newer: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    let total = newer["components"].as_array().unwrap().len();
    newer["components"][0]["adapter"] = "added-later".into();
    let first = newer["components"][0]["id"].as_str().unwrap().to_string();
    let loaded = parse(newer.to_string().as_bytes(), "").unwrap();
    assert_eq!(loaded.components.len(), total - 1);
    assert!(!loaded.components.iter().any(|c| c.id == first));
    assert!(loaded.components.iter().any(|c| c.id == "clancy"));
}
