use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Serialize, Clone)]
pub struct UpdateStatus {
    pub configured: bool,
    pub current_version: String,
    pub available_version: Option<String>,
    pub notes: Option<String>,
    pub size: Option<u64>,
}

pub fn is_configured(app: &AppHandle) -> bool {
    let Some(settings) = app.config().plugins.0.get("updater") else {
        return false;
    };
    let has_key = settings
        .get("pubkey")
        .and_then(|key| key.as_str())
        .is_some_and(|key| !key.trim().is_empty());
    let has_endpoint = settings
        .get("endpoints")
        .and_then(|endpoints| endpoints.as_array())
        .is_some_and(|endpoints| !endpoints.is_empty());
    has_key && has_endpoint
}

async fn find_update(app: &AppHandle) -> Result<Option<Update>, String> {
    if !is_configured(app) {
        return Err("Canal de atualização não configurado nesta compilação.".to_string());
    }
    let updater = app.updater().map_err(|error| error.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|error| format!("Não foi possível consultar atualizações: {error}"))?;
    if let Some(u) = &update {
        let prefix = format!(
            "https://github.com/lopesdevi/h-unit-launcher/releases/download/v{}/",
            u.version
        );
        if !u.download_url.as_str().starts_with(&prefix)
            || !u.download_url.path().ends_with("x64-setup.exe")
            || u.signature.is_empty()
        {
            return Err("Origem ou assinatura inválida.".into());
        }
    }
    Ok(update)
}

pub async fn check(app: &AppHandle) -> Result<UpdateStatus, String> {
    let current_version = app.package_info().version.to_string();
    if !is_configured(app) {
        return Ok(UpdateStatus {
            configured: false,
            current_version,
            available_version: None,
            notes: None,
            size: None,
        });
    }
    let update = find_update(app).await?;
    Ok(UpdateStatus {
        configured: true,
        current_version,
        available_version: update.as_ref().map(|update| update.version.clone()),
        size: update
            .as_ref()
            .and_then(|v| v.raw_json.get("size")?.as_u64()),
        notes: update.and_then(|update| update.body),
    })
}

pub async fn install(app: &AppHandle, version: &str) -> Result<(), String> {
    let update = find_update(app)
        .await?
        .ok_or("O launcher já está na versão mais recente.")?;
    if update.version != version {
        return Err("A versão mudou. Consulte as atualizações novamente.".into());
    }
    use tauri::Emitter;
    let mut downloaded = 0u64;
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                let _ = app.emit("update-progress", (downloaded, total));
            },
            || {},
        )
        .await
        .map_err(|error| format!("Falha ao instalar a atualização: {error}"))?;
    app.restart()
}
