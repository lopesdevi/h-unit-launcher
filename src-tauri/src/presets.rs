//! Graphics presets expressed in launcher-neutral parameters. Each runtime adapter
//! declares which of these parameters it really understands and how to write them;
//! everything else is shown as unsupported and never written.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub enum Kind {
    Choice(&'static [&'static str]),
    Range(u32, u32),
}

pub struct Parameter {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}

const quality: &[&str] = &["low", "medium", "high", "ultra"];
const switch: &[&str] = &["off", "on"];

/// Interface groups, in display order.
pub const groups: &[(&str, &str)] = &[
    ("console", "Console e memória"),
    ("display", "Imagem e tela"),
    ("frames", "Quadros e latência"),
    ("quality", "Qualidade"),
    ("raytracing", "Ray tracing"),
    ("effects", "Efeitos"),
];

macro_rules! parameter {
    ($id:literal, $group:literal, $label:literal, $kind:expr) => {
        Parameter {
            id: $id,
            group: $group,
            label: $label,
            kind: $kind,
        }
    };
}

/// Launcher-neutral parameters. Every choice also accepts "game", which the adapters write
/// as `default`: the documented value that removes the override and leaves the game's own
/// setting in charge. Keys used by catalog presets must stay here, or older catalogs fail
/// validation.
pub const parameters: &[Parameter] = &[
    parameter!(
        "console_profile",
        "console",
        "Perfil de console",
        Kind::Choice(&["series-s", "series-x"])
    ),
    parameter!(
        "stream_budget_mb",
        "console",
        "Orçamento de streaming (MB, 0 = automático)",
        Kind::Range(0, 32768)
    ),
    parameter!(
        "resolution",
        "display",
        "Resolução",
        Kind::Choice(&[
            "native",
            "1280x720",
            "1920x1080",
            "2560x1440",
            "3440x1440",
            "3840x2160"
        ])
    ),
    parameter!(
        "window_mode",
        "display",
        "Modo de janela",
        Kind::Choice(&["borderless", "windowed"])
    ),
    parameter!("hdr", "display", "HDR", Kind::Choice(switch)),
    parameter!(
        "upscaler",
        "display",
        "Upscaling",
        Kind::Choice(&["off", "fsr", "dlss", "xess"])
    ),
    parameter!(
        "upscaler_mode",
        "display",
        "Modo do upscaling",
        Kind::Choice(&[
            "native",
            "ultra_quality",
            "quality",
            "balanced",
            "performance",
            "ultra_performance",
        ])
    ),
    parameter!(
        "sharpening",
        "display",
        "Nitidez do upscaling",
        Kind::Choice(&["off", "0.2", "0.4", "0.6", "0.8", "1"])
    ),
    parameter!(
        "frame_rate",
        "frames",
        "Limite de FPS (0 = o maior aceito)",
        Kind::Range(0, 360)
    ),
    parameter!(
        "frame_generation",
        "frames",
        "Frame Generation",
        Kind::Choice(&["off", "fsr", "dlss", "xess", "mvfg"])
    ),
    parameter!(
        "frame_generation_factor",
        "frames",
        "Multiplicador de quadros",
        Kind::Choice(&["2x", "3x", "4x", "5x", "6x"])
    ),
    parameter!(
        "reflex",
        "frames",
        "NVIDIA Reflex",
        Kind::Choice(&["off", "on", "boost"])
    ),
    parameter!(
        "amd_anti_lag",
        "frames",
        "AMD Anti-Lag",
        Kind::Choice(switch)
    ),
    parameter!(
        "texture_quality",
        "quality",
        "Texturas",
        Kind::Choice(quality)
    ),
    parameter!(
        "texture_streaming_quality",
        "quality",
        "Streaming de texturas",
        Kind::Choice(quality)
    ),
    parameter!(
        "draw_distance",
        "quality",
        "Distância de renderização",
        Kind::Choice(quality)
    ),
    parameter!(
        "object_density",
        "quality",
        "Densidade de pessoas e trânsito",
        Kind::Choice(quality)
    ),
    parameter!(
        "shadow_quality",
        "quality",
        "Sombras do sol",
        Kind::Choice(quality)
    ),
    parameter!(
        "local_shadow_quality",
        "quality",
        "Sombras de luzes locais",
        Kind::Choice(quality)
    ),
    parameter!(
        "soft_shadows",
        "quality",
        "Sombras suaves",
        Kind::Choice(quality)
    ),
    parameter!(
        "lighting_quality",
        "quality",
        "Iluminação",
        Kind::Choice(quality)
    ),
    parameter!(
        "global_illumination_quality",
        "quality",
        "Iluminação global",
        Kind::Choice(quality)
    ),
    parameter!(
        "reflection_quality",
        "quality",
        "Reflexos",
        Kind::Choice(quality)
    ),
    parameter!(
        "volumetrics_quality",
        "quality",
        "Efeitos volumétricos",
        Kind::Choice(quality)
    ),
    parameter!("water_quality", "quality", "Água", Kind::Choice(quality)),
    parameter!(
        "particle_quality",
        "quality",
        "Partículas",
        Kind::Choice(quality)
    ),
    parameter!("tree_quality", "quality", "Árvores", Kind::Choice(quality)),
    parameter!(
        "tessellation",
        "quality",
        "Tesselação",
        Kind::Choice(quality)
    ),
    parameter!(
        "rt_sun_shadows",
        "raytracing",
        "Sombras do sol com RT",
        Kind::Choice(quality)
    ),
    parameter!(
        "rt_local_shadows",
        "raytracing",
        "Sombras de luzes locais com RT",
        Kind::Choice(quality)
    ),
    parameter!(
        "rt_dynamic_shadows",
        "raytracing",
        "Sombras dinâmicas com RT",
        Kind::Choice(switch)
    ),
    parameter!(
        "rt_distant_light_shadows",
        "raytracing",
        "Sombras de luzes distantes com RT",
        Kind::Choice(switch)
    ),
    parameter!(
        "rt_bvh_quality",
        "raytracing",
        "Qualidade da estrutura de RT (BVH)",
        Kind::Choice(quality)
    ),
    parameter!(
        "ray_reconstruction",
        "raytracing",
        "Ray Reconstruction (DLSS)",
        Kind::Choice(switch)
    ),
    parameter!(
        "motion_blur",
        "effects",
        "Desfoque de movimento",
        Kind::Choice(switch)
    ),
    parameter!(
        "depth_of_field",
        "effects",
        "Profundidade de campo",
        Kind::Choice(switch)
    ),
];

pub fn parameter(id: &str) -> Option<&'static Parameter> {
    parameters.iter().find(|p| p.id == id)
}

pub fn value_ok(id: &str, value: &str) -> bool {
    match parameter(id).map(|p| &p.kind) {
        Some(Kind::Choice(options)) => value == "game" || options.contains(&value),
        Some(Kind::Range(low, high)) => {
            let canonical = value == "0"
                || (!value.starts_with('0')
                    && !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit()));
            canonical
                && value
                    .parse::<u32>()
                    .is_ok_and(|n| (*low..=*high).contains(&n))
        }
        None => false,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphicsPreset {
    pub id: String,
    pub name: String,
    /// "preset" for the main library, "vram" for memory profiles layered on top.
    pub kind: String,
    pub vram_gb: Option<u32>,
    pub art: String,
    pub goal: String,
    pub description: String,
    pub requirements: String,
    pub limitations: String,
    pub values: BTreeMap<String, String>,
}

pub fn validate(list: &[GraphicsPreset]) -> Result<(), String> {
    if list.len() > 64 {
        return Err("Presets gráficos acima do limite.".into());
    }
    let mut ids = std::collections::HashSet::new();
    for p in list {
        let text_ok = |t: &str, max: usize| t.len() <= max && !t.chars().any(char::is_control);
        let valid = (2..=32).contains(&p.id.len())
            && p.id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && ids.insert(p.id.clone())
            && !p.name.trim().is_empty()
            && text_ok(&p.name, 40)
            && text_ok(&p.goal, 200)
            && text_ok(&p.description, 300)
            && text_ok(&p.requirements, 200)
            && text_ok(&p.limitations, 300)
            && matches!(
                p.art.as_str(),
                "engine" | "station" | "summit" | "city" | "archive" | "memory" | "gpu"
            )
            && match p.kind.as_str() {
                "preset" => p.vram_gb.is_none(),
                "vram" => p.vram_gb.is_some_and(|g| (2..=256).contains(&g)),
                _ => false,
            }
            && p.values.len() <= parameters.len()
            && p.values.iter().all(|(k, v)| value_ok(k, v));
        if !valid {
            return Err(format!("Preset gráfico inválido: {}", p.id));
        }
    }
    Ok(())
}

/// Picks the memory profile for the detected VRAM: the largest band not above it.
pub fn vram_profile(list: &[GraphicsPreset], vram_mb: u64) -> Option<&GraphicsPreset> {
    let gib = vram_mb as f64 / 1024.0;
    list.iter()
        .filter(|p| p.kind == "vram")
        .filter(|p| f64::from(p.vram_gb.unwrap_or(0)) <= gib + 0.25)
        .max_by_key(|p| p.vram_gb)
}

/// Overlays the memory profile on the preset: memory-related keys from the profile win.
pub fn compose(preset: &GraphicsPreset, vram: Option<&GraphicsPreset>) -> BTreeMap<String, String> {
    let mut values = preset.values.clone();
    if let Some(profile) = vram {
        for (key, value) in &profile.values {
            values.insert(key.clone(), value.clone());
        }
    }
    values
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub created: u64,
    pub preset: String,
    pub values: BTreeMap<String, String>,
    /// Files written by the adapter with their backup copies, used by restore.
    pub writes: Vec<crate::adapters::Write>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileGraphics {
    pub preset: String,
    pub values: BTreeMap<String, String>,
    pub history: Vec<Revision>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GameGraphics {
    /// Catalog id of the compatibility runtime used to start this game, if any.
    pub component: Option<String>,
    pub profiles: BTreeMap<String, ProfileGraphics>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_registry() {
        assert!(value_ok("upscaler", "fsr"));
        assert!(!value_ok("upscaler", "fsr; del"));
        assert!(value_ok("frame_rate", "0"));
        assert!(value_ok("frame_rate", "144"));
        assert!(!value_ok("frame_rate", "1000"));
        assert!(!value_ok("frame_rate", "060"));
        assert!(value_ok("stream_budget_mb", "1500"));
        assert!(!value_ok("stream_budget_mb", "40000"));
        assert!(!value_ok("unknown", "1"));
        assert!(
            value_ok("hdr", "game"),
            "every choice accepts the game default"
        );
        assert!(!value_ok("frame_rate", "game"), "ranges do not");
        assert!(value_ok("sharpening", "0.4"));
        assert!(!value_ok("sharpening", "0.3"));
        for p in parameters {
            assert!(groups.iter().any(|(id, _)| *id == p.group), "{}", p.id);
        }
    }

    #[test]
    fn memory_profile_selection() {
        let make = |gb| GraphicsPreset {
            id: format!("vram-{gb}"),
            name: format!("{gb} GB"),
            kind: "vram".into(),
            vram_gb: Some(gb),
            art: "memory".into(),
            goal: String::new(),
            description: String::new(),
            requirements: String::new(),
            limitations: String::new(),
            values: BTreeMap::new(),
        };
        let list = vec![make(4), make(8), make(12)];
        assert_eq!(vram_profile(&list, 8147).unwrap().vram_gb, Some(8));
        assert_eq!(
            vram_profile(&list, 12 * 1024 - 200).unwrap().vram_gb,
            Some(12)
        );
        assert!(vram_profile(&list, 3000).is_none());
        validate(&list).unwrap();
    }
}
