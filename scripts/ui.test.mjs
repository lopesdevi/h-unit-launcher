import { readFileSync, existsSync } from "node:fs";
import { test } from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";

class Element {
  constructor(tag) { this.tag = tag; this.nodeType = 1; this.children = []; this.style = {}; }
  setAttribute(k, v) { this[k] = v; }
  addEventListener(k, v) { this[k] = v; }
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
  querySelector() { return null; }
  get firstChild() { return this.children[0]; }
  get text() { return [this.textContent ?? "", ...this.children.map((c) => c.text ?? "")].join(" "); }
}
const document = { createElement: (t) => new Element(t), createTextNode: (text) => ({ text }), createElementNS: (_, t) => new Element(t), getElementById: () => null, documentElement: {} };
const storage = new Map();
const empty_console = { session: null, lines: [], total: 0, findings: [], crash_report: null, live: false };
const window = { __TAURI__: { core: { invoke: async (command) => ({ console_snapshot: empty_console, console_history: [] })[command] }, event: {}, window: { getCurrentWindow: () => ({}) } }, localStorage: { getItem: (k) => storage.get(k) ?? null, setItem: (k, v) => storage.set(k, v) } };
const files = ["src/icons.js", "src/i18n.js", "src/studio.js", "src/components.js", "src/graphics.js", "src/mods.js", "src/shell.js", "src/setup.js", "src/console.js", "src/bench.js"];
const source = files.map((f) => readFileSync(f, "utf8")).join("\n") + "\n" + readFileSync("src/app.js", "utf8").split("start().catch")[0];

function load(language = "pt-BR") {
  storage.set("hunit.language", language);
  const context = vm.createContext({ URL, document, window, queueMicrotask: () => {}, structuredClone, requestAnimationFrame: () => 0 });
  return vm.runInContext(source + "\n;({desk,state,renderers,render_saves,runtime,graphics,setup,tr,console_state,bench})", context);
}

const catalog = JSON.parse(readFileSync("catalog/catalog.json"));
const game = { name: "Local", id: "abc", active_profile: "a", profiles: [{ id: "a", name: "Principal" }], executable: "C:/Games/title/game_scarlett_master.exe", save_directories: [], sessions: [] };

function setup(ui) {
  const { desk, state, runtime } = ui;
  desk.catalog = catalog;
  state.overview = { games: [], running: null, hardware: { gpus: [], memory: { total_mb: 16384 }, display: { refresh_hz: 60, width: 1920, height: 1080 }, system: {}, cpu: {}, primary_gpu: null } };
  state.analysis = { tier: "intermediario", preset: "Balanced", alternative: "Performance", component: "vodka", alternatives: ["larpcity-amd"], console_profile: "series-s", confidence: "medium", target_resolution: "1920x1080", upscaler: "fsr", upscaler_mode: "quality", texture_quality: "high", ray_tracing: "off", frame_generation: "fsr", bottleneck: "balanced", frame_rate_target: 60, reason_codes: ["runtime_compatible"], recommended_tweaks: [], source: "local" };
  runtime.inventory = {
    components: catalog.components, dependencies: catalog.dependencies, dependency_status: {},
    compatibility: catalog.components.map((c, i) => ({ component: c.id, status: i === 0 ? "compatible" : "incompatible", score: 100 - i, gpu: "Test GPU", checks: [{ key: "shader_model", label: "Shader Model", required: "6.6", measured: "6.8", status: "ok" }] })),
    recommended: catalog.components[0].id, installed: [], active: {}, history: [], busy: false, catalog_version: catalog.version, catalog_origin: "Integrado",
  };
  return ui;
}

function read(ui, view) {
  ui.state.view = view;
  const content = ui.renderers[view]();
  return [content].flat(8).filter(Boolean).map((el) => el.text ?? "").join(" ");
}

test("every view renders without a game", () => {
  const ui = setup(load());
  for (const key of Object.keys(ui.renderers)) assert.ok(read(ui, key).length, key);
});

test("components list the catalog with measured compatibility", () => {
  const ui = setup(load());
  const text = read(ui, "builds");
  for (const component of catalog.components) assert.match(text, new RegExp(component.name.replace(/[()]/g, "\\$&")));
  assert.match(text, /Recomendado para este PC/);
  assert.match(text, /Incompatível/);
  assert.match(text, /GPL-3\.0-or-later/);
});

test("mods view exposes curated PortWatch projects and lets the player keep references", () => {
  const ui = setup(load());
  const text = read(ui, "mods");
  for (const name of ["MFG Unlocker", "SafeExit", "Rotating Quicksave & Autosave", "GTA 6 Save to Anything", "HDR LARP"]) assert.ok(text.includes(name), name);
  assert.match(text, /não é instalação universal para ports/);
  assert.match(text, /Abrir catálogo completo do PortWatch/);
  assert.match(text, /não baixa nem injeta mods/);
  assert.match(text, /Adicionar referência/);
});

test("presets library shows presets and memory profiles", () => {
  const ui = setup(load());
  const text = read(ui, "presets");
  for (const preset of catalog.graphics.filter((p) => p.kind === "preset")) assert.ok(text.includes(preset.name), preset.name);
  assert.match(text, /64 GB ou mais/);
  for (const preset of catalog.graphics) assert.ok(existsSync(`src/assets/${preset.art}.webp`), preset.art);
});

test("graphics settings for a bound game", () => {
  const ui = setup(load());
  ui.state.overview.games = [game];
  ui.graphics.game = game.id;
  ui.graphics.view = {
    component: "vodka", adapter: "vodka", profile_id: "a", preset: "Balanced", values: { upscaler: "fsr" }, history: [{ created: 1000, preset: "Balanced", values: { upscaler: "fsr" }, writes: [{ file: "C:/x/settings.ini", backup: "1-settings.ini", sha256_after: "a".repeat(64) }] }],
    groups: [["display", "Imagem e tela"], ["raytracing", "Ray tracing"]],
    parameters: [
      { id: "upscaler", group: "display", label: "Upscaling", options: ["game", "off", "fsr", "dlss", "xess"], range: null, supported: true, untested: false, written_as: ["upscaler"] },
      { id: "rt_sun_shadows", group: "raytracing", label: "Sombras do sol com RT", options: ["game", "low", "medium", "high", "ultra"], range: null, supported: true, untested: true, written_as: ["rt_directional_shadows"] },
      { id: "anti_aliasing", group: "display", label: "Anti-aliasing", options: ["game"], range: null, supported: false, untested: false, written_as: [] },
    ],
    title_id: "7952987A", settings_file: "C:/x/settings.ini", current_settings: { upscaler: "fsr" }, data_dir: "C:/x", runtime_save_dirs: ["C:/x/7952987A/saves", "C:/x/7952987A/storage"], existing_saves: ["C:/old/7952987A"], frame_rates: [20, 30, 40, 60],
    recommended_preset: "Balanced", vram_profile: "8 GB", recommended: { upscaler: "fsr", console_profile: "series-s" },
  };
  const text = read(ui, "graphics");
  assert.match(text, /Aplicar recomendação/);
  assert.match(text, /Balanced\s+· Recomendado/);
  assert.match(text, /Não suportado por este componente: Anti-aliasing/);
  assert.match(text, /7952987A/);
  assert.match(text, /Restaurar a anterior/);
  assert.match(text, /Defina as pastas do componente antes de importar/);
  assert.match(text, /Todos os ajustes/);
  assert.match(text, /Ray tracing/);
  assert.match(text, /Sombras do sol com RT\s+· não testado pelo projeto/);
  assert.match(text, /Recomendado: FSR · grava upscaler/);
  assert.match(text, /Padrão do jogo/);
});

test("graphics view names a bound component that left the catalog", () => {
  const ui = setup(load());
  ui.state.overview.games = [game];
  ui.graphics.game = game.id;
  ui.graphics.view = {
    component: "larp-amd", component_name: "Larp AMD", component_retired: true, adapter: null, profile_id: "a", preset: "", values: {}, history: [],
    groups: [], parameters: [], title_id: "7952987A", settings_file: null, current_settings: {}, data_dir: null, runtime_save_dirs: [], existing_saves: [], frame_rates: [],
    recommended_preset: "Balanced", vram_profile: "8 GB", recommended: {},
  };
  const text = read(ui, "graphics");
  assert.match(text, /Larp AMD · saiu do catálogo/);
  assert.match(text, /Larp AMD saiu do catálogo do launcher, e este jogo não inicia com ele/);
  assert.match(text, /Usar o recomendado/);
  assert.doesNotMatch(text, /Aplicar recomendação/);
  assert.doesNotMatch(text, /Saves do componente/);
  assert.doesNotMatch(text, /Instale e ative este componente/);
});

test("first steps lead from the recommended layer to Play", () => {
  const ui = setup(load());
  const first = catalog.components[0];
  let text = read(ui, "setup");
  assert.match(text, /Camada recomendada para o seu PC/);
  assert.ok(text.includes(`Instalar ${first.name}`), "install button for the recommended layer");
  assert.match(text, /Escolher a pasta do jogo/);
  assert.match(text, /Conclua os passos acima/);
  assert.match(text, /Atualizar as camadas sozinho/);
  assert.match(read(ui, "home"), /Comece em três passos/);
  ui.runtime.inventory.active = { [first.id]: "1.0" };
  ui.state.overview.games = [game];
  ui.setup.view_for = game.id;
  ui.setup.view = { title_id: "7952987A", preset: "", values: {}, recommended_preset: "Balanced", recommended: { console_profile: "series-s", stream_budget_mb: "0", upscaler: "fsr", upscaler_mode: "quality" }, parameters: [] };
  text = read(ui, "setup");
  assert.match(text, /Instalada · versão 1\.0/);
  assert.match(text, /TitleId 7952987A encontrado/);
  assert.match(text, /Aplicar e jogar/);
  assert.match(text, /Series S/);
  assert.match(text, /Automático/);
  assert.doesNotMatch(read(ui, "home"), /Comece em três passos/, "teaser leaves once set up");
});

test("legacy DXVK presets and local builds stay reachable", () => {
  const ui = setup(load());
  ui.state.overview.games = [game];
  ui.desk.game = game.id;
  ui.desk.data = { builds: [{ path: "local.exe", architecture: "x64", sha256: "a".repeat(64), added: 1000 }], profiles: { a: [{ settings: { fps: 60, latency: 1, sync: 0 }, created: 1000 }] } };
  assert.match(read(ui, "local-builds"), /Verificar/);
  assert.match(read(ui, "dxvk"), /Reverter/);
});

test("save details and settings", () => {
  const ui = setup(load());
  ui.state.overview.games = [game];
  assert.match(read(ui, "saves"), /Configurar pastas/);
  assert.match(read(ui, "about"), /Reduzir movimento/);
  ui.state.backups = [{ name: "Test", checksum: "a".repeat(64), created_at: 1000, bytes: 12 }];
  assert.match(ui.render_saves(game).text, /aaaaaaaaaaaaaaaa/);
});

test("english interface translates navigation and keeps untranslated text", () => {
  const ui = setup(load("en"));
  assert.equal(ui.tr("Configurações gráficas"), "Graphics settings");
  assert.equal(ui.tr("Texto sem tradução"), "Texto sem tradução");
  assert.match(read(ui, "builds"), /Builds and components/);
  assert.match(read(ui, "assistant"), /AI analysis/);
});

test("console shows the session, the analysis and the log", () => {
  const ui = setup(load());
  const lines = [
    { seq: 0, at_ms: 0, source: "launcher", level: "info", text: "H-Unit Launcher 0.6.2 · Local · Clancy 1.8.6" },
    { seq: 1, at_ms: 1500, source: "stderr", level: "error", text: "ERROR clancy::gpu: device lost" },
    { seq: 2, at_ms: 1600, source: "stdout", level: "info", text: "INFO clancy: ready" },
  ];
  ui.console_state.snapshot = {
    session: { log: "1797232415-abc.log", game_name: "Local", runtime: "Clancy 1.8.6", started_at: 1797232415, running: false, exit_code: -2147483645, exit_title: "Verificação interna do jogo (0x80000003)" },
    lines, total: 3, crash_report: null, live: false,
    findings: [{ id: "stream-deadlock", severity: "error", title: "Streaming travado por falta de orçamento (+0x2279daa)", cause: "O orçamento ficou abaixo do que o jogo espera.", fixes: ["Deixe o orçamento de streaming automático (0)."], evidence: ["clancy: unhandled exception 0x80000003 at clancy-image-b99f876b74d4a77f.dll+0x2279daa"], source: "Clancy · README" }],
  };
  ui.console_state.lines = lines;
  ui.console_state.history = [{ name: "1797000000-abc.log", started_at: 1797000000, title: "Local", bytes: 100 }];
  const text = read(ui, "console");
  assert.match(text, /Streaming travado/);
  assert.match(text, /Como corrigir/);
  assert.match(text, /0x80000003/);
  assert.match(text, /device lost/);
  assert.match(text, /clancy: ready/);
  ui.console_state.filter = "problems";
  const problems = read(ui, "console");
  assert.match(problems, /device lost/);
  assert.doesNotMatch(problems, /clancy: ready/);
  ui.console_state.filter = "all";
  ui.console_state.query = "READY";
  assert.doesNotMatch(read(ui, "console"), /device lost/);
  const english = setup(load("en"));
  english.console_state.snapshot = ui.console_state.snapshot;
  english.console_state.lines = lines;
  english.console_state.history = [];
  assert.match(read(english, "console"), /How to fix/);
});

test("bench tab shows a recorded session, its usage and the processor finding", () => {
  const ui = setup(load());
  const finding = { id: "cpu-list-translation", severity: "warn", title: "Processador no limite: a tradução de listas disputa com o carregamento do mapa", cause: "Em 6 de 16 travadas durante o jogo, a camada esperou as threads que traduzem as listas.", fixes: ["No perfil do jogo (Biblioteca > Jogos > Perfis), em Variáveis de ambiente, adicione LARP_THIN_THREADS com valor 2."], evidence: ["6 de 16 travadas em jogo com thin_wait_ms de 10 ms ou mais; mediana 42.0 ms."], source: "VODKA · issues #1896 e #2342 (processadores de 6 núcleos)" };
  const spread = (mean, max) => ({ mean, low: mean / 2, p95: max, max, samples: 600 });
  const summary = { cpu: spread(92, 100), cpu_game: spread(82, 85), gpu: spread(74, 97), vram_mb: spread(8000, 9300), ram_mb: spread(12000, 12500), ram_game_mb: spread(4500, 4700), fps: null, cpu_saturated: 0.7, vram_full: 0, vram_total_mb: 12288, ram_total_mb: 16384 };
  const layer = {
    hitches: [{ at_ms: 5000, dt_ms: 88, thin_wait_ms: 42, prep_ms: 31, gpu_wait_ms: 3, pso_wait_ms: 0, draws: 12850 }], hitch_count: 16, world_hitch_count: 16, translator_hitch_count: 6,
    memory: [{ at_ms: 30000, card_mb: 9100, budget_mb: 10600, target_mb: 10200, over_target_samples: 0, at_budget_samples: 0, window_refused: 0, level: 0, pc_ram_free_mb: 5318, pc_commit_free_mb: 9000 }],
    pacing: [{ at_ms: 30000, frames: 540, median_ms: 52.6, p95_ms: 81.3, longest_ms: 105 }], translator_threads: 6, config_fit: "fits", errors: 0, warnings: 16,
  };
  const brief = { name: "1797232415-abc", game_name: "Local", profile_name: "Principal", runtime: "VODKA 0.7.6", started_at: 1797232415, duration_seconds: 900, exit_code: 0, exit_title: "Jogo encerrado normalmente", crashed: false, summary, findings: [finding], layer: { hitch_count: 16, world_hitch_count: 16, translator_hitch_count: 6 } };
  const machine = { cpu: "AMD Ryzen 5 5500", logical_cores: 12, physical_cores: 6, ram_mb: 16384, commit_limit_mb: 40000, gpu: "NVIDIA GeForce RTX 3060", vram_mb: 12288, dxgi_budget_mb: 11366, driver: "32.0.15.9", windows: "Windows 11", windows_build: 26100, laptop: false, display: "1920x1080 60 Hz" };
  const sample = { t: 0, cpu: 100, cpu_game: 82, gpu: 74, vram_mb: 7900, ram_mb: 12000, ram_game_mb: 4700, fps: null, cpu_mhz: null, gpu_mhz: null, gpu_temp_c: null, gpu_power_w: null };
  ui.state.library_mode = "bench";
  ui.bench.list = [brief];
  ui.bench.selected = brief.name;
  ui.bench.detail = { record: { ...brief, format: 1, log: "1797232415-abc.log", launcher_version: "0.6.4", entry_id: "abc", adapter: "vodka", forced_stop: false, machine, environment: [{ name: "LARP_THIN_THREADS", value: "2" }, { name: "TOKEN", value: null }], interval_seconds: 1, layer, frames: null }, samples: [sample], log_saved: true };
  const text = read(ui, "library");
  for (const expected of [/BENCH/, /Processador no limite/, /LARP_THIN_THREADS com valor 2/, /Exportar pacote/, /Abrir no Console/, /AMD Ryzen 5 5500/, /LARP_THIN_THREADS=2/, /TOKEN \(valor oculto\)/, /16 durante o jogo: 0 compilando shader, 6 esperando a tradução de listas/, /19\.0 FPS/, /95% ou mais em 70% da sessão/, /sem pausa registrada/]) {
    assert.match(text, expected);
  }
  assert.doesNotMatch(text, /undefined|NaN|\[object Object\]/);

  // Shader compiles while the layer paused its preload for lack of free memory.
  Object.assign(layer, {
    hitches: [...layer.hitches, { at_ms: 70000, dt_ms: 4189.5, thin_wait_ms: 4005.8, prep_ms: 34.7, gpu_wait_ms: 0, pso_wait_ms: 20849.1, draws: 4025 }],
    compile_hitch_count: 7, compile_hitch_ms: 29326.5, compile_hitch_paused: 6, shader_stalls: 244, shader_stall_longest_ms: 817,
    preload_pauses: [{ from_ms: 26185, to_ms: 677249, floor_mb: 2048, free_mb: 1523 }], preload_floor_low_mb: 2048, preload_floor_high_mb: 4096,
    compile_throttle: { at_ms: 26130, free_mb: 1522, workers: 2 }, lowest_free_mb: 884, last_ms: 1000000,
  });
  const compiled = read(ui, "library");
  for (const expected of [/16 durante o jogo: 7 compilando shader, 6 esperando a tradução de listas/, /Compilando shader\s+29\.3 s travado/, /6 com a pré-compilação pausada · 244 compilações no meio do desenho, a mais longa de 817 ms/, /pausada por falta de RAM: 10 min 51 s, a partir de 0:26/, /menor RAM livre registrada: 884 MB/]) {
    assert.match(compiled, expected);
  }
  assert.doesNotMatch(compiled, /undefined|NaN|\[object Object\]/);

  ui.bench.list = [];
  ui.bench.detail = null;
  assert.match(read(ui, "library"), /Nenhuma sessão gravada ainda/);

  ui.state.checks = [];
  ui.state.last_exit = { entry_id: "abc", game_name: "Local", diagnosis: { code_hex: "0x00000000", crashed: false, title: "Jogo encerrado normalmente", detail: "O processo terminou com código 0.", suggestions: [], faulting_module: null, confidence: "média" }, session: { duration_seconds: 900 }, findings: [finding], log: "1797232415-abc.log", bench: brief.name };
  const diagnostics = read(ui, "diagnostics");
  assert.match(diagnostics, /Processador no limite/);
  assert.match(diagnostics, /Ver no Bench/);
});