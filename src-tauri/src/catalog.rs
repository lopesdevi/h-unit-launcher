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
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    version: u32,
    entries: Vec<Entry>,
    #[serde(default)]
    pub packages: Vec<crate::packages::Package>,
    #[serde(skip_deserializing)]
    origin: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}

fn parse(bytes: &[u8], origin: &str) -> Result<Catalog, String> {
    let mut data: Catalog = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if data.version == 0 || !(1..=64).contains(&data.entries.len()) {
        return Err("Catálogo inválido.".into());
    }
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
        .get("https://raw.githubusercontent.com/lopesdevi/h-unit-launcher/catalog/catalog.json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if data.len() + chunk.len() > 65536 {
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

pub fn cached(base: &std::path::Path) -> Result<Catalog, String> {
    let mut best = parse(include_bytes!("../../catalog/presets.json"), "Integrado")?;
    let Some(key) = option_env!("HUNIT_CATALOG_KEY").filter(|k| !k.is_empty()) else {
        return Ok(best);
    };
    let path = base.join("catalog.json");
    if let Ok(cached) = fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| verify(&b, key))
    {
        if cached.version >= best.version {
            best = cached;
        }
    }
    Ok(best)
}

pub async fn load(base: &std::path::Path, refresh: bool) -> Result<Catalog, String> {
    let mut best = cached(base)?;
    let Some(key) = option_env!("HUNIT_CATALOG_KEY").filter(|k| !k.is_empty()) else {
        return Ok(best);
    };
    let path = base.join("catalog.json");
    if refresh {
        if let Ok(bytes) = download().await {
            let newer = verify(&bytes, key)?;
            if newer.version > best.version {
                let tmp = path.with_extension("tmp");
                fs::write(&tmp, bytes)
                    .and_then(|_| fs::rename(tmp, path))
                    .map_err(|e| e.to_string())?;
                best = newer;
            }
        }
    }
    Ok(best)
}

#[test]
fn catalog_validation() {
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let bytes = include_bytes!("../../catalog/presets.json");
    let pair = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(pair.as_ref()).unwrap();
    let key = STANDARD.encode(pair.public_key());
    let mut signed = serde_json::json!({"payload":STANDARD.encode(bytes),"signature":STANDARD.encode(pair.sign(bytes))});
    assert!(verify(signed.to_string().as_bytes(), &key).is_ok());
    signed["payload"] = STANDARD.encode("changed").into();
    assert!(verify(signed.to_string().as_bytes(), &key).is_err());
    assert!(parse(br#"{"version":1,"entries":[]}"#, "").is_err());
}
