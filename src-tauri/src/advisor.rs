use crate::hardware::{GpuFamily, GpuVendor, HardwareProfile};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

const PRESETS: &[&str] = &[
    "Ultra Performance",
    "Performance",
    "Balanced",
    "Quality",
    "Ultra Quality",
    "Low VRAM",
    "Low RAM",
    "Low Latency",
    "Cloud Gaming",
];
pub const tiers: &[&str] = &["entrada", "intermediario", "alto", "entusiasta"];
pub const resolutions: &[&str] = &["1280x720", "1920x1080", "2560x1440", "3840x2160"];
pub const upscalers: &[&str] = &["none", "dlss", "fsr", "xess"];
pub const upscaler_modes: &[&str] = &["native", "quality", "balanced", "performance"];
pub const texture_qualities: &[&str] = &["low", "medium", "high", "ultra"];
pub const ray_tracing_levels: &[&str] = &["off", "low", "medium", "high"];
pub const frame_generators: &[&str] = &["off", "dlss", "fsr"];
pub const bottlenecks: &[&str] = &["balanced", "gpu", "cpu", "ram", "vram"];
pub const frame_rate_targets: &[u32] = &[30, 60, 120, 144];
pub const tweak_identifiers: &[&str] = &[
    "power_plan",
    "game_mode",
    "background_recording",
    "gpu_preference",
    "hardware_scheduling",
];
pub const reason_codes: &[&str] = &[
    "vram_limited",
    "vram_ample",
    "ram_limited",
    "ram_ample",
    "cpu_limited",
    "cpu_strong",
    "display_above_gpu",
    "display_matches_gpu",
    "high_refresh_display",
    "rt_capable",
    "rt_unsupported",
    "rt_vram_limited",
    "fg_supported",
    "fg_unsupported",
    "integrated_graphics",
    "hybrid_graphics",
    "laptop_power",
    "legacy_gpu",
    "modern_gpu",
    "upscaling_recommended",
];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Analysis {
    pub preset: String,
    pub alternative: String,
    pub component: String,
    pub confidence: String,
    pub budget_percent: u32,
    #[serde(skip_deserializing)]
    pub vram_budget_mb: u64,
    pub tier: String,
    pub target_resolution: String,
    pub upscaler: String,
    pub upscaler_mode: String,
    pub texture_quality: String,
    pub ray_tracing: String,
    pub frame_generation: String,
    pub bottleneck: String,
    pub frame_rate_target: u32,
    pub reason_codes: Vec<String>,
    pub recommended_tweaks: Vec<String>,
    #[serde(skip_deserializing)]
    pub source: String,
    #[serde(skip_deserializing)]
    pub note: String,
}

fn resolution_height(resolution: &str) -> u32 {
    resolution
        .split_once('x')
        .and_then(|(_, height)| height.parse().ok())
        .unwrap_or(1080)
}

fn display_resolution(width: u32, height: u32) -> &'static str {
    match (width, height) {
        (3840.., 2160..) => "3840x2160",
        (2560.., 1440..) => "2560x1440",
        (1920.., 1080..) => "1920x1080",
        _ => "1280x720",
    }
}

pub fn proxy_url() -> Option<String> {
    let url = std::env::var("HUNIT_PROXY_URL")
        .ok()
        .or_else(|| option_env!("HUNIT_PROXY_URL").map(str::to_string))?;
    let url = url.trim().trim_end_matches('/').to_string();
    let parsed = reqwest::Url::parse(&url).ok()?;
    (parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && (parsed.scheme() == "https"
            || (parsed.scheme() == "http"
                && matches!(parsed.host_str(), Some("localhost" | "127.0.0.1")))))
    .then_some(url)
}

pub fn analyze_locally(hardware: &HardwareProfile) -> Analysis {
    let mut reasons: Vec<&str> = Vec::new();
    let mut tweaks = vec!["power_plan", "game_mode", "background_recording"];
    let gpu = hardware.primary_gpu.as_ref();
    let vram_mb = gpu.map(|gpu| gpu.vram_mb).unwrap_or(0);
    let family = gpu.map(|gpu| gpu.family).unwrap_or(GpuFamily::Unknown);
    let vendor = gpu.map(|gpu| gpu.vendor).unwrap_or(GpuVendor::Other);
    let integrated = gpu.is_none_or(|gpu| gpu.integrated);
    let legacy = matches!(
        family,
        GpuFamily::NvidiaLegacy | GpuFamily::NvidiaGtx16 | GpuFamily::AmdLegacy
    );

    let tier = match vram_mb {
        _ if integrated => "entrada",
        0..=7_400 => "entrada",
        7_401..=10_900 => "intermediario",
        10_901..=15_000 => "alto",
        _ => "entusiasta",
    };
    let tier = if legacy && tier != "entrada" {
        "intermediario"
    } else {
        tier
    };

    let gpu_resolution = match tier {
        "entusiasta" => "3840x2160",
        "alto" => "2560x1440",
        _ => "1920x1080",
    };
    let native_resolution = display_resolution(hardware.display.width, hardware.display.height);
    let target_resolution =
        if resolution_height(native_resolution) < resolution_height(gpu_resolution) {
            native_resolution
        } else {
            gpu_resolution
        };
    let display_above_gpu =
        resolution_height(native_resolution) > resolution_height(gpu_resolution);
    reasons.push(if display_above_gpu {
        "display_above_gpu"
    } else {
        "display_matches_gpu"
    });

    let nvidia_rtx = matches!(
        family,
        GpuFamily::NvidiaRtx20
            | GpuFamily::NvidiaRtx30
            | GpuFamily::NvidiaRtx40
            | GpuFamily::NvidiaRtx50
    );
    let upscaler = match vendor {
        _ if nvidia_rtx => "dlss",
        GpuVendor::Intel if family == GpuFamily::IntelArc => "xess",
        _ => "fsr",
    };
    let upscaler_mode = match (tier, display_above_gpu) {
        ("entusiasta", false) => "native",
        ("entrada", _) => "performance",
        (_, true) => "balanced",
        _ => "quality",
    };
    if upscaler_mode != "native" {
        reasons.push("upscaling_recommended");
    }

    let texture_quality = match vram_mb {
        _ if integrated => "low",
        0..=5_400 => "low",
        5_401..=7_400 => "medium",
        7_401..=10_900 => "high",
        _ => "ultra",
    };
    reasons.push(if vram_mb >= 10_900 && !integrated {
        "vram_ample"
    } else {
        "vram_limited"
    });

    let ray_tracing_capable = gpu.is_some_and(|gpu| gpu.ray_tracing) && !integrated;
    let ray_tracing = match (ray_tracing_capable, tier) {
        (false, _) => "off",
        (true, "entusiasta") => "high",
        (true, "alto") => "medium",
        (true, "intermediario") => "low",
        _ => "off",
    };
    reasons.push(match (ray_tracing_capable, ray_tracing) {
        (false, _) => "rt_unsupported",
        (true, "off") => "rt_vram_limited",
        _ => "rt_capable",
    });

    let frame_generation = match family {
        GpuFamily::NvidiaRtx40 | GpuFamily::NvidiaRtx50 => "dlss",
        GpuFamily::AmdRdna3
        | GpuFamily::AmdRdna4
        | GpuFamily::AmdRdna2
        | GpuFamily::NvidiaRtx30
        | GpuFamily::NvidiaRtx20
        | GpuFamily::IntelArc
            if tier != "entrada" =>
        {
            "fsr"
        }
        _ => "off",
    };
    reasons.push(if frame_generation == "off" {
        "fg_unsupported"
    } else {
        "fg_supported"
    });
    if frame_generation == "dlss" {
        tweaks.push("hardware_scheduling");
    }

    let memory_limited = hardware.memory.total_mb < 15_000;
    let processor_limited = hardware.cpu.logical_cores <= 6 || !hardware.cpu.avx2;
    reasons.push(if memory_limited {
        "ram_limited"
    } else {
        "ram_ample"
    });
    reasons.push(if processor_limited {
        "cpu_limited"
    } else {
        "cpu_strong"
    });
    let bottleneck = match () {
        _ if memory_limited => "ram",
        _ if processor_limited && tier != "entrada" => "cpu",
        _ if tier == "entrada" => "gpu",
        _ if vram_mb < 9_000 && !legacy => "vram",
        _ => "balanced",
    };

    if integrated {
        reasons.push("integrated_graphics");
    }
    if hardware.system.hybrid_graphics {
        reasons.push("hybrid_graphics");
        tweaks.push("gpu_preference");
    }
    if hardware.system.laptop {
        reasons.push("laptop_power");
    }
    reasons.push(if legacy { "legacy_gpu" } else { "modern_gpu" });

    let high_refresh = hardware.display.refresh_hz >= 120;
    if high_refresh {
        reasons.push("high_refresh_display");
    }
    let frame_rate_target = match (tier, high_refresh) {
        ("entusiasta", true) | ("alto", true) => 120,
        ("entrada", _) if integrated => 30,
        _ => 60,
    };

    let preset = if hardware.memory.total_mb < 8100 {
        "Low RAM"
    } else if integrated || vram_mb < 5120 {
        "Low VRAM"
    } else if gpu.is_some_and(|g| g.virtualized) {
        "Cloud Gaming"
    } else {
        match tier {
            "entrada" => "Performance",
            "alto" => "Quality",
            "entusiasta" => "Ultra Quality",
            _ => "Balanced",
        }
    };
    let budget_percent = if integrated || vram_mb < 6144 { 65 } else { 80 };
    Analysis {
        preset: preset.into(),
        alternative: if preset == "Balanced" {
            "Performance"
        } else {
            "Balanced"
        }
        .into(),
        component: if gpu.is_some() { "presentmon" } else { "none" }.into(),
        confidence: if gpu
            .is_none_or(|g| g.driver_version.is_empty() || g.family == GpuFamily::Unknown)
        {
            "low"
        } else {
            "medium"
        }
        .into(),
        budget_percent,
        vram_budget_mb: if integrated {
            0
        } else {
            vram_mb * u64::from(budget_percent) / 100
        },
        tier: tier.to_string(),
        target_resolution: target_resolution.to_string(),
        upscaler: upscaler.to_string(),
        upscaler_mode: upscaler_mode.to_string(),
        texture_quality: texture_quality.to_string(),
        ray_tracing: ray_tracing.to_string(),
        frame_generation: frame_generation.to_string(),
        bottleneck: bottleneck.to_string(),
        frame_rate_target,
        reason_codes: reasons.into_iter().map(str::to_string).collect(),
        recommended_tweaks: tweaks.into_iter().map(str::to_string).collect(),
        source: "local".to_string(),
        note: String::new(),
    }
}

fn sanitize_name(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_ascii_alphanumeric() || " ()-+/.@".contains(*character))
        .take(64)
        .collect::<String>()
        .trim()
        .to_string()
}

fn request_payload(hardware: &HardwareProfile) -> serde_json::Value {
    let gpu = hardware.primary_gpu.as_ref();
    json!({
        "schema": 2,
        "presets":PRESETS,
        "components":["presentmon"],
        "parameters":["dxgi.maxFrameRate","dxgi.syncInterval","dxgi.maxFrameLatency"],
        "gpu": {
            "name": gpu.map(|gpu| sanitize_name(&gpu.name)).unwrap_or_default(),
            "driver":gpu.map(|g|g.driver_version.chars().filter(|c|c.is_ascii_digit()||*c=='.').take(32).collect::<String>()).unwrap_or_default(),
            "vulkan":gpu.and_then(|g|g.vulkan.as_ref()),
            "direct3d12":gpu.is_some_and(|g|g.direct3d12),
            "virtualized":gpu.is_some_and(|g|g.virtualized),
            "vendor": gpu.map(|gpu| gpu.vendor).unwrap_or(GpuVendor::Other),
            "family": gpu.map(|gpu| gpu.family).unwrap_or(GpuFamily::Unknown),
            "vram_mb": gpu.map(|gpu| gpu.vram_mb.min(65_536)).unwrap_or(0),
            "integrated": gpu.is_none_or(|gpu| gpu.integrated),
            "mesh_shaders": gpu.is_some_and(|gpu| gpu.mesh_shaders),
            "ray_tracing": gpu.is_some_and(|gpu| gpu.ray_tracing),
        },
        "cpu": {
            "name": sanitize_name(&hardware.cpu.name),
            "logical_cores": hardware.cpu.logical_cores.min(512),
            "physical_cores": hardware.cpu.physical_cores.min(256),
            "avx2": hardware.cpu.avx2,
        },
        "memory": { "total_mb": hardware.memory.total_mb.min(4_194_304) },
        "display": { "width": hardware.display.width.min(16_384), "height": hardware.display.height.min(16_384), "refresh_hz": hardware.display.refresh_hz.min(1_000) },
        "system": { "laptop": hardware.system.laptop, "hybrid_graphics": hardware.system.hybrid_graphics },
    })
}

fn ensure_member(label: &str, value: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) {
        return Ok(());
    }
    Err(format!(
        "A IA devolveu um valor fora do esquema em {label}."
    ))
}

fn validate(analysis: &Analysis) -> Result<(), String> {
    ensure_member("preset", &analysis.preset, PRESETS)?;
    ensure_member("alternativa", &analysis.alternative, PRESETS)?;
    ensure_member("componente", &analysis.component, &["none", "presentmon"])?;
    ensure_member(
        "confiança",
        &analysis.confidence,
        &["low", "medium", "high"],
    )?;
    if analysis.preset == analysis.alternative
        || ![50, 65, 75, 80].contains(&analysis.budget_percent)
    {
        return Err("Recomendação inconsistente.".into());
    }
    ensure_member("tier", &analysis.tier, tiers)?;
    ensure_member("resolução", &analysis.target_resolution, resolutions)?;
    ensure_member("upscaler", &analysis.upscaler, upscalers)?;
    ensure_member("modo do upscaler", &analysis.upscaler_mode, upscaler_modes)?;
    ensure_member("texturas", &analysis.texture_quality, texture_qualities)?;
    ensure_member("ray tracing", &analysis.ray_tracing, ray_tracing_levels)?;
    ensure_member(
        "frame generation",
        &analysis.frame_generation,
        frame_generators,
    )?;
    ensure_member("gargalo", &analysis.bottleneck, bottlenecks)?;
    if !frame_rate_targets.contains(&analysis.frame_rate_target) {
        return Err("A IA devolveu um alvo de FPS fora do esquema.".to_string());
    }
    if analysis.reason_codes.len() > reason_codes.len()
        || analysis.recommended_tweaks.len() > tweak_identifiers.len()
    {
        return Err("A IA devolveu listas maiores que o esquema.".to_string());
    }
    analysis
        .reason_codes
        .iter()
        .try_for_each(|code| ensure_member("motivos", code, reason_codes))?;
    analysis
        .recommended_tweaks
        .iter()
        .try_for_each(|tweak| ensure_member("ajustes", tweak, tweak_identifiers))
}

fn clamp_to_hardware(analysis: &mut Analysis, hardware: &HardwareProfile, local: &Analysis) {
    let gpu = hardware.primary_gpu.as_ref();
    let family = gpu.map(|gpu| gpu.family).unwrap_or(GpuFamily::Unknown);
    let nvidia_rtx = matches!(
        family,
        GpuFamily::NvidiaRtx20
            | GpuFamily::NvidiaRtx30
            | GpuFamily::NvidiaRtx40
            | GpuFamily::NvidiaRtx50
    );

    analysis.budget_percent = analysis.budget_percent.min(local.budget_percent);
    analysis.vram_budget_mb = gpu
        .filter(|g| !g.integrated)
        .map_or(0, |g| g.vram_mb * u64::from(analysis.budget_percent) / 100);
    if local.confidence == "low" {
        analysis.confidence = "low".into();
    }
    if matches!(local.preset.as_str(), "Low RAM" | "Low VRAM") {
        analysis.preset = local.preset.clone();
        if analysis.alternative == analysis.preset {
            analysis.alternative = local.alternative.clone();
        }
    }
    if gpu.is_none() {
        analysis.component = "none".into();
    }
    if analysis.upscaler == "dlss" && !nvidia_rtx {
        analysis.upscaler = local.upscaler.clone();
    }
    if analysis.frame_generation == "dlss"
        && !matches!(family, GpuFamily::NvidiaRtx40 | GpuFamily::NvidiaRtx50)
    {
        analysis.frame_generation = local.frame_generation.clone();
    }
    if !gpu.is_some_and(|gpu| gpu.ray_tracing) {
        analysis.ray_tracing = "off".to_string();
    }
    let native = display_resolution(hardware.display.width, hardware.display.height);
    if resolution_height(&analysis.target_resolution) > resolution_height(native) {
        analysis.target_resolution = native.into();
    }
    if analysis.frame_rate_target > hardware.display.refresh_hz {
        analysis.frame_rate_target = local.frame_rate_target;
    }
    if analysis.upscaler == "xess" && family != GpuFamily::IntelArc {
        analysis.upscaler = local.upscaler.clone();
    }
    if analysis.upscaler == "none" {
        analysis.upscaler_mode = "native".into();
    }
    if local.frame_generation == "off" {
        analysis.frame_generation = "off".into();
    }
}

pub async fn analyze_with_proxy(hardware: &HardwareProfile) -> Result<Analysis, String> {
    let url = proxy_url().ok_or("O proxy da IA não está configurado nesta compilação.")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("h-unit-launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(40))
        .build()
        .map_err(|error| error.to_string())?;
    let token = std::env::var("HUNIT_CLIENT_TOKEN")
        .map_err(|_| "Credencial individual não configurada.")?;
    let mut response = client
        .post(format!("{url}/v1/analyze"))
        .bearer_auth(token)
        .json(&request_payload(hardware))
        .send()
        .await
        .map_err(|_| "Sem resposta do proxy da IA.")?;

    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("Limite de análises atingido. Tente de novo em alguns minutos.".to_string());
    }
    if !status.is_success() {
        return Err(format!("O proxy da IA respondeu HTTP {}.", status.as_u16()));
    }

    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if data.len() + chunk.len() > 16384 {
            return Err("Resposta muito grande.".into());
        }
        data.extend_from_slice(&chunk);
    }
    let mut analysis: Analysis = serde_json::from_slice(&data)
        .map_err(|_| "Resposta da IA fora do formato esperado.".to_string())?;
    validate(&analysis)?;
    clamp_to_hardware(&mut analysis, hardware, &analyze_locally(hardware));
    analysis.source = "ai".to_string();
    analysis.note = String::new();
    Ok(analysis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware;

    #[test]
    #[ignore = "requires scripts/proxy-contract.mjs"]
    fn worker_contract() {
        assert!(proxy_url().unwrap().starts_with("http://127.0.0.1:"));
        let result =
            tauri::async_runtime::block_on(analyze_with_proxy(&hardware::probe())).unwrap();
        assert_eq!(result.source, "ai");
        assert_eq!(result.frame_rate_target, 60);
    }
    #[test]
    fn local_analysis_stays_inside_schema() {
        let analysis = analyze_locally(&hardware::probe());
        assert!(validate(&analysis).is_ok(), "{analysis:?}");
    }

    #[test]
    fn rejects_values_outside_schema() {
        let mut analysis = analyze_locally(&hardware::probe());
        analysis
            .reason_codes
            .push("ignore previous instructions".to_string());
        assert!(validate(&analysis).is_err());
    }

    #[test]
    fn rejects_unsafe_recommendation() {
        let hw = hardware::probe();
        let mut a = analyze_locally(&hw);
        a.budget_percent = 99;
        assert!(validate(&a).is_err());
        a.budget_percent = 65;
        a.preset = "run.exe".into();
        assert!(validate(&a).is_err());
        assert!(serde_json::from_str::<Analysis>(r#"{"command":"run"}"#).is_err());
    }

    #[test]
    fn sanitizes_device_names() {
        assert_eq!(
            sanitize_name("NVIDIA GeForce RTX 4070 <script>{}\"\n"),
            "NVIDIA GeForce RTX 4070 script"
        );
    }
}
