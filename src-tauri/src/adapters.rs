//! Per-runtime knowledge: which documented settings each compatibility layer reads,
//! with which exact values, and how it is started. Every key and value below comes from
//! the projects' own sources (`crates/larp-game/src/settings.rs`, READMEs and docs), as
//! recorded in docs/research/compat-layers.md. Anything not listed there is not written.

use crate::components::{self, Component};
use crate::library::{new_identifier, unix_time, GameEntry, Profile};
use crate::presets::{self, GameGraphics, Revision};
use crate::state::StateManager;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::State;

pub const ids: &[&str] = &[
    "vodka",
    "vodka-rdna",
    "larpcity",
    "larp-amd",
    "minixs",
    "clancy",
    "oldwolf",
    "sixmoon",
    "sixmoon-classic",
    "victory-bogdy",
];

type Map = &'static [(&'static str, &'static str)];

pub struct IniSetting {
    pub param: &'static str,
    pub key: &'static str,
    pub map: Map,
    /// The project lists the key on its "Untested" settings page.
    pub untested: bool,
}

pub struct Adapter {
    pub id: &'static str,
    pub frame_rates: &'static [u32],
    /// `frame_generator` values the project documents, in the launcher's names.
    pub frame_generators: &'static [&'static str],
    pub frame_generation_factors: &'static [&'static str],
    /// Settings tables, read in order (picture page first, then the shared untested page).
    pub tables: &'static [&'static [IniSetting]],
    /// Environment variables pointing at folders shipped beside the executable, set only
    /// when the folder exists.
    pub env_dirs: &'static [(&'static str, &'static str)],
    /// Files inside the package the runtime or its scripts rewrite.
    pub mutable: &'static [&'static str],
    /// Prefix of the runtime's own variables (`<prefix>_DATA_DIR`, `_CACHE_DIR`, `_RESOLUTION`).
    pub prefix: &'static str,
    /// Variables the project's own launcher sets by default on every start.
    pub start_env: &'static [(&'static str, &'static str)],
    /// `--stream-budget` values (MB) the project documents as safe; others are not passed.
    pub stream_budget: (u32, u32),
}

impl Adapter {
    pub fn settings(&self) -> impl Iterator<Item = &'static IniSetting> + '_ {
        self.tables.iter().flat_map(|table| table.iter())
    }
}

/// Written instead of a value to drop the launcher's override (documented by every project:
/// "Value `default` removes an override").
const game_default: &str = "default";

const upscaler_xess: Map = &[
    ("off", "off"),
    ("fsr", "fsr"),
    ("dlss", "dlss"),
    ("xess", "xess"),
];
const upscaler_plain: Map = &[("off", "off"), ("fsr", "fsr"), ("dlss", "dlss")];
const modes_full: Map = &[
    ("native", "native"),
    ("ultra_quality", "ultra quality"),
    ("quality", "quality"),
    ("balanced", "balanced"),
    ("performance", "performance"),
    ("ultra_performance", "ultra performance"),
];
const modes_amd: Map = &[
    ("native", "native"),
    ("quality", "quality"),
    ("balanced", "balanced"),
    ("performance", "performance"),
    ("ultra_performance", "ultra performance"),
];
const reflex: Map = &[("off", "off"), ("on", "on"), ("boost", "boost")];
const switch: Map = &[("off", "off"), ("on", "on")];
const sharpening: Map = &[
    ("off", "off"),
    ("0.2", "0.2"),
    ("0.4", "0.4"),
    ("0.6", "0.6"),
    ("0.8", "0.8"),
    ("1", "1"),
];
const display_mode: Map = &[("borderless", "borderless"), ("windowed", "windowed")];
/// larp-amd documents `borderless = off|on` instead of `display_mode`.
const borderless: Map = &[("borderless", "on"), ("windowed", "off")];
const texture_detail: Map = &[
    ("low", "2 levels down"),
    ("medium", "1 level down"),
    ("high", "full"),
    ("ultra", "full"),
];
const quality: Map = &[
    ("low", "low"),
    ("medium", "medium"),
    ("high", "high"),
    ("ultra", "ultra"),
];
const draw_vodka: Map = &[
    ("low", "60%"),
    ("medium", "80%"),
    ("high", "100%"),
    ("ultra", "125%"),
];
const draw_larpcity: Map = &[
    ("low", "60%"),
    ("medium", "80%"),
    ("high", "100%"),
    ("ultra", "120%"),
];
const density: Map = &[
    ("low", "50%"),
    ("medium", "75%"),
    ("high", "100%"),
    ("ultra", "125%"),
];
/// Clancy offers 25% to 100% (`crowd_density`, `traffic_density`), nothing above the title's.
const density_clancy: Map = &[("low", "50%"), ("medium", "75%"), ("high", "100%")];

macro_rules! setting {
    ($param:literal, $key:literal, $map:expr) => {
        IniSetting {
            param: $param,
            key: $key,
            map: $map,
            untested: false,
        }
    };
    ($param:literal, $key:literal, $map:expr, untested) => {
        IniSetting {
            param: $param,
            key: $key,
            map: $map,
            untested: true,
        }
    };
}

/// Keys every project lists on its "Untested" page with identical values (Appendix B of
/// docs/research/compat-layers.md).
const untested_shared: &[IniSetting] = &[
    setting!(
        "shadow_quality",
        "directional_shadow_quality",
        quality,
        untested
    ),
    setting!(
        "local_shadow_quality",
        "local_shadow_quality",
        quality,
        untested
    ),
    setting!("soft_shadows", "shadow_soft_shadows", quality, untested),
    setting!("lighting_quality", "lighting_quality", quality, untested),
    setting!(
        "global_illumination_quality",
        "global_illumination_quality",
        quality,
        untested
    ),
    setting!(
        "reflection_quality",
        "reflection_quality",
        quality,
        untested
    ),
    setting!(
        "volumetrics_quality",
        "volumetrics_quality",
        quality,
        untested
    ),
    setting!("water_quality", "water_quality", quality, untested),
    setting!("particle_quality", "particle_quality", quality, untested),
    setting!("tree_quality", "tree_quality", quality, untested),
    setting!("tessellation", "tessellation", quality, untested),
    setting!(
        "texture_streaming_quality",
        "texture_streaming_quality",
        quality,
        untested
    ),
    setting!(
        "rt_sun_shadows",
        "rt_directional_shadows",
        quality,
        untested
    ),
    setting!("rt_local_shadows", "rt_local_shadows", quality, untested),
    setting!("rt_dynamic_shadows", "rt_dynamic_shadows", switch, untested),
    setting!(
        "rt_distant_light_shadows",
        "rt_lod_light_shadows",
        switch,
        untested
    ),
    setting!("rt_bvh_quality", "bvh_quality", quality, untested),
];

const vodka_picture: &[IniSetting] = &[
    setting!("upscaler", "upscaler", upscaler_xess),
    setting!("upscaler_mode", "upscaler_mode", modes_full),
    setting!("sharpening", "upscaler_sharpening", sharpening),
    setting!("reflex", "reflex", reflex),
    setting!("window_mode", "display_mode", display_mode),
    setting!("hdr", "hdr", switch),
    setting!("ray_reconstruction", "ray_reconstruction", switch),
    setting!("texture_quality", "texture_detail", texture_detail),
    setting!("draw_distance", "draw_scale", draw_vodka),
    setting!("object_density", "crowd_density", density),
    setting!("object_density", "traffic_density", density),
    setting!("motion_blur", "motion_blur", switch),
    setting!("depth_of_field", "depth_of_field", switch),
];
const rdna_picture: &[IniSetting] = &[setting!("amd_anti_lag", "anti_lag", switch)];
const larpcity_picture: &[IniSetting] = &[
    setting!("upscaler", "upscaler", upscaler_plain),
    setting!("upscaler_mode", "upscaler_mode", modes_full),
    setting!("sharpening", "upscaler_sharpening", sharpening),
    setting!("reflex", "reflex", reflex),
    setting!("amd_anti_lag", "antilag2", switch),
    setting!("hdr", "hdr", switch),
    setting!("texture_quality", "texture_detail", texture_detail),
    setting!("draw_distance", "draw_scale", draw_larpcity),
    setting!("motion_blur", "motion_blur", switch),
];
const larp_amd_picture: &[IniSetting] = &[
    setting!("upscaler", "upscaler", upscaler_plain),
    setting!("upscaler_mode", "upscaler_mode", modes_amd),
    setting!("sharpening", "upscaler_sharpening", sharpening),
    setting!("reflex", "reflex", reflex),
    setting!("amd_anti_lag", "antilag2", switch),
    setting!("window_mode", "borderless", borderless),
    setting!("texture_quality", "texture_detail", texture_detail),
    setting!("motion_blur", "motion_blur", switch),
    setting!("depth_of_field", "depth_of_field", switch),
];
const minixs_picture: &[IniSetting] = &[
    setting!("upscaler", "upscaler", upscaler_plain),
    setting!("upscaler_mode", "upscaler_mode", modes_full),
    setting!("sharpening", "upscaler_sharpening", sharpening),
    setting!("reflex", "reflex", reflex),
    setting!("texture_quality", "texture_detail", texture_detail),
    setting!("motion_blur", "motion_blur", switch),
];
/// Picture page of Clancy (`crates/clancy-game/src/settings.rs`, `SETTINGS`, `Page::Picture`).
const clancy_picture: &[IniSetting] = &[
    setting!("upscaler", "upscaler", upscaler_plain),
    setting!("upscaler_mode", "upscaler_mode", modes_full),
    setting!("sharpening", "upscaler_sharpening", sharpening),
    setting!("reflex", "reflex", reflex),
    setting!("amd_anti_lag", "antilag2", switch),
    setting!("window_mode", "borderless", borderless),
    setting!("hdr", "hdr", switch),
    setting!("ray_reconstruction", "dlss_rr", switch),
    setting!("texture_quality", "texture_detail", texture_detail),
    setting!("object_density", "crowd_density", density_clancy),
    setting!("object_density", "traffic_density", density_clancy),
    setting!("motion_blur", "motion_blur", switch),
];

/// Any positive `--stream-budget`: the larp-based projects document no bounds.
const any_budget: (u32, u32) = (1, u32::MAX);

const sixmoon_picture: &[IniSetting] = &[
    setting!("upscaler", "upscaler", upscaler_plain),
    setting!("upscaler_mode", "upscaler_mode", modes_full),
    setting!("sharpening", "upscaler_sharpening", sharpening),
    setting!("reflex", "reflex", reflex),
    setting!("texture_quality", "texture_detail", texture_detail),
    setting!("motion_blur", "motion_blur", switch),
];
pub const adapters: &[Adapter] = &[
    Adapter {
        id: "sixmoon",
        frame_rates: &[30, 40, 60, 120],
        frame_generators: &["dlss", "fsr"],
        frame_generation_factors: &["2x", "3x", "4x", "5x", "6x"],
        tables: &[sixmoon_picture],
        env_dirs: &[],
        mutable: &[],
        prefix: "SIXMOON",
        start_env: &[],
        stream_budget: any_budget,
    },
    Adapter {
        id: "sixmoon-classic",
        frame_rates: &[],
        frame_generators: &[],
        frame_generation_factors: &[],
        tables: &[],
        env_dirs: &[],
        mutable: &[],
        prefix: "SIXMOON",
        start_env: &[],
        stream_budget: (0, 0),
    },
    Adapter {
        id: "oldwolf",
        frame_rates: &[],
        frame_generators: &[],
        frame_generation_factors: &[],
        tables: &[],
        env_dirs: &[],
        mutable: &[],
        prefix: "VICTORY",
        start_env: &[],
        stream_budget: (0, 0),
    },
    Adapter {
        id: "victory-bogdy",
        frame_rates: &[],
        frame_generators: &[],
        frame_generation_factors: &[],
        tables: &[],
        env_dirs: &[],
        mutable: &[],
        prefix: "VICTORY",
        start_env: &[],
        stream_budget: (0, 0),
    },
    Adapter {
        id: "vodka",
        frame_rates: &[20, 30, 40, 60],
        frame_generators: &["dlss", "fsr", "xess"],
        frame_generation_factors: &["2x", "3x", "4x"],
        tables: &[vodka_picture, untested_shared],
        env_dirs: &[
            ("LARP_FSR_PATH", "fsr"),
            ("LARP_DLSS_PATH", "dlss"),
            ("LARP_XESS_PATH", "xess"),
            ("LARP_SHADER_REPLACE", "shader-replace"),
        ],
        mutable: &[],
        prefix: "LARP",
        start_env: &[],
        stream_budget: any_budget,
    },
    Adapter {
        id: "vodka-rdna",
        frame_rates: &[20, 30, 40, 60],
        frame_generators: &["dlss", "fsr", "xess"],
        frame_generation_factors: &["2x", "3x", "4x"],
        tables: &[vodka_picture, rdna_picture, untested_shared],
        env_dirs: &[
            ("LARP_FSR_PATH", "fsr"),
            ("LARP_XESS_PATH", "xess"),
            ("LARP_SHADER_REPLACE", "shader-replace"),
        ],
        mutable: &["play.txt"],
        prefix: "LARP",
        start_env: &[],
        stream_budget: any_budget,
    },
    Adapter {
        id: "larpcity",
        frame_rates: &[15, 20, 25, 30, 40, 60],
        frame_generators: &["dlss", "fsr"],
        frame_generation_factors: &["2x", "3x", "4x", "5x", "6x"],
        tables: &[larpcity_picture, untested_shared],
        env_dirs: &[
            ("LARP_DLSS_PATH", "dlss"),
            ("LARP_FSR_PATH", "fsr"),
            ("LARP_SHADER_REPLACE", "shader-replace"),
        ],
        mutable: &["Larp/options.ini"],
        prefix: "LARP",
        start_env: &[],
        stream_budget: any_budget,
    },
    Adapter {
        id: "larp-amd",
        frame_rates: &[30, 40, 60, 120, 240],
        frame_generators: &["dlss", "fsr", "xess"],
        frame_generation_factors: &["2x", "3x", "4x", "5x", "6x"],
        tables: &[larp_amd_picture, untested_shared],
        env_dirs: &[
            ("LARP_DLSS_PATH", "dlss"),
            ("LARP_FSR_PATH", "fsr"),
            ("LARP_SHADER_REPLACE", "shader-replace"),
        ],
        mutable: &["options.ini", "bindings.ini"],
        prefix: "LARP",
        start_env: &[],
        stream_budget: any_budget,
    },
    Adapter {
        id: "minixs",
        frame_rates: &[30, 40, 60],
        frame_generators: &["dlss", "fsr"],
        frame_generation_factors: &["2x", "3x", "4x"],
        tables: &[minixs_picture, untested_shared],
        env_dirs: &[("LARP_FSR_PATH", "fsr"), ("LARP_DLSS_PATH", "dlss")],
        mutable: &[],
        prefix: "LARP",
        start_env: &[],
        stream_budget: any_budget,
    },
    // Clancy: docs/environment-variables.md and apps/clancy-launcher/src/play.rs.
    Adapter {
        id: "clancy",
        frame_rates: &[30, 40, 60, 120, 240],
        // `mvfg` is the layer's own generator (any card, up to 6x); FSR's is 2x only.
        frame_generators: &["dlss", "fsr", "mvfg"],
        frame_generation_factors: &["2x", "3x", "4x", "5x", "6x"],
        tables: &[clancy_picture, untested_shared],
        env_dirs: &[
            ("CLANCY_FSR_PATH", "fsr"),
            ("CLANCY_DLSS_PATH", "dlss"),
            ("CLANCY_SHADER_REPLACE", "shader-replace"),
        ],
        mutable: &[],
        prefix: "CLANCY",
        // The project's launcher default "Picture at the size of the screen" (`screen_size = on`).
        start_env: &[("CLANCY_DISPLAY_SIZE", "host")],
        // play.rs `stream_budget`: lower budgets starve the title into its own stop (0x80000003).
        stream_budget: (2000, 16000),
    },
];

pub fn adapter(id: &str) -> Option<&'static Adapter> {
    adapters.iter().find(|a| a.id == id)
}

pub fn mutable_files(id: &str) -> &'static [&'static str] {
    adapter(id).map(|a| a.mutable).unwrap_or(&[])
}

/// Parameters every adapter passes on the command line or in the environment.
const launch_parameters: &[&str] = &[
    "console_profile",
    "stream_budget_mb",
    "resolution",
    "frame_rate",
    "frame_generation",
    "frame_generation_factor",
];

/// Parameters written only to the command line or the environment: "game" has no meaning
/// there, so the launcher's own default is used instead.
const start_only: &[&str] = &["console_profile", "stream_budget_mb", "resolution"];

fn supports(a: &Adapter, param: &str) -> bool {
    if matches!(a.id, "oldwolf" | "sixmoon-classic") {
        return param == "console_profile";
    }
    launch_parameters.contains(&param) || a.settings().any(|s| s.param == param)
}

/// Values offered for a parameter on this runtime: the documented ones, plus "game" for
/// everything stored in settings.ini.
fn options_for(a: &Adapter, p: &presets::Parameter) -> Vec<String> {
    let mut options: Vec<String> = match (p.id, &p.kind) {
        ("frame_generation", _) => std::iter::once("off")
            .chain(a.frame_generators.iter().copied())
            .map(String::from)
            .collect(),
        ("frame_generation_factor", _) => a
            .frame_generation_factors
            .iter()
            .map(|f| f.to_string())
            .collect(),
        (_, presets::Kind::Range(..)) => return Vec::new(),
        (_, presets::Kind::Choice(list)) => match a.settings().find(|s| s.param == p.id) {
            Some(s) => s.map.iter().map(|(from, _)| from.to_string()).collect(),
            None => list.iter().map(|s| s.to_string()).collect(),
        },
    };
    options.dedup();
    if !start_only.contains(&p.id) && p.id != "frame_generation_factor" {
        options.insert(0, "game".into());
    }
    options
}

/// Largest documented frame rate not above the request; 0 asks for the highest.
pub fn nearest_frame_rate(a: &Adapter, wanted: u32) -> u32 {
    let highest = *a.frame_rates.last().unwrap_or(&60);
    if wanted == 0 {
        return highest;
    }
    a.frame_rates
        .iter()
        .copied()
        .filter(|r| *r <= wanted)
        .max()
        .unwrap_or(a.frame_rates[0])
}

/// Concrete `settings.ini` lines for the given launcher-neutral values.
pub fn ini_values(a: &Adapter, values: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for s in a.settings() {
        let Some(value) = values.get(s.param) else {
            continue;
        };
        if value == "game" {
            out.push((s.key.into(), game_default.into()));
        } else if let Some((_, concrete)) = s.map.iter().find(|(from, _)| *from == value) {
            out.push((s.key.into(), (*concrete).into()));
        }
    }
    if a.frame_rates.is_empty() {
        return out;
    }
    if let Some(rate) = values.get("frame_rate").and_then(|v| v.parse::<u32>().ok()) {
        out.push(("frame_rate".into(), nearest_frame_rate(a, rate).to_string()));
    }
    match values.get("frame_generation").map(String::as_str) {
        Some("off") => out.push(("frame_generation".into(), "off".into())),
        Some("game") => {
            out.push(("frame_generator".into(), game_default.into()));
            out.push(("frame_generation".into(), game_default.into()));
        }
        Some(generator) if a.frame_generators.contains(&generator) => {
            let factor = values
                .get("frame_generation_factor")
                .filter(|f| a.frame_generation_factors.contains(&f.as_str()))
                .cloned()
                .unwrap_or_else(|| "2x".into());
            out.push(("frame_generator".into(), generator.into()));
            out.push(("frame_generation".into(), factor));
        }
        _ => {}
    }
    out
}

/// Rewrites only the managed keys of a `key = value` file. Comments, section headers,
/// unknown keys and line endings are preserved; missing keys are appended.
pub fn edit_ini(text: &str, values: &[(String, String)]) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut seen = std::collections::HashSet::new();
    let mut out = String::with_capacity(text.len() + 256);
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let ending = &line[body.len()..];
        let trimmed = body.trim_start();
        let managed = (!trimmed.starts_with([';', '#', '[']))
            .then(|| trimmed.split_once('='))
            .flatten()
            .and_then(|(key, rest)| {
                let key = key.trim();
                values
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(k, v)| (k, v, rest))
            });
        match managed {
            Some((key, value, rest)) => {
                let comment = rest.find([';', '#']).map(|i| &rest[i..]).unwrap_or("");
                let indent = &body[..body.len() - trimmed.len()];
                out.push_str(&format!("{indent}{key} = {value}"));
                if !comment.is_empty() {
                    out.push(' ');
                    out.push_str(comment.trim_end());
                }
                out.push_str(ending);
                seen.insert(key.clone());
            }
            None => out.push_str(line),
        }
    }
    let missing: Vec<&(String, String)> =
        values.iter().filter(|(k, _)| !seen.contains(k)).collect();
    if !missing.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(newline);
        }
        for (key, value) in missing {
            out.push_str(&format!("{key} = {value}{newline}"));
        }
    }
    out
}

/// Last assignment of each key, as the runtimes read the file.
pub fn read_ini(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with([';', '#', '[']) {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            let value = value.split([';', '#']).next().unwrap_or("").trim();
            map.insert(key.trim().to_string(), value.trim_matches('"').to_string());
        }
    }
    map
}

/// Title ID from the game's MicrosoftGame.config, which the runtimes use for the data folder.
pub fn title_id(game: &GameEntry) -> Option<String> {
    let folder = Path::new(&game.executable).parent()?;
    let config = folder.join("MicrosoftGame.config");
    let meta = fs::metadata(&config).ok()?;
    if meta.len() > 1 << 20 {
        return None;
    }
    let text = fs::read_to_string(config).ok()?;
    let start = text.find("<TitleId>")? + "<TitleId>".len();
    let end = start + text[start..].find("</TitleId>")?;
    let id = text[start..end].trim();
    (id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_uppercase())
}

pub fn runtime_dirs(base: &Path, component: &str) -> (PathBuf, PathBuf) {
    let root = base.join("runtime-data").join(component);
    (root.join("data"), root.join("cache"))
}

pub fn settings_file(base: &Path, component: &str, title: &str) -> PathBuf {
    runtime_dirs(base, component)
        .0
        .join(title)
        .join("settings.ini")
}

/// Save folders of a runtime: `saves` and `storage` must always travel together.
pub fn save_dirs(base: &Path, component: &str, title: &str) -> [PathBuf; 2] {
    let folder = runtime_dirs(base, component).0.join(title);
    [folder.join("saves"), folder.join("storage")]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Write {
    pub file: String,
    pub backup: Option<String>,
    pub sha256_after: String,
}

fn backups(base: &Path, entry: &str) -> PathBuf {
    base.join("graphics-backups").join(entry)
}

fn write_settings(
    base: &Path,
    entry: &str,
    file: &Path,
    values: &[(String, String)],
) -> Result<Write, String> {
    let existing = match fs::read(file) {
        Ok(bytes) => {
            if bytes.len() > 1 << 20 {
                return Err("settings.ini grande demais.".into());
            }
            Some(String::from_utf8(bytes).map_err(|_| "settings.ini não está em UTF-8.")?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let backup = match &existing {
        Some(text) => {
            let folder = backups(base, entry);
            fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let name = format!("{}-settings.ini", new_identifier());
            fs::write(folder.join(&name), text).map_err(|e| e.to_string())?;
            Some(name)
        }
        None => None,
    };
    let output = edit_ini(existing.as_deref().unwrap_or(""), values);
    fs::create_dir_all(file.parent().ok_or("Pasta inválida.")?).map_err(|e| e.to_string())?;
    let temporary = file.with_extension("ini.hunit-tmp");
    fs::write(&temporary, &output)
        .and_then(|_| fs::rename(&temporary, file))
        .map_err(|e| e.to_string())?;
    let written = read_ini(&fs::read_to_string(file).map_err(|e| e.to_string())?);
    if let Some((key, _)) = values.iter().find(|(k, v)| written.get(k) != Some(v)) {
        return Err(format!(
            "Verificação falhou: {key} não ficou com o valor aplicado."
        ));
    }
    Ok(Write {
        file: file.display().to_string(),
        backup,
        sha256_after: components::sha256_text(&output),
    })
}

fn restore_write(base: &Path, entry: &str, write: &Write) -> Result<(), String> {
    let file = PathBuf::from(&write.file);
    let folder = backups(base, entry);
    // Keep whatever is there now (the game may have changed it) before restoring.
    if let Ok(current) = fs::read(&file) {
        if components::sha256_bytes(&current) != write.sha256_after {
            fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            fs::write(
                folder.join(format!("{}-before-restore.ini", new_identifier())),
                &current,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    match &write.backup {
        Some(name) => {
            if name.contains(['/', '\\']) || !name.ends_with(".ini") {
                return Err("Backup inválido.".into());
            }
            let data =
                fs::read(folder.join(name)).map_err(|_| "Backup da configuração ausente.")?;
            fs::write(&file, data).map_err(|e| e.to_string())
        }
        None => match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        },
    }
}

pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub label: String,
    pub adapter: &'static str,
    /// `crashes.log` the runtime writes under its data folder for this title.
    pub crash_log: Option<PathBuf>,
}

pub fn find_pwsh() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join("pwsh.exe"))
        .collect();
    for variable in ["ProgramW6432", "ProgramFiles"] {
        if let Some(root) = std::env::var_os(variable) {
            candidates.push(PathBuf::from(root).join(r"PowerShell\7\pwsh.exe"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Programs\PowerShell\7\pwsh.exe"));
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn profile_values(graphics: &GameGraphics, profile: &Profile) -> BTreeMap<String, String> {
    graphics
        .profiles
        .get(&profile.id)
        .map(|p| p.values.clone())
        .unwrap_or_default()
}

/// Applies the profile's file settings to the bound runtime, recording a revision.
fn apply_profile(
    state: &StateManager,
    game: &GameEntry,
    profile_id: &str,
    component: &Component,
    preset: &str,
    values: BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    let a = adapter(&component.adapter).ok_or("Adaptador desconhecido.")?;
    let mut notes = Vec::new();
    let mut accepted = BTreeMap::new();
    for (key, value) in values {
        if !presets::value_ok(&key, &value) {
            return Err(format!("Valor inválido para {key}."));
        }
        if supports(a, &key) {
            accepted.insert(key, value);
        } else {
            notes.push(key);
        }
    }
    let base = state.base_directory();
    let mut writes = Vec::new();
    let lines = ini_values(a, &accepted);
    if !lines.is_empty() {
        let title = title_id(game).ok_or(
            "MicrosoftGame.config sem TitleId na pasta do jogo: o launcher não sabe onde fica o settings.ini.",
        )?;
        writes.push(write_settings(
            base,
            &game.id,
            &settings_file(base, &component.id, &title),
            &lines,
        )?);
    }
    let revision = Revision {
        created: unix_time(),
        preset: preset.to_string(),
        values: accepted.clone(),
        writes,
    };
    state.update(|db| {
        let graphics = db.graphics.entry(game.id.clone()).or_default();
        let profile = graphics.profiles.entry(profile_id.to_string()).or_default();
        profile.preset = preset.to_string();
        profile.values = accepted;
        profile.history.push(revision);
        if profile.history.len() > 20 {
            profile.history.remove(0);
        }
        Ok(())
    })?;
    Ok(notes)
}

/// Command line after the runtime's executable: `run <game> --execute --console <profile>`,
/// the stream budget when the project documents it as safe, then the title's own arguments.
fn start_arguments(
    a: &Adapter,
    values: &BTreeMap<String, String>,
    executable: &str,
    title_args: Vec<String>,
) -> Vec<String> {
    let mut args = vec![
        "run".to_string(),
        executable.to_string(),
        "--execute".to_string(),
        "--console".to_string(),
        values
            .get("console_profile")
            .filter(|v| matches!(v.as_str(), "series-s" | "series-x"))
            .cloned()
            .unwrap_or_else(|| "series-s".into()),
    ];
    if a.id == "sixmoon" {
        args[0] = "play".into();
        args.remove(2);
    }
    let (lowest, highest) = a.stream_budget;
    if let Some(budget) = values
        .get("stream_budget_mb")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| *v > 0 && (lowest..=highest).contains(v))
    {
        args.push("--stream-budget".into());
        args.push(budget.to_string());
    }
    if !title_args.is_empty() {
        args.push("--".into());
        args.extend(title_args);
    }
    args
}

/// Variables the runtime starts with: its data and cache folders, the project's start
/// defaults, the vendor folders shipped beside the executable and the output size.
fn start_environment(
    a: &Adapter,
    values: &BTreeMap<String, String>,
    data: &Path,
    cache: &Path,
    exe_dir: &Path,
) -> Vec<(String, String)> {
    let mut env = vec![
        (format!("{}_DATA_DIR", a.prefix), data.display().to_string()),
        (
            format!("{}_CACHE_DIR", a.prefix),
            cache.display().to_string(),
        ),
    ];
    env.extend(
        a.start_env
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string())),
    );
    for (name, folder) in a.env_dirs {
        let path = exe_dir.join(folder);
        if path.is_dir() {
            env.push(((*name).to_string(), path.display().to_string()));
        }
    }
    if let Some(resolution) = values
        .get("resolution")
        .filter(|_| supports(a, "resolution"))
        .filter(|r| !matches!(r.as_str(), "native" | "game"))
    {
        env.push((format!("{}_RESOLUTION", a.prefix), resolution.clone()));
    }
    env
}

/// Why a game bound to a component the catalog no longer has does not start.
fn retired_message(game: &str, list: &[components::Component], id: &str) -> String {
    format!(
        "{game} está vinculado ao componente {}, que saiu do catálogo do launcher. \
         Abra Mais seções > Configurações gráficas e escolha outro componente para este jogo.",
        components::display_name(list, id)
    )
}

pub fn plan(
    state: &StateManager,
    game: &GameEntry,
    profile: &Profile,
) -> Result<Option<LaunchPlan>, String> {
    let snapshot = state.snapshot();
    let Some(graphics) = snapshot.graphics.get(&game.id) else {
        return Ok(None);
    };
    let Some(component_id) = graphics.component.as_deref() else {
        return Ok(None);
    };
    let base = state.base_directory();
    let catalog = crate::catalog::cached(base)?;
    if !catalog.components.iter().any(|c| c.id == component_id) {
        return Err(retired_message(
            &game.name,
            &catalog.components,
            component_id,
        ));
    }
    let (component, mut program, directory) =
        components::resolve(state, &catalog.components, component_id)?;
    let a = adapter(&component.adapter).ok_or("Adaptador desconhecido.")?;
    let version = snapshot
        .runtimes
        .active
        .get(component_id)
        .cloned()
        .unwrap_or_default();
    if let Some(missing) =
        components::dependency_status(base, &component, &version, &catalog.dependencies)
            .into_iter()
            .find(|d| d.required && !d.installed)
    {
        let dependency_name = catalog
            .dependencies
            .iter()
            .find(|d| d.id == missing.id)
            .map(|d| d.name.as_str())
            .unwrap_or(&missing.id);
        return Err(format!(
            "{} precisa de {} ao lado do executável. Instale em Componentes.",
            component.name, dependency_name
        ));
    }
    if component.id == "vodka-rdna" && !components::shader_pack_valid(&directory) {
        return Err("A pasta de shaders do VODKA RDNA está ausente ou incompleta. Abra Componentes e use Corrigir shaders para instalar o pacote verificado.".into());
    }
    let mut values = profile_values(graphics, profile);

    // Settings written for another runtime (or never written) are applied before starting.
    let applied_here = graphics
        .profiles
        .get(&profile.id)
        .and_then(|p| p.history.last())
        .is_some_and(|r| {
            title_id(game).is_some_and(|t| {
                r.writes
                    .iter()
                    .any(|w| Path::new(&w.file) == settings_file(base, &component.id, &t))
            }) || ini_values(a, &r.values).is_empty()
        });
    if !values.is_empty() && !applied_here {
        let preset = graphics
            .profiles
            .get(&profile.id)
            .map(|p| p.preset.clone())
            .unwrap_or_default();
        apply_profile(
            state,
            game,
            &profile.id,
            &component,
            &preset,
            values.clone(),
        )?;
        values = profile_values(
            state.snapshot().graphics.get(&game.id).unwrap_or(graphics),
            profile,
        );
    }

    let mut args = start_arguments(
        a,
        &values,
        &game.executable,
        crate::library::split_arguments(&profile.arguments),
    );
    let (data, cache) = runtime_dirs(base, &component.id);
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let exe_dir = program.parent().unwrap_or(&directory).to_path_buf();
    let env = start_environment(a, &values, &data, &cache, &exe_dir);
    if a.id == "victory-bogdy" {
        let runtime = program.clone();
        let script = exe_dir.join("scripts").join("PLAY_AMD.ps1");
        if !script.is_file() {
            return Err(
                "O pacote Victory Bogdy está incompleto: scripts/PLAY_AMD.ps1 não foi encontrado."
                    .into(),
            );
        }
        program = find_pwsh()
            .or_else(|| {
                let bundled = exe_dir.join("powershell7").join("pwsh.exe");
                bundled.is_file().then_some(bundled)
            })
            .ok_or_else(|| {
                "O Victory Bogdy precisa do PowerShell 7. Em Componentes, instale a dependência PowerShell 7 portátil e tente novamente.".to_string()
        })?;
        let game_dir = Path::new(&game.executable)
            .parent()
            .ok_or("Não foi possível localizar a pasta do jogo.")?;
        args = vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-ExecutionPolicy".into(),
            "Bypass".into(),
            "-File".into(),
            script.display().to_string(),
            "-GameDirectory".into(),
            game_dir.display().to_string(),
            "-Executable".into(),
            runtime.display().to_string(),
        ];
    }
    Ok(Some(LaunchPlan {
        label: format!("{} {version}", component.name),
        program,
        args,
        cwd: exe_dir,
        env,
        adapter: a.id,
        crash_log: title_id(game).map(|t| data.join(t).join("crashes.log")),
    }))
}

#[derive(Serialize)]
pub struct ParameterView {
    id: &'static str,
    group: &'static str,
    label: &'static str,
    options: Vec<String>,
    range: Option<(u32, u32)>,
    supported: bool,
    untested: bool,
    written_as: Vec<String>,
}

#[derive(Serialize)]
pub struct GraphicsView {
    component: Option<String>,
    /// Name of the bound component, also when it left the catalog.
    component_name: Option<String>,
    /// The bound component is no longer in the catalog: the game does not start until
    /// another one is chosen.
    component_retired: bool,
    adapter: Option<String>,
    profile_id: String,
    preset: String,
    values: BTreeMap<String, String>,
    history: Vec<Revision>,
    groups: &'static [(&'static str, &'static str)],
    parameters: Vec<ParameterView>,
    title_id: Option<String>,
    settings_file: Option<String>,
    current_settings: BTreeMap<String, String>,
    data_dir: Option<String>,
    runtime_save_dirs: Vec<String>,
    existing_saves: Vec<String>,
    frame_rates: Vec<u32>,
    recommended_preset: Option<String>,
    vram_profile: Option<String>,
    recommended: BTreeMap<String, String>,
}

/// Local, deterministic recommendation: preset chosen by the advisor, memory profile for
/// the measured VRAM, upscaler and frame generation the GPU supports.
pub fn recommendation(
    presets_list: &[presets::GraphicsPreset],
    analysis: &crate::advisor::Analysis,
    vram_mb: u64,
) -> (Option<String>, Option<String>, BTreeMap<String, String>) {
    let preset = presets_list
        .iter()
        .find(|p| p.kind == "preset" && p.name == analysis.preset);
    let profile = presets::vram_profile(presets_list, vram_mb);
    let mut values = preset
        .map(|p| presets::compose(p, profile))
        .unwrap_or_default();
    if preset.is_some() {
        values.insert(
            "upscaler".into(),
            if analysis.upscaler == "none" {
                "off".into()
            } else {
                analysis.upscaler.clone()
            },
        );
        values
            .entry("frame_generation".into())
            .or_insert_with(|| analysis.frame_generation.clone());
        values.insert("resolution".into(), "native".into());
        if matches!(analysis.tier.as_str(), "alto" | "entusiasta")
            && !matches!(analysis.preset.as_str(), "Low RAM" | "Low VRAM")
        {
            values.insert("upscaler_mode".into(), analysis.upscaler_mode.clone());
            values.insert("texture_quality".into(), analysis.texture_quality.clone());
            values.insert("frame_generation".into(), analysis.frame_generation.clone());
        }
        if analysis.console_profile == "series-s" {
            values.insert("console_profile".into(), "series-s".into());
        }
    }
    (
        preset.map(|p| p.name.clone()),
        profile.map(|p| p.name.clone()),
        values,
    )
}

/// Places where these runtimes and their predecessors are documented to keep saves.
pub fn existing_save_roots(base: &Path, title: &str, components: &[Component]) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for name in ["larp", "darner", "victory", "clancy", "sixmoon", "sixmoon2"] {
            roots.push(local.join(name).join("data").join(title));
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        roots.push(
            roaming
                .join("app.vglalala.vodka-rdna")
                .join("data")
                .join(title),
        );
        roots.push(roaming.join("app.skuza.vodka").join("data").join(title));
    }
    for c in components {
        roots.push(runtime_dirs(base, &c.id).0.join(title));
    }
    roots.retain(|r| r.join("saves").is_dir());
    roots.dedup();
    roots
}

#[tauri::command(async)]
pub fn graphics_state(
    state: State<StateManager>,
    entry_id: String,
) -> Result<GraphicsView, String> {
    view(&state, &entry_id)
}

pub(crate) fn view(state: &StateManager, entry_id: &str) -> Result<GraphicsView, String> {
    let game = state.game(entry_id)?;
    let base = state.base_directory();
    let catalog = crate::catalog::cached(base)?;
    let graphics = state
        .snapshot()
        .graphics
        .get(entry_id)
        .cloned()
        .unwrap_or_default();
    let component = graphics
        .component
        .as_deref()
        .and_then(|id| catalog.components.iter().find(|c| c.id == id));
    let a = component.and_then(|c| adapter(&c.adapter));
    let profile = graphics
        .profiles
        .get(&game.active_profile)
        .cloned()
        .unwrap_or_default();
    let title = title_id(&game);
    let parameters = presets::parameters
        .iter()
        .map(|p| {
            let settings: Vec<&IniSetting> = a
                .map(|a| a.settings().filter(|s| s.param == p.id).collect())
                .unwrap_or_default();
            let range = match p.kind {
                presets::Kind::Choice(_) => None,
                presets::Kind::Range(low, high) => Some((low, high)),
            };
            let options = match (a, &p.kind) {
                (Some(a), _) => options_for(a, p),
                (None, presets::Kind::Choice(list)) => list.iter().map(|s| s.to_string()).collect(),
                (None, presets::Kind::Range(..)) => Vec::new(),
            };
            let written_as = match p.id {
                "console_profile" => vec!["--console".into()],
                "stream_budget_mb" => vec!["--stream-budget".into()],
                "resolution" => vec![format!("{}_RESOLUTION", a.map_or("LARP", |a| a.prefix))],
                "frame_rate" => vec!["frame_rate".into()],
                "frame_generation" | "frame_generation_factor" => {
                    vec!["frame_generator".into(), "frame_generation".into()]
                }
                _ => settings.iter().map(|s| s.key.to_string()).collect(),
            };
            ParameterView {
                id: p.id,
                group: p.group,
                label: p.label,
                options,
                range,
                supported: a.is_some_and(|a| supports(a, p.id)),
                untested: settings.iter().any(|s| s.untested),
                written_as,
            }
        })
        .collect();
    let settings_path = match (component, &title) {
        (Some(c), Some(t)) => Some(settings_file(base, &c.id, t)),
        _ => None,
    };
    let current_settings = settings_path
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|t| read_ini(&t))
        .unwrap_or_default();
    let hardware = state.hardware();
    let analysis = crate::advisor::current_analysis(
        state.base_directory(),
        &hardware,
        &components::ranking(&catalog.components, &hardware),
    );
    let (recommended_preset, vram_profile, mut recommended) = recommendation(
        &catalog.graphics,
        &analysis,
        hardware.primary_gpu.as_ref().map_or(0, |g| g.vram_mb),
    );
    if let Some(adapter) = a {
        recommended.retain(|key, _| supports(adapter, key));
        if let Some(rate) = recommended.get_mut("frame_rate") {
            *rate = nearest_frame_rate(adapter, analysis.frame_rate_target).to_string();
        }
        if recommended
            .get("frame_generation")
            .is_some_and(|s| !adapter.frame_generators.contains(&s.as_str()))
        {
            recommended.insert("frame_generation".into(), "off".into());
        }
        if recommended
            .get("frame_generation")
            .is_some_and(|s| adapter.frame_generators.contains(&s.as_str()))
            && adapter.frame_generation_factors.contains(&"2x")
        {
            // Keep the automatic profile conservative. Higher multipliers, up to 6x
            // where this runtime supports them, remain an explicit player choice.
            recommended
                .entry("frame_generation_factor".into())
                .or_insert_with(|| "2x".into());
        }
        if hardware
            .primary_gpu
            .as_ref()
            .is_none_or(|g| g.vendor != crate::hardware::GpuVendor::Nvidia)
        {
            recommended.remove("reflex");
        }
    }
    Ok(GraphicsView {
        recommended_preset,
        vram_profile,
        recommended,
        component_name: graphics
            .component
            .as_deref()
            .map(|id| components::display_name(&catalog.components, id)),
        component_retired: graphics.component.is_some() && component.is_none(),
        component: graphics.component.clone(),
        adapter: component.map(|c| c.adapter.clone()),
        profile_id: game.active_profile.clone(),
        preset: profile.preset.clone(),
        values: profile.values.clone(),
        history: profile.history.clone(),
        groups: presets::groups,
        parameters,
        settings_file: settings_path.map(|p| p.display().to_string()),
        current_settings,
        data_dir: component.map(|c| runtime_dirs(base, &c.id).0.display().to_string()),
        runtime_save_dirs: match (component, &title) {
            (Some(c), Some(t)) => save_dirs(base, &c.id, t)
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            _ => Vec::new(),
        },
        existing_saves: title
            .as_deref()
            .map(|t| {
                existing_save_roots(base, t, &catalog.components)
                    .into_iter()
                    .map(|p| p.display().to_string())
                    .collect()
            })
            .unwrap_or_default(),
        frame_rates: a.map(|a| a.frame_rates.to_vec()).unwrap_or_default(),
        title_id: title,
    })
}

#[tauri::command(async)]
pub fn graphics_action(
    state: State<StateManager>,
    entry_id: String,
    action: String,
    component: Option<String>,
    preset: Option<String>,
    values: Option<BTreeMap<String, String>>,
    path: Option<String>,
) -> Result<GraphicsView, String> {
    if state.running().is_some() {
        return Err("Feche o jogo antes de alterar a configuração.".into());
    }
    let game = state.game(&entry_id)?;
    let base = state.base_directory().to_path_buf();
    let catalog = crate::catalog::cached(&base)?;
    match action.as_str() {
        "bind" => {
            if let Some(id) = &component {
                if !catalog.components.iter().any(|c| c.id == *id) {
                    return Err("Componente fora do catálogo.".into());
                }
            }
            state.update(|db| {
                db.graphics.entry(entry_id.clone()).or_default().component = component.clone();
                Ok(())
            })?;
        }
        "apply" => {
            let graphics = state
                .snapshot()
                .graphics
                .get(&entry_id)
                .cloned()
                .unwrap_or_default();
            let id = graphics
                .component
                .ok_or("Escolha o componente deste jogo primeiro.")?;
            let c = catalog
                .components
                .iter()
                .find(|c| c.id == id)
                .ok_or("Componente fora do catálogo.")?;
            let preset = preset.unwrap_or_else(|| "Custom".into());
            if preset.len() > 40 || preset.chars().any(char::is_control) {
                return Err("Nome de preset inválido.".into());
            }
            apply_profile(
                &state,
                &game,
                &game.active_profile,
                c,
                &preset,
                values.unwrap_or_default(),
            )?;
        }
        "restore" => {
            let revision = state
                .snapshot()
                .graphics
                .get(&entry_id)
                .and_then(|g| g.profiles.get(&game.active_profile))
                .and_then(|p| p.history.last().cloned())
                .ok_or("Nenhuma alteração para restaurar.")?;
            for write in revision.writes.iter().rev() {
                restore_write(&base, &entry_id, write)?;
            }
            state.update(|db| {
                let profile = db
                    .graphics
                    .entry(entry_id.clone())
                    .or_default()
                    .profiles
                    .entry(game.active_profile.clone())
                    .or_default();
                profile.history.pop();
                match profile.history.last() {
                    Some(previous) => {
                        profile.values = previous.values.clone();
                        profile.preset = previous.preset.clone();
                    }
                    None => {
                        profile.values.clear();
                        profile.preset.clear();
                    }
                }
                Ok(())
            })?;
        }
        "use_runtime_saves" => {
            let id = state
                .snapshot()
                .graphics
                .get(&entry_id)
                .and_then(|g| g.component.clone())
                .ok_or("Escolha o componente deste jogo primeiro.")?;
            let title =
                title_id(&game).ok_or("TitleId não encontrado no MicrosoftGame.config do jogo.")?;
            let dirs = save_dirs(&base, &id, &title);
            for dir in &dirs {
                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            state.update(|db| {
                let stored = db
                    .games
                    .iter_mut()
                    .find(|g| g.id == entry_id)
                    .ok_or("Jogo removido.")?;
                stored.save_directories = dirs.iter().map(|d| d.display().to_string()).collect();
                Ok(())
            })?;
        }
        "import_saves" => {
            let source = PathBuf::from(path.ok_or("Pasta ausente.")?);
            let title =
                title_id(&game).ok_or("TitleId não encontrado no MicrosoftGame.config do jogo.")?;
            if !existing_save_roots(&base, &title, &catalog.components).contains(&source) {
                return Err("Pasta fora dos locais conhecidos de saves.".into());
            }
            let game = state.game(&entry_id)?;
            crate::saves::import_directories(
                &base,
                &game,
                &[source.join("saves"), source.join("storage")],
                &format!("Importado de {}", source.display()),
            )?;
        }
        _ => return Err("Ação inválida.".into()),
    }
    view(&state, &entry_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_bound_to_a_retired_component_names_it() {
        let base = std::env::temp_dir().join(new_identifier());
        fs::create_dir_all(&base).unwrap();
        let state = StateManager::new(base.clone());
        let profile = crate::library::default_profile();
        let game = GameEntry {
            id: "abc".into(),
            name: "Grand Theft Auto VI".into(),
            executable: String::new(),
            working_directory: String::new(),
            save_directories: vec![],
            active_profile: profile.id.clone(),
            profiles: vec![profile.clone()],
            requirements: Default::default(),
            automatic_backup: false,
            added_at: 0,
            last_played: None,
            play_seconds: 0,
            sessions: vec![],
            cover: None,
        };
        state
            .update(|db| {
                db.games.push(game.clone());
                db.graphics.entry("abc".into()).or_default().component = Some("larp-amd".into());
                Ok(())
            })
            .unwrap();
        assert_eq!(
            plan(&state, &game, &profile).err().unwrap(),
            "Grand Theft Auto VI está vinculado ao componente Larp AMD, que saiu do catálogo do \
             launcher. Abra Mais seções > Configurações gráficas e escolha outro componente para \
             este jogo."
        );
        let shown = view(&state, "abc").unwrap();
        assert!(shown.component_retired);
        assert_eq!(shown.component_name.as_deref(), Some("Larp AMD"));
        assert_eq!(shown.component.as_deref(), Some("larp-amd"));

        state
            .update(|db| {
                db.graphics.entry("abc".into()).or_default().component = Some("vodka".into());
                Ok(())
            })
            .unwrap();
        let shown = view(&state, "abc").unwrap();
        assert!(!shown.component_retired);
        assert_eq!(shown.component_name.as_deref(), Some("VODKA"));
        assert_eq!(
            plan(&state, &game, &profile).err().unwrap(),
            "Instale e ative VODKA em Componentes.",
            "a catalog component still goes through the install check"
        );
        drop(state);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn ini_edit_preserves_everything_else() {
        let text = "[picture]\r\n; comment\r\nupscaler = dlss ; mine\r\nhdr = on\r\n[untested]\r\nwater_quality = high\r\n";
        let values = vec![
            ("upscaler".to_string(), "fsr".to_string()),
            ("frame_rate".to_string(), "60".to_string()),
        ];
        let out = edit_ini(text, &values);
        assert!(out.starts_with("[picture]\r\n; comment\r\nupscaler = fsr ; mine\r\nhdr = on\r\n"));
        assert!(out.contains("water_quality = high\r\n"));
        assert!(out.ends_with("frame_rate = 60\r\n"));
        let parsed = read_ini(&out);
        assert_eq!(parsed["upscaler"], "fsr");
        assert_eq!(parsed["hdr"], "on");
        assert_eq!(edit_ini(&out, &values), out, "idempotent");
    }

    #[test]
    fn values_follow_each_runtime() {
        let mut values = BTreeMap::new();
        values.insert("upscaler".to_string(), "xess".to_string());
        values.insert("upscaler_mode".to_string(), "ultra_quality".to_string());
        values.insert("frame_rate".to_string(), "144".to_string());
        values.insert("frame_generation".to_string(), "fsr".to_string());
        values.insert("frame_generation_factor".to_string(), "3x".to_string());
        values.insert("texture_quality".to_string(), "low".to_string());
        let vodka = ini_values(adapter("vodka").unwrap(), &values);
        assert!(vodka.contains(&("upscaler".into(), "xess".into())));
        assert!(vodka.contains(&("upscaler_mode".into(), "ultra quality".into())));
        assert!(vodka.contains(&("frame_rate".into(), "60".into())));
        assert!(vodka.contains(&("frame_generation".into(), "3x".into())));
        assert!(vodka.contains(&("frame_generator".into(), "fsr".into())));
        assert!(vodka.contains(&("texture_detail".into(), "2 levels down".into())));
        let amd = ini_values(adapter("larp-amd").unwrap(), &values);
        assert!(
            !amd.iter().any(|(k, _)| k == "upscaler"),
            "xess not offered by larp-amd"
        );
        assert!(
            !amd.iter().any(|(k, _)| k == "upscaler_mode"),
            "no ultra quality in larp-amd"
        );
        assert!(amd.contains(&("frame_rate".into(), "120".into())));
        assert_eq!(nearest_frame_rate(adapter("larpcity").unwrap(), 0), 60);
        assert_eq!(nearest_frame_rate(adapter("minixs").unwrap(), 10), 30);
    }

    #[test]
    fn full_settings_follow_the_documented_keys() {
        let values: BTreeMap<String, String> = [
            ("window_mode", "windowed"),
            ("hdr", "on"),
            ("amd_anti_lag", "on"),
            ("rt_sun_shadows", "high"),
            ("rt_dynamic_shadows", "off"),
            ("ray_reconstruction", "on"),
            ("sharpening", "0.4"),
            ("object_density", "game"),
            ("frame_generation", "xess"),
            ("frame_generation_factor", "6x"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let has = |lines: &[(String, String)], key: &str, value: &str| {
            lines.iter().any(|(k, v)| k == key && v == value)
        };
        let vodka = ini_values(adapter("vodka").unwrap(), &values);
        assert!(has(&vodka, "display_mode", "windowed"));
        assert!(has(&vodka, "hdr", "on"));
        assert!(has(&vodka, "rt_directional_shadows", "high"));
        assert!(has(&vodka, "rt_dynamic_shadows", "off"));
        assert!(has(&vodka, "ray_reconstruction", "on"));
        assert!(has(&vodka, "upscaler_sharpening", "0.4"));
        assert!(has(&vodka, "crowd_density", "default"), "game default");
        assert!(has(&vodka, "traffic_density", "default"));
        assert!(has(&vodka, "frame_generator", "xess"));
        assert!(
            has(&vodka, "frame_generation", "2x"),
            "6x is not documented by VODKA"
        );
        assert!(
            !vodka.iter().any(|(k, _)| k == "anti_lag"),
            "Anti-Lag is RDNA only"
        );
        let rdna = ini_values(adapter("vodka-rdna").unwrap(), &values);
        assert!(has(&rdna, "anti_lag", "on"));
        let amd = ini_values(adapter("larp-amd").unwrap(), &values);
        assert!(
            has(&amd, "borderless", "off"),
            "windowed is borderless = off"
        );
        assert!(has(&amd, "antilag2", "on"));
        assert!(has(&amd, "frame_generation", "6x"));
        assert!(
            !amd.iter().any(|(k, _)| k == "hdr"),
            "larp-amd keeps HDR elsewhere"
        );
        let city = ini_values(adapter("larpcity").unwrap(), &values);
        assert!(
            !city.iter().any(|(k, _)| k == "frame_generator"),
            "no XeSS FG"
        );
        assert!(!city.iter().any(|(k, _)| k == "display_mode"));
        let minixs = ini_values(adapter("minixs").unwrap(), &values);
        assert!(has(&minixs, "rt_directional_shadows", "high"));
        assert!(!minixs
            .iter()
            .any(|(k, _)| k == "hdr" || k == "ray_reconstruction"));
        let mut game: BTreeMap<String, String> = BTreeMap::new();
        game.insert("frame_generation".into(), "game".into());
        let lines = ini_values(adapter("minixs").unwrap(), &game);
        assert!(
            has(&lines, "frame_generator", "default") && has(&lines, "frame_generation", "default")
        );
    }

    #[test]
    fn clancy_follows_its_own_keys_and_variables() {
        let a = adapter("clancy").unwrap();
        let values: BTreeMap<String, String> = [
            ("upscaler", "dlss"),
            ("window_mode", "windowed"),
            ("ray_reconstruction", "on"),
            ("amd_anti_lag", "on"),
            ("object_density", "low"),
            ("frame_rate", "144"),
            ("frame_generation", "mvfg"),
            ("frame_generation_factor", "6x"),
            ("rt_local_shadows", "ultra"),
            ("depth_of_field", "off"),
            ("draw_distance", "ultra"),
            ("console_profile", "series-x"),
            ("stream_budget_mb", "1500"),
            ("resolution", "2560x1440"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let has = |lines: &[(String, String)], key: &str, value: &str| {
            lines.iter().any(|(k, v)| k == key && v == value)
        };
        let lines = ini_values(a, &values);
        assert!(has(&lines, "upscaler", "dlss"));
        assert!(has(&lines, "borderless", "off"));
        assert!(has(&lines, "dlss_rr", "on"));
        assert!(has(&lines, "antilag2", "on"));
        assert!(has(&lines, "crowd_density", "50%") && has(&lines, "traffic_density", "50%"));
        assert!(has(&lines, "frame_rate", "120"));
        assert!(has(&lines, "frame_generator", "mvfg") && has(&lines, "frame_generation", "6x"));
        assert!(has(&lines, "rt_local_shadows", "ultra"));
        assert!(
            !lines
                .iter()
                .any(|(k, _)| k == "depth_of_field" || k == "draw_scale"),
            "not documented by Clancy"
        );
        let mut dense = values.clone();
        dense.insert("object_density".into(), "ultra".into());
        assert!(
            !ini_values(a, &dense)
                .iter()
                .any(|(k, _)| k == "crowd_density"),
            "Clancy offers nothing above 100%"
        );

        let args = start_arguments(a, &values, "G:\\game.exe", Vec::new());
        assert_eq!(
            args,
            ["run", "G:\\game.exe", "--execute", "--console", "series-x"]
        );
        let mut safe = values.clone();
        safe.insert("stream_budget_mb".into(), "3000".into());
        assert!(start_arguments(a, &safe, "g.exe", Vec::new())
            .ends_with(&["--stream-budget".into(), "3000".into()]));
        let larp = start_arguments(adapter("larpcity").unwrap(), &values, "g.exe", Vec::new());
        assert!(larp.ends_with(&["--stream-budget".into(), "1500".into()]));

        let exe_dir = std::env::temp_dir().join(new_identifier());
        fs::create_dir_all(exe_dir.join("fsr")).unwrap();
        let env = start_environment(a, &values, Path::new("D"), Path::new("C"), &exe_dir);
        let get = |name: &str| env.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        assert_eq!(get("CLANCY_DATA_DIR"), Some("D"));
        assert_eq!(get("CLANCY_CACHE_DIR"), Some("C"));
        assert_eq!(get("CLANCY_DISPLAY_SIZE"), Some("host"));
        assert_eq!(get("CLANCY_RESOLUTION"), Some("2560x1440"));
        assert!(get("CLANCY_FSR_PATH").is_some() && get("CLANCY_DLSS_PATH").is_none());
        assert!(!env.iter().any(|(k, _)| k.starts_with("LARP_")));
        let larp = start_environment(
            adapter("minixs").unwrap(),
            &values,
            Path::new("D"),
            Path::new("C"),
            &exe_dir,
        );
        assert!(larp.iter().any(|(k, _)| k == "LARP_DATA_DIR"));
        assert!(!larp.iter().any(|(k, _)| k.starts_with("CLANCY_")));
        fs::remove_dir_all(exe_dir).unwrap();
    }

    #[test]
    fn options_offer_game_default_only_for_file_settings() {
        let a = adapter("larpcity").unwrap();
        let options = |id: &str| options_for(a, presets::parameter(id).unwrap());
        assert_eq!(options("console_profile"), ["series-s", "series-x"]);
        assert_eq!(options("frame_generation"), ["game", "off", "dlss", "fsr"]);
        assert_eq!(options("upscaler"), ["game", "off", "fsr", "dlss"]);
        assert_eq!(options("frame_generation_factor").len(), 5);
        assert!(options("stream_budget_mb").is_empty());
    }

    #[test]
    fn settings_roundtrip_with_backup_and_restore() {
        let base = std::env::temp_dir().join(new_identifier());
        fs::create_dir_all(&base).unwrap();
        let file = base.join("data/7952987A/settings.ini");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "hdr = on\nupscaler = dlss\n").unwrap();
        let write =
            write_settings(&base, "abc", &file, &[("upscaler".into(), "fsr".into())]).unwrap();
        assert_eq!(
            read_ini(&fs::read_to_string(&file).unwrap())["upscaler"],
            "fsr"
        );
        restore_write(&base, "abc", &write).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "hdr = on\nupscaler = dlss\n"
        );
        let fresh = base.join("data/other/settings.ini");
        let write =
            write_settings(&base, "abc", &fresh, &[("reflex".into(), "on".into())]).unwrap();
        assert!(write.backup.is_none());
        restore_write(&base, "abc", &write).unwrap();
        assert!(!fresh.exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn port_arguments_follow_cli() {
        let args = |id| {
            start_arguments(
                adapter(id).unwrap(),
                &BTreeMap::from([
                    ("console_profile".into(), "series-s".into()),
                    ("stream_budget_mb".into(), "3500".into()),
                ]),
                "game.exe",
                vec![],
            )
        };
        assert_eq!(
            args("sixmoon"),
            [
                "play",
                "game.exe",
                "--console",
                "series-s",
                "--stream-budget",
                "3500"
            ]
        );
        for id in ["sixmoon-classic", "oldwolf"] {
            assert_eq!(
                args(id),
                ["run", "game.exe", "--execute", "--console", "series-s"]
            );
            assert!(!supports(adapter(id).unwrap(), "stream_budget_mb"));
        }
        assert_eq!(nearest_frame_rate(adapter("sixmoon").unwrap(), 144), 120);
    }

    #[test]
    fn every_catalog_component_has_an_adapter() {
        for c in crate::catalog::embedded().unwrap().components {
            assert!(adapter(&c.adapter).is_some(), "{}", c.id);
        }
        for a in adapters {
            for s in a.settings() {
                assert!(presets::parameter(s.param).is_some(), "{}", s.param);
                for (from, _) in s.map {
                    assert!(presets::value_ok(s.param, from), "{} {from}", s.param);
                }
            }
        }
    }
}
