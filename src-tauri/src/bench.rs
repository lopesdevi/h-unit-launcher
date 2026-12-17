//! Bench: what each session used, second by second, and what the layer logged about its frames
//! and memory. Saved under `bench\` with the session log's name, so the team can see where a
//! machine runs out of processor, card or memory, and exported as one package to send them.

use crate::console;
use crate::crash::Finding;
use crate::hardware::HardwareProfile;
use crate::monitor::PerformanceSample;
use crate::state::StateManager;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::State;

/// Records kept in `bench\`, as many as session logs.
const kept_records: usize = 30;
/// Samples before the timeline keeps every other one: four hours at one a second.
const most_samples: usize = 14_400;
/// Layer events kept per kind; the counts still cover the whole session.
const most_events: usize = 3_000;
/// Error and warning lines copied into a package.
const most_problem_lines: usize = 5_000;
/// Frames the layers log with fewer draws are menus and loading screens
/// (skuza-oss/vodka#3408 compares in-world hitches the same way).
const gameplay_draws: u64 = 1_000;
/// A hitch counts as waiting for list translation from this `thin_wait_ms` on. Reports of late
/// streaming on 6-core processors show 10 to 69 ms on such hitches (skuza-oss/vodka#2342, #3408).
const translator_wait_ms: f32 = 10.0;
/// Variables whose values go into a record; any other profile value is the user's own.
const layer_prefixes: &[&str] = &["LARP_", "VODKA_", "CLANCY_", "MINIXS_", "DXVK_", "VKD3D_"];
const csv_header: &str = "t_s,cpu_pc_pct,cpu_game_pct,gpu_pct,vram_mb,ram_pc_mb,ram_game_mb,fps,cpu_mhz,gpu_mhz,gpu_temp_c,gpu_power_w";

/// The last frame rate PresentMon measured, for the timeline.
static last_fps: Mutex<Option<(u32, f32, Instant)>> = Mutex::new(None);

pub fn note_fps(process_id: u32, fps: f64) {
    if !(fps.is_finite() && fps > 0.0) {
        return;
    }
    if let Ok(mut last) = last_fps.lock() {
        *last = Some((process_id, fps as f32, Instant::now()));
    }
}

fn recent_fps(process_id: u32) -> Option<f32> {
    let (id, fps, at) = (*last_fps.lock().ok()?)?;
    (id == process_id && at.elapsed().as_millis() < 2_500).then_some(fps)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the session started.
    pub t: u32,
    /// The whole PC's processor, percent.
    pub cpu: f32,
    /// The game's process, percent of the whole processor.
    pub cpu_game: Option<f32>,
    pub gpu: Option<f32>,
    /// The card's dedicated memory in use, every process included.
    pub vram_mb: Option<u64>,
    /// The PC's memory in use.
    pub ram_mb: u64,
    pub ram_game_mb: Option<u64>,
    pub fps: Option<f32>,
    pub cpu_mhz: Option<u32>,
    pub gpu_mhz: Option<u32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_power_w: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub samples: Vec<Sample>,
    stride: u32,
    tick: u32,
    started: Option<Instant>,
    pub vram_total_mb: u64,
    pub ram_total_mb: u64,
}

impl Timeline {
    pub fn starting_now() -> Self {
        Self {
            started: Some(Instant::now()),
            ..Self::default()
        }
    }

    pub fn record(&mut self, sample: &PerformanceSample, process_id: u32) {
        let started = *self.started.get_or_insert_with(Instant::now);
        let t = started.elapsed().as_secs().min(u64::from(u32::MAX)) as u32;
        self.push(sample, recent_fps(process_id), t);
    }

    fn push(&mut self, sample: &PerformanceSample, fps: Option<f32>, t: u32) {
        let stride = self.stride.max(1);
        let tick = self.tick;
        self.tick = tick.wrapping_add(1);
        self.vram_total_mb = sample.vram_total_mb;
        self.ram_total_mb = sample.memory_total_mb;
        if !tick.is_multiple_of(stride) {
            return;
        }
        self.samples.push(Sample {
            t,
            cpu: sample.cpu_percent,
            cpu_game: sample.process_cpu_percent,
            gpu: sample.gpu_percent,
            vram_mb: sample.vram_used_mb,
            ram_mb: sample.memory_used_mb,
            ram_game_mb: sample.process_memory_mb,
            fps,
            cpu_mhz: sample.cpu_clock_mhz,
            gpu_mhz: sample.gpu_clock_mhz,
            gpu_temp_c: sample.gpu_temperature_c,
            gpu_power_w: sample.gpu_power_w,
        });
        if self.samples.len() >= most_samples {
            let mut index = 0;
            self.samples.retain(|_| {
                index += 1;
                index % 2 == 1
            });
            self.stride = stride * 2;
        }
    }

    /// Seconds between kept samples.
    pub fn interval_seconds(&self) -> u32 {
        self.stride.max(1)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    pub mean: f32,
    /// The 5th percentile: the slow end of a frame rate.
    pub low: f32,
    pub p95: f32,
    pub max: f32,
    pub samples: u32,
}

fn spread(values: impl Iterator<Item = f32>) -> Option<Spread> {
    let mut values: Vec<f32> = values.filter(|v| v.is_finite()).collect();
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let at = |share: f32| values[((values.len() - 1) as f32 * share).round() as usize];
    Some(Spread {
        mean: values.iter().sum::<f32>() / values.len() as f32,
        low: at(0.05),
        p95: at(0.95),
        max: values[values.len() - 1],
        samples: values.len() as u32,
    })
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub cpu: Option<Spread>,
    pub cpu_game: Option<Spread>,
    pub gpu: Option<Spread>,
    pub vram_mb: Option<Spread>,
    pub ram_mb: Option<Spread>,
    pub ram_game_mb: Option<Spread>,
    pub fps: Option<Spread>,
    /// Share of samples with the whole PC's processor at 95% or more.
    pub cpu_saturated: f32,
    /// Share of samples with the card's memory at 95% of its size or more.
    pub vram_full: f32,
    pub vram_total_mb: u64,
    pub ram_total_mb: u64,
}

impl Summary {
    pub fn of(timeline: &Timeline) -> Self {
        let samples = &timeline.samples;
        let share = |hits: usize| {
            if samples.is_empty() {
                0.0
            } else {
                hits as f32 / samples.len() as f32
            }
        };
        let vram_total = timeline.vram_total_mb;
        Self {
            cpu: spread(samples.iter().map(|s| s.cpu)),
            cpu_game: spread(samples.iter().filter_map(|s| s.cpu_game)),
            gpu: spread(samples.iter().filter_map(|s| s.gpu)),
            vram_mb: spread(samples.iter().filter_map(|s| s.vram_mb.map(|v| v as f32))),
            ram_mb: spread(samples.iter().map(|s| s.ram_mb as f32)),
            ram_game_mb: spread(
                samples
                    .iter()
                    .filter_map(|s| s.ram_game_mb.map(|v| v as f32)),
            ),
            fps: spread(samples.iter().filter_map(|s| s.fps)),
            cpu_saturated: share(samples.iter().filter(|s| s.cpu >= 95.0).count()),
            vram_full: if vram_total == 0 {
                0.0
            } else {
                share(
                    samples
                        .iter()
                        .filter(|s| s.vram_mb.is_some_and(|v| v * 100 >= vram_total * 95))
                        .count(),
                )
            },
            vram_total_mb: vram_total,
            ram_total_mb: timeline.ram_total_mb,
        }
    }
}

/// `hitch: frame interval exceeded threshold` of the larp-based layers.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Hitch {
    /// Milliseconds since the session started.
    pub at_ms: u64,
    pub dt_ms: f32,
    pub thin_wait_ms: Option<f32>,
    pub prep_ms: Option<f32>,
    pub gpu_wait_ms: Option<f32>,
    pub pso_wait_ms: Option<f32>,
    pub draws: Option<u64>,
}

impl Hitch {
    fn in_world(&self) -> bool {
        self.draws.is_none_or(|draws| draws >= gameplay_draws)
    }

    fn translating(&self) -> bool {
        self.thin_wait_ms
            .is_some_and(|wait| wait >= translator_wait_ms)
    }

    /// The frame waited for a pipeline compile. The translator threads compile what their
    /// lists need, so these frames also show a translator wait: that wait is the compile,
    /// not processor contention.
    fn compiling(&self) -> bool {
        self.pso_wait_ms.is_some_and(|wait| wait > 0.0)
    }
}

/// `pipelines: graphics preload admission changed tier=N paused=true floor_mb=N
/// headroom_mb=Some((commit, physical))`: the layer stops precompiling pipelines in the
/// background while Windows has less free memory than the floor.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PreloadPause {
    pub from_ms: u64,
    /// `None` while the layer had not resumed when the session ended.
    pub to_ms: Option<u64>,
    /// Free memory the layer asked for when it paused.
    pub floor_mb: Option<u64>,
    /// Lowest free physical memory it saw during the pause.
    pub free_mb: Option<u64>,
}

impl PreloadPause {
    fn length_ms(&self, end_ms: u64) -> u64 {
        self.to_ms.unwrap_or(end_ms).saturating_sub(self.from_ms)
    }
}

/// `host pipeline workers: low Windows memory headroom, throttling bulk compile
/// avail_phys_mb=N workers=N`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CompileThrottle {
    pub at_ms: u64,
    pub free_mb: Option<u64>,
    pub workers: Option<u64>,
}

/// `card memory summary` of the larp-based layers (LarpCity PR #5691).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CardMemory {
    pub at_ms: u64,
    pub card_mb: Option<u64>,
    pub budget_mb: Option<u64>,
    pub target_mb: Option<u64>,
    pub over_target_samples: u64,
    pub at_budget_samples: u64,
    pub window_refused: u64,
    pub level: u64,
    pub pc_ram_free_mb: Option<u64>,
    pub pc_commit_free_mb: Option<u64>,
}

impl CardMemory {
    /// Over the target, at the budget, refusing textures, or a streaming pressure level of 2
    /// or more: texture eviction under memory pressure (skuza-oss/vodka#3151).
    fn pressured(&self) -> bool {
        self.over_target_samples > 0
            || self.at_budget_samples > 0
            || self.window_refused > 0
            || self.level >= 2
    }
}

/// `times between presents over N frames: ... median M, 95th percentile P, ... longest L`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Pacing {
    pub at_ms: u64,
    pub frames: u32,
    pub median_ms: f32,
    pub p95_ms: f32,
    pub longest_ms: f32,
}

/// What a larp-based layer logged about frames and memory during a session.
/// Fields added after 0.6.5 default when an older record is read.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct LayerLog {
    pub hitches: Vec<Hitch>,
    pub hitch_count: u32,
    pub world_hitch_count: u32,
    /// Gameplay hitches waiting on the list translator threads without a pipeline compile:
    /// processor contention. (Records from 0.6.5 also counted compiles here.)
    pub translator_hitch_count: u32,
    /// Gameplay hitches waiting on a pipeline compile.
    pub compile_hitch_count: u32,
    /// Their frame times added up.
    pub compile_hitch_ms: f64,
    /// Of those, the ones that came while the pipeline preload was paused.
    pub compile_hitch_paused: u32,
    /// `pipeline: stall on draw/dispatch ms=N`: a draw waited for its pipeline to compile.
    pub shader_stalls: u32,
    pub shader_stall_longest_ms: u64,
    pub preload_pauses: Vec<PreloadPause>,
    /// Lowest and highest `floor_mb` of the preload tiers (2048 and 4096 on VODKA 0.7.6).
    pub preload_floor_low_mb: Option<u64>,
    pub preload_floor_high_mb: Option<u64>,
    pub compile_throttle: Option<CompileThrottle>,
    /// Lowest free physical memory any layer line reported.
    pub lowest_free_mb: Option<u64>,
    /// Time of the last layer line, to close a pause still open at the end.
    pub last_ms: u64,
    pub memory: Vec<CardMemory>,
    pub pacing: Vec<Pacing>,
    /// `deferred lists: ... threads=N`: the layer's list translator threads.
    pub translator_threads: Option<u32>,
    /// `performance advisor: configuration estimate config_fit=...`.
    pub config_fit: Option<String>,
    pub errors: u32,
    pub warnings: u32,
}

/// The value of `key=value` in a tracing line.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split_whitespace()
        .find_map(|token| token.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim_end_matches(',').trim_matches('"'))
}

fn float(text: &str, key: &str) -> Option<f32> {
    field(text, key)?
        .parse()
        .ok()
        .filter(|v: &f32| v.is_finite())
}

fn whole(text: &str, key: &str) -> Option<u64> {
    field(text, key)?.parse().ok()
}

/// The number right after `marker`.
fn after(text: &str, marker: &str) -> Option<f32> {
    let rest = &text[text.find(marker)? + marker.len()..];
    let digits: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.parse().ok().filter(|v: &f32| v.is_finite())
}

/// The physical half of `headroom_mb=Some((commit, physical))`.
fn headroom_physical(text: &str) -> Option<u64> {
    let marker = "headroom_mb=Some((";
    let rest = &text[text.find(marker)? + marker.len()..];
    rest.split("))")
        .next()?
        .split(',')
        .nth(1)?
        .trim()
        .parse()
        .ok()
}

impl LayerLog {
    fn preload_paused(&self) -> bool {
        self.preload_pauses
            .last()
            .is_some_and(|p| p.to_ms.is_none())
    }

    fn note_free(&mut self, free_mb: Option<u64>) {
        if let Some(free) = free_mb {
            self.lowest_free_mb = Some(self.lowest_free_mb.map_or(free, |low| low.min(free)));
        }
    }

    /// Total time the preload stayed paused, closing an open pause at the last line.
    pub fn paused_ms(&self) -> u64 {
        self.preload_pauses
            .iter()
            .map(|p| p.length_ms(self.last_ms))
            .sum()
    }

    pub fn read(&mut self, at_ms: u64, level: &str, text: &str) {
        self.last_ms = self.last_ms.max(at_ms);
        match level {
            "error" => self.errors += 1,
            "warn" => self.warnings += 1,
            _ => {}
        }
        if text.contains("hitch: frame interval exceeded threshold") {
            let Some(dt_ms) = float(text, "dt_ms") else {
                return;
            };
            let hitch = Hitch {
                at_ms,
                dt_ms,
                thin_wait_ms: float(text, "thin_wait_ms"),
                prep_ms: float(text, "prep_ms"),
                gpu_wait_ms: float(text, "gpu_wait_ms"),
                pso_wait_ms: float(text, "pso_wait_ms"),
                draws: whole(text, "draws"),
            };
            self.hitch_count += 1;
            if hitch.in_world() {
                self.world_hitch_count += 1;
                if hitch.compiling() {
                    self.compile_hitch_count += 1;
                    self.compile_hitch_ms += f64::from(hitch.dt_ms);
                    if self.preload_paused() {
                        self.compile_hitch_paused += 1;
                    }
                } else if hitch.translating() {
                    self.translator_hitch_count += 1;
                }
            }
            if self.hitches.len() < most_events {
                self.hitches.push(hitch);
            }
        } else if text.contains("pipeline: stall on draw/dispatch") {
            self.shader_stalls += 1;
            if let Some(ms) = whole(text, "ms") {
                self.shader_stall_longest_ms = self.shader_stall_longest_ms.max(ms);
            }
        } else if text.contains("graphics preload admission changed") {
            let free = headroom_physical(text);
            let floor = whole(text, "floor_mb");
            self.note_free(free);
            if let Some(floor) = floor {
                self.preload_floor_low_mb =
                    Some(self.preload_floor_low_mb.map_or(floor, |f| f.min(floor)));
                self.preload_floor_high_mb =
                    Some(self.preload_floor_high_mb.map_or(floor, |f| f.max(floor)));
            }
            let paused = field(text, "paused") == Some("true");
            if self.preload_paused() {
                if let Some(open) = self.preload_pauses.last_mut() {
                    if paused {
                        // A higher tier paused too: same pause, lowest free memory kept.
                        open.free_mb = match (open.free_mb, free) {
                            (Some(a), Some(b)) => Some(a.min(b)),
                            (a, b) => a.or(b),
                        };
                    } else {
                        open.to_ms = Some(at_ms);
                    }
                }
            } else if paused && self.preload_pauses.len() < most_events {
                self.preload_pauses.push(PreloadPause {
                    from_ms: at_ms,
                    to_ms: None,
                    floor_mb: floor,
                    free_mb: free,
                });
            }
        } else if text.contains("low Windows memory headroom") {
            let free = whole(text, "avail_phys_mb");
            self.note_free(free);
            if self.compile_throttle.is_none() {
                self.compile_throttle = Some(CompileThrottle {
                    at_ms,
                    free_mb: free,
                    workers: whole(text, "workers"),
                });
            }
        } else if text.contains("card memory summary") {
            self.note_free(whole(text, "pc_ram_free_mb"));
            if self.memory.len() < most_events {
                self.memory.push(CardMemory {
                    at_ms,
                    card_mb: whole(text, "card_mb"),
                    budget_mb: whole(text, "budget_mb"),
                    target_mb: whole(text, "target_mb"),
                    over_target_samples: whole(text, "over_target_samples").unwrap_or(0),
                    at_budget_samples: whole(text, "at_budget_samples").unwrap_or(0),
                    window_refused: whole(text, "window_refused").unwrap_or(0),
                    level: whole(text, "level").unwrap_or(0),
                    pc_ram_free_mb: whole(text, "pc_ram_free_mb"),
                    pc_commit_free_mb: whole(text, "pc_commit_free_mb"),
                });
            }
        } else if let Some(frames) = after(text, "times between presents over ") {
            let values = (
                after(text, "median "),
                after(text, "95th percentile "),
                after(text, "longest "),
            );
            if let (Some(median_ms), Some(p95_ms), Some(longest_ms)) = values {
                if self.pacing.len() < most_events && median_ms > 0.0 {
                    self.pacing.push(Pacing {
                        at_ms,
                        frames: frames as u32,
                        median_ms,
                        p95_ms,
                        longest_ms,
                    });
                }
            }
        } else if text.contains("deferred lists: list calls are written down") {
            self.translator_threads = whole(text, "threads").map(|n| n.min(1024) as u32);
        } else if let Some(fit) = field(text, "config_fit") {
            self.config_fit = Some(fit.chars().take(40).collect());
        }
    }

    /// Reads the runtime's lines of a saved session log.
    pub fn from_log(base: &Path, log: &str) -> Self {
        let mut layer = Self::default();
        let _ = console::each_line(base, log, |line| {
            if matches!(line.source, "stdout" | "stderr") {
                layer.read(line.at_ms, line.level, &line.text);
            }
        });
        layer
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Setting {
    pub name: String,
    /// Kept for the layers' own variables only.
    pub value: Option<String>,
}

impl Setting {
    pub fn from_profile(name: &str, value: &str) -> Self {
        let upper = name.to_ascii_uppercase();
        let shown = layer_prefixes
            .iter()
            .any(|prefix| upper.starts_with(prefix));
        Self {
            name: name.to_string(),
            value: shown.then(|| value.to_string()),
        }
    }
}

pub struct Context<'a> {
    pub adapter: Option<&'a str>,
    pub logical_cores: u32,
    pub environment: &'a [Setting],
}

fn median(mut values: Vec<f32>) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    Some(values[values.len() / 2])
}

/// Session time as m:ss (h:mm:ss past an hour).
fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds % 3600 / 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn whole_gigabytes(megabytes: u64) -> String {
    format!("{:.0} GB", megabytes as f64 / 1024.0)
}

/// Most compile hitches came while the layer had stopped precompiling for lack of free
/// memory: the shaders were compiled at the moment the game needed them.
fn shader_compile_finding(layer: &LayerLog, summary: &Summary) -> Option<Finding> {
    let (compiles, paused) = (layer.compile_hitch_count, layer.compile_hitch_paused);
    if compiles < 5 || paused * 2 < compiles || layer.preload_pauses.is_empty() {
        return None;
    }
    let throttle = layer
        .compile_throttle
        .as_ref()
        .and_then(|t| t.workers)
        .map(|w| format!(" e reduziu a compilação em segundo plano para {w} threads"))
        .unwrap_or_default();
    let cause = format!(
        "Com pouca memória livre no Windows, a camada pausou a pré-compilação de shaders{throttle}. Os shaders que o jogo pede passam a ser compilados na hora em que aparecem, e o quadro espera: em {compiles} travadas durante o jogo ({paused} delas com a pré-compilação pausada), o jogo parou para compilar, somando {:.1} s travado.",
        layer.compile_hitch_ms / 1000.0
    );
    let mut evidence = Vec::new();
    let total = layer.paused_ms();
    if let Some(longest) = layer
        .preload_pauses
        .iter()
        .max_by_key(|p| p.length_ms(layer.last_ms))
    {
        let until = longest
            .to_ms
            .map(clock)
            .unwrap_or_else(|| "o fim da sessão".to_string());
        let times = if layer.preload_pauses.len() > 1 {
            format!(
                " ({} vezes, {} no total)",
                layer.preload_pauses.len(),
                minutes(total / 1000)
            )
        } else {
            String::new()
        };
        let free = match (longest.free_mb, longest.floor_mb) {
            (Some(free), Some(floor)) => {
                format!(": o Windows tinha {free} MB livres e a camada pede pelo menos {floor} MB")
            }
            (Some(free), None) => format!(": o Windows tinha {free} MB livres"),
            _ => String::new(),
        };
        evidence.push(format!(
            "Pré-compilação pausada por {}, de {} a {until}{times}{free}.",
            minutes(longest.length_ms(layer.last_ms) / 1000),
            clock(longest.from_ms)
        ));
    }
    if let Some(t) = &layer.compile_throttle {
        if let (Some(workers), Some(free)) = (t.workers, t.free_mb) {
            evidence.push(format!(
                "Compilação em segundo plano reduzida para {workers} threads em {}, com {free} MB livres.",
                clock(t.at_ms)
            ));
        }
    }
    if let Some(worst) = layer
        .hitches
        .iter()
        .filter(|h| h.in_world() && h.compiling())
        // The first of equally long frames, the easiest to find on the timeline.
        .reduce(|worst, h| if h.dt_ms > worst.dt_ms { h } else { worst })
    {
        evidence.push(format!(
            "Pior: quadro de {:.0} ms esperando a compilação de shader, em {}.",
            worst.dt_ms,
            clock(worst.at_ms)
        ));
    }
    if layer.shader_stalls > 0 {
        evidence.push(format!(
            "{} compilações no meio do desenho; a mais longa levou {} ms.",
            layer.shader_stalls, layer.shader_stall_longest_ms
        ));
    }
    if let (Some(ram), true) = (summary.ram_mb, summary.ram_total_mb > 0) {
        evidence.push(format!(
            "RAM do PC em uso: média {} e pico {} de {}.",
            gigabytes(ram.mean),
            gigabytes(ram.max),
            gigabytes(summary.ram_total_mb as f32)
        ));
    }
    if let Some(free) = layer.lowest_free_mb {
        evidence.push(format!(
            "Menor RAM livre registrada pela camada: {free} MB."
        ));
    }

    let mut fixes = vec![match (layer.preload_floor_low_mb, layer.preload_floor_high_mb) {
        (Some(low), Some(high)) => format!(
            "Antes de jogar, feche navegador, Discord, outros launchers e overlays. Deixe pelo menos {} livres com o jogo aberto: abaixo de {} a camada pausa a pré-compilação de shaders.",
            whole_gigabytes(high.max(low * 2)),
            whole_gigabytes(low)
        ),
        _ => "Antes de jogar, feche navegador, Discord, outros launchers e overlays, para sobrar memória livre com o jogo aberto.".to_string(),
    }];
    if summary.ram_total_mb > 0 && summary.ram_total_mb <= 16_896 {
        fixes.push(format!(
            "Com {} de RAM, o jogo e o Windows encostam no limite. O upgrade que mais ajuda é ir para 32 GB.",
            gigabytes(summary.ram_total_mb as f32)
        ));
    }
    fixes.push(
        "Rode outra sessão depois de liberar memória e compare no Bench: com a RAM livre acima do piso, a pré-compilação não pausa."
            .to_string(),
    );
    Some(Finding {
        id: "ram-shader-compile",
        severity: "warn",
        title: "RAM no limite: os shaders passam a ser compilados durante o jogo".to_string(),
        cause,
        fixes,
        evidence,
        source: "Log da camada (graphics preload admission, stall on draw/dispatch)",
    })
}

/// Where the session ran out of memory, processor or card memory, from the layer's own log.
pub fn findings(layer: &LayerLog, summary: &Summary, context: &Context) -> Vec<Finding> {
    let mut found = Vec::new();
    found.extend(shader_compile_finding(layer, summary));
    let pressured: Vec<&CardMemory> = layer.memory.iter().filter(|m| m.pressured()).collect();
    let (world, translating) = (layer.world_hitch_count, layer.translator_hitch_count);

    if translating >= 5 && translating * 4 >= world {
        let waiting: Vec<&Hitch> = layer
            .hitches
            .iter()
            .filter(|h| h.in_world() && h.translating() && !h.compiling())
            .collect();
        let wait = median(waiting.iter().filter_map(|h| h.thin_wait_ms).collect());
        let threads = layer
            .translator_threads
            .map(|n| format!(" ({n} nesta sessão)"))
            .unwrap_or_default();
        let processor = if context.logical_cores > 0 {
            format!("Neste processador de {} threads", context.logical_cores)
        } else {
            "Neste processador".to_string()
        };
        let cause = format!(
            "Em {translating} de {world} travadas durante o jogo, a camada esperou as threads que traduzem as listas de comandos da placa de vídeo. {processor}, essas threads{threads} disputam o processador com o carregamento do mapa, que chega atrasado: chão, ruas e objetos aparecem tarde ou somem por um instante, e o jogo trava enquanto alcança."
        );
        let mut evidence = vec![format!(
            "{translating} de {world} travadas em jogo com thin_wait_ms de {translator_wait_ms:.0} ms ou mais, sem compilação de shader{}.",
            wait.map(|w| format!("; mediana {w:.1} ms")).unwrap_or_default()
        )];
        // The frame that waited longest on the translator shows the contention best; the
        // longest frame overall may have stalled on something else.
        let wait_of = |h: &Hitch| h.thin_wait_ms.unwrap_or(0.0);
        if let Some(worst) =
            waiting
                .iter()
                .copied()
                .reduce(|top, h| if wait_of(h) > wait_of(top) { h } else { top })
        {
            evidence.push(format!(
                "Maior espera: quadro de {:.0} ms com {:.0} ms de espera pela tradução{}.",
                worst.dt_ms,
                worst.thin_wait_ms.unwrap_or(0.0),
                worst
                    .draws
                    .map(|d| format!(", {d} draws"))
                    .unwrap_or_default()
            ));
        }
        if let Some(cpu) = summary.cpu {
            evidence.push(format!(
                "Processador do PC em 95% ou mais em {:.0}% das amostras (média {:.0}%).",
                summary.cpu_saturated * 100.0,
                cpu.mean
            ));
        }
        if !layer.memory.is_empty() && pressured.is_empty() {
            evidence.push(
                "Resumos de memória da camada sem pressão de VRAM: a memória de vídeo não explica as travadas.".to_string(),
            );
        }
        let mut fixes = Vec::new();
        if matches!(context.adapter, Some("vodka" | "vodka-rdna")) {
            let thin = context
                .environment
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case("LARP_THIN_THREADS"));
            match thin {
                None => {
                    fixes.push("No perfil do jogo (Biblioteca > Jogos > Perfis), em Variáveis de ambiente, adicione LARP_THIN_THREADS com valor 2. A camada passa a usar menos threads de tradução e sobra processador para o carregamento do mapa.".to_string());
                    fixes.push("Se continuar, troque por LARP_DEFER_LISTS com valor 0: a tradução volta para as threads do próprio jogo. Custa alguns FPS, mas o mapa para de chegar atrasado.".to_string());
                }
                Some(setting) => fixes.push(format!(
                    "Com LARP_THIN_THREADS={} as esperas continuaram: troque por LARP_DEFER_LISTS com valor 0. A tradução volta para as threads do próprio jogo; custa alguns FPS, mas o mapa para de chegar atrasado.",
                    setting.value.as_deref().unwrap_or("?")
                )),
            }
        } else {
            fixes.push("Veja na documentação da camada como reduzir as threads de tradução de listas (no VODKA são LARP_THIN_THREADS e LARP_DEFER_LISTS).".to_string());
        }
        fixes.push("Feche programas em segundo plano: com o processador no limite, qualquer processo a mais tira tempo do carregamento do mapa.".to_string());
        found.push(Finding {
            id: "cpu-list-translation",
            severity: "warn",
            title: "Processador no limite: a tradução de listas disputa com o carregamento do mapa"
                .to_string(),
            cause,
            fixes,
            evidence,
            source: "VODKA · issues #1896 e #2342 (processadores de 6 núcleos)",
        });
    }

    if pressured.len() >= 2 {
        let mut evidence = Vec::new();
        if let Some(worst) = pressured.iter().max_by_key(|m| m.card_mb.unwrap_or(0)) {
            if let (Some(card), Some(budget)) = (worst.card_mb, worst.budget_mb) {
                evidence.push(format!(
                    "Pior resumo: {card} MB em uso para um orçamento de {budget} MB{}; amostras acima do alvo {}, no orçamento {}, nível de pressão {}.",
                    worst.target_mb.map(|t| format!(" (alvo {t} MB)")).unwrap_or_default(),
                    worst.over_target_samples,
                    worst.at_budget_samples,
                    worst.level
                ));
            }
        }
        if let Some(free) = layer.memory.iter().filter_map(|m| m.pc_ram_free_mb).min() {
            evidence.push(format!("RAM livre do PC no pior momento: {free} MB."));
        }
        found.push(Finding {
            id: "vram-pressure",
            severity: "warn",
            title: "Memória de vídeo no limite".to_string(),
            cause: format!(
                "Em {} de {} resumos de memória, a camada registrou a placa acima do alvo, no orçamento ou recusando texturas. Com a VRAM cheia, a camada descarta texturas e o Windows passa parte da memória da placa para a RAM, o que traz travadas e texturas borradas.",
                pressured.len(),
                layer.memory.len()
            ),
            fixes: vec![
                "Em Configurações gráficas, abaixe as texturas um nível.".to_string(),
                "Use o perfil de memória Series S.".to_string(),
                "Feche programas que usam a placa de vídeo (navegador, Wallpaper Engine, gravação de tela).".to_string(),
            ],
            evidence,
            source: "Log da camada (card memory summary)",
        });
    }
    found
}

/// A finding as stored in a record.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    pub severity: String,
    pub title: String,
    pub cause: String,
    pub fixes: Vec<String>,
    pub evidence: Vec<String>,
    pub source: String,
}

impl From<&Finding> for Note {
    fn from(f: &Finding) -> Self {
        Self {
            id: f.id.to_string(),
            severity: f.severity.to_string(),
            title: f.title.clone(),
            cause: f.cause.clone(),
            fixes: f.fixes.clone(),
            evidence: f.evidence.clone(),
            source: f.source.to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub cpu: String,
    pub logical_cores: u32,
    pub physical_cores: u32,
    pub ram_mb: u64,
    /// RAM plus the paging file.
    pub commit_limit_mb: u64,
    pub gpu: Option<String>,
    pub vram_mb: u64,
    pub dxgi_budget_mb: Option<u64>,
    pub driver: Option<String>,
    pub windows: String,
    pub windows_build: u32,
    pub laptop: bool,
    pub display: String,
}

impl Machine {
    pub fn of(hardware: &HardwareProfile) -> Self {
        let gpu = hardware.primary_gpu.as_ref();
        Self {
            cpu: hardware.cpu.name.clone(),
            logical_cores: hardware.cpu.logical_cores,
            physical_cores: hardware.cpu.physical_cores,
            ram_mb: hardware.memory.total_mb,
            commit_limit_mb: hardware.memory.commit_limit_mb,
            gpu: gpu.map(|g| g.name.clone()),
            vram_mb: gpu.map_or(0, |g| g.vram_mb),
            dxgi_budget_mb: gpu.and_then(|g| g.dxgi_budget_mb),
            driver: gpu.map(|g| g.driver_version.clone()),
            windows: hardware.system.os_name.clone(),
            windows_build: hardware.system.os_build,
            laptop: hardware.system.laptop,
            display: format!(
                "{}x{} {} Hz",
                hardware.display.width, hardware.display.height, hardware.display.refresh_hz
            ),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Record {
    pub format: u32,
    /// The session log's name without `.log`.
    pub name: String,
    pub log: String,
    pub launcher_version: String,
    pub entry_id: String,
    pub game_name: String,
    pub profile_name: String,
    /// The layer and version that ran the title, e.g. `VODKA 0.7.6`.
    pub runtime: Option<String>,
    pub adapter: Option<String>,
    pub started_at: u64,
    pub duration_seconds: u64,
    pub exit_code: i64,
    pub exit_title: String,
    pub crashed: bool,
    pub forced_stop: bool,
    pub machine: Machine,
    pub environment: Vec<Setting>,
    pub interval_seconds: u32,
    pub summary: Summary,
    pub layer: LayerLog,
    pub findings: Vec<Note>,
    pub frames: Option<crate::frames::Metrics>,
}

/// A record without its layer events, for the list of sessions.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Brief {
    pub name: String,
    pub game_name: String,
    pub profile_name: String,
    pub runtime: Option<String>,
    pub started_at: u64,
    pub duration_seconds: u64,
    pub exit_code: i64,
    pub exit_title: String,
    pub crashed: bool,
    pub summary: Summary,
    pub findings: Vec<Note>,
    pub layer: Counts,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Counts {
    #[serde(default)]
    pub hitch_count: u32,
    #[serde(default)]
    pub world_hitch_count: u32,
    #[serde(default)]
    pub translator_hitch_count: u32,
    #[serde(default)]
    pub compile_hitch_count: u32,
}

#[derive(Serialize)]
pub struct Detail {
    pub record: Record,
    pub samples: Vec<Sample>,
    pub log_saved: bool,
}

pub fn directory(base: &Path) -> PathBuf {
    base.join("bench")
}

/// The record name of a session log.
pub fn name_of(log: &str) -> String {
    log.strip_suffix(".log").unwrap_or(log).to_string()
}

fn path(base: &Path, name: &str, extension: &str) -> Result<PathBuf, String> {
    let valid = !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if !valid {
        return Err("Sessão inválida.".into());
    }
    Ok(directory(base).join(format!("{name}.{extension}")))
}

fn decimal(value: Option<f32>) -> String {
    value.map(|v| format!("{v:.1}")).unwrap_or_default()
}

fn integer<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

pub fn csv(samples: &[Sample]) -> String {
    let mut out = String::with_capacity(samples.len() * 64 + csv_header.len() + 1);
    out.push_str(csv_header);
    out.push('\n');
    for s in samples {
        out.push_str(&format!(
            "{},{:.1},{},{},{},{},{},{},{},{},{},{}\n",
            s.t,
            s.cpu,
            decimal(s.cpu_game),
            decimal(s.gpu),
            integer(s.vram_mb),
            s.ram_mb,
            integer(s.ram_game_mb),
            decimal(s.fps),
            integer(s.cpu_mhz),
            integer(s.gpu_mhz),
            decimal(s.gpu_temp_c),
            decimal(s.gpu_power_w),
        ));
    }
    out
}

fn parse_csv(text: &str) -> Vec<Sample> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            if cells.len() != 12 {
                return None;
            }
            let float = |i: usize| cells[i].parse::<f32>().ok().filter(|v| v.is_finite());
            let whole = |i: usize| cells[i].parse::<u64>().ok();
            Some(Sample {
                t: cells[0].parse().ok()?,
                cpu: float(1)?,
                cpu_game: float(2),
                gpu: float(3),
                vram_mb: whole(4),
                ram_mb: whole(5)?,
                ram_game_mb: whole(6),
                fps: float(7),
                cpu_mhz: cells[8].parse().ok(),
                gpu_mhz: cells[9].parse().ok(),
                gpu_temp_c: float(10),
                gpu_power_w: float(11),
            })
        })
        .collect()
}

fn prune(folder: &Path) {
    let Ok(read) = fs::read_dir(folder) else {
        return;
    };
    let mut records: Vec<PathBuf> = read
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    records.sort();
    while records.len() >= kept_records {
        let oldest = records.remove(0);
        let _ = fs::remove_file(oldest.with_extension("csv"));
        let _ = fs::remove_file(oldest);
    }
}

pub fn save(base: &Path, record: &Record, samples: &[Sample]) -> Result<(), String> {
    let folder = directory(base);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    prune(&folder);
    fs::write(path(base, &record.name, "csv")?, csv(samples)).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    fs::write(path(base, &record.name, "json")?, json).map_err(|e| e.to_string())
}

fn read(base: &Path, name: &str) -> Result<Record, String> {
    let text =
        fs::read(path(base, name, "json")?).map_err(|_| "Sessão não encontrada.".to_string())?;
    serde_json::from_slice(&text).map_err(|e| format!("Registro ilegível: {e}"))
}

pub fn list(base: &Path) -> Vec<Brief> {
    let mut briefs: Vec<Brief> = fs::read_dir(directory(base))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| serde_json::from_slice(&fs::read(p).ok()?).ok())
        .collect();
    briefs.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.name.cmp(&a.name)));
    briefs
}

pub fn load(base: &Path, name: &str) -> Result<Detail, String> {
    let record = read(base, name)?;
    let samples = fs::read_to_string(path(base, name, "csv")?)
        .map(|text| parse_csv(&text))
        .unwrap_or_default();
    let log_saved = console::log_file(base, &record.log).is_ok();
    Ok(Detail {
        record,
        samples,
        log_saved,
    })
}

/// Hides the Windows user name in every text a package carries.
fn scrub(record: &mut Record) {
    let clean = |text: &mut String| *text = console::redact(text);
    clean(&mut record.game_name);
    clean(&mut record.profile_name);
    clean(&mut record.exit_title);
    if let Some(runtime) = record.runtime.as_mut() {
        clean(runtime);
    }
    for setting in &mut record.environment {
        if let Some(value) = setting.value.as_mut() {
            clean(value);
        }
    }
    for note in &mut record.findings {
        clean(&mut note.title);
        clean(&mut note.cause);
        note.fixes.iter_mut().for_each(clean);
        note.evidence.iter_mut().for_each(clean);
    }
}

fn percent(value: f32) -> String {
    format!("{value:.0}%")
}

fn gigabytes(megabytes: f32) -> String {
    format!("{:.1} GB", megabytes / 1024.0)
}

fn minutes(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{} h {:02} min", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{} min {:02} s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds} s")
    }
}

/// The package's `resumo.txt`, also what Copy summary puts on the clipboard.
pub fn summary_text(record: &Record) -> String {
    let mut out = Vec::new();
    let m = &record.machine;
    let s = &record.summary;
    out.push(format!(
        "H-Unit Launcher {} · bench de sessão",
        record.launcher_version
    ));
    out.push(format!(
        "Jogo: {} · Perfil: {} · Camada: {}",
        record.game_name,
        record.profile_name,
        record.runtime.as_deref().unwrap_or("executável direto")
    ));
    out.push(format!(
        "Início: {} · Duração: {} · Saída: {} (0x{:08X}) {}{}",
        console::utc(record.started_at),
        minutes(record.duration_seconds),
        record.exit_code,
        record.exit_code as u32,
        record.exit_title,
        if record.forced_stop {
            " · encerrado pelo launcher"
        } else {
            ""
        }
    ));
    out.push(format!(
        "PC: {} ({} núcleos, {} threads) · {} de RAM, {} com paginação · {} {} · driver {} · {} build {} · tela {}",
        m.cpu,
        m.physical_cores,
        m.logical_cores,
        gigabytes(m.ram_mb as f32),
        gigabytes(m.commit_limit_mb as f32),
        m.gpu.as_deref().unwrap_or("GPU não detectada"),
        gigabytes(m.vram_mb as f32),
        m.driver.as_deref().unwrap_or("?"),
        m.windows,
        m.windows_build,
        m.display
    ));
    if !record.environment.is_empty() {
        out.push(format!(
            "Variáveis do perfil: {}",
            record
                .environment
                .iter()
                .map(|v| match &v.value {
                    Some(value) => format!("{}={value}", v.name),
                    None => format!("{} (valor oculto)", v.name),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push(String::new());
    out.push(format!(
        "Consumo, uma amostra a cada {} s (média / 95% / máximo):",
        record.interval_seconds
    ));
    let line = |label: &str, spread: Option<Spread>, show: &dyn Fn(f32) -> String| {
        spread.map(|v| {
            format!(
                "  {label}: {} / {} / {}",
                show(v.mean),
                show(v.p95),
                show(v.max)
            )
        })
    };
    out.extend(line("CPU do PC", s.cpu, &percent));
    if s.cpu.is_some() {
        out.push(format!(
            "    em 95% ou mais durante {:.0}% da sessão",
            s.cpu_saturated * 100.0
        ));
    }
    out.extend(line("CPU do jogo", s.cpu_game, &percent));
    out.extend(line("GPU", s.gpu, &percent));
    out.extend(line("VRAM em uso (placa inteira)", s.vram_mb, &gigabytes));
    if s.vram_mb.is_some() && s.vram_total_mb > 0 {
        out.push(format!(
            "    de {} na placa; 95% ou mais durante {:.0}% da sessão",
            gigabytes(s.vram_total_mb as f32),
            s.vram_full * 100.0
        ));
    }
    out.extend(line("RAM do PC", s.ram_mb, &gigabytes));
    out.extend(line("RAM do jogo", s.ram_game_mb, &gigabytes));
    if let Some(fps) = s.fps {
        out.push(format!(
            "  FPS (PresentMon): média {:.1}, 5% mais lentos {:.1}",
            fps.mean, fps.low
        ));
    }
    let layer = &record.layer;
    if layer.hitch_count > 0 || !layer.memory.is_empty() || !layer.pacing.is_empty() {
        out.push(String::new());
        out.push("Log da camada:".to_string());
        if let Some(frame) = median(layer.pacing.iter().map(|p| p.median_ms).collect()) {
            out.push(format!(
                "  Quadro mediano {frame:.1} ms ({:.0} FPS do jogo) em {} janelas",
                1000.0 / frame,
                layer.pacing.len()
            ));
        }
        out.push(format!(
            "  Travadas registradas: {} · durante o jogo: {} · esperando tradução de listas: {} · esperando compilação de shader: {}",
            layer.hitch_count,
            layer.world_hitch_count,
            layer.translator_hitch_count,
            layer.compile_hitch_count
        ));
        if layer.compile_hitch_count > 0 {
            out.push(format!(
                "    compilando shader: {:.1} s travado; {} com a pré-compilação pausada",
                layer.compile_hitch_ms / 1000.0,
                layer.compile_hitch_paused
            ));
        }
        if layer.shader_stalls > 0 {
            out.push(format!(
                "  Compilações no meio do desenho: {} · a mais longa: {} ms",
                layer.shader_stalls, layer.shader_stall_longest_ms
            ));
        }
        if let Some(first) = layer.preload_pauses.first() {
            out.push(format!(
                "  Pré-compilação de shaders pausada por falta de RAM: {} no total, a partir de {}",
                minutes(layer.paused_ms() / 1000),
                clock(first.from_ms)
            ));
        }
        if let Some(free) = layer.lowest_free_mb {
            out.push(format!(
                "  Menor RAM livre registrada pela camada: {free} MB"
            ));
        }
        if let Some(threads) = layer.translator_threads {
            out.push(format!("  Threads de tradução de listas: {threads}"));
        }
        if let Some(worst) = layer.memory.iter().max_by_key(|m| m.card_mb.unwrap_or(0)) {
            out.push(format!(
                "  Memória da placa no pior resumo: {} de {} MB de orçamento · resumos com pressão: {} de {}",
                integer(worst.card_mb),
                integer(worst.budget_mb),
                layer.memory.iter().filter(|m| m.pressured()).count(),
                layer.memory.len()
            ));
        }
        if let Some(fit) = &layer.config_fit {
            out.push(format!("  Estimativa da camada (config_fit): {fit}"));
        }
        out.push(format!(
            "  Linhas de erro: {} · de aviso: {}",
            layer.errors, layer.warnings
        ));
    }
    out.push(String::new());
    if record.findings.is_empty() {
        out.push("Achados: nenhum caso conhecido nesta sessão.".to_string());
    } else {
        out.push("Achados:".to_string());
        for note in &record.findings {
            out.push(format!("- {} ({})", note.title, note.source));
            for evidence in &note.evidence {
                out.push(format!("    > {evidence}"));
            }
        }
    }
    out.push(String::new());
    out.push("Arquivos do pacote: resumo.txt, consumo.csv (uma linha por amostra), sessao.json (tudo o que foi medido), console.log (saída completa da camada) e erros.txt.".to_string());
    out.join("\n") + "\n"
}

/// One zip with the summary, the timeline, the record and the session log, without the
/// Windows user name.
pub fn export(base: &Path, name: &str, destination: &Path) -> Result<(), String> {
    if !destination
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err("Escolha um arquivo .zip.".into());
    }
    let mut record = read(base, name)?;
    scrub(&mut record);
    let timeline = fs::read_to_string(path(base, name, "csv")?).unwrap_or_else(|_| csv(&[]));
    let failed = |e: &dyn std::fmt::Display| format!("Não foi possível gravar o pacote: {e}");
    let output = File::create(destination).map_err(|e| failed(&e))?;
    let mut zip = zip::ZipWriter::new(output);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("resumo.txt", options)
        .map_err(|e| failed(&e))?;
    zip.write_all(summary_text(&record).as_bytes())
        .map_err(|e| failed(&e))?;
    zip.start_file("consumo.csv", options)
        .map_err(|e| failed(&e))?;
    zip.write_all(timeline.as_bytes()).map_err(|e| failed(&e))?;
    zip.start_file("sessao.json", options)
        .map_err(|e| failed(&e))?;
    serde_json::to_writer_pretty(&mut zip, &record).map_err(|e| failed(&e))?;
    if let Ok(log) = console::log_file(base, &record.log) {
        let file = File::open(&log).map_err(|e| failed(&e))?;
        let mut reader = BufReader::new(file);
        let mut problems = Vec::new();
        let mut buffer = Vec::new();
        zip.start_file("console.log", options)
            .map_err(|e| failed(&e))?;
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&buffer);
            let text = console::redact(text.trim_end_matches(['\r', '\n']));
            zip.write_all(text.as_bytes()).map_err(|e| failed(&e))?;
            zip.write_all(b"\n").map_err(|e| failed(&e))?;
            if problems.len() < most_problem_lines
                && console::parse_file_line(0, &text).is_some_and(|line| {
                    matches!(line.level, "error" | "warn")
                        || matches!(line.source, "crash" | "analysis")
                })
            {
                problems.push(text);
            }
        }
        zip.start_file("erros.txt", options)
            .map_err(|e| failed(&e))?;
        let header = format!(
            "Linhas de erro e aviso da sessão, o relatório de falha e a análise ({} linhas).\n\n",
            problems.len()
        );
        zip.write_all(header.as_bytes()).map_err(|e| failed(&e))?;
        zip.write_all(problems.join("\n").as_bytes())
            .map_err(|e| failed(&e))?;
    }
    zip.finish().map_err(|e| failed(&e))?;
    Ok(())
}

#[tauri::command(async)]
pub fn bench_list(state: State<StateManager>) -> Vec<Brief> {
    list(state.base_directory())
}

#[tauri::command(async)]
pub fn bench_load(state: State<StateManager>, name: String) -> Result<Detail, String> {
    load(state.base_directory(), &name)
}

#[tauri::command(async)]
pub fn bench_summary(state: State<StateManager>, name: String) -> Result<String, String> {
    let mut record = read(state.base_directory(), &name)?;
    scrub(&mut record);
    Ok(summary_text(&record))
}

#[tauri::command(async)]
pub fn bench_export(
    state: State<StateManager>,
    name: String,
    destination: String,
) -> Result<(), String> {
    export(state.base_directory(), &name, Path::new(&destination))
}

#[tauri::command]
pub fn bench_reveal(state: State<StateManager>) -> Result<(), String> {
    let folder = directory(state.base_directory());
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Lines as VODKA 0.7.6 prints them through tracing-subscriber (host.rs hitch line,
    // cardmem.rs summary, list/thin.rs start line, overlay/advisor.rs estimate).
    const hitch_line: &str = "2026-12-16T10:00:01.000000Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=88.4 present_ms=0.2 dlssfg_ms=0.0 prep_ms=31.0 pre_prep_ms=1.1 gpu_wait_ms=3.0 thin_wait_ms=42.5 reflex_ms=0.0 frame_wait_ms=0.0 heapfeed_ms=0.4 pso_wait_ms=0.0 copies_ms=0.3 copies_mb=1.20 copyback_ms=0.0 copyback_mb=0.00 draws=12850 making=0";
    const menu_line: &str = "2026-12-16T10:00:02.000000Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=120.0 thin_wait_ms=60.0 draws=40 making=3";
    const calm_line: &str = "2026-12-16T10:00:03.000000Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=70.0 thin_wait_ms=2.0 draws=9000 making=0";
    const memory_line: &str = "2026-12-16T10:00:30.000000Z  INFO larp_gpu::cardmem: card memory summary pools=Streamed 1600, Textures 2400 ram_mb=13000 committed_mb=20000 pc_ram_free_mb=5318 pc_commit_free_mb=9000 free_in_layer_heaps_mb=548 card_mb=9100 budget_mb=10600 target_mb=10200 budget_samples=30 over_target_samples=0 at_budget_samples=0 min_headroom_mb=1500 window_refused=0 heaps_mb=1 taken_mb=1 kept_mb=64 moved=0 moved_mb=0 dropped=0 no_room=0 pool_mb=2653 pool_budget_mb=3977 refused=0 level=0 pipelines=22149";
    const pressured_line: &str = "INFO larp_gpu::cardmem: card memory summary card_mb=7900 budget_mb=6600 target_mb=6300 over_target_samples=12 at_budget_samples=4 window_refused=3 refused=9 level=2 pc_ram_free_mb=900";
    const threads_line: &str = "INFO larp_gpu::list::thin: deferred lists: list calls are written down and translated by threads of ours (LARP_DEFER_LISTS=1, or auto: as tried) threads=6 early_priority=true largest_first=false priority=normal disable_throttling=false cores=all";
    const pacing_line: &str = "INFO larp_gpu::host: times between presents over 540 frames: shortest 40.1 ms, median 52.6, 95th percentile 81.3, 99th 90.2, longest 105.0; change from one to the next: median 4.0 ms, 95th percentile 20.1, largest 50.3; total interval 29000000 us";
    const fit_line: &str = "INFO larp_gpu::overlay::advisor: performance advisor: configuration estimate config_fit=fits est_gb=6.90 budget_gb=10.98 arch=Ampere features=[rt]";

    fn layer(lines: &[&str]) -> LayerLog {
        let mut layer = LayerLog::default();
        for (i, line) in lines.iter().enumerate() {
            layer.read(i as u64 * 1000, console::level(line), line);
        }
        layer
    }

    fn sample(cpu: f32, vram: u64) -> PerformanceSample {
        PerformanceSample {
            cpu_percent: cpu,
            memory_used_mb: 12_000,
            memory_total_mb: 16_384,
            gpu_percent: Some(74.0),
            vram_used_mb: Some(vram),
            vram_total_mb: 12_288,
            process_cpu_percent: Some(82.0),
            process_memory_mb: Some(4_700),
            ..Default::default()
        }
    }

    #[test]
    fn layer_lines_are_read() {
        let log = layer(&[
            hitch_line,
            menu_line,
            calm_line,
            memory_line,
            threads_line,
            pacing_line,
            fit_line,
        ]);
        assert_eq!(log.hitch_count, 3);
        assert_eq!(log.world_hitch_count, 2, "the 40-draw frame is a menu");
        assert_eq!(log.translator_hitch_count, 1);
        assert_eq!(log.hitches[0].thin_wait_ms, Some(42.5));
        assert_eq!(log.hitches[0].draws, Some(12_850));
        assert_eq!(log.hitches[0].prep_ms, Some(31.0));
        assert_eq!(log.memory[0].card_mb, Some(9_100));
        assert_eq!(log.memory[0].budget_mb, Some(10_600));
        assert_eq!(log.memory[0].pc_ram_free_mb, Some(5_318));
        assert!(!log.memory[0].pressured());
        assert_eq!(log.translator_threads, Some(6));
        assert_eq!(log.pacing[0].frames, 540);
        assert_eq!(log.pacing[0].median_ms, 52.6);
        assert_eq!(
            log.pacing[0].p95_ms, 81.3,
            "the first 95th percentile is the frame times'"
        );
        assert_eq!(log.pacing[0].longest_ms, 105.0);
        assert_eq!(log.config_fit.as_deref(), Some("fits"));
        assert_eq!(log.warnings, 3);
        assert_eq!(field("refused=9 window_refused=3", "refused"), Some("9"));
    }

    #[test]
    fn translator_contention_is_detected_from_hitches() {
        let mut lines = vec![threads_line, memory_line, memory_line];
        lines.extend([hitch_line; 6]);
        lines.extend([calm_line; 10]);
        let log = layer(&lines);
        let mut timeline = Timeline::default();
        for (t, cpu) in [100.0, 100.0, 97.0, 60.0].into_iter().enumerate() {
            timeline.push(&sample(cpu, 9_000), None, t as u32);
        }
        let summary = Summary::of(&timeline);
        assert_eq!(summary.cpu_saturated, 0.75);
        let none = Vec::new();
        let context = Context {
            adapter: Some("vodka"),
            logical_cores: 12,
            environment: &none,
        };
        let found = findings(&log, &summary, &context);
        assert_eq!(found.len(), 1, "{found:?}");
        let f = &found[0];
        assert_eq!(f.id, "cpu-list-translation");
        assert!(f.cause.contains("6 de 16"), "{}", f.cause);
        assert!(f.cause.contains("12 threads") && f.cause.contains("6 nesta sessão"));
        assert!(f.fixes[0].contains("LARP_THIN_THREADS com valor 2"));
        assert!(f.evidence.iter().any(|e| e.contains("75%")));
        assert!(f.evidence.iter().any(|e| e.contains("sem pressão")));

        let set = vec![Setting::from_profile("LARP_THIN_THREADS", "2")];
        let context = Context {
            adapter: Some("vodka"),
            logical_cores: 12,
            environment: &set,
        };
        assert!(
            findings(&log, &summary, &context)[0].fixes[0].contains("LARP_DEFER_LISTS com valor 0")
        );
        let context = Context {
            adapter: Some("clancy"),
            logical_cores: 12,
            environment: &none,
        };
        assert!(findings(&log, &summary, &context)[0].fixes[0].contains("documentação da camada"));

        // Few translation waits among many hitches: something else stalls.
        let mut lines = vec![hitch_line; 5];
        lines.extend([calm_line; 30]);
        let context = Context {
            adapter: Some("vodka"),
            logical_cores: 12,
            environment: &none,
        };
        assert!(findings(&layer(&lines), &summary, &context).is_empty());
    }

    // Lines from a VODKA 0.7.6 session on a Ryzen 5 5500 with 16 GB of RAM (2026-12-16).
    const compile_hitch_line: &str = "2026-12-16T20:44:07.404335Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=4189.5 present_ms=0.7 dlssfg_ms=0.0 prep_ms=34.7 pre_prep_ms=13.1 gpu_wait_ms=0.0 thin_wait_ms=4005.8 reflex_ms=0.0 frame_wait_ms=0.0 heapfeed_ms=0.0 pso_wait_ms=20849.1 copies_ms=0.2 copies_mb=0.29 copyback_ms=0.1 copyback_mb=0.00 draws=4025 making=278";
    const contention_line: &str = "2026-12-16T20:44:09.301540Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=86.0 present_ms=0.6 dlssfg_ms=0.0 prep_ms=6.6 pre_prep_ms=1.0 gpu_wait_ms=0.0 thin_wait_ms=68.1 reflex_ms=22.2 frame_wait_ms=0.0 heapfeed_ms=0.0 pso_wait_ms=0.0 copies_ms=0.1 copies_mb=0.37 copyback_ms=0.0 copyback_mb=0.00 draws=4361 making=278";
    const throttle_line: &str = "2026-12-16T20:43:23.539163Z  WARN larp_gpu::pipeline::make: host pipeline workers: low Windows memory headroom, throttling bulk compile avail_commit_mb=21209 avail_phys_mb=1522 workers=2";
    const paused_line: &str = "2026-12-16T20:43:23.593400Z  INFO larp_gpu::pipeline::make: pipelines: graphics preload admission changed tier=1 paused=true floor_mb=2048 headroom_mb=Some((21207, 1523))";
    const paused_more_line: &str = "2026-12-16T20:43:25.838455Z  INFO larp_gpu::pipeline::make: pipelines: graphics preload admission changed tier=2 paused=true floor_mb=4096 headroom_mb=Some((21358, 1709))";
    const resumed_line: &str = "2026-12-16T20:54:14.646050Z  INFO larp_gpu::pipeline::make: pipelines: graphics preload admission changed tier=1 paused=false floor_mb=2048 headroom_mb=Some((13568, 2616))";
    const stall_line: &str = "2026-12-16T20:43:58.334132Z  INFO larp_gpu::pipeline::make: pipeline: stall on draw/dispatch ms=75 kind=\"bake\" rts=0 made_here=true frame=3132 being_made=0 shaders=[mesh d4111a6e6ea49d91, pixel c0a7fe77b1862e10] key=7e437bddc27121a6a99a7ed887a88426 prior_draw=true tier=1 warmed=true";

    fn timed(lines: &[(u64, &str)]) -> LayerLog {
        let mut layer = LayerLog::default();
        for (at_ms, line) in lines {
            layer.read(*at_ms, console::level(line), line);
        }
        layer
    }

    #[test]
    fn shader_compiles_under_low_ram_are_told_apart() {
        let mut lines = vec![
            (26_130, throttle_line),
            (26_185, paused_line),
            (28_430, paused_more_line),
            (60_925, stall_line),
        ];
        lines.extend((0..6).map(|i| (70_000 + i * 1_000, compile_hitch_line)));
        lines.extend((0..6).map(|i| (80_000 + i * 1_000, contention_line)));
        lines.push((677_249, resumed_line));
        lines.push((700_000, compile_hitch_line));
        lines.push((1_000_000, pacing_line));
        let log = timed(&lines);
        assert_eq!(log.world_hitch_count, 13);
        assert_eq!(log.compile_hitch_count, 7);
        assert_eq!(log.compile_hitch_paused, 6);
        assert_eq!(
            log.translator_hitch_count, 6,
            "the compile frames also wait on the translator, but are not counted as contention"
        );
        assert_eq!(
            log.preload_pauses,
            vec![PreloadPause {
                from_ms: 26_185,
                to_ms: Some(677_249),
                floor_mb: Some(2_048),
                free_mb: Some(1_523),
            }]
        );
        assert_eq!(
            (log.preload_floor_low_mb, log.preload_floor_high_mb),
            (Some(2_048), Some(4_096))
        );
        assert_eq!(log.paused_ms(), 651_064);
        assert_eq!(
            log.compile_throttle,
            Some(CompileThrottle {
                at_ms: 26_130,
                free_mb: Some(1_522),
                workers: Some(2),
            })
        );
        assert_eq!(log.lowest_free_mb, Some(1_522));
        assert_eq!((log.shader_stalls, log.shader_stall_longest_ms), (1, 75));
        assert_eq!(headroom_physical(resumed_line), Some(2_616));

        let mut timeline = Timeline::default();
        for t in 0..4 {
            timeline.push(&sample(98.0, 7_000), None, t);
        }
        let summary = Summary::of(&timeline);
        let none = Vec::new();
        let context = Context {
            adapter: Some("vodka"),
            logical_cores: 12,
            environment: &none,
        };
        let found = findings(&log, &summary, &context);
        let ids: Vec<&str> = found.iter().map(|f| f.id).collect();
        assert_eq!(ids, ["ram-shader-compile", "cpu-list-translation"]);
        let ram = &found[0];
        assert!(
            ram.cause
                .contains("em 7 travadas durante o jogo (6 delas com a pré-compilação pausada)"),
            "{}",
            ram.cause
        );
        assert!(
            ram.cause.contains("para 2 threads") && ram.cause.contains("29.3 s travado"),
            "{}",
            ram.cause
        );
        assert_eq!(
            ram.evidence[0],
            "Pré-compilação pausada por 10 min 51 s, de 0:26 a 11:17: o Windows tinha 1523 MB livres e a camada pede pelo menos 2048 MB."
        );
        assert!(ram
            .evidence
            .iter()
            .any(|e| e == "Pior: quadro de 4190 ms esperando a compilação de shader, em 1:10."));
        assert!(ram
            .evidence
            .iter()
            .any(|e| e == "Menor RAM livre registrada pela camada: 1522 MB."));
        assert!(
            ram.fixes[0].contains("pelo menos 4 GB livres")
                && ram.fixes[0].contains("abaixo de 2 GB"),
            "{}",
            ram.fixes[0]
        );
        assert!(
            ram.fixes[1].contains("32 GB"),
            "16 GB of RAM: {}",
            ram.fixes[1]
        );
        assert!(
            found[1].evidence[0].starts_with("6 de 13 travadas")
                && found[1].evidence[0].contains("sem compilação de shader")
        );
        assert!(
            found[1].evidence[1].contains("quadro de 86 ms"),
            "the worst contention frame is not a compile: {}",
            found[1].evidence[1]
        );

        // Compiles with the preload running: a first visit, not a memory problem.
        let calm: Vec<(u64, &str)> = (0..8).map(|i| (i * 1_000, compile_hitch_line)).collect();
        assert!(shader_compile_finding(&timed(&calm), &summary).is_none());
        // A pause that never ends runs to the last line.
        let open = timed(&[(1_000, paused_line), (31_000, pacing_line)]);
        assert_eq!(open.paused_ms(), 30_000);
        // A record saved by 0.6.5 still reads.
        let old: LayerLog = serde_json::from_str(r#"{"hitches":[],"hitch_count":2,"world_hitch_count":2,"translator_hitch_count":2,"memory":[],"pacing":[],"translator_threads":6,"config_fit":null,"errors":0,"warnings":0}"#).unwrap();
        assert_eq!((old.hitch_count, old.compile_hitch_count), (2, 0));
    }

    /// Re-reads the console.log of an exported bench package with this version's parser:
    /// HUNIT_BENCH_LOG=<console.log> cargo test replay_exported_log -- --ignored --nocapture
    /// The sessao.json beside it supplies the usage summary and the profile. With
    /// HUNIT_BENCH_OUT=<file.json>, also writes the reprocessed layer and findings.
    #[test]
    #[ignore = "reads an exported package"]
    fn replay_exported_log() {
        let path = PathBuf::from(std::env::var("HUNIT_BENCH_LOG").expect("HUNIT_BENCH_LOG"));
        let text = fs::read_to_string(&path).unwrap();
        let mut layer = LayerLog::default();
        for (seq, line) in text.lines().enumerate() {
            if let Some(line) = console::parse_file_line(seq as u64, line) {
                if matches!(line.source, "stdout" | "stderr") {
                    layer.read(line.at_ms, line.level, &line.text);
                }
            }
        }
        // The package's sessao.json carries the usage summary, the layer and the profile.
        let record: Option<Record> = path
            .parent()
            .and_then(|folder| fs::read(folder.join("sessao.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let summary = record
            .as_ref()
            .map(|r| r.summary.clone())
            .unwrap_or_default();
        let environment = record
            .as_ref()
            .map(|r| r.environment.clone())
            .unwrap_or_default();
        let context = Context {
            adapter: record
                .as_ref()
                .and_then(|r| r.adapter.as_deref())
                .or(Some("vodka")),
            logical_cores: record.as_ref().map_or(12, |r| r.machine.logical_cores),
            environment: &environment,
        };
        println!(
            "world {} · compile {} ({:.1} s, {} paused) · translator {} · stalls {} (longest {} ms) · paused {} ms · lowest free {:?} MB",
            layer.world_hitch_count,
            layer.compile_hitch_count,
            layer.compile_hitch_ms / 1000.0,
            layer.compile_hitch_paused,
            layer.translator_hitch_count,
            layer.shader_stalls,
            layer.shader_stall_longest_ms,
            layer.paused_ms(),
            layer.lowest_free_mb
        );
        let found = findings(&layer, &summary, &context);
        if let Ok(out) = std::env::var("HUNIT_BENCH_OUT") {
            let notes: Vec<Note> = found.iter().map(Note::from).collect();
            let json = serde_json::json!({ "layer": layer, "findings": notes });
            fs::write(out, serde_json::to_vec_pretty(&json).unwrap()).unwrap();
        }
        for f in found {
            println!("\n## {} · {}\n{}", f.id, f.title, f.cause);
            for e in &f.evidence {
                println!("  > {e}");
            }
            for x in &f.fixes {
                println!("  - {x}");
            }
        }
    }

    #[test]
    fn card_memory_pressure_is_reported_apart() {
        let log = layer(&[memory_line, pressured_line, pressured_line]);
        let none = Vec::new();
        let context = Context {
            adapter: Some("vodka"),
            logical_cores: 12,
            environment: &none,
        };
        let found = findings(&log, &Summary::default(), &context);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "vram-pressure");
        assert!(found[0].cause.contains("2 de 3"));
        assert!(found[0].evidence[0].contains("7900 MB"));
        assert!(found[0].evidence[1].contains("900 MB"));
    }

    #[test]
    fn profile_values_are_kept_only_for_layer_variables() {
        assert_eq!(
            Setting::from_profile("larp_thin_threads", "2")
                .value
                .as_deref(),
            Some("2")
        );
        assert_eq!(Setting::from_profile("MY_TOKEN", "secret").value, None);
    }

    #[test]
    fn long_sessions_are_thinned_and_csv_round_trips() {
        let mut timeline = Timeline::default();
        for t in 0..(most_samples as u32 + 10) {
            timeline.push(&sample(50.0, 4_000), Some(60.0), t);
        }
        assert!(timeline.samples.len() < most_samples);
        assert_eq!(timeline.interval_seconds(), 2);
        assert_eq!(timeline.samples[1].t, 2);
        let text = csv(&timeline.samples[..3]);
        assert!(text.starts_with(csv_header));
        assert_eq!(parse_csv(&text), timeline.samples[..3].to_vec());
        let spread = spread([10.0, 20.0, 30.0, 40.0].into_iter()).unwrap();
        assert_eq!((spread.mean, spread.max, spread.samples), (25.0, 40.0, 4));
    }

    #[test]
    fn a_session_is_saved_listed_and_exported() {
        let base = std::env::temp_dir().join(crate::library::new_identifier());
        let console = console::ConsoleManager::new();
        let log = console.begin(
            &base,
            "abc",
            "Jogo",
            Some("VODKA 0.7.6".into()),
            1_797_232_415,
        );
        for line in [
            threads_line,
            hitch_line,
            memory_line,
            r"ERROR larp: C:\Users\Maria\AppData\x failed",
        ] {
            console.push("stderr", line);
        }
        console.flush();
        let layer = LayerLog::from_log(&base, &log);
        assert_eq!(layer.hitch_count, 1);
        assert_eq!(layer.translator_threads, Some(6));
        assert_eq!(layer.errors, 1);
        console.finish(0, "Normal", Vec::new(), None);

        let mut timeline = Timeline::default();
        timeline.push(&sample(99.0, 9_000), Some(18.0), 0);
        timeline.push(&sample(100.0, 9_100), Some(19.0), 1);
        let record = Record {
            format: 1,
            name: name_of(&log),
            log: log.clone(),
            launcher_version: "test".into(),
            entry_id: "abc".into(),
            game_name: r"C:\Users\Maria\Jogo".into(),
            profile_name: "Padrão".into(),
            runtime: Some("VODKA 0.7.6".into()),
            adapter: Some("vodka".into()),
            started_at: 1_797_232_415,
            duration_seconds: 125,
            exit_code: 0,
            exit_title: "Normal".into(),
            crashed: false,
            forced_stop: false,
            machine: Machine {
                cpu: "AMD Ryzen 5 5500".into(),
                logical_cores: 12,
                physical_cores: 6,
                ..Default::default()
            },
            environment: vec![
                Setting::from_profile("LARP_THIN_THREADS", "2"),
                Setting::from_profile("TOKEN", "x"),
            ],
            interval_seconds: timeline.interval_seconds(),
            summary: Summary::of(&timeline),
            layer,
            findings: Vec::new(),
            frames: None,
        };
        save(&base, &record, &timeline.samples).unwrap();
        let briefs = list(&base);
        assert_eq!(briefs.len(), 1);
        assert_eq!(briefs[0].layer.hitch_count, 1);
        let detail = load(&base, &record.name).unwrap();
        assert_eq!(detail.samples.len(), 2);
        assert!(detail.log_saved);
        assert!(load(&base, "../launcher").is_err());

        let text = summary_text(&record);
        assert!(text.contains("LARP_THIN_THREADS=2") && text.contains("TOKEN (valor oculto)"));
        assert!(text.contains("Threads de tradução de listas: 6"));

        let zip_path = base.join("pacote.zip");
        assert!(export(&base, &record.name, &base.join("pacote.txt")).is_err());
        export(&base, &record.name, &zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&zip_path).unwrap()).unwrap();
        let mut names: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "console.log",
                "consumo.csv",
                "erros.txt",
                "resumo.txt",
                "sessao.json"
            ]
        );
        let mut content = String::new();
        for name in ["console.log", "erros.txt", "sessao.json", "resumo.txt"] {
            std::io::Read::read_to_string(&mut archive.by_name(name).unwrap(), &mut content)
                .unwrap();
        }
        assert!(!content.contains("Maria"), "user name leaked");
        assert!(content.contains("failed"));
        fs::remove_dir_all(base).unwrap();
    }
}
