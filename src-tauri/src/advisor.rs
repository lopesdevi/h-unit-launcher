use crate::components::Compatibility;
use crate::hardware::{GpuFamily, GpuVendor, HardwareProfile};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;
use std::time::Duration;

pub const PRESETS: &[&str] = &[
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
pub const upscaler_modes: &[&str] = &["native", "quality", "balanced", "performance"];
pub const texture_qualities: &[&str] = &["low", "medium", "high", "ultra"];
pub const ray_tracing_levels: &[&str] = &["off", "low", "medium", "high"];
pub const bottlenecks: &[&str] = &["balanced", "gpu", "cpu", "ram", "vram"];
pub const frame_rate_targets: &[u32] = &[30, 60, 120, 144];
pub const console_profiles: &[&str] = &["series-s", "series-x"];
pub const tweak_identifiers: &[&str] = &[
    "power_plan",
    "game_mode",
    "background_recording",
    "gpu_preference",
    "hardware_scheduling",
    "background_apps",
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
    "runtime_compatible",
    "runtime_experimental",
    "runtime_unavailable",
    "virtual_machine",
    "cloud_instance",
];
/// The model may never see more than this proof-of-work difficulty; a higher request means
/// a misbehaving server.
const largest_work_bits: u32 = 22;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Analysis {
    pub component: String,
    pub alternatives: Vec<String>,
    pub preset: String,
    pub alternative: String,
    pub console_profile: String,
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
    /// The proxy returned the analysis already made for this PC instead of a new one.
    #[serde(default)]
    pub reused: bool,
    /// When the single analysis of this PC was made (Unix seconds), set by the proxy.
    #[serde(default)]
    pub analyzed_at: Option<u64>,
}

const analysis_file: &str = "ai-analysis.json";

// A cached answer is valid only for this hardware, display and compatible catalog.
fn fingerprint(hw: &HardwareProfile, ranking: &[Compatibility]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(request_payload(hw, ranking).to_string())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn current_analysis(base: &Path, hw: &HardwareProfile, ranking: &[Compatibility]) -> Analysis {
    let local = analyze_locally(hw, ranking);
    let load = || -> Option<Analysis> {
        let bytes = std::fs::read(base.join(analysis_file)).ok()?;
        let (key, mut a): (String, Analysis) = serde_json::from_slice(&bytes).ok()?;
        if key != fingerprint(hw, ranking) {
            return None;
        }
        validate(&a, hw, ranking).ok()?;
        clamp_to_hardware(&mut a, hw, &local);
        a.source = "ai".into();
        a.reused = true;
        Some(a)
    };
    load().unwrap_or(local)
}

fn store_analysis(
    base: &Path,
    analysis: &Analysis,
    hw: &HardwareProfile,
    ranking: &[Compatibility],
) {
    // Only store input fields. Derived fields are intentionally rejected by the wire schema.
    let Ok(serde_json::Value::Object(mut payload)) = serde_json::to_value(analysis) else {
        return;
    };
    for key in ["source", "note", "vram_budget_mb"] {
        payload.remove(key);
    }
    if let Ok(bytes) = serde_json::to_vec(&(fingerprint(hw, ranking), payload)) {
        let _ = std::fs::write(base.join(analysis_file), bytes);
    }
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

/// Deterministic recommendation used offline and as the safety net for the AI answer.
pub fn analyze_locally(hardware: &HardwareProfile, ranking: &[Compatibility]) -> Analysis {
    let mut reasons: Vec<&str> = Vec::new();
    let mut tweaks = vec!["power_plan", "game_mode", "background_recording"];
    let gpu = hardware.primary_gpu.as_ref();
    let vram_mb = gpu.map(|gpu| gpu.vram_mb).unwrap_or(0);
    let family = gpu.map(|gpu| gpu.family).unwrap_or(GpuFamily::Unknown);
    let integrated = gpu.is_none_or(|gpu| gpu.integrated);
    let legacy = matches!(
        family,
        GpuFamily::NvidiaLegacy | GpuFamily::NvidiaGtx16 | GpuFamily::AmdLegacy
    ) || gpu.is_some_and(|g| g.caps.shader_model_at_least(6, 6) == Some(false));

    // The same capacity can describe a midrange card or a flagship. Model tiers
    // are starting points, subject to memory, mobile power and measured capabilities.
    let model = gpu.map(|g| g.name.to_ascii_uppercase()).unwrap_or_default();
    let desktop = !hardware.system.laptop && !model.contains("LAPTOP") && !model.contains("MOBILE");
    let top = [
        "RTX 5090",
        "RTX 5080",
        "RTX 5070 TI",
        "RTX 4090",
        "RTX 4080",
        "RTX 4070 TI SUPER",
        "RTX 3090",
        "RX 9070 XT",
        "RX 7900 XT",
        "RX 6950 XT",
        "RX 6900 XT",
    ]
    .iter()
    .any(|name| model.contains(name));
    let mid = [
        "RTX 4060", "RTX 5060", "RTX 3060", "RX 7600", "RX 9060", "ARC A770",
    ]
    .iter()
    .any(|name| model.contains(name));
    let tier = match vram_mb {
        _ if integrated => "entrada",
        0..=7_400 => "entrada",
        _ if mid => "intermediario",
        _ if top && desktop && vram_mb >= 15_800 => "entusiasta",
        _ if !desktop && vram_mb > 10_900 => "alto",
        7_401..=10_900 => "intermediario",
        10_901..=15_799 => "alto",
        _ if !top => "alto",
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

    let upscalers = gpu.map(|g| g.upscalers.clone()).unwrap_or_default();
    let upscaler = ["dlss", "xess", "fsr"]
        .into_iter()
        .filter(|u| *u != "xess" || family == GpuFamily::IntelArc)
        .find(|u| upscalers.iter().any(|s| s == u))
        .unwrap_or("none");
    let upscaler_mode = match (tier, display_above_gpu, upscaler) {
        (_, _, "none") => "native",
        ("entusiasta", false, _) => "native",
        ("entrada", _, _) => "performance",
        (_, true, _) => "balanced",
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
        (true, "entusiasta") => "high",
        (true, "alto") => "medium",
        _ => "off",
    };
    reasons.push(match (ray_tracing_capable, ray_tracing) {
        (false, _) => "rt_unsupported",
        (true, "off") => "rt_vram_limited",
        _ => "rt_capable",
    });

    let generators = gpu.map(|g| g.frame_generators.clone()).unwrap_or_default();
    // A high-end GPU at native resolution can still benefit from frame generation.
    // Only recommend it when the display can show the extra frames and the GPU is
    // above the entry tier; adapter-specific support is checked before applying it.
    let frame_generation = if tier == "entrada" || hardware.display.refresh_hz <= 60 {
        "off"
    } else if generators.iter().any(|g| g == "dlss") {
        "dlss"
    } else if generators.iter().any(|g| g == "fsr") {
        "fsr"
    } else {
        "off"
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
    if hardware.system.virtual_machine {
        reasons.push("virtual_machine");
    }
    if hardware.system.cloud_instance {
        reasons.push("cloud_instance");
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

    let usable: Vec<&Compatibility> = ranking
        .iter()
        .filter(|c| c.status != "incompatible")
        .collect();
    let component = usable
        .first()
        .map(|c| c.component.clone())
        .unwrap_or_else(|| "none".into());
    reasons.push(match usable.first().map(|c| c.status) {
        Some("compatible") => "runtime_compatible",
        Some(_) => "runtime_experimental",
        None => "runtime_unavailable",
    });

    let virtual_host = gpu.is_some_and(|g| g.virtualized)
        || hardware.system.virtual_machine
        || hardware.system.cloud_instance;
    let preset = if hardware.memory.total_mb < 8_100 {
        "Low RAM"
    } else if integrated || vram_mb < 6_144 {
        "Low VRAM"
    } else if virtual_host && !matches!(tier, "alto" | "entusiasta") {
        "Cloud Gaming"
    } else {
        match tier {
            "entrada" => "Performance",
            "alto" => "Quality",
            "entusiasta" => "Ultra Quality",
            _ => "Balanced",
        }
    };
    let budget_percent = if integrated || vram_mb < 6_144 {
        65
    } else {
        80
    };
    let unknown_caps = gpu.is_none_or(|g| {
        g.driver_version.is_empty()
            || g.caps.shader_model.is_none()
            || g.caps.feature_level.is_none()
    });
    Analysis {
        alternatives: usable
            .iter()
            .skip(1)
            .take(3)
            .map(|c| c.component.clone())
            .collect(),
        component,
        preset: preset.into(),
        alternative: if preset == "Ultra Quality" {
            "Quality"
        } else if preset == "Balanced" {
            "Performance"
        } else {
            "Balanced"
        }
        .into(),
        // LarpCity documents Series S for 8 to 12 GB and Series X for 16 GB or more.
        console_profile: if vram_mb >= 15_800 && !integrated {
            "series-x"
        } else {
            "series-s"
        }
        .into(),
        confidence: if unknown_caps || usable.first().is_none_or(|c| c.status != "compatible") {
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
        reused: false,
        analyzed_at: None,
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

pub fn request_payload(hardware: &HardwareProfile, ranking: &[Compatibility]) -> serde_json::Value {
    let gpu = hardware.primary_gpu.as_ref();
    let caps = gpu.map(|g| g.caps.clone()).unwrap_or_default();
    json!({
        "schema": 3,
        "presets": PRESETS,
        "components": ranking.iter().take(16).map(|c| json!({"id": c.component, "status": c.status})).collect::<Vec<_>>(),
        "gpu": {
            "name": gpu.map(|gpu| sanitize_name(&gpu.name)).unwrap_or_default(),
            "driver": gpu.map(|g| g.driver_version.chars().filter(|c| c.is_ascii_digit() || *c == '.').take(32).collect::<String>()).unwrap_or_default(),
            "vulkan": gpu.and_then(|g| g.vulkan.as_ref()),
            "direct3d12": gpu.is_some_and(|g| g.direct3d12),
            "virtualized": gpu.is_some_and(|g| g.virtualized),
            "vendor": gpu.map(|gpu| gpu.vendor).unwrap_or(GpuVendor::Other),
            "family": gpu.map(|gpu| gpu.family).unwrap_or(GpuFamily::Unknown),
            "segment": gpu.map(|gpu| gpu.segment).unwrap_or(crate::hardware::GpuSegment::Unknown),
            "vram_mb": gpu.map(|gpu| gpu.vram_mb.min(262_144)).unwrap_or(0),
            "integrated": gpu.is_none_or(|gpu| gpu.integrated),
            "mesh_shaders": gpu.is_some_and(|gpu| gpu.mesh_shaders),
            "ray_tracing": gpu.is_some_and(|gpu| gpu.ray_tracing),
            "caps": {
                "feature_level": caps.feature_level,
                "shader_model": caps.shader_model,
                "resource_binding_tier": caps.resource_binding_tier,
                "enhanced_barriers": caps.enhanced_barriers,
                "wave_lane_min": caps.wave_lane_min,
                "wave_lane_max": caps.wave_lane_max,
                "mesh_shader_tier": caps.mesh_shader_tier,
                "raytracing_tier": caps.raytracing_tier,
            },
            "upscalers": gpu.map(|g| g.upscalers.clone()).unwrap_or_default(),
            "frame_generators": gpu.map(|g| g.frame_generators.clone()).unwrap_or_default(),
        },
        "cpu": {
            "name": sanitize_name(&hardware.cpu.name),
            "logical_cores": hardware.cpu.logical_cores.clamp(1, 512),
            "physical_cores": hardware.cpu.physical_cores.clamp(1, 256),
            "avx2": hardware.cpu.avx2,
            "x86_64_v3": hardware.cpu.x86_64_v3,
        },
        "memory": { "total_mb": hardware.memory.total_mb.min(4_194_304) },
        "display": { "width": hardware.display.width.clamp(320, 16_384), "height": hardware.display.height.clamp(200, 16_384), "refresh_hz": hardware.display.refresh_hz.clamp(1, 1_000) },
        "system": {
            "laptop": hardware.system.laptop,
            "hybrid_graphics": hardware.system.hybrid_graphics,
            "virtual_machine": hardware.system.virtual_machine,
            "cloud_instance": hardware.system.cloud_instance,
        },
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

/// Same closed sets the proxy offered to the model, rebuilt from the request.
fn validate(
    analysis: &Analysis,
    hardware: &HardwareProfile,
    ranking: &[Compatibility],
) -> Result<(), String> {
    let gpu = hardware.primary_gpu.as_ref();
    let mut components: Vec<&str> = ranking
        .iter()
        .filter(|c| c.status != "incompatible")
        .map(|c| c.component.as_str())
        .collect();
    components.push("none");
    let mut upscalers: Vec<&str> = gpu
        .map(|g| g.upscalers.iter().map(String::as_str).collect())
        .unwrap_or_default();
    upscalers.push("none");
    let mut generators: Vec<&str> = gpu
        .map(|g| g.frame_generators.iter().map(String::as_str).collect())
        .unwrap_or_default();
    generators.push("off");

    ensure_member("componente", &analysis.component, &components)?;
    if analysis.alternatives.len() > 3 {
        return Err("A IA devolveu alternativas demais.".into());
    }
    analysis
        .alternatives
        .iter()
        .try_for_each(|c| ensure_member("alternativas", c, &components))?;
    ensure_member("preset", &analysis.preset, PRESETS)?;
    ensure_member("alternativa", &analysis.alternative, PRESETS)?;
    ensure_member(
        "perfil de memória",
        &analysis.console_profile,
        console_profiles,
    )?;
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
    ensure_member("upscaler", &analysis.upscaler, &upscalers)?;
    ensure_member("modo do upscaler", &analysis.upscaler_mode, upscaler_modes)?;
    ensure_member("texturas", &analysis.texture_quality, texture_qualities)?;
    ensure_member("ray tracing", &analysis.ray_tracing, ray_tracing_levels)?;
    ensure_member("frame generation", &analysis.frame_generation, &generators)?;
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

/// Keeps hard limits from the measured hardware even when the model disagrees.
fn clamp_to_hardware(analysis: &mut Analysis, hardware: &HardwareProfile, local: &Analysis) {
    let gpu = hardware.primary_gpu.as_ref();
    let capable = matches!(local.tier.as_str(), "entusiasta" | "alto")
        && !matches!(local.bottleneck.as_str(), "cpu" | "ram");
    // The proxy can reuse an earlier PC record. Reconcile the complete
    // recommendation, including explanations, when its hardware assumptions fail.
    if analysis.tier != local.tier
        || (capable
            && (matches!(
                analysis.preset.as_str(),
                "Low VRAM" | "Low RAM" | "Cloud Gaming" | "Ultra Performance" | "Performance"
            ) || analysis.console_profile != local.console_profile
                || resolution_height(&analysis.target_resolution)
                    < resolution_height(&local.target_resolution)
                || (local.tier == "entusiasta"
                    && (analysis.preset != "Ultra Quality"
                        || analysis.upscaler_mode != "native"
                        || analysis.texture_quality != "ultra"
                        || analysis.frame_rate_target < local.frame_rate_target))
                || matches!(analysis.texture_quality.as_str(), "low" | "medium")
                || analysis.reason_codes.iter().any(|r| {
                    r == "vram_limited" || r == "legacy_gpu" || r == "integrated_graphics"
                })))
    {
        let (source, reused, at) = (
            analysis.source.clone(),
            analysis.reused,
            analysis.analyzed_at,
        );
        *analysis = local.clone();
        analysis.source = source;
        analysis.reused = reused;
        analysis.analyzed_at = at;
        analysis.note = "Sugestão ajustada aos dados atuais da GPU, memória e tela.".into();
    }
    if hardware.display.refresh_hz <= 60 {
        analysis.frame_generation = "off".into();
    }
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
    if local.console_profile == "series-s" {
        analysis.console_profile = "series-s".into();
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
    if analysis.upscaler == "none" {
        analysis.upscaler_mode = "native".into();
    }
    analysis.alternatives.retain(|c| *c != analysis.component);
}

#[derive(Serialize, Deserialize)]
struct StoredToken {
    token: String,
    obtained: u64,
}

fn token_file(base: &Path) -> std::path::PathBuf {
    base.join("ai-token.json")
}

fn leading_zero_bits(digest: &[u8]) -> u32 {
    let mut bits = 0;
    for byte in digest {
        if *byte == 0 {
            bits += 8;
            continue;
        }
        return bits + byte.leading_zeros();
    }
    bits
}

/// Finds a hex answer whose SHA-256 together with the challenge has `bits` leading zero bits.
pub fn solve_challenge(challenge: &str, bits: u32) -> Option<String> {
    use sha2::{Digest, Sha256};
    (0u64..(1u64 << (bits + 6))).find_map(|n| {
        let answer = format!("{n:x}");
        let digest = Sha256::digest(format!("{challenge}:{answer}").as_bytes());
        (leading_zero_bits(&digest) >= bits).then_some(answer)
    })
}

async fn read_limited(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if data.len() + chunk.len() > limit {
            return Err("Resposta muito grande.".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

/// Per-installation credential: an explicit HUNIT_CLIENT_TOKEN, a stored token, or a new one
/// obtained from the proxy after solving its proof-of-work challenge.
async fn client_token(
    client: &reqwest::Client,
    url: &str,
    base: &Path,
    device: &str,
    renew: bool,
) -> Result<String, String> {
    if let Some(token) = std::env::var("HUNIT_CLIENT_TOKEN")
        .ok()
        .filter(|t| !t.is_empty())
    {
        return Ok(token);
    }
    if !renew {
        if let Some(stored) = std::fs::read(token_file(base))
            .ok()
            .and_then(|b| serde_json::from_slice::<StoredToken>(&b).ok())
        {
            return Ok(stored.token);
        }
    }
    #[derive(Deserialize)]
    struct Challenge {
        challenge: String,
        bits: u32,
    }
    #[derive(Deserialize)]
    struct Registered {
        token: String,
    }
    let response = client
        .get(format!("{url}/v1/challenge"))
        .send()
        .await
        .map_err(|_| "Sem resposta do proxy da IA.")?;
    if !response.status().is_success() {
        return Err(format!(
            "O proxy recusou o registro (HTTP {}).",
            response.status().as_u16()
        ));
    }
    let challenge: Challenge = serde_json::from_slice(&read_limited(response, 1024).await?)
        .map_err(|_| "Desafio inválido do proxy.")?;
    if challenge.bits > largest_work_bits
        || challenge.challenge.len() > 80
        || !challenge
            .challenge
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.')
    {
        return Err("Desafio fora dos limites aceitos.".into());
    }
    let (text, bits) = (challenge.challenge.clone(), challenge.bits);
    let answer = tauri::async_runtime::spawn_blocking(move || solve_challenge(&text, bits))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Não foi possível resolver o desafio.")?;
    let response = client
        .post(format!("{url}/v1/register"))
        .json(&json!({"challenge": challenge.challenge, "answer": answer, "device": device}))
        .send()
        .await
        .map_err(|_| "Sem resposta do proxy da IA.")?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("Limite de registros atingido hoje. Use as regras locais.".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "Registro recusado (HTTP {}).",
            response.status().as_u16()
        ));
    }
    let registered: Registered = serde_json::from_slice(&read_limited(response, 1024).await?)
        .map_err(|_| "Registro inválido do proxy.")?;
    let token = registered.token;
    if token.len() > 160 || !token.bytes().all(|b| b.is_ascii_hexdigit() || b == b'.') {
        return Err("Credencial inválida do proxy.".into());
    }
    let stored = StoredToken {
        token: token.clone(),
        obtained: crate::library::unix_time(),
    };
    let _ = std::fs::write(
        token_file(base),
        serde_json::to_vec(&stored).unwrap_or_default(),
    );
    Ok(token)
}

pub async fn analyze_with_proxy(
    hardware: &HardwareProfile,
    ranking: &[Compatibility],
    base: &Path,
) -> Result<Analysis, String> {
    let url = proxy_url().ok_or("O proxy da IA não está configurado nesta compilação.")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("h-unit-launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(40))
        .build()
        .map_err(|error| error.to_string())?;
    let device = crate::device::device_id()
        .ok_or("Este PC não expõe um identificador de hardware estável; a análise por IA fica indisponível.")?;
    let mut payload = request_payload(hardware, ranking);
    payload["device"] = json!(device);
    let mut renew = false;
    let response = loop {
        let token = client_token(&client, &url, base, &device, renew).await?;
        let response = client
            .post(format!("{url}/v1/analyze"))
            .bearer_auth(token)
            .json(&payload)
            .send()
            .await
            .map_err(|_| "Sem resposta do proxy da IA.")?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED
            && !renew
            && std::env::var("HUNIT_CLIENT_TOKEN").map_or(true, |t| t.is_empty())
        {
            let _ = std::fs::remove_file(token_file(base));
            renew = true;
            continue;
        }
        break response;
    };

    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("Limite diário de análises atingido no servidor. Tente amanhã.".to_string());
    }
    if status == reqwest::StatusCode::CONFLICT {
        return Err(
            "A análise deste PC está em andamento em outra janela. Tente em alguns minutos."
                .to_string(),
        );
    }
    if !status.is_success() {
        return Err(format!("O proxy da IA respondeu HTTP {}.", status.as_u16()));
    }
    let data = read_limited(response, 16384).await?;
    let mut analysis: Analysis = serde_json::from_slice(&data)
        .map_err(|_| "Resposta da IA fora do formato esperado.".to_string())?;
    validate(&analysis, hardware, ranking)?;
    analysis.note.clear();
    clamp_to_hardware(&mut analysis, hardware, &analyze_locally(hardware, ranking));
    analysis.source = "ai".to_string();
    store_analysis(base, &analysis, hardware, ranking);
    Ok(analysis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware;

    fn ranking() -> Vec<Compatibility> {
        let catalog = crate::catalog::embedded().unwrap();
        crate::components::ranking(&catalog.components, &hardware::probe())
    }

    #[test]
    #[ignore = "requires scripts/proxy-contract.mjs"]
    fn worker_contract() {
        assert!(proxy_url().unwrap().starts_with("http://127.0.0.1:"));
        let base = std::env::temp_dir().join(crate::library::new_identifier());
        std::fs::create_dir(&base).unwrap();
        let hw = hardware::probe();
        let result =
            tauri::async_runtime::block_on(analyze_with_proxy(&hw, &ranking(), &base)).unwrap();
        assert_eq!(result.source, "ai");
        assert!(frame_rate_targets.contains(&result.frame_rate_target));
        std::fs::remove_dir_all(base).unwrap();
    }

    /// One paid call against the deployed Worker. Needs HUNIT_PROXY_URL (https) and
    /// HUNIT_QA_DEVICE, so this PC's own single analysis is never spent. The second pass is a
    /// fresh install of the same device and must come back from the Worker's device record.
    #[test]
    #[ignore = "calls the deployed Worker and the paid model"]
    fn live_worker() {
        assert!(proxy_url()
            .expect("HUNIT_PROXY_URL")
            .starts_with("https://"));
        assert!(
            std::env::var("HUNIT_QA_DEVICE").is_ok_and(|v| !v.is_empty()),
            "set HUNIT_QA_DEVICE so the real device ID is not used"
        );
        let hw = hardware::probe();
        let mut results = Vec::new();
        for _ in 0..2 {
            let base = std::env::temp_dir().join(crate::library::new_identifier());
            std::fs::create_dir(&base).unwrap();
            let result = tauri::async_runtime::block_on(analyze_with_proxy(&hw, &ranking(), &base));
            std::fs::remove_dir_all(base).unwrap();
            let result = result.unwrap();
            assert_eq!(result.source, "ai");
            results.push(result);
        }
        assert!(!results[0].reused, "first pass must be a new analysis");
        assert!(results[1].reused, "reinstall must get the stored analysis");
        assert_eq!(results[0].preset, results[1].preset);
        println!("{:#?}", results[0]);
    }

    #[test]
    fn strong_gpu_and_stale_recommendations() {
        let mut hw = hardware::probe();
        let Some(mut gpu) = hw.primary_gpu.clone() else {
            return;
        };
        hw.system.laptop = false;
        hw.system.virtual_machine = false;
        hw.system.cloud_instance = false;
        hw.cpu.logical_cores = 16;
        hw.cpu.avx2 = true;
        hw.memory.total_mb = 32768;
        hw.display.width = 3840;
        hw.display.height = 2160;
        hw.display.refresh_hz = 144;
        gpu.integrated = false;
        gpu.virtualized = false;
        gpu.ray_tracing = true;
        gpu.caps.shader_model = Some("6.7".into());
        let base = std::env::temp_dir().join(crate::library::new_identifier());
        std::fs::create_dir(&base).unwrap();
        for (name, family, vram) in [
            ("NVIDIA GeForce RTX 5090", GpuFamily::NvidiaRtx50, 32600),
            (
                "NVIDIA GeForce RTX 4080 SUPER",
                GpuFamily::NvidiaRtx40,
                16340,
            ),
            ("AMD Radeon RX 7900 XTX", GpuFamily::AmdRdna3, 24576),
            ("AMD Radeon RX 9070 XT", GpuFamily::AmdRdna4, 16384),
        ] {
            gpu.name = name.into();
            gpu.vram_mb = vram;
            gpu.family = family;
            gpu.frame_generators =
                if matches!(family, GpuFamily::NvidiaRtx40 | GpuFamily::NvidiaRtx50) {
                    vec!["dlss".into(), "fsr".into()]
                } else {
                    vec!["fsr".into()]
                };
            hw.primary_gpu = Some(gpu.clone());
            let local = analyze_locally(&hw, &[]);
            assert_eq!(local.preset, "Ultra Quality", "{name}");
            assert_eq!(
                local.frame_generation,
                if family == GpuFamily::NvidiaRtx40 || family == GpuFamily::NvidiaRtx50 {
                    "dlss"
                } else {
                    "fsr"
                },
                "high-refresh native-resolution recommendation for {name}"
            );
            let mut bad = local.clone();
            bad.preset = "Performance".into();
            bad.console_profile = "series-s".into();
            bad.target_resolution = "1280x720".into();
            bad.frame_rate_target = 30;
            clamp_to_hardware(&mut bad, &hw, &local);
            assert_eq!(bad.preset, "Ultra Quality");
            assert_eq!(bad.console_profile, "series-x");
            assert_eq!(bad.frame_rate_target, 120);
            assert_eq!(bad.target_resolution, "3840x2160");
            store_analysis(&base, &bad, &hw, &[]);
            assert!(current_analysis(&base, &hw, &[]).reused);
        }
        gpu.name = "NVIDIA GeForce RTX 4060 Ti".into();
        gpu.family = GpuFamily::NvidiaRtx40;
        hw.primary_gpu = Some(gpu);
        let mid = current_analysis(&base, &hw, &[]);
        assert!(!mid.reused);
        assert_eq!(mid.preset, "Balanced");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn local_analysis_stays_inside_schema() {
        let hw = hardware::probe();
        let analysis = analyze_locally(&hw, &ranking());
        assert!(validate(&analysis, &hw, &ranking()).is_ok(), "{analysis:?}");
    }

    #[test]
    fn rejects_values_outside_schema() {
        let hw = hardware::probe();
        let mut analysis = analyze_locally(&hw, &ranking());
        analysis
            .reason_codes
            .push("ignore previous instructions".to_string());
        assert!(validate(&analysis, &hw, &ranking()).is_err());
        let mut analysis = analyze_locally(&hw, &ranking());
        analysis.component = "C:\\evil.exe".into();
        assert!(validate(&analysis, &hw, &ranking()).is_err());
        let mut analysis = analyze_locally(&hw, &ranking());
        analysis.upscaler = "magic".into();
        assert!(validate(&analysis, &hw, &ranking()).is_err());
    }

    #[test]
    fn rejects_unsafe_recommendation() {
        let hw = hardware::probe();
        let mut a = analyze_locally(&hw, &ranking());
        a.budget_percent = 99;
        assert!(validate(&a, &hw, &ranking()).is_err());
        a.budget_percent = 65;
        a.preset = "run.exe".into();
        assert!(validate(&a, &hw, &ranking()).is_err());
        assert!(serde_json::from_str::<Analysis>(r#"{"command":"run"}"#).is_err());
    }

    #[test]
    fn sanitizes_device_names() {
        assert_eq!(
            sanitize_name("NVIDIA GeForce RTX 4070 <script>{}\"\n"),
            "NVIDIA GeForce RTX 4070 script"
        );
    }

    #[test]
    fn proof_of_work_matches_proxy_rule() {
        use sha2::{Digest, Sha256};
        let answer = solve_challenge("1765000000.abc.def", 12).unwrap();
        let digest = Sha256::digest(format!("1765000000.abc.def:{answer}").as_bytes());
        assert!(leading_zero_bits(&digest) >= 12);
        assert_eq!(leading_zero_bits(&[0, 0x10]), 11);
    }
}
