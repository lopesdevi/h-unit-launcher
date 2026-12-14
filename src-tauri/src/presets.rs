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
    pub label: &'static str,
    pub kind: Kind,
}

const quality: &[&str] = &["low", "medium", "high", "ultra"];

pub const parameters: &[Parameter] = &[
    Parameter {
        id: "console_profile",
        label: "Perfil de memória",
        kind: Kind::Choice(&["series-s", "series-x"]),
    },
    Parameter {
        id: "resolution",
        label: "Resolução",
        kind: Kind::Choice(&["native", "1280x720", "1920x1080", "2560x1440", "3840x2160"]),
    },
    Parameter {
        id: "render_scale",
        label: "Escala de renderização (%)",
        kind: Kind::Range(50, 100),
    },
    Parameter {
        id: "upscaler",
        label: "Upscaling",
        kind: Kind::Choice(&["game", "off", "fsr", "dlss", "xess"]),
    },
    Parameter {
        id: "upscaler_mode",
        label: "Modo do upscaling",
        kind: Kind::Choice(&[
            "native",
            "ultra_quality",
            "quality",
            "balanced",
            "performance",
            "ultra_performance",
        ]),
    },
    Parameter {
        id: "frame_generation",
        label: "Frame Generation",
        kind: Kind::Choice(&["off", "fsr", "dlss"]),
    },
    Parameter {
        id: "frame_generation_factor",
        label: "Multiplicador de quadros",
        kind: Kind::Choice(&["2x", "3x", "4x"]),
    },
    Parameter {
        id: "frame_rate",
        label: "Limite de FPS (0 = sem limite)",
        kind: Kind::Range(0, 360),
    },
    Parameter {
        id: "vsync",
        label: "Sincronização vertical",
        kind: Kind::Choice(&["game", "on", "off"]),
    },
    Parameter {
        id: "reflex",
        label: "NVIDIA Reflex",
        kind: Kind::Choice(&["off", "on"]),
    },
    Parameter {
        id: "ray_tracing",
        label: "Ray tracing",
        kind: Kind::Choice(&["game", "off", "on"]),
    },
    Parameter {
        id: "texture_quality",
        label: "Texturas",
        kind: Kind::Choice(quality),
    },
    Parameter {
        id: "shadow_quality",
        label: "Sombras",
        kind: Kind::Choice(quality),
    },
    Parameter {
        id: "lighting_quality",
        label: "Iluminação",
        kind: Kind::Choice(quality),
    },
    Parameter {
        id: "reflection_quality",
        label: "Reflexos",
        kind: Kind::Choice(quality),
    },
    Parameter {
        id: "ambient_occlusion",
        label: "Oclusão de ambiente",
        kind: Kind::Choice(&["off", "low", "high"]),
    },
    Parameter {
        id: "draw_distance",
        label: "Distância de renderização",
        kind: Kind::Choice(quality),
    },
    Parameter {
        id: "object_density",
        label: "Densidade de objetos",
        kind: Kind::Choice(quality),
    },
    Parameter {
        id: "anti_aliasing",
        label: "Anti-aliasing",
        kind: Kind::Choice(&["game", "off", "fxaa", "taa"]),
    },
    Parameter {
        id: "shader_cache",
        label: "Cache de shaders",
        kind: Kind::Choice(&["on", "off"]),
    },
    Parameter {
        id: "stream_budget_mb",
        label: "Orçamento de streaming (MB, 0 = automático)",
        kind: Kind::Range(0, 32768),
    },
];

pub fn parameter(id: &str) -> Option<&'static Parameter> {
    parameters.iter().find(|p| p.id == id)
}

pub fn value_ok(id: &str, value: &str) -> bool {
    match parameter(id).map(|p| &p.kind) {
        Some(Kind::Choice(options)) => options.contains(&value),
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
        assert!(value_ok("render_scale", "75"));
        assert!(!value_ok("render_scale", "0"));
        assert!(!value_ok("unknown", "1"));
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
