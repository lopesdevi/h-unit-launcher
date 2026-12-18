//! Compatibility runtimes distributed by their authors on GitHub Releases.
//! The catalog lists each authorized source with pinned SHA-256 digests; the launcher
//! downloads, verifies, extracts and switches versions without running anything
//! until the user starts a game.

use crate::archive::{extract_component, ExtractLimits, FileRecord};
use crate::hardware::{GpuVendor, HardwareProfile};
use crate::library::{new_identifier, unix_time};
use crate::state::StateManager;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

pub const licenses: &[&str] = &[
    "GPL-3.0-or-later",
    "GPL-3.0-only",
    "GPL-2.0-or-later",
    "LGPL-3.0-or-later",
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "MPL-2.0",
    "Zlib",
];
const vendor_levels: &[&str] = &["tested", "experimental", "unverified", "unsupported"];
const largest_archive: u64 = 1 << 30;
const largest_unpacked: u64 = 4 << 30;
const kept_history: usize = 60;

static busy: AtomicBool = AtomicBool::new(false);
static cancel_requested: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorSupport {
    pub nvidia: String,
    pub amd: String,
    pub intel: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub os_build: u32,
    pub feature_level: String,
    pub shader_model: String,
    pub resource_binding_tier: u8,
    pub enhanced_barriers: bool,
    pub wave32: bool,
    pub mesh_shaders: String,
    pub raytracing: String,
    pub avx2: bool,
    pub x86_64_v3: bool,
}

/// Documented figures only. `None` means the project does not state the value.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Resources {
    pub vram_mb: Option<u64>,
    pub ram_mb: Option<u64>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: String,
    pub tag: String,
    pub channel: String,
    pub published: String,
    pub asset: String,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    pub format: String,
    pub executable: String,
    pub entries: u32,
    pub unpacked_bytes: u64,
    pub changelog: String,
    /// Optional ordered, individually pinned files that concatenate into `asset`.
    #[serde(default)]
    pub parts: Vec<ReleasePart>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleasePart {
    pub asset: String,
    pub sha256: String,
    pub bytes: u64,
}

/// A vendor runtime some components expect beside their executable (Agility SDK, FSR...).
/// Sources and digests are pinned in the catalog; files land in `<install>/<folder>/<name>`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub id: String,
    pub name: String,
    pub version: String,
    pub developer: String,
    pub license: String,
    pub purpose: String,
    pub folder: String,
    pub archive: Option<String>,
    pub archive_sha256: Option<String>,
    /// Extract every validated archive entry into `folder` (portable tool runtimes).
    #[serde(default)]
    pub extract_all: bool,
    #[serde(default)]
    pub unpacked_bytes: u64,
    pub files: Vec<DependencyFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencyFile {
    pub name: String,
    /// Path inside the archive, or an absolute https URL when there is no archive.
    pub source: String,
    pub sha256: String,
}

fn dependency_url_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if url.contains("..") || url.contains('?') || url.contains('#') || url.contains('\\') {
        return false;
    }
    if rest.starts_with("api.nuget.org/v3-flatcontainer/") {
        return true;
    }
    let Some(path) = rest.strip_prefix("github.com/") else {
        return false;
    };
    let parts: Vec<&str> = path.split('/').collect();
    parts.len() >= 5
        && source_ok(&format!("{}/{}", parts[0], parts[1]))
        && match parts[2] {
            "releases" => parts[3] == "download" && parts.len() == 6,
            // Raw files must be pinned to a full commit hash.
            "raw" => parts[3].len() == 40 && parts[3].bytes().all(|b| b.is_ascii_hexdigit()),
            _ => false,
        }
}

pub fn validate_dependencies(list: &[Dependency]) -> Result<(), String> {
    if list.len() > 16 {
        return Err("Dependências acima do limite.".into());
    }
    let mut ids = std::collections::HashSet::new();
    for d in list {
        let folder_ok = d.folder.is_empty() || token(&d.folder, 32);
        let files_ok = !d.files.is_empty()
            && d.files.len() <= 16
            && d.files.iter().all(|f| {
                token(&f.name, 64)
                    && digest_ok(&f.sha256)
                    && match &d.archive {
                        Some(_) => !crate::archive::unsafe_entry_name(&f.source),
                        None => dependency_url_ok(&f.source),
                    }
            });
        let archive_ok = match (&d.archive, &d.archive_sha256) {
            (Some(url), Some(hash)) => dependency_url_ok(url) && digest_ok(hash),
            (None, None) => !d.extract_all && d.unpacked_bytes == 0,
            _ => false,
        };
        let extraction_ok = if d.extract_all {
            d.archive.is_some() && (1..=(1 << 30)).contains(&d.unpacked_bytes)
        } else {
            d.unpacked_bytes == 0
        };
        if !(2..=32).contains(&d.id.len())
            || !d
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !ids.insert(d.id.clone())
            || ![&d.name, &d.version, &d.developer, &d.license, &d.purpose]
                .iter()
                .all(|t| plain(t, 200))
            || !folder_ok
            || !files_ok
            || !archive_ok
            || !extraction_ok
        {
            return Err(format!("Dependência inválida: {}", d.id));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub id: String,
    pub name: String,
    pub developer: String,
    pub source: String,
    pub license: String,
    pub description: String,
    pub adapter: String,
    pub based_on: Option<String>,
    pub dependencies: Vec<String>,
    pub optional_dependencies: Vec<String>,
    pub vendors: VendorSupport,
    pub requirements: Requirements,
    pub minimum: Resources,
    pub recommended: Resources,
    pub usage: Resources,
    pub features: Vec<String>,
    pub known_issues: Vec<String>,
    pub stability: String,
    pub releases: Vec<Release>,
}

fn plain(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}

fn token(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        && !text.starts_with('.')
}

fn digest_ok(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn date_ok(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 3
        && parts[0].len() == 4
        && parts[1].len() == 2
        && parts[2].len() == 2
        && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()))
}

fn relative_ok(path: &str) -> bool {
    !path.starts_with('/')
        && !crate::archive::unsafe_entry_name(path)
        && path.to_ascii_lowercase().ends_with(".exe")
}

fn project(c: &Component) -> String {
    match (c.id.as_str(), c.source.as_str()) {
        ("victory-bogdy", "victory-bogdy/victory-bogdy") => {
            "https://git.victorybogdy.com/victory-bogdy/victory-bogdy".into()
        }
        ("larpcity" | "larpcity-amd" | "larpcity-arc", "larpcity/larp") => {
            "https://git.larpcity.xyz/larpcity/larp".into()
        }
        ("sixmoon", "SrMoon/sixmoon") => "https://git.sixmoon.org/SrMoon/sixmoon".into(),
        _ => format!("https://github.com/{}", c.source),
    }
}

fn source_ok(source: &str) -> bool {
    let Some((owner, repo)) = source.split_once('/') else {
        return false;
    };
    (1..=39).contains(&owner.len())
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && token(repo, 100)
}

pub fn validate(list: &[Component], dependencies: &[Dependency]) -> Result<(), String> {
    validate_dependencies(dependencies)?;
    if list.len() > 48 {
        return Err("Catálogo de componentes acima do limite.".into());
    }
    for c in list {
        if c.dependencies.len() + c.optional_dependencies.len() > 8
            || c.dependencies
                .iter()
                .chain(&c.optional_dependencies)
                .any(|id| !dependencies.iter().any(|d| d.id == *id))
        {
            return Err(format!("Componente {}: dependência desconhecida.", c.id));
        }
    }
    let mut ids = std::collections::HashSet::new();
    for c in list {
        let fail = |what: &str| Err(format!("Componente {}: {what}.", c.id));
        if !(2..=40).contains(&c.id.len())
            || !c
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !ids.insert(c.id.clone())
        {
            return fail("identificador inválido ou repetido");
        }
        if !plain(&c.name, 64)
            || !plain(&c.developer, 96)
            || !plain(&c.description, 600)
            || !source_ok(&c.source)
            || !licenses.contains(&c.license.as_str())
            || !crate::adapters::ids.contains(&c.adapter.as_str())
            || !matches!(
                c.stability.as_str(),
                "stable" | "experimental" | "prerelease"
            )
            || c.based_on.as_deref().is_some_and(|b| !source_ok(b))
        {
            return fail("metadados, licença, origem ou adaptador inválidos");
        }
        if [&c.vendors.nvidia, &c.vendors.amd, &c.vendors.intel]
            .iter()
            .any(|v| !vendor_levels.contains(&v.as_str()))
        {
            return fail("suporte por fabricante inválido");
        }
        let r = &c.requirements;
        if !matches!(
            r.feature_level.as_str(),
            "11_0" | "11_1" | "12_0" | "12_1" | "12_2"
        ) || !r.shader_model.starts_with("6.")
            || r.shader_model.len() != 3
            || r.resource_binding_tier > 3
            || !matches!(
                r.mesh_shaders.as_str(),
                "required" | "recommended" | "optional"
            )
            || !matches!(r.raytracing.as_str(), "required" | "optional")
        {
            return fail("requisitos inválidos");
        }
        for resources in [&c.minimum, &c.recommended, &c.usage] {
            if resources.vram_mb.is_some_and(|v| v > 262_144)
                || resources.ram_mb.is_some_and(|v| v > 1_048_576)
                || resources.note.len() > 300
            {
                return fail("recursos fora dos limites");
            }
        }
        if c.features.len() > 16
            || c.known_issues.len() > 16
            || c.features
                .iter()
                .chain(&c.known_issues)
                .any(|t| !plain(t, 300))
        {
            return fail("listas de recursos ou problemas inválidas");
        }
        if c.releases.is_empty() || c.releases.len() > 12 {
            return fail("quantidade de versões inválida");
        }
        let mut versions = std::collections::HashSet::new();
        for r in &c.releases {
            let url = format!("{}/releases/download/{}/{}", project(c), r.tag, r.asset);
            let ok = token(&r.version, 48)
                && versions.insert(r.version.clone())
                && token(&r.tag, 64)
                && token(&r.asset, 120)
                && r.url == url
                && digest_ok(&r.sha256)
                && (1..=largest_archive).contains(&r.bytes)
                && matches!(r.channel.as_str(), "stable" | "prerelease")
                && date_ok(&r.published)
                && relative_ok(&r.executable)
                && r.changelog == format!("{}/releases/tag/{}", project(c), r.tag)
                && match r.format.as_str() {
                    "zip" => {
                        r.parts.is_empty()
                            && r.asset.to_ascii_lowercase().ends_with(".zip")
                            && (1..=50_000).contains(&r.entries)
                            && (1..=largest_unpacked).contains(&r.unpacked_bytes)
                    }
                    "zip-split" => {
                        let mut total = 0u64;
                        let valid = r.parts.len() >= 2
                            && r.parts.len() <= 32
                            && r.asset.to_ascii_lowercase().ends_with(".zip")
                            && r.parts.iter().enumerate().all(|(index, part)| {
                                total = total.saturating_add(part.bytes);
                                part.asset == format!("{}.{:03}", r.asset, index + 1)
                                    && token(&part.asset, 160)
                                    && digest_ok(&part.sha256)
                                    && part.bytes > 0
                                    && part.bytes <= largest_archive
                            });
                        valid
                            && total == r.bytes
                            && (1..=50_000).contains(&r.entries)
                            && (1..=largest_unpacked).contains(&r.unpacked_bytes)
                    }
                    "exe" => {
                        r.parts.is_empty()
                            && r.executable == r.asset
                            && r.entries == 1
                            && r.unpacked_bytes == r.bytes
                    }
                    _ => false,
                };
            if !ok {
                return Err(format!(
                    "Componente {} {}: versão com origem, hash ou formato inválido.",
                    c.id, r.version
                ));
            }
        }
    }
    Ok(())
}

#[derive(Serialize, Clone, Debug)]
pub struct Requirement {
    pub key: &'static str,
    pub label: &'static str,
    pub required: String,
    pub measured: String,
    /// ok, warn, fail or unknown
    pub status: &'static str,
}

#[derive(Serialize, Clone, Debug)]
pub struct Compatibility {
    pub component: String,
    /// compatible, experimental, unknown or incompatible
    pub status: &'static str,
    pub score: i32,
    pub gpu: String,
    pub checks: Vec<Requirement>,
}

fn level_value(level: &str) -> Option<(u32, u32)> {
    let (a, b) = level.split_once('_')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn yes(value: bool) -> String {
    if value { "sim" } else { "não" }.to_string()
}

fn gib(mb: u64) -> String {
    format!("{:.1} GB", mb as f64 / 1024.0)
}

pub fn evaluate(c: &Component, hw: &HardwareProfile) -> Compatibility {
    let mut checks = Vec::new();
    let mut push = |key, label, required: String, measured: String, status| {
        checks.push(Requirement {
            key,
            label,
            required,
            measured,
            status,
        })
    };
    let r = &c.requirements;
    let Some(gpu) = hw.primary_gpu.as_ref() else {
        push(
            "gpu",
            "Placa de vídeo",
            "Direct3D 12".into(),
            "nenhuma detectada".into(),
            "fail",
        );
        return Compatibility {
            component: c.id.clone(),
            status: "incompatible",
            score: 0,
            gpu: String::new(),
            checks,
        };
    };
    let vendor_level = match gpu.vendor {
        GpuVendor::Nvidia => c.vendors.nvidia.as_str(),
        GpuVendor::Amd => c.vendors.amd.as_str(),
        GpuVendor::Intel => c.vendors.intel.as_str(),
        GpuVendor::Other => "unsupported",
    };
    push(
        "vendor",
        "Fabricante da GPU",
        "documentado pelo projeto".into(),
        format!(
            "{} · {}",
            gpu.name,
            match vendor_level {
                "tested" => "testado pelo projeto",
                "experimental" => "suporte experimental",
                "unverified" => "não verificado pelo projeto",
                _ => "sem suporte",
            }
        ),
        match vendor_level {
            "tested" => "ok",
            "unsupported" => "fail",
            _ => "warn",
        },
    );
    push(
        "os",
        "Windows",
        format!("build {}+", r.os_build),
        format!("build {}", hw.system.os_build),
        if hw.system.os_build >= r.os_build {
            "ok"
        } else {
            "fail"
        },
    );
    let caps = &gpu.caps;
    let measured_level = caps.feature_level.clone();
    push(
        "feature_level",
        "Nível de recursos D3D12",
        r.feature_level.replace('_', "."),
        measured_level
            .as_deref()
            .map(|l| l.replace('_', "."))
            .unwrap_or_else(|| "sem resposta".into()),
        match (
            measured_level.as_deref().and_then(level_value),
            level_value(&r.feature_level),
        ) {
            (Some(have), Some(need)) if have >= need => "ok",
            (Some(_), Some(_)) => "fail",
            _ => "unknown",
        },
    );
    let (major, minor) = r
        .shader_model
        .split_once('.')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .unwrap_or((6, 0));
    push(
        "shader_model",
        "Shader Model",
        r.shader_model.clone(),
        caps.shader_model
            .clone()
            .unwrap_or_else(|| "sem resposta".into()),
        match caps.shader_model_at_least(major, minor) {
            Some(true) => "ok",
            Some(false) => "fail",
            None => "unknown",
        },
    );
    if r.resource_binding_tier > 0 {
        push(
            "binding_tier",
            "Resource Binding Tier",
            r.resource_binding_tier.to_string(),
            caps.resource_binding_tier
                .map(|t| t.to_string())
                .unwrap_or_else(|| "sem resposta".into()),
            match caps.resource_binding_tier {
                Some(t) if t >= r.resource_binding_tier => "ok",
                Some(_) => "fail",
                None => "unknown",
            },
        );
    }
    if r.enhanced_barriers {
        push(
            "enhanced_barriers",
            "Enhanced barriers",
            "sim".into(),
            caps.enhanced_barriers
                .map(yes)
                .unwrap_or_else(|| "sem resposta do runtime".into()),
            match caps.enhanced_barriers {
                Some(true) => "ok",
                Some(false) => "fail",
                None => "unknown",
            },
        );
    }
    if r.wave32 {
        push(
            "wave32",
            "Waves de 32 lanes",
            "32 dentro do intervalo".into(),
            match (caps.wave_lane_min, caps.wave_lane_max) {
                (Some(a), Some(b)) => format!("{a}–{b}"),
                _ => "sem resposta".into(),
            },
            match caps.wave32() {
                Some(true) => "ok",
                Some(false) => "fail",
                None => "unknown",
            },
        );
    }
    let mesh = caps.mesh_shader_tier;
    push(
        "mesh_shaders",
        "Mesh shaders",
        match r.mesh_shaders.as_str() {
            "required" => "obrigatório",
            "recommended" => "recomendado",
            _ => "opcional",
        }
        .into(),
        mesh.map(|t| {
            if t > 0 {
                format!("tier {t}")
            } else {
                "não".into()
            }
        })
        .unwrap_or_else(|| "sem resposta".into()),
        match (r.mesh_shaders.as_str(), mesh) {
            (_, Some(t)) if t > 0 => "ok",
            ("required", Some(_)) => "fail",
            ("recommended", Some(_)) => "warn",
            ("optional", _) => "ok",
            _ => "unknown",
        },
    );
    let rt = caps.raytracing_tier.clone();
    push(
        "raytracing",
        "Ray tracing (DXR)",
        if r.raytracing == "required" {
            "obrigatório"
        } else {
            "opcional"
        }
        .into(),
        rt.as_deref()
            .map(|t| {
                if t == "0" {
                    "não".into()
                } else {
                    format!("tier {t}")
                }
            })
            .unwrap_or_else(|| "sem resposta".into()),
        match (r.raytracing.as_str(), rt.as_deref()) {
            (_, Some(t)) if t != "0" => "ok",
            ("required", Some(_)) => "fail",
            ("required", None) => "unknown",
            _ => "ok",
        },
    );
    if r.avx2 || r.x86_64_v3 {
        let (need, have) = if r.x86_64_v3 {
            ("x86-64-v3", hw.cpu.x86_64_v3)
        } else {
            ("AVX2", hw.cpu.avx2)
        };
        push(
            "cpu",
            "Instruções do processador",
            need.into(),
            yes(have),
            if have { "ok" } else { "fail" },
        );
    }
    let vram = gpu.vram_mb;
    if let Some(min) = c.minimum.vram_mb.or(c.recommended.vram_mb) {
        let recommended = c.recommended.vram_mb.unwrap_or(min);
        push(
            "vram",
            "Memória de vídeo",
            format!("mín. {} · rec. {}", gib(min), gib(recommended)),
            if gpu.integrated {
                "compartilhada".into()
            } else {
                gib(vram)
            },
            if gpu.integrated || vram < min {
                "fail"
            } else if vram < recommended {
                "warn"
            } else {
                "ok"
            },
        );
    }
    let ram = hw.memory.total_mb;
    if let Some(min) = c.minimum.ram_mb.or(c.recommended.ram_mb) {
        let recommended = c.recommended.ram_mb.unwrap_or(min);
        push(
            "ram",
            "Memória RAM",
            format!("mín. {} · rec. {}", gib(min), gib(recommended)),
            gib(ram),
            if ram < min {
                "fail"
            } else if ram < recommended {
                "warn"
            } else {
                "ok"
            },
        );
    }
    if gpu.virtualized || hw.system.virtual_machine {
        push(
            "virtual",
            "Ambiente",
            "GPU física".into(),
            if hw.system.cloud_instance {
                "instância de nuvem"
            } else {
                "máquina virtual"
            }
            .into(),
            "warn",
        );
    }
    let any = |s: &str| checks.iter().any(|c| c.status == s);
    let status = if any("fail") {
        "incompatible"
    } else if any("unknown") {
        "unknown"
    } else if any("warn") || c.stability != "stable" {
        "experimental"
    } else {
        "compatible"
    };
    let mut score = match status {
        "compatible" => 300,
        "experimental" => 200,
        "unknown" => 100,
        _ => 0,
    };
    score += match vendor_level {
        "tested" => 40,
        "experimental" => 15,
        _ => 0,
    };
    if c.stability == "stable" {
        score += 10;
    }
    if c.releases.iter().any(|r| r.channel == "stable") {
        score += 5;
    }
    Compatibility {
        component: c.id.clone(),
        status,
        score,
        gpu: gpu.name.clone(),
        checks,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installed {
    pub component: String,
    pub version: String,
    pub sha256: String,
    pub installed_at: u64,
    pub files: u64,
    pub bytes: u64,
    pub origin: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RuntimeState {
    pub installed: Vec<Installed>,
    pub active: BTreeMap<String, String>,
    pub history: Vec<String>,
}

fn root(base: &Path) -> PathBuf {
    base.join("components")
}

pub fn install_dir(base: &Path, id: &str, version: &str) -> PathBuf {
    root(base).join(id).join(version)
}

fn manifest_path(base: &Path, id: &str, version: &str) -> PathBuf {
    root(base).join(id).join(format!("{version}.files.json"))
}

fn read_manifest(base: &Path, id: &str, version: &str) -> Result<Vec<FileRecord>, String> {
    let text = fs::read_to_string(manifest_path(base, id, version))
        .map_err(|_| "Manifesto da instalação ausente. Reinstale a versão.")?;
    serde_json::from_str(&text).map_err(|_| "Manifesto da instalação ilegível.".into())
}

struct Busy;
impl Busy {
    fn take() -> Result<Self, String> {
        if busy.swap(true, Ordering::SeqCst) {
            return Err("Outra operação de componente está em andamento.".into());
        }
        cancel_requested.store(false, Ordering::SeqCst);
        Ok(Busy)
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        busy.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize, Clone)]
struct Progress<'a> {
    id: &'a str,
    version: &'a str,
    stage: &'a str,
    done: u64,
    total: u64,
}

fn emit(app: Option<&AppHandle>, id: &str, version: &str, stage: &str, done: u64, total: u64) {
    if let Some(app) = app {
        let _ = app.emit(
            "component-progress",
            Progress {
                id,
                version,
                stage,
                done,
                total,
            },
        );
    }
}

fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let url = attempt.url();
        if attempt.previous().len() <= 4
            && url.scheme() == "https"
            && url.port().is_none()
            && matches!(
                url.host_str(),
                Some(
                    "github.com"
                        | "git.larpcity.xyz"
                        | "git.sixmoon.org"
                        | "git.victorybogdy.com"
                        | "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "raw.githubusercontent.com"
                        | "api.nuget.org"
                )
            )
        {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

/// Streams a pinned file to disk while hashing it. `exact` enforces the catalog size,
/// `limit` caps files whose size the catalog does not record.
async fn fetch(
    url: &str,
    target: &Path,
    sha256: &str,
    exact: Option<u64>,
    limit: u64,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .redirect(redirect_policy())
        .user_agent(concat!("h-unit-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "Falha na conexão com a origem autorizada.")?;
    if !response.status().is_success() {
        return Err(format!(
            "A origem respondeu HTTP {}.",
            response.status().as_u16()
        ));
    }
    let expected = exact.or(response.content_length()).unwrap_or(0);
    if exact.is_some_and(|n| response.content_length().is_some_and(|m| m != n))
        || response.content_length().is_some_and(|n| n > limit)
    {
        return Err("Tamanho publicado difere do catálogo. Download cancelado.".into());
    }
    let mut file = fs::File::create_new(target).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut received: u64 = 0;
    let mut reported = u64::MAX;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Download interrompido.")?
    {
        if cancel_requested.load(Ordering::SeqCst) {
            return Err("Download cancelado.".into());
        }
        received += chunk.len() as u64;
        if received > exact.unwrap_or(limit) {
            return Err("O arquivo excedeu o tamanho permitido.".into());
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        let step = if let Some(percent) = (received * 100).checked_div(expected) {
            percent
        } else {
            received >> 20
        };
        if step != reported {
            reported = step;
            progress(received, expected);
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if exact.is_some_and(|n| received != n) || digest != sha256 {
        return Err("SHA-256 diferente do catálogo. O arquivo foi descartado.".into());
    }
    Ok(())
}

async fn download(
    app: Option<&AppHandle>,
    c: &Component,
    r: &Release,
    target: &Path,
) -> Result<(), String> {
    if !r.parts.is_empty() {
        let mut assembled = fs::File::create(target).map_err(|e| e.to_string())?;
        let staging = target.with_extension("split-part");
        let mut combined = 0u64;
        for (index, part) in r.parts.iter().enumerate() {
            let url = format!("{}/releases/download/{}/{}", project(c), r.tag, part.asset);
            if let Err(error) = fetch(
                &url,
                &staging,
                &part.sha256,
                Some(part.bytes),
                part.bytes,
                |done, _| emit(app, &c.id, &r.version, "download", combined + done, r.bytes),
            )
            .await
            {
                let _ = fs::remove_file(&staging);
                let _ = fs::remove_file(target);
                return Err(error);
            }
            let mut file = fs::File::open(&staging).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut assembled).map_err(|e| e.to_string())?;
            combined += part.bytes;
            let _ = fs::remove_file(&staging);
            emit(app, &c.id, &r.version, "download", combined, r.bytes);
            if index + 1 < r.parts.len() {
                assembled.flush().map_err(|e| e.to_string())?;
            }
        }
        assembled.sync_all().map_err(|e| e.to_string())?;
        if combined != r.bytes || hash_file(target)? != r.sha256 {
            let _ = fs::remove_file(target);
            return Err("O ZIP combinado não corresponde ao SHA-256 do catálogo.".into());
        }
        return Ok(());
    }
    fetch(
        &r.url,
        target,
        &r.sha256,
        Some(r.bytes),
        r.bytes,
        |done, total| emit(app, &c.id, &r.version, "download", done, total),
    )
    .await
}

const largest_dependency: u64 = 256 << 20;

/// Downloads the pinned files of one dependency into an installed component version.
pub async fn install_dependency(
    app: Option<&AppHandle>,
    base: &Path,
    c: &Component,
    version: &str,
    d: &Dependency,
) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let install = install_dir(base, &c.id, version);
    if !install.is_dir() {
        return Err("Versão não instalada.".into());
    }
    let folder = if d.folder.is_empty() {
        install.clone()
    } else {
        install.join(&d.folder)
    };
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let downloads = root(base).join(".downloads");
    fs::create_dir_all(&downloads).map_err(|e| e.to_string())?;
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = async {
        if let (Some(url), Some(sha)) = (&d.archive, &d.archive_sha256) {
            let archive = downloads.join(format!("{}.part", new_identifier()));
            let fetched = fetch(
                url,
                &archive,
                sha,
                None,
                largest_dependency,
                |done, total| {
                    emit(
                        app,
                        &c.id,
                        version,
                        &format!("dependency:{}", d.id),
                        done,
                        total,
                    )
                },
            )
            .await;
            if let Err(error) = fetched {
                let _ = fs::remove_file(&archive);
                return Err(error);
            }
            if d.extract_all {
                let staging_dir =
                    folder.with_file_name(format!(".{}-staging-{}", d.id, new_identifier()));
                let extracted = crate::archive::extract_component(
                    &archive,
                    &staging_dir,
                    &crate::archive::ExtractLimits {
                        entries: 10_000,
                        total_bytes: d.unpacked_bytes,
                        file_bytes: largest_dependency,
                    },
                    |done| {
                        emit(
                            app,
                            &c.id,
                            version,
                            &format!("dependency:{}:extract", d.id),
                            done,
                            d.unpacked_bytes,
                        )
                    },
                );
                let _ = fs::remove_file(&archive);
                let records = match extracted {
                    Ok(records) => records,
                    Err(error) => {
                        let _ = fs::remove_dir_all(&staging_dir);
                        return Err(error);
                    }
                };
                for required in &d.files {
                    let Some(record) = records.iter().find(|r| r.path == required.source) else {
                        let _ = fs::remove_dir_all(&staging_dir);
                        return Err(format!(
                            "{} ausente no pacote de {}.",
                            required.source, d.name
                        ));
                    };
                    if record.sha256 != required.sha256 {
                        let _ = fs::remove_dir_all(&staging_dir);
                        return Err(format!("SHA-256 de {} difere do catálogo.", required.name));
                    }
                }
                let backup =
                    folder.with_file_name(format!(".{}-previous-{}", d.id, new_identifier()));
                let had_previous = folder.exists();
                if had_previous {
                    fs::rename(&folder, &backup).map_err(|e| e.to_string())?;
                }
                if let Err(error) = fs::rename(&staging_dir, &folder) {
                    if had_previous {
                        let _ = fs::rename(&backup, &folder);
                    }
                    let _ = fs::remove_dir_all(&staging_dir);
                    return Err(error.to_string());
                }
                if had_previous {
                    let _ = fs::remove_dir_all(&backup);
                }
                return Ok(());
            }
            let opened = (|| -> Result<(), String> {
                let mut zip =
                    zip::ZipArchive::new(fs::File::open(&archive).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                for file in &d.files {
                    let mut entry = zip
                        .by_name(&file.source)
                        .map_err(|_| format!("{} ausente no pacote de {}.", file.source, d.name))?;
                    if entry.size() > largest_dependency {
                        return Err("Arquivo de dependência grande demais.".into());
                    }
                    let mut data = Vec::with_capacity(entry.size() as usize);
                    entry
                        .by_ref()
                        .take(largest_dependency)
                        .read_to_end(&mut data)
                        .map_err(|e| e.to_string())?;
                    let digest: String = Sha256::digest(&data)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    if digest != file.sha256 {
                        return Err(format!("SHA-256 de {} difere do catálogo.", file.name));
                    }
                    let part = folder.join(format!("{}.{}.part", file.name, new_identifier()));
                    fs::write(&part, &data).map_err(|e| e.to_string())?;
                    staged.push((part, folder.join(&file.name)));
                }
                Ok(())
            })();
            let _ = fs::remove_file(&archive);
            opened?;
        } else {
            for file in &d.files {
                let part = folder.join(format!("{}.{}.part", file.name, new_identifier()));
                let fetched = fetch(
                    &file.source,
                    &part,
                    &file.sha256,
                    None,
                    largest_dependency,
                    |done, total| {
                        emit(
                            app,
                            &c.id,
                            version,
                            &format!("dependency:{}", d.id),
                            done,
                            total,
                        )
                    },
                )
                .await;
                if let Err(error) = fetched {
                    let _ = fs::remove_file(&part);
                    return Err(error);
                }
                staged.push((part, folder.join(&file.name)));
            }
        }
        // Publish only after every file of the dependency verified.
        for (part, target) in &staged {
            fs::rename(part, target).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    .await;
    for (part, _) in &staged {
        let _ = fs::remove_file(part);
    }
    result
}

#[derive(Serialize, Clone, Debug)]
pub struct DependencyStatus {
    pub id: String,
    pub required: bool,
    pub installed: bool,
}

/// Presence check by file name; the files were hashed when they were installed.
pub fn dependency_status(
    base: &Path,
    c: &Component,
    version: &str,
    list: &[Dependency],
) -> Vec<DependencyStatus> {
    let install = install_dir(base, &c.id, version);
    c.dependencies
        .iter()
        .map(|id| (id, true))
        .chain(c.optional_dependencies.iter().map(|id| (id, false)))
        .filter_map(|(id, required)| {
            let d = list.iter().find(|d| d.id == *id)?;
            let folder = if d.folder.is_empty() {
                install.clone()
            } else {
                install.join(&d.folder)
            };
            Some(DependencyStatus {
                id: id.clone(),
                required,
                installed: (d.id == "powershell7" && crate::adapters::find_pwsh().is_some())
                    || d.files.iter().all(|f| {
                        let path = folder.join(&f.name);
                        path.is_file()
                            && (d.id != "powershell7"
                                || hash_file(&path).is_ok_and(|hash| hash == f.sha256))
                    }),
            })
        })
        .collect()
}

fn hash_file(path: &Path) -> Result<String, String> {
    crate::studio::file_hash(path)
}

pub fn sha256_bytes(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn sha256_text(text: &str) -> String {
    sha256_bytes(text.as_bytes())
}

/// Unpacks a verified asset into `components/<id>/<version>` and records every file hash.
fn unpack(
    app: Option<&AppHandle>,
    base: &Path,
    c: &Component,
    r: &Release,
    asset: &Path,
) -> Result<Vec<FileRecord>, String> {
    let destination = install_dir(base, &c.id, &r.version);
    if destination.exists() {
        return Err("Esta versão já está instalada.".into());
    }
    let parent = destination.parent().ok_or("Pasta inválida.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = parent.join(format!(".staging-{}", new_identifier()));
    let result = (|| {
        let records = if matches!(r.format.as_str(), "zip" | "zip-split") {
            let limits = ExtractLimits {
                entries: r.entries as usize,
                total_bytes: r.unpacked_bytes,
                file_bytes: r.unpacked_bytes,
            };
            extract_component(asset, &staging, &limits, |done| {
                emit(app, &c.id, &r.version, "extract", done, r.unpacked_bytes)
            })?
        } else {
            fs::create_dir(&staging).map_err(|e| e.to_string())?;
            fs::copy(asset, staging.join(&r.asset)).map_err(|e| e.to_string())?;
            vec![FileRecord {
                path: r.asset.clone(),
                bytes: r.bytes,
                sha256: r.sha256.clone(),
            }]
        };
        let main = staging.join(&r.executable);
        let data = fs::read(&main).map_err(|_| format!("O pacote não contém {}.", r.executable))?;
        if !goblin::pe::PE::parse(&data)
            .is_ok_and(|pe| !pe.is_lib && pe.header.coff_header.machine == 0x8664)
        {
            return Err("O executável principal não é um PE x64 válido.".into());
        }
        fs::write(
            manifest_path(base, &c.id, &r.version),
            serde_json::to_vec(&records).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        fs::rename(&staging, &destination).map_err(|e| e.to_string())?;
        Ok(records)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(manifest_path(base, &c.id, &r.version));
    }
    result
}

fn log(state: &mut RuntimeState, action: &str, id: &str, version: &str) {
    state
        .history
        .insert(0, format!("{} · {action} · {id} · {version}", unix_time()));
    state.history.truncate(kept_history);
}

fn find<'a>(list: &'a [Component], id: &str) -> Result<&'a Component, String> {
    list.iter()
        .find(|c| c.id == id)
        .ok_or_else(|| "Componente fora do catálogo autorizado.".to_string())
}

/// Components the signed catalog dropped (catalog v8). Games bound before that still keep
/// the id, so the interface needs the name to say what left.
const retired_components: &[(&str, &str)] = &[("larp-amd", "Larp AMD"), ("minixs", "MiniXS")];

/// Name to show for a component id, including one that already left the catalog.
pub fn display_name(list: &[Component], id: &str) -> String {
    list.iter()
        .find(|c| c.id == id)
        .map(|c| c.name.as_str())
        .or_else(|| {
            retired_components
                .iter()
                .find(|(retired, _)| *retired == id)
                .map(|(_, name)| *name)
        })
        .unwrap_or(id)
        .to_string()
}

/// "a", "a e b", "a, b e c" (with `last` as the final conjunction).
fn spoken_list(items: &[String], last: &str) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., final_item] => format!("{} {last} {final_item}", rest.join(", ")),
    }
}

/// The files a local import accepts for `c`, grouped by asset name.
fn accepted_files(c: &Component) -> String {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for r in &c.releases {
        match groups.iter_mut().find(|(asset, _)| *asset == r.asset) {
            Some((_, versions)) => versions.push(r.version.clone()),
            None => groups.push((&r.asset, vec![r.version.clone()])),
        }
    }
    let described: Vec<String> = groups
        .into_iter()
        .map(|(asset, versions)| {
            let word = if versions.len() == 1 {
                "da versão"
            } else {
                "das versões"
            };
            format!("o {asset} {word} {}", spoken_list(&versions, "e"))
        })
        .collect();
    spoken_list(&described, "ou")
}

/// Explains why a local file is not an authorized release of `c`: a release of another
/// component, a file of another kind (the project's installer, usually), or a package that
/// differs from every release the catalog keeps.
fn import_mismatch(
    list: &[Component],
    c: &Component,
    path: &Path,
    digest: &str,
    size: u64,
) -> String {
    let elsewhere = list.iter().filter(|o| o.id != c.id).find_map(|o| {
        o.releases
            .iter()
            .find(|r| r.sha256 == digest && r.bytes == size)
            .map(|r| (o, r))
    });
    if let Some((other, r)) = elsewhere {
        return format!(
            "Este arquivo é o {} {}, não o {}. Importe-o na página do {}.",
            other.name, r.version, c.name, other.name
        );
    }
    let accepted = accepted_files(c);
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !c
        .releases
        .iter()
        .any(|r| r.format == extension || (extension == "zip" && r.format == "zip-split"))
    {
        let kind = match extension.as_str() {
            "exe" => "um programa (.exe), como o instalador do projeto,".to_string(),
            "" => "um arquivo sem extensão,".to_string(),
            other => format!("um arquivo .{other},"),
        };
        return format!(
            "Este arquivo é {kind} e não o pacote do {}. O launcher importa só {accepted}. \
             Ou use Instalar, que baixa a versão verificada.",
            c.name
        );
    }
    format!(
        "O arquivo não corresponde a nenhuma versão autorizada do {}. São aceitos, sem nenhuma \
         alteração, {accepted}. Versões mais antigas, pastas extraídas e compactadas de novo e o \
         código-fonte não passam. Use Instalar para baixar a versão verificada.",
        c.name
    )
}

fn release<'a>(c: &'a Component, version: Option<&str>) -> Result<&'a Release, String> {
    match version {
        Some(v) => c.releases.iter().find(|r| r.version == v),
        None => c
            .releases
            .iter()
            .find(|r| r.channel == "stable")
            .or(c.releases.first()),
    }
    .ok_or_else(|| "Versão fora do catálogo.".to_string())
}

pub async fn install(
    app: Option<&AppHandle>,
    state: &StateManager,
    list: &[Component],
    id: &str,
    version: Option<&str>,
    local: Option<&Path>,
) -> Result<(), String> {
    let _guard = Busy::take()?;
    let c = find(list, id)?;
    let base = state.base_directory().to_path_buf();
    let downloads = root(&base).join(".downloads");
    fs::create_dir_all(&downloads).map_err(|e| e.to_string())?;
    let (r, asset, origin) = if let Some(path) = local {
        // Local import is accepted only when the file is byte-identical to a catalog release.
        let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
        let digest = hash_file(path)?;
        let r = c
            .releases
            .iter()
            .find(|r| r.sha256 == digest && r.bytes == size)
            .ok_or_else(|| import_mismatch(list, c, path, &digest, size))?;
        if version.is_some_and(|v| v != r.version) {
            return Err(format!("O arquivo corresponde à versão {}.", r.version));
        }
        (r, path.to_path_buf(), "import")
    } else {
        let r = release(c, version)?;
        let needed = (r.bytes + r.unpacked_bytes) / (1 << 20) + 512;
        if crate::hardware::free_space_mb(&base) < needed {
            return Err(format!(
                "Espaço insuficiente: são necessários cerca de {needed} MB."
            ));
        }
        let target = downloads.join(format!("{}.part", new_identifier()));
        if let Err(error) = download(app, c, r, &target).await {
            let _ = fs::remove_file(&target);
            return Err(error);
        }
        (r, target, "download")
    };
    if state
        .snapshot()
        .runtimes
        .installed
        .iter()
        .any(|i| i.component == c.id && i.version == r.version)
    {
        if origin == "download" {
            let _ = fs::remove_file(&asset);
        }
        return Err("Esta versão já está instalada.".into());
    }
    emit(app, &c.id, &r.version, "verify", 0, 1);
    let unpacked = unpack(app, &base, c, r, &asset);
    if origin == "download" {
        let _ = fs::remove_file(&asset);
    }
    let records = unpacked?;
    let entry = Installed {
        component: c.id.clone(),
        version: r.version.clone(),
        sha256: r.sha256.clone(),
        installed_at: unix_time(),
        files: records.len() as u64,
        bytes: records.iter().map(|f| f.bytes).sum(),
        origin: origin.into(),
    };
    let stored = state.update(|db| {
        let runtimes = &mut db.runtimes;
        runtimes.installed.push(entry.clone());
        runtimes
            .active
            .entry(c.id.clone())
            .or_insert_with(|| r.version.clone());
        log(runtimes, origin, &c.id, &r.version);
        Ok(())
    });
    if stored.is_err() {
        let _ = fs::remove_dir_all(install_dir(&base, &c.id, &r.version));
        let _ = fs::remove_file(manifest_path(&base, &c.id, &r.version));
    }
    emit(app, &c.id, &r.version, "done", 1, 1);
    stored
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Integrity {
    pub component: String,
    pub version: String,
    pub checked: usize,
    pub missing: Vec<String>,
    pub modified: Vec<String>,
    pub settings_changed: Vec<String>,
    pub ok: bool,
}

pub fn verify(base: &Path, c: &Component, version: &str) -> Result<Integrity, String> {
    let directory = install_dir(base, &c.id, version);
    let records = read_manifest(base, &c.id, version)?;
    let mutable = crate::adapters::mutable_files(&c.adapter);
    let mut report = Integrity {
        component: c.id.clone(),
        version: version.into(),
        checked: records.len(),
        ..Default::default()
    };
    for record in &records {
        let path = directory.join(&record.path);
        match fs::metadata(&path) {
            Err(_) => report.missing.push(record.path.clone()),
            Ok(meta) => {
                if meta.len() != record.bytes || hash_file(&path)? != record.sha256 {
                    if mutable.iter().any(|m| record.path.eq_ignore_ascii_case(m)) {
                        report.settings_changed.push(record.path.clone());
                    } else {
                        report.modified.push(record.path.clone());
                    }
                }
            }
        }
    }
    report.ok = report.missing.is_empty() && report.modified.is_empty();
    Ok(report)
}

/// Resolves the executable of the active version and checks it against the install manifest.
pub fn resolve(
    state: &StateManager,
    list: &[Component],
    id: &str,
) -> Result<(Component, PathBuf, PathBuf), String> {
    let c = find(list, id)?.clone();
    let version = state
        .snapshot()
        .runtimes
        .active
        .get(id)
        .cloned()
        .ok_or_else(|| format!("Instale e ative {} em Componentes.", c.name))?;
    let r = c
        .releases
        .iter()
        .find(|r| r.version == version)
        .ok_or("A versão ativa saiu do catálogo. Escolha outra versão em Componentes.")?;
    let base = state.base_directory();
    let directory = install_dir(base, id, &version);
    let main = directory.join(&r.executable);
    let record = read_manifest(base, id, &version)?
        .into_iter()
        .find(|f| f.path.eq_ignore_ascii_case(&r.executable))
        .ok_or("Executável ausente no manifesto.")?;
    if hash_file(&main)? != record.sha256 {
        return Err(format!(
            "{} {version} foi alterado depois da instalação. Verifique ou reinstale em Componentes.",
            c.name
        ));
    }
    Ok((c, main, directory))
}

#[derive(Serialize)]
pub struct Inventory {
    components: Vec<Component>,
    dependencies: Vec<Dependency>,
    dependency_status: BTreeMap<String, Vec<DependencyStatus>>,
    compatibility: Vec<Compatibility>,
    recommended: Option<String>,
    installed: Vec<Installed>,
    active: BTreeMap<String, String>,
    history: Vec<String>,
    busy: bool,
    powershell_available: bool,
    shader_replacements: BTreeMap<String, bool>,
    catalog_version: u32,
    catalog_origin: String,
}

/// Installs every required dependency that is missing from `version`.
async fn ensure_required(
    app: Option<&AppHandle>,
    state: &StateManager,
    c: &Component,
    version: &str,
    list: &[Dependency],
) -> Result<(), String> {
    let base = state.base_directory();
    for status in dependency_status(base, c, version, list) {
        if !status.required || status.installed {
            continue;
        }
        let d = list
            .iter()
            .find(|d| d.id == status.id)
            .ok_or("Dependência fora do catálogo.")?;
        install_dependency(app, base, c, version, d)
            .await
            .map_err(|e| format!("{} {version} instalado, mas {} falhou: {e}", c.name, d.name))?;
        state.update(|db| {
            log(
                &mut db.runtimes,
                "dependency",
                &c.id,
                &format!("{version}+{}", d.id),
            );
            Ok(())
        })?;
    }
    if c.id == "vodka-rdna" {
        sync_vodka_rdna_shaders(app, base, c, version).await?;
    }
    Ok(())
}

/// Confirms the VODKA RDNA shader manifest and every file it lists.
pub fn shader_pack_valid(version_dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(version_dir.join("shader-pack-manifest.json")) else {
        return false;
    };
    let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    if manifest
        .get("tag")
        .and_then(|v| v.as_str())
        .is_none_or(str::is_empty)
        || manifest
            .get("archiveSha256")
            .and_then(|v| v.as_str())
            .is_none_or(|hash| !valid_sha256(hash))
    {
        return false;
    }
    let Some(files) = manifest.get("files").and_then(|v| v.as_object()) else {
        return false;
    };
    let mut has_dxil = false;
    !files.is_empty()
        && files.iter().all(|(name, expected)| {
            let safe_name = !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
            let Some(expected) = expected.as_str() else {
                return false;
            };
            if !safe_name || !valid_sha256(expected) {
                return false;
            }
            has_dxil |= name.to_ascii_lowercase().ends_with(".dxil");
            hash_file(&version_dir.join("shader-replace").join(name))
                .is_ok_and(|actual| actual.eq_ignore_ascii_case(expected))
        })
        && has_dxil
}

fn valid_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn sync_vodka_rdna_shaders(
    app: Option<&AppHandle>,
    base: &Path,
    component: &Component,
    version: &str,
) -> Result<(), String> {
    let directory = install_dir(base, &component.id, version);
    if shader_pack_valid(&directory) {
        return Ok(());
    }
    let script = directory.join("scripts").join("get-runtimes.ps1");
    if !script.is_file() {
        return Err("O script oficial para instalar shaders não está presente nesta versão do VODKA RDNA. Atualize ou reinstale o port.".into());
    }
    let powershell = crate::adapters::find_pwsh()
        .filter(|path| path.is_file())
        .or_else(|| {
            let bundled = directory.join("powershell7").join("pwsh.exe");
            bundled.is_file().then_some(bundled)
        })
        .ok_or("PowerShell 7 não está instalado. Instale a dependência em Componentes e tente novamente.")?;
    emit(app, &component.id, version, "shader-replace", 0, 1);
    let base = directory.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let output = crate::process::run_hidden(
            powershell.to_string_lossy().as_ref(),
            &[
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                script.to_string_lossy().as_ref(),
                "-Destination",
                base.to_string_lossy().as_ref(),
                "-Components",
                "Shaders",
            ],
        )?;
        if !output.success {
            let detail = if output.stderr.is_empty() {
                output.stdout
            } else {
                output.stderr
            };
            return Err(format!(
                "O script oficial de shaders falhou (código {}). {}",
                output.code, detail
            ));
        }
        if !shader_pack_valid(&base) {
            return Err(
                "O script terminou, mas o pacote de shaders não passou na verificação SHA-256."
                    .into(),
            );
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?;
    result?;
    emit(app, &component.id, version, "shader-replace", 1, 1);
    Ok(())
}

pub fn ranking(list: &[Component], hw: &HardwareProfile) -> Vec<Compatibility> {
    let mut ranked: Vec<Compatibility> = list.iter().map(|c| evaluate(c, hw)).collect();
    ranked.sort_by(|a, b| b.score.cmp(&a.score).then(a.component.cmp(&b.component)));
    ranked
}

pub(crate) async fn inventory(state: &StateManager) -> Result<Inventory, String> {
    let catalog = crate::catalog::load(state.base_directory(), false).await?;
    let hardware = state.hardware();
    let compatibility = ranking(&catalog.components, &hardware);
    let runtimes = state.snapshot().runtimes;
    let dependency_status: BTreeMap<String, Vec<DependencyStatus>> = runtimes
        .installed
        .iter()
        .filter_map(|i| {
            let c = catalog.components.iter().find(|c| c.id == i.component)?;
            Some((
                format!("{}@{}", i.component, i.version),
                dependency_status(state.base_directory(), c, &i.version, &catalog.dependencies),
            ))
        })
        .collect();
    let powershell_available = crate::adapters::find_pwsh().is_some()
        || dependency_status
            .values()
            .flatten()
            .any(|status| status.id == "powershell7" && status.installed);
    let shader_replacements = runtimes
        .installed
        .iter()
        .filter(|item| item.component == "vodka-rdna")
        .map(|item| {
            (
                format!("{}@{}", item.component, item.version),
                shader_pack_valid(&install_dir(
                    state.base_directory(),
                    &item.component,
                    &item.version,
                )),
            )
        })
        .collect();
    Ok(Inventory {
        dependencies: catalog.dependencies,
        dependency_status,
        recommended: compatibility
            .first()
            .filter(|c| c.status != "incompatible")
            .map(|c| c.component.clone()),
        compatibility,
        components: catalog.components,
        installed: runtimes.installed,
        active: runtimes.active,
        history: runtimes.history,
        busy: busy.load(Ordering::SeqCst),
        powershell_available,
        shader_replacements,
        catalog_version: catalog.version,
        catalog_origin: catalog.origin,
    })
}

fn switch(state: &StateManager, c: &Component, version: &str, action: &str) -> Result<(), String> {
    if !state
        .snapshot()
        .runtimes
        .installed
        .iter()
        .any(|i| i.component == c.id && i.version == version)
    {
        return Err("Versão não instalada.".into());
    }
    let report = verify(state.base_directory(), c, version)?;
    if !report.ok {
        return Err(format!(
            "A versão {version} está incompleta ou alterada ({} ausentes, {} modificados). Reinstale antes de ativar.",
            report.missing.len(),
            report.modified.len()
        ));
    }
    state.update(|db| {
        db.runtimes.active.insert(c.id.clone(), version.into());
        log(&mut db.runtimes, action, &c.id, version);
        Ok(())
    })
}

/// Version installed before the active one, newest first, used by rollback.
fn previous_version(state: &StateManager, c: &Component) -> Option<String> {
    let snapshot = state.snapshot().runtimes;
    let active = snapshot.active.get(&c.id)?;
    let order: Vec<&str> = c.releases.iter().map(|r| r.version.as_str()).collect();
    let position = |v: &str| order.iter().position(|o| *o == v).unwrap_or(usize::MAX);
    let mut candidates: Vec<&Installed> = snapshot
        .installed
        .iter()
        .filter(|i| i.component == c.id && i.version != *active)
        .collect();
    candidates.sort_by_key(|i| position(&i.version));
    candidates
        .into_iter()
        .find(|i| position(&i.version) > position(active))
        .or_else(|| {
            snapshot
                .installed
                .iter()
                .filter(|i| i.component == c.id && i.version != *active)
                .max_by_key(|i| i.installed_at)
        })
        .map(|i| i.version.clone())
}

fn remove(state: &StateManager, c: &Component, version: &str) -> Result<(), String> {
    let base = state.base_directory();
    let directory = install_dir(base, &c.id, version);
    let trash = directory.with_file_name(format!(".removing-{}", new_identifier()));
    if directory.exists() {
        fs::rename(&directory, &trash)
            .map_err(|e| format!("Não foi possível remover (arquivo em uso?): {e}"))?;
    }
    let result = state.update(|db| {
        let runtimes = &mut db.runtimes;
        runtimes
            .installed
            .retain(|i| !(i.component == c.id && i.version == version));
        if runtimes.active.get(&c.id).is_some_and(|v| v == version) {
            let fallback = runtimes
                .installed
                .iter()
                .filter(|i| i.component == c.id)
                .max_by_key(|i| i.installed_at)
                .map(|i| i.version.clone());
            match fallback {
                Some(v) => runtimes.active.insert(c.id.clone(), v),
                None => runtimes.active.remove(&c.id),
            };
        }
        log(runtimes, "remove", &c.id, version);
        Ok(())
    });
    match result {
        Ok(()) => {
            let _ = fs::remove_dir_all(&trash);
            let _ = fs::remove_file(manifest_path(base, &c.id, version));
            Ok(())
        }
        Err(error) => {
            let _ = fs::rename(&trash, &directory);
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn components(state: State<'_, StateManager>) -> Result<Inventory, String> {
    inventory(&state).await
}

/// Opens the release page of a catalog entry. Only URLs that passed catalog validation
/// (https://github.com/<source>/releases/tag/<tag>) can be opened.
#[tauri::command]
pub async fn open_component_link(
    state: State<'_, StateManager>,
    id: String,
    version: Option<String>,
) -> Result<(), String> {
    let catalog = crate::catalog::load(state.base_directory(), false).await?;
    let c = find(&catalog.components, &id)?;
    let url = match version {
        Some(v) => release(c, Some(&v))?.changelog.clone(),
        None => project(c),
    };
    crate::process::run_hidden("rundll32.exe", &["url.dll,FileProtocolHandler", &url]).map(|_| ())
}

#[tauri::command]
pub async fn component_verify(
    state: State<'_, StateManager>,
    id: String,
    version: String,
) -> Result<Integrity, String> {
    let catalog = crate::catalog::load(state.base_directory(), false).await?;
    let c = find(&catalog.components, &id)?.clone();
    let base = state.base_directory().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || verify(&base, &c, &version))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn component_action(
    app: AppHandle,
    state: State<'_, StateManager>,
    action: String,
    id: String,
    version: Option<String>,
    path: Option<String>,
) -> Result<Inventory, String> {
    if action == "cancel" {
        cancel_requested.store(true, Ordering::SeqCst);
        return inventory(&state).await;
    }
    if state.running().is_some() {
        return Err("Feche o jogo antes de alterar componentes.".into());
    }
    let catalog = crate::catalog::load(state.base_directory(), false).await?;
    let list = catalog.components;
    let dependencies = catalog.dependencies;
    let c = find(&list, &id)?.clone();
    let installed_version = |state: &StateManager, path: Option<&Path>| -> Option<String> {
        let runtimes = state.snapshot().runtimes;
        match (version.as_deref(), path) {
            (Some(v), _) => Some(v.to_string()),
            (None, Some(p)) => {
                let digest = hash_file(p).ok()?;
                c.releases
                    .iter()
                    .find(|r| r.sha256 == digest)
                    .map(|r| r.version.clone())
            }
            (None, None) => runtimes.active.get(&c.id).cloned(),
        }
    };
    match action.as_str() {
        "install" => {
            install(Some(&app), &state, &list, &id, version.as_deref(), None).await?;
            let v = version
                .clone()
                .unwrap_or(release(&c, None)?.version.clone());
            let _guard = Busy::take()?;
            ensure_required(Some(&app), &state, &c, &v, &dependencies).await?;
        }
        "import" => {
            let path = PathBuf::from(path.ok_or("Selecione o arquivo.")?);
            install(
                Some(&app),
                &state,
                &list,
                &id,
                version.as_deref(),
                Some(&path),
            )
            .await?;
            if let Some(v) = installed_version(&state, Some(&path)) {
                let _guard = Busy::take()?;
                ensure_required(Some(&app), &state, &c, &v, &dependencies).await?;
            }
        }
        "dependency" => {
            let dependency_id = path.ok_or("Dependência ausente.")?;
            let v = installed_version(&state, None).ok_or("Versão ausente.")?;
            let d = dependencies
                .iter()
                .find(|d| d.id == dependency_id)
                .filter(|d| {
                    c.dependencies.contains(&d.id) || c.optional_dependencies.contains(&d.id)
                })
                .ok_or("Dependência não prevista para este componente.")?;
            let _guard = Busy::take()?;
            install_dependency(Some(&app), state.base_directory(), &c, &v, d).await?;
            state.update(|db| {
                log(
                    &mut db.runtimes,
                    "dependency",
                    &c.id,
                    &format!("{v}+{}", d.id),
                );
                Ok(())
            })?;
            if c.id == "vodka-rdna" {
                sync_vodka_rdna_shaders(Some(&app), state.base_directory(), &c, &v).await?;
            }
        }
        "repair-shaders" => {
            if c.id != "vodka-rdna" {
                return Err("Esta ação só está disponível para VODKA RDNA.".into());
            }
            let v = installed_version(&state, None).ok_or("Versão ausente.")?;
            let _guard = Busy::take()?;
            ensure_required(Some(&app), &state, &c, &v, &dependencies).await?;
        }
        "update" => {
            let latest = release(&c, None)?.version.clone();
            let installed = state
                .snapshot()
                .runtimes
                .installed
                .iter()
                .any(|i| i.component == id && i.version == latest);
            if !installed {
                install(Some(&app), &state, &list, &id, Some(&latest), None).await?;
            }
            let _guard = Busy::take()?;
            ensure_required(Some(&app), &state, &c, &latest, &dependencies).await?;
            switch(&state, &c, &latest, "update")?;
        }
        "activate" => {
            let _guard = Busy::take()?;
            switch(
                &state,
                &c,
                version.as_deref().ok_or("Versão ausente.")?,
                "activate",
            )?;
        }
        "rollback" => {
            let _guard = Busy::take()?;
            let previous = previous_version(&state, &c)
                .ok_or("Nenhuma outra versão instalada para voltar.")?;
            switch(&state, &c, &previous, "rollback")?;
        }
        "remove" => {
            let _guard = Busy::take()?;
            remove(&state, &c, version.as_deref().ok_or("Versão ausente.")?)?;
        }
        "reveal" => {
            let v = version.ok_or("Versão ausente.")?;
            let directory = install_dir(state.base_directory(), &id, &v);
            if !directory.is_dir() {
                return Err("Versão não instalada.".into());
            }
            std::process::Command::new("explorer.exe")
                .arg(&directory)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        _ => return Err("Ação de componente inválida.".into()),
    }
    inventory(&state).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vodka_rdna_shader_pack_requires_safe_hashed_dxil_files() {
        let base = std::env::temp_dir().join(format!("hunit-shaders-{}", new_identifier()));
        let shader_dir = base.join("shader-replace");
        fs::create_dir_all(&shader_dir).unwrap();
        let contents = b"verified shader";
        fs::write(shader_dir.join("shader.dxil"), contents).unwrap();
        let manifest = serde_json::json!({
            "tag": "v0.7.6",
            "archiveSha256": "a".repeat(64),
            "files": { "shader.dxil": sha256_bytes(contents) }
        });
        fs::write(
            base.join("shader-pack-manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(shader_pack_valid(&base));

        fs::write(shader_dir.join("shader.dxil"), b"changed").unwrap();
        assert!(!shader_pack_valid(&base));

        let unsafe_manifest = serde_json::json!({
            "tag": "v0.7.6",
            "archiveSha256": "a".repeat(64),
            "files": { "../outside.dxil": sha256_bytes(contents) }
        });
        fs::write(
            base.join("shader-pack-manifest.json"),
            serde_json::to_vec(&unsafe_manifest).unwrap(),
        )
        .unwrap();
        assert!(!shader_pack_valid(&base));
        let _ = fs::remove_dir_all(base);
    }

    pub(crate) fn sample() -> Component {
        Component {
            id: "sample".into(),
            name: "Sample".into(),
            developer: "QA".into(),
            source: "owner/repo".into(),
            license: "GPL-3.0-or-later".into(),
            description: "Test".into(),
            adapter: crate::adapters::ids[0].into(),
            based_on: None,
            dependencies: vec![],
            optional_dependencies: vec![],
            vendors: VendorSupport {
                nvidia: "tested".into(),
                amd: "experimental".into(),
                intel: "unverified".into(),
            },
            requirements: Requirements {
                os_build: 19041,
                feature_level: "12_0".into(),
                shader_model: "6.6".into(),
                resource_binding_tier: 3,
                enhanced_barriers: true,
                wave32: true,
                mesh_shaders: "recommended".into(),
                raytracing: "optional".into(),
                avx2: true,
                x86_64_v3: false,
            },
            minimum: Resources::default(),
            recommended: Resources::default(),
            usage: Resources::default(),
            features: vec![],
            known_issues: vec![],
            stability: "stable".into(),
            releases: vec![Release {
                version: "1.0.0".into(),
                tag: "v1.0.0".into(),
                channel: "stable".into(),
                published: "2026-12-01".into(),
                asset: "pkg.zip".into(),
                url: "https://github.com/owner/repo/releases/download/v1.0.0/pkg.zip".into(),
                sha256: "a".repeat(64),
                bytes: 10,
                format: "zip".into(),
                executable: "bin/tool.exe".into(),
                entries: 2,
                unpacked_bytes: 100,
                changelog: "https://github.com/owner/repo/releases/tag/v1.0.0".into(),
                parts: vec![],
            }],
        }
    }

    #[test]
    fn local_import_says_what_the_file_is() {
        let base = std::env::temp_dir().join(format!("hunit-import-{}", new_identifier()));
        fs::create_dir_all(&base).unwrap();
        let state = StateManager::new(base.join("data"));
        let file = |name: &str, bytes: &[u8]| {
            let path = base.join(name);
            fs::write(&path, bytes).unwrap();
            (path, sha256_bytes(bytes), bytes.len() as u64)
        };
        let (zip, zip_digest, zip_bytes) = file("vodka-win64.zip", b"PK vodka 0.7.6");
        let (installer, _, _) = file("VODKA-Setup.exe", b"MZ installer");
        let (old_zip, _, _) = file("vodka-win64 (1).zip", b"PK vodka 0.7.3");

        let mut vodka = sample();
        vodka.id = "vodka".into();
        vodka.name = "VODKA".into();
        vodka.releases[0].version = "0.7.6".into();
        vodka.releases[0].asset = "vodka-win64.zip".into();
        vodka.releases[0].sha256 = zip_digest;
        vodka.releases[0].bytes = zip_bytes;
        for version in ["0.7.5", "0.7.4"] {
            let mut older = vodka.releases[0].clone();
            older.version = version.into();
            older.sha256 = sha256_text(version);
            vodka.releases.push(older);
        }
        let mut rdna = sample();
        rdna.id = "vodka-rdna".into();
        rdna.name = "VODKA RDNA".into();
        rdna.releases[0].version = "1.4.0".into();
        rdna.releases[0].asset = "vodka-rdna-win64.zip".into();
        let list = [vodka, rdna];

        let attempt = |id: &str, path: &Path| {
            tauri::async_runtime::block_on(install(None, &state, &list, id, None, Some(path)))
                .unwrap_err()
        };
        assert_eq!(
            attempt("vodka-rdna", &zip),
            "Este arquivo é o VODKA 0.7.6, não o VODKA RDNA. Importe-o na página do VODKA."
        );
        assert_eq!(
            attempt("vodka", &installer),
            "Este arquivo é um programa (.exe), como o instalador do projeto, e não o pacote do \
             VODKA. O launcher importa só o vodka-win64.zip das versões 0.7.6, 0.7.5 e 0.7.4. \
             Ou use Instalar, que baixa a versão verificada."
        );
        assert_eq!(
            attempt("vodka", &old_zip),
            "O arquivo não corresponde a nenhuma versão autorizada do VODKA. São aceitos, sem \
             nenhuma alteração, o vodka-win64.zip das versões 0.7.6, 0.7.5 e 0.7.4. Versões mais \
             antigas, pastas extraídas e compactadas de novo e o código-fonte não passam. Use \
             Instalar para baixar a versão verificada."
        );
        assert!(state.snapshot().runtimes.installed.is_empty());

        let mut split = list[1].clone();
        let mut next = split.releases[0].clone();
        next.version = "1.4.1-pre.4".into();
        next.asset = "vodka-rdna-pre.zip".into();
        split.releases.insert(0, next);
        assert_eq!(
            accepted_files(&split),
            "o vodka-rdna-pre.zip da versão 1.4.1-pre.4 ou o vodka-rdna-win64.zip da versão 1.4.0"
        );
        assert_eq!(display_name(&list, "larp-amd"), "Larp AMD");
        assert_eq!(display_name(&list, "minixs"), "MiniXS");
        assert_eq!(display_name(&list, "vodka"), "VODKA");
        assert_eq!(display_name(&list, "unknown-port"), "unknown-port");
        drop(state);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn validation_rejects_foreign_origins() {
        let good = sample();
        validate(std::slice::from_ref(&good), &[]).unwrap();
        let mut c = good.clone();
        c.releases[0].url = "https://example.com/pkg.zip".into();
        assert!(validate(&[c], &[]).is_err());
        let mut c = good.clone();
        c.releases[0].executable = "../evil.exe".into();
        assert!(validate(&[c], &[]).is_err());
        let mut c = good.clone();
        c.license = "Proprietary".into();
        assert!(validate(&[c], &[]).is_err());
        let mut c = good.clone();
        c.releases[0].sha256 = "A".repeat(64);
        assert!(validate(&[c], &[]).is_err());
        let mut c = good;
        c.adapter = "unknown".into();
        assert!(validate(&[c], &[]).is_err());
    }

    /// Network test against the real GitHub assets: install two versions of VODKA RDNA with
    /// their required Agility SDK, switch, roll back, detect tampering and remove. Nothing
    /// downloaded is executed.
    #[test]
    #[ignore = "downloads release assets from GitHub and nuget.org"]
    fn real_port_archives() {
        let folder = PathBuf::from(std::env::var_os("HUNIT_PORT_ARCHIVES").unwrap());
        let base = std::env::temp_dir().join(new_identifier());
        fs::create_dir(&base).unwrap();
        let state = StateManager::new(base.clone());
        let catalog = crate::catalog::embedded().unwrap();
        let mut count = 0;
        for c in &catalog.components {
            if !matches!(
                c.adapter.as_str(),
                "larpcity" | "oldwolf" | "sixmoon" | "sixmoon-classic"
            ) {
                continue;
            }
            for r in &c.releases {
                let path = folder.join(&r.asset);
                tauri::async_runtime::block_on(install(
                    None,
                    &state,
                    &catalog.components,
                    &c.id,
                    Some(&r.version),
                    Some(&path),
                ))
                .unwrap_or_else(|e| panic!("{}: {e}", r.asset));
                assert!(verify(&base, c, &r.version).unwrap().ok);
                println!("verified {}", r.asset);
                count += 1;
            }
        }
        fs::remove_dir_all(base).unwrap();
        assert!(count >= 6);
    }

    #[test]
    #[ignore = "network and temporary install"]
    fn real_component_install() {
        let base = std::env::temp_dir().join(format!("hunit-components-{}", new_identifier()));
        fs::create_dir_all(&base).unwrap();
        let state = StateManager::new(base.clone());
        let catalog = crate::catalog::embedded().unwrap();
        let c = find(&catalog.components, "vodka-rdna").unwrap().clone();
        let stable: Vec<&Release> = c
            .releases
            .iter()
            .filter(|r| r.channel == "stable")
            .collect();
        let (newer, older) = (stable[0].version.clone(), stable[1].version.clone());
        tauri::async_runtime::block_on(async {
            for version in [&older, &newer] {
                install(
                    None,
                    &state,
                    &catalog.components,
                    &c.id,
                    Some(version),
                    None,
                )
                .await
                .unwrap();
                ensure_required(None, &state, &c, version, &catalog.dependencies)
                    .await
                    .unwrap();
            }
            let fsr = catalog.dependencies.iter().find(|d| d.id == "fsr").unwrap();
            install_dependency(None, &base, &c, &newer, fsr)
                .await
                .unwrap();
        });
        assert_eq!(
            state.snapshot().runtimes.active[&c.id],
            older,
            "first install stays active"
        );
        switch(&state, &c, &newer, "activate").unwrap();
        let status = dependency_status(&base, &c, &newer, &catalog.dependencies);
        assert!(status
            .iter()
            .all(|d| d.installed || d.id != "d3d12-agility" && d.id != "fsr"));
        assert!(install_dir(&base, &c.id, &newer)
            .join("D3D12/D3D12Core.dll")
            .is_file());
        assert!(verify(&base, &c, &newer).unwrap().ok);
        let (_, exe, _) = resolve(&state, &catalog.components, &c.id).unwrap();
        assert!(exe.ends_with("vodka.exe"));

        assert_eq!(previous_version(&state, &c), Some(older.clone()));
        switch(&state, &c, &older, "rollback").unwrap();
        assert_eq!(
            StateManager::new(base.clone()).snapshot().runtimes.active[&c.id],
            older
        );

        let readme = install_dir(&base, &c.id, &newer).join("README.md");
        fs::write(&readme, b"tampered").unwrap();
        let report = verify(&base, &c, &newer).unwrap();
        assert_eq!(report.modified, vec!["README.md".to_string()]);
        assert!(
            switch(&state, &c, &newer, "activate").is_err(),
            "tampered version refused"
        );

        remove(&state, &c, &newer).unwrap();
        assert!(!install_dir(&base, &c.id, &newer).exists());
        assert_eq!(state.snapshot().runtimes.installed.len(), 1);
        let history = state.snapshot().runtimes.history;
        assert!(history.iter().any(|h| h.contains("rollback")));
        println!("{}", history.join("\n"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn dependency_sources_are_pinned() {
        assert!(dependency_url_ok(
            "https://api.nuget.org/v3-flatcontainer/x/1/x.1.nupkg"
        ));
        assert!(dependency_url_ok(
            "https://github.com/NVIDIA/DLSS/raw/9981c6350dc58c0ce21f024fd65e31e851c31689/LICENSE.txt"
        ));
        assert!(!dependency_url_ok(
            "https://github.com/NVIDIA/DLSS/raw/main/LICENSE.txt"
        ));
        assert!(!dependency_url_ok("https://example.com/x.dll"));
        assert!(!dependency_url_ok(
            "https://github.com/a/b/raw/9981c6350dc58c0ce21f024fd65e31e851c31689/../x"
        ));
        crate::catalog::embedded().unwrap();
    }

    #[test]
    fn evaluation_uses_measured_capabilities() {
        let mut hw = crate::hardware::probe();
        let Some(gpu) = hw.primary_gpu.as_mut() else {
            return;
        };
        gpu.vendor = GpuVendor::Nvidia;
        gpu.caps.shader_model = Some("6.8".into());
        gpu.caps.feature_level = Some("12_2".into());
        gpu.caps.resource_binding_tier = Some(3);
        gpu.caps.enhanced_barriers = Some(true);
        gpu.caps.wave_lane_min = Some(32);
        gpu.caps.wave_lane_max = Some(32);
        gpu.caps.mesh_shader_tier = Some(1);
        gpu.virtualized = false;
        hw.system.virtual_machine = false;
        hw.cpu.avx2 = true;
        hw.system.os_build = 26100;
        let c = sample();
        assert_eq!(evaluate(&c, &hw).status, "compatible");
        hw.primary_gpu.as_mut().unwrap().caps.shader_model = Some("6.5".into());
        assert_eq!(evaluate(&c, &hw).status, "incompatible");
        hw.primary_gpu.as_mut().unwrap().caps.shader_model = None;
        assert_eq!(evaluate(&c, &hw).status, "unknown");
        hw.primary_gpu.as_mut().unwrap().caps.shader_model = Some("6.6".into());
        hw.primary_gpu.as_mut().unwrap().vendor = GpuVendor::Amd;
        assert_eq!(evaluate(&c, &hw).status, "experimental");
        hw.primary_gpu = None;
        assert_eq!(evaluate(&c, &hw).status, "incompatible");
    }
}
