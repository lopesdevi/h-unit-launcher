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
const files = ["src/icons.js", "src/i18n.js", "src/studio.js", "src/components.js", "src/graphics.js", "src/mods.js", "src/shell.js", "src/setup.js", "src/console.js"];
const source = files.map((f) => readFileSync(f, "utf8")).join("\n") + "\n" + readFileSync("src/app.js", "utf8").split("start().catch")[0];

function load(language = "pt-BR") {
  storage.set("hunit.language", language);
  const context = vm.createContext({ URL, document, window, queueMicrotask: () => {}, structuredClone, requestAnimationFrame: () => 0 });
  return vm.runInContext(source + "\n;({desk,state,renderers,render_saves,runtime,graphics,setup,tr,console_state})", context);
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
