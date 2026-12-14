const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const dialog = window.__TAURI__.dialog;
const app_window = window.__TAURI__.window.getCurrentWindow();

const history_length = 90;

const icons = {
  home: '<path d="M3 11.5 12 4l9 7.5"/><path d="M5.5 10v9.5h13V10"/>',
  library: '<rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/>',
  optimizer: '<path d="M4 7h9M19 7h1M4 17h3M13 17h7"/><circle cx="16" cy="7" r="2.5"/><circle cx="10" cy="17" r="2.5"/>',
  performance: '<path d="M3 12h4l3-8 4 16 3-8h4"/>',
  diagnostics: '<path d="M12 3 5 6v5.5c0 4.2 2.9 7.7 7 9 4.1-1.3 7-4.8 7-9V6z"/><path d="m9 12 2.2 2.2L15.2 10"/>',
  assistant: '<path d="M12 3.5 13.8 9l5.7 1.5-5.7 1.5L12 17.5 10.2 12 4.5 10.5 10.2 9z"/><path d="M18.5 16v4M16.5 18h4"/>',
  about: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.6v.4"/>',
  play: '<path d="M8 5.5v13l11-6.5z" fill="currentColor" stroke="none"/>',
  stop: '<rect x="6.5" y="6.5" width="11" height="11" rx="2" fill="currentColor" stroke="none"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  back: '<path d="M19 12H5M11 6l-6 6 6 6"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>',
  folder: '<path d="M3.5 7.5v10a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2V10a2 2 0 0 0-2-2H12L10 5.5H5.5a2 2 0 0 0-2 2z"/>',
  gpu: '<rect x="2.5" y="6.5" width="19" height="11" rx="2"/><circle cx="9" cy="12" r="2.6"/><path d="M15 10h3M15 14h3M6 17.5v2M10 17.5v2"/>',
  cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3"/>',
  memory: '<rect x="2.5" y="7" width="19" height="9" rx="1.5"/><path d="M6.5 10v3M10.2 10v3M13.8 10v3M17.5 10v3M5 16v2.5M9.5 16v2.5M14.5 16v2.5M19 16v2.5"/>',
  display: '<rect x="3" y="4.5" width="18" height="12" rx="2"/><path d="M9 20h6M12 16.5V20"/>',
  chat: '<path d="M5 5.5h14a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-6l-4.5 3.5v-3.5H5A1.5 1.5 0 0 1 3.5 15V7A1.5 1.5 0 0 1 5 5.5z"/>',
  code: '<path d="m8.5 7.5-5 4.5 5 4.5M15.5 7.5l5 4.5-5 4.5"/>',
  download: '<path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14"/>',
  refresh: '<path d="M19.5 12a7.5 7.5 0 1 1-2.4-5.5"/><path d="M19.8 4.5v4.2h-4.2"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  alert: '<path d="M12 7.5v6M12 16.6v.4"/>',
  image: '<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="m5 18 5-5 3.5 3.5 2.5-2.5 3.5 3.5"/>',
  info: '<path d="M12 11v5.5M12 7.6v.4"/>',
};

icons.builds=icons.cpu;
icons.saves=icons.folder;
icons.presets=icons.gpu;
icons.graphics=icons.display;
const views = [
  ["home", "Início"],
  ["library", "Biblioteca"],
  ["builds","Builds e componentes"],
  ["graphics","Configurações gráficas"],
  ["presets","Presets"],
  ["assistant", "Análise por IA"],
  ["saves", "Saves"],
  ["optimizer", "Otimização"],
  ["performance", "Desempenho"],
  ["diagnostics", "Diagnóstico"],
  ["about", "Configurações"],
];

const labels = {
  tier: { entrada: "Entrada", intermediario: "Intermediário", alto: "Alto", entusiasta: "Entusiasta" },
  upscaler: { none: "Sem upscaling", dlss: "DLSS", fsr: "FSR", xess: "XeSS" },
  upscaler_mode: { native: "nativo", quality: "qualidade", balanced: "equilibrado", performance: "desempenho" },
  texture: { low: "Baixas", medium: "Médias", high: "Altas", ultra: "Ultra" },
  ray_tracing: { off: "Desligado", low: "Baixo", medium: "Médio", high: "Alto" },
  frame_generation: { off: "Desligada", dlss: "DLSS Frame Generation", fsr: "FSR Frame Generation" },
  bottleneck: { balanced: "Conjunto equilibrado", gpu: "Placa de vídeo", cpu: "Processador", ram: "Memória RAM", vram: "Memória de vídeo" },
  priority: { normal: "Normal", above_normal: "Acima do normal", high: "Alta" },
  gpu_preference: { default: "Deixar o Windows decidir", high_performance: "GPU de alto desempenho", power_saving: "GPU de economia de energia" },
  vendor: { nvidia: "NVIDIA", amd: "AMD", intel: "Intel", other: "Outro" },
  reason: {
    vram_limited: ["Memória de vídeo limitada", "Texturas e ray tracing ficam contidos para não estourar a VRAM."],
    vram_ample: ["Memória de vídeo folgada", "Dá para usar texturas no máximo."],
    ram_limited: ["Pouca memória RAM", "Com menos de 16 GB, feche navegadores antes de jogar."],
    ram_ample: ["Memória RAM suficiente", "A RAM não limita os jogos atuais."],
    cpu_limited: ["Processador limita o FPS", "Poucos núcleos ou falta de AVX2 seguram a taxa de quadros."],
    cpu_strong: ["Processador acompanha a GPU", "O processador não é o gargalo."],
    display_above_gpu: ["Tela acima do alcance da GPU", "Renderizar abaixo da resolução da tela e ampliar com upscaling rende mais."],
    display_matches_gpu: ["Tela compatível com a GPU", "A GPU sustenta a resolução do monitor."],
    high_refresh_display: ["Monitor de alta taxa", "Vale mirar em mais de 60 FPS."],
    rt_capable: ["Ray tracing disponível", "A GPU acelera ray tracing por hardware."],
    rt_unsupported: ["Sem ray tracing por hardware", "A GPU não oferece DXR."],
    rt_vram_limited: ["Ray tracing desaconselhado", "A GPU suporta, mas falta folga de desempenho ou VRAM."],
    fg_supported: ["Geração de quadros sugerida", "Confirme o suporte no jogo e no driver antes de ativar."],
    fg_unsupported: ["Geração de quadros desligada", "Não há indicação suficiente para sugerir esse recurso."],
    integrated_graphics: ["Gráficos integrados", "A GPU divide memória com o sistema."],
    hybrid_graphics: ["Duas GPUs no sistema", "É preciso garantir que os jogos abram na GPU dedicada."],
    laptop_power: ["Notebook", "Jogue na tomada e com o plano de energia de desempenho."],
    legacy_gpu: ["GPU de geração antiga", "Recursos recentes do DirectX 12 podem faltar."],
    modern_gpu: ["GPU atual", "Suporta os recursos recentes do DirectX 12."],
    upscaling_recommended: ["Upscaling recomendado", "Melhor relação entre nitidez e desempenho neste hardware."],
    runtime_compatible: ["Componente compatível", "Os requisitos medidos via D3D12 atendem ao componente sugerido."],
    runtime_experimental: ["Componente experimental", "O componente sugerido funciona com ressalvas neste hardware ou ainda não foi testado pelo autor nesta GPU."],
    runtime_unavailable: ["Nenhum componente compatível", "Nenhuma camada do catálogo passou na verificação de requisitos."],
    virtual_machine: ["Máquina virtual", "GPUs virtualizadas podem não expor todos os recursos do Direct3D 12."],
    cloud_instance: ["Instância de nuvem", "Use o preset Cloud Gaming e confirme os recursos da GPU do provedor."],
  },
};

const state = {
  view: "home",
  overview: null,
  analysis: null,
  checks: [],
  tweaks: [],
  applied_tweaks: [],
  covers: {},
  selected_game: null,
  game_tab: "profiles",
  selected_profile: null,
  search: "",
  inspection: null,
  backups: [],
  sample: null,
  history: { cpu: [], gpu: [], memory: [], vram: [] },
  last_exit: null,
  update: null,
  busy: false,
};

function h(tag, attributes = {}, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (value === null || value === undefined || value === false) continue;
    if (name === "class") element.className = value;
    else if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (name === "value") element.value = value;
    else if (name === "checked" || name === "disabled" || name === "selected") element[name] = Boolean(value);
    else if (name === "placeholder" || name === "aria-label" || name === "title") element.setAttribute(name, tr(String(value)));
    else element.setAttribute(name, value === true ? "" : value);
  }
  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) continue;
    element.append(child.nodeType ? child : document.createTextNode(tr(String(child))));
  }
  return element;
}

function icon(name) {
  const element = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  element.setAttribute("viewBox", "0 0 24 24");
  element.setAttribute("class", "icon");
  element.setAttribute("aria-hidden", "true");
  element.innerHTML = icons[name];
  return element;
}

function button(text, onclick, options = {}) {
  return h("button", { class: `button ${options.kind ?? ""} ${options.size ?? ""}`, disabled: options.disabled, onclick, "aria-label": options.label }, options.icon && icon(options.icon), text);
}

function card(title, description, body, options = {}) {
  return h(
    "section",
    { class: "card" },
    (title || options.action) && h("div", { class: "card-head" }, h("div", {}, title && h("h2", {}, title), description && h("p", {}, description)), options.action),
    h("div", { class: `card-body ${options.flush ? "flush" : ""}` }, body),
  );
}

function toast(message, kind = "") {
  const element = h("div", { class: `toast ${kind}` }, tr(String(message)));
  document.getElementById("toasts").append(element);
  setTimeout(() => element.remove(), kind === "error" ? 9000 : 4500);
}

async function call(command, payload) {
  try {
    return await invoke(command, payload);
  } catch (error) {
    toast(error, "error");
    throw error;
  }
}

function gigabytes(megabytes, digits = 0) {
  return (megabytes / 1024).toFixed(digits);
}

function memory_amount(megabytes) {
  if (megabytes < 1024) return `${megabytes} MB`;
  return `${gigabytes(megabytes, 1)} GB`;
}

function duration(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours > 0) return `${hours} h ${String(minutes).padStart(2, "0")} min`;
  if (minutes > 0) return `${minutes} min`;
  return `${seconds} s`;
}

function date_time(unix_seconds) {
  return new Date(unix_seconds * 1000).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

function game_by_id(entry_id) {
  return state.overview.games.find((game) => game.id === entry_id) ?? null;
}

function selected_game() {
  return game_by_id(state.selected_game);
}

function name_hue(name) {
  let hash = 0;
  for (const character of name) hash = (hash * 31 + character.codePointAt(0)) % 360;
  return hash;
}

function initials(name) {
  const words = name.trim().split(/\s+/).filter(Boolean);
  return (words.length > 1 ? words[0][0] + words[1][0] : name.trim().slice(0, 2)).toUpperCase();
}

function cover_background(game) {
  const image = state.covers[game.id];
  if (image) return `url("${image}")`;
  const hue = name_hue(game.name);
  return `linear-gradient(150deg, hsl(${hue} 62% 34%), hsl(${(hue + 48) % 360} 58% 14%))`;
}

function cover(game, class_name = "") {
  const element = h("div", { class: `cover ${class_name}` }, state.covers[game.id] ? null : initials(game.name));
  element.style.backgroundImage = cover_background(game);
  return element;
}

function draw_series(canvas, series, color, fill) {
  const ratio = window.devicePixelRatio || 1;
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  if (width === 0 || height === 0) return;
  canvas.width = width * ratio;
  canvas.height = height * ratio;
  const context = canvas.getContext("2d");
  context.scale(ratio, ratio);
  context.clearRect(0, 0, width, height);

  context.strokeStyle = "rgba(255,255,255,0.06)";
  context.lineWidth = 1;
  for (const fraction of [0.25, 0.5, 0.75]) {
    context.beginPath();
    context.moveTo(0, Math.round(height * fraction) + 0.5);
    context.lineTo(width, Math.round(height * fraction) + 0.5);
    context.stroke();
  }
  if (series.length < 2) return;

  const step = width / (history_length - 1);
  const start = width - (series.length - 1) * step;
  context.beginPath();
  series.forEach((value, index) => {
    const x = start + index * step;
    const y = height - 1 - (Math.min(100, Math.max(0, value)) / 100) * (height - 2);
    if (index === 0) context.moveTo(x, y);
    else context.lineTo(x, y);
  });
  context.strokeStyle = color;
  context.lineWidth = 2;
  context.lineJoin = "round";
  context.stroke();
  context.lineTo(width, height);
  context.lineTo(start, height);
  context.closePath();
  context.fillStyle = fill;
  context.fill();
}

const gauges = [
  { key: "cpu", name: "CPU" },
  { key: "gpu", name: "GPU" },
  { key: "memory", name: "RAM" },
  { key: "vram", name: "VRAM" },
];

function build_statusbar() {
  document.getElementById("statusbar").replaceChildren(
    ...gauges.map((gauge) => h("div", { class: "gauge", id: `gauge-${gauge.key}` }, h("span", { class: "gauge-name" }, gauge.name), h("span", { class: "gauge-value" }, "–"), h("div", { class: "gauge-track" }, h("div", { class: "gauge-fill" })))),
    h("div", { class: "session", id: "session" }),
  );
}

function gauge_readings(sample) {
  const memory_percent = sample.memory_total_mb ? (sample.memory_used_mb / sample.memory_total_mb) * 100 : 0;
  const vram_percent = sample.vram_used_mb !== null && sample.vram_total_mb ? (sample.vram_used_mb / sample.vram_total_mb) * 100 : null;
  return {
    cpu: { percent: sample.cpu_percent, text: Math.round(sample.cpu_percent), unit: "%" },
    gpu: { percent: sample.gpu_percent, text: sample.gpu_percent === null ? null : Math.round(sample.gpu_percent), unit: "%" },
    memory: { percent: memory_percent, text: gigabytes(sample.memory_used_mb, 1), unit: `/ ${gigabytes(sample.memory_total_mb)} GB` },
    vram: { percent: vram_percent, text: sample.vram_used_mb === null ? null : gigabytes(sample.vram_used_mb, 1), unit: `/ ${gigabytes(sample.vram_total_mb)} GB` },
  };
}

function update_statusbar() {
  if (!state.sample) return;
  const readings = gauge_readings(state.sample);
  for (const gauge of gauges) {
    const reading = readings[gauge.key];
    const element = document.getElementById(`gauge-${gauge.key}`);
    element.querySelector(".gauge-value").replaceChildren(reading.text === null ? "–" : reading.text, reading.text === null ? "" : h("small", {}, reading.unit));
    const fill = element.querySelector(".gauge-fill");
    fill.style.width = `${Math.min(100, reading.percent ?? 0)}%`;
    fill.classList.toggle("hot", (reading.percent ?? 0) >= 92);
  }
  update_session();
}

function update_session() {
  const container = document.getElementById("session");
  const running = state.overview?.running;
  if (!running) {
    container.replaceChildren(h("span", {}, "Nenhum jogo em execução"));
    return;
  }
  const game = game_by_id(running.entry_id);
  const elapsed = Math.max(0, Math.floor(Date.now() / 1000) - running.started_at);
  const sample = state.sample;
  const usage = sample && sample.process_memory_mb !== null ? `${memory_amount(sample.process_memory_mb)} de RAM, ${Math.round(sample.process_cpu_percent ?? 0)}% de CPU` : "medindo";
  container.replaceChildren(h("span", { class: "session-dot" }), h("span", { class: "session-name" }, game?.name ?? "Jogo"), h("span", {}, `${duration(elapsed)} em jogo, ${usage}`), button("Encerrar", stop_running_game, { kind: "ghost", size: "small", icon: "stop" }));
}

function build_rail() {
  document.getElementById("rail-items").replaceChildren(
    ...views.map(([id, title]) => {
      const pending = id === "diagnostics" ? state.checks.filter((check) => check.level === "error" || check.level === "warning").length : 0;
      return h("button", { class: "rail-item", "data-view": id, "aria-current": state.view === id ? "page" : null, onclick: () => navigate(id) }, icon(id), h("span", {}, title), pending > 0 && h("span", { class: "rail-count", title: `${pending} itens pedem atenção` }, pending));
    }),
  );
  document.getElementById("rail-foot").replaceChildren(button("Comunidade no Discord", () => call("open_link", { key: "discord" }), { icon: "chat" }), h("div", { class: "rail-version" }, state.overview ? `Versão ${state.overview.version}` : ""));
}

function navigate(view) {
  if (view === "library" && state.view === "library") state.selected_game = null;
  state.view = view;
  render();
  document.getElementById("view").scrollTop = 0;
}

function check_list(checks) {
  const mark = { ok: "check", warning: "alert", error: "alert", info: "info" };
  return checks.map((check) =>
    h(
      "div",
      { class: `check ${check.level}` },
      h("span", { class: "check-mark" }, icon(mark[check.level] ?? "info")),
      h("div", {}, h("div", { class: "check-title" }, check.title), h("div", { class: "check-detail" }, check.detail)),
      check.link ? button("Abrir página oficial", () => call("open_link", { key: check.link }), { size: "small" }) : h("span"),
    ),
  );
}

function sheet(rows) {
  return h(
    "dl",
    { class: "sheet" },
    rows.map(([term, value, detail]) => h("div", { class: "sheet-row" }, h("dt", {}, term), h("dd", {}, value, detail && h("span", {}, detail)))),
  );
}

function analysis_readout(analysis) {
  const upscaling = analysis.upscaler === "none" ? labels.upscaler.none : `${labels.upscaler[analysis.upscaler]}, ${labels.upscaler_mode[analysis.upscaler_mode]}`;
  const cells = [
    ["Faixa do hardware", labels.tier[analysis.tier]],
    ["Preset",analysis.preset||"—"],
    ["Alternativa",analysis.alternative||"—"],
    ["Confiança",({low:"Baixa",medium:"Média",high:"Alta"})[analysis.confidence]||"—"],
    ["Orçamento sugerido",analysis.vram_budget_mb?gigabytes(analysis.vram_budget_mb,1)+" GB":"Indeterminado"],
    ["Componente",analysis.component==="none"?"Nenhum compatível":(runtime.inventory?.components.find(c=>c.id===analysis.component)?.name??analysis.component)],
    ["Perfil de memória",analysis.console_profile==="series-x"?"Series X":"Series S"],
    ["Resolução alvo", state.overview.hardware.display.width<1280 || state.overview.hardware.display.height<720 ? "Use a nativa" : analysis.target_resolution.replace("x"," × ")],
    ["Upscaling", upscaling],
    ["Texturas", labels.texture[analysis.texture_quality]],
    ["Ray tracing", labels.ray_tracing[analysis.ray_tracing]],
    ["Geração de quadros", labels.frame_generation[analysis.frame_generation]],
    ["Alvo de FPS", `${analysis.frame_rate_target} FPS`],
    ["O que mais limita", labels.bottleneck[analysis.bottleneck]],
  ];
  return h(
    "dl",
    { class: "readout" },
    cells.map(([term, value]) => h("div", {}, h("dt", {}, term), h("dd", {}, value))),
  );
}

async function launch(entry_id) {
  on_start(await call("launch_game", { entryId: entry_id }));
}

async function stop_running_game() {
  const confirmed = await dialog.ask("Forçar o encerramento pode perder progresso não salvo. Prefira sair pelo menu do jogo.", { title: "Encerrar o jogo", kind: "warning", okLabel: "Encerrar mesmo assim", cancelLabel: "Cancelar" });
  if (!confirmed) return;
  await call("stop_game");
}

function play_button(game, size = "large") {
  const running = state.overview.running;
  if (running && running.entry_id === game.id) return button("Encerrar", stop_running_game, { kind: "danger", size, icon: "stop" });
  return button("Jogar", () => launch(game.id), { kind: "primary", size, icon: "play", disabled: Boolean(running) });
}

function hero(game, kicker, actions) {
  const backdrop = h("div", { class: "hero-backdrop" });
  backdrop.style.backgroundImage = cover_background(game);
  const profile = game.profiles.find((item) => item.id === game.active_profile);
  return h(
    "div",
    { class: "hero" },
    backdrop,
    cover(game, "hero-cover"),
    h(
      "div",
      { class: "hero-text" },
      kicker && h("div", { class: "hero-kicker" }, kicker),
      h("h1", {}, game.name),
      h("div", { class: "hero-meta" }, h("span", { class: "badge" }, game.play_seconds ? `${duration(game.play_seconds)} jogados` : "Nunca iniciado"), game.last_played && h("span", { class: "badge" }, `Última sessão em ${date_time(game.last_played)}`), profile && h("span", { class: "badge" }, `Perfil ${profile.name}`)),
    ),
    h("div", { class: "row-actions" }, actions),
  );
}

function stat(icon_name, label, value, detail) {
  return h("div", { class: "card stat" }, h("div", { class: "stat-label" }, icon(icon_name), label), h("div", { class: "stat-value", title: value }, value), h("div", { class: "stat-detail", title: detail }, detail));
}

function render_home() {
  const { hardware, games } = state.overview;
  const gpu = hardware.primary_gpu;
  const recent = [...games].sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0))[0];
  const features = gpu ? [gpu.mesh_shaders && "mesh shaders", gpu.ray_tracing && "ray tracing"].filter(Boolean).join(", ") : "";

  const top = recent
    ? hero(recent, recent.last_played ? "Continuar jogando" : "Pronto para jogar", [button("Detalhes", () => open_game(recent.id), { size: "large" }), play_button(recent)])
    : h("div", { class: "empty brand-home" }, h("img",{src:"assets/logo.png",width:238,alt:"H-Unit Launcher"}), h("h2", {}, "Sua biblioteca está vazia"), h("p", {}, "Adicione o executável de um jogo que você já tem instalado para criar perfis, guardar seus saves e acompanhar o desempenho."), button("Adicionar jogo", add_game, { kind: "primary", icon: "plus" }));

  const issues = state.checks.filter((check) => check.level !== "ok").length;
  return [
    h("div", { class: "head" }, h("div", {}, h("h1", {}, "Início"), h("p", { class: "lead" }, "Seus jogos, o seu PC e o que vale ajustar antes de jogar.")), h("div", { class: "head-actions" }, button("Detectar hardware de novo", refresh_hardware, { icon: "refresh" }))),
    h(
      "div",
      { class: "stack" },
      top,
      h(
        "div",
        { class: "stats" },
        stat("gpu", "Placa de vídeo", gpu ? gpu.name : "Não detectada", gpu ? `${gigabytes(gpu.vram_mb, 1)} GB de VRAM${features ? `, ${features}` : ""}` : "Nenhum adaptador Direct3D"),
        stat("cpu", "Processador", hardware.cpu.name || "Não identificado", `${hardware.cpu.physical_cores} núcleos, ${hardware.cpu.logical_cores} threads${hardware.cpu.avx2 ? ", AVX2" : ""}`),
        stat("memory", "Memória", `${gigabytes(hardware.memory.total_mb)} GB de RAM`, `${gigabytes(hardware.memory.commit_limit_mb)} GB com o arquivo de paginação`),
        stat("display", "Tela", `${hardware.display.width} × ${hardware.display.height}`, `${hardware.display.refresh_hz} Hz, ${hardware.system.os_name}`),
      ),
      h(
        "div",
        { class: "columns" },
        state.analysis && card("Configuração sugerida", "Ponto de partida para jogos pesados neste hardware.", analysis_readout(state.analysis), { action: button("Ver os motivos", () => navigate("assistant"), { kind: "ghost", size: "small" }) }),
        card("Verificação do sistema", issues ? `${issues} item(ns) pedem atenção.` : "Nada atrapalhando seus jogos.", check_list(state.checks), { flush: true }),
      ),
    ),
  ];
}

async function refresh_hardware() {
  state.overview.hardware = await call("refresh_hardware");
  await load_system_data();
  toast("Hardware detectado de novo.", "success");
  render();
}

async function add_game() {
  const executable = await dialog.open({ multiple: false, title: "Escolha o executável do jogo", filters: [{ name: "Executáveis", extensions: ["exe"] }] });
  if (!executable) return;
  const entry = await call("add_game", { executable });
  state.overview.games.push(entry);
  await open_game(entry.id);
}

async function open_game(entry_id) {
  state.selected_game = entry_id;
  state.selected_profile = game_by_id(entry_id)?.active_profile ?? null;
  state.inspection = null;
  state.backups = [];
  state.view = "library";
  render();
  document.getElementById("view").scrollTop = 0;
  await load_game_tab();
}

async function load_game_tab() {
  const game = selected_game();
  if (!game) return;
  if (state.game_tab === "compatibility") state.inspection = await call("inspect_game", { entryId: game.id });
  if (state.game_tab === "saves") {
    const backups = await call("list_backups", { entryId: game.id });
    if (state.selected_game !== game.id) return;
    state.backups = backups;
  }
  render();
}

async function persist(game) {
  try {
    const stored = await invoke("save_game", { entry: game });
    Object.assign(game_by_id(stored.id), stored);
  } catch (error) {
    toast(error, "error");
    state.overview = await invoke("overview");
  }
  render();
}

function field(label, control, hint) {
  return h("label", { class: "field" }, h("span", {}, label), control, hint && h("small", {}, hint));
}

function toggle(label, hint, checked, onchange) {
  return h("label", { class: "switch" }, h("span", { class: "switch-text" }, h("b", {}, label), hint && h("small", {}, hint)), h("input", { type: "checkbox", role: "switch", checked, onchange: (event) => onchange(event.target.checked) }));
}

function select(options, value, onchange) {
  return h(
    "select",
    { onchange: (event) => onchange(event.target.value) },
    Object.entries(options).map(([key, text]) => h("option", { value: key, selected: key === value }, text)),
  );
}

function new_identifier() {
  return Array.from(crypto.getRandomValues(new Uint8Array(10)), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function render_profiles(game) {
  const profile = game.profiles.find((item) => item.id === state.selected_profile) ?? game.profiles[0];
  state.selected_profile = profile.id;
  const commit = () => persist(game);

  const add_profile = (source) => {
    const copy = source ? structuredClone(source) : { name: "", arguments: "", environment: [], priority: "normal", gpu_preference: "high_performance", disable_fullscreen_optimizations: false, high_dpi_aware: false };
    copy.id = new_identifier();
    copy.name = source ? `${source.name} (cópia)`.slice(0, 40) : `Perfil ${game.profiles.length + 1}`;
    game.profiles.push(copy);
    state.selected_profile = copy.id;
    commit();
  };

  const remove_profile = () => {
    game.profiles = game.profiles.filter((item) => item.id !== profile.id);
    if (game.active_profile === profile.id) game.active_profile = game.profiles[0].id;
    state.selected_profile = game.profiles[0].id;
    commit();
  };

  const variables = h(
    "div",
    { class: "variables" },
    profile.environment.map((variable, index) =>
      h(
        "div",
        { class: "variable" },
        h("input", { type: "text", value: variable.name, placeholder: "NOME", "aria-label": "Nome da variável", spellcheck: "false", onchange: (event) => ((variable.name = event.target.value.trim()), commit()) }),
        h("input", { type: "text", value: variable.value, placeholder: "valor", "aria-label": "Valor da variável", spellcheck: "false", onchange: (event) => ((variable.value = event.target.value), commit()) }),
        button("Remover", () => (profile.environment.splice(index, 1), commit()), { kind: "ghost", label: `Remover ${variable.name || "variável"}` }),
      ),
    ),
    h("div", {}, button("Adicionar variável", () => (profile.environment.push({ name: `VARIAVEL_${profile.environment.length + 1}`, value: "" }), commit()), { size: "small", icon: "plus" })),
  );

  const chips = h(
    "div",
    { class: "chips" },
    game.profiles.map((item) => h("button", { class: "chip", "aria-pressed": String(item.id === profile.id), onclick: () => ((state.selected_profile = item.id), render()) }, item.name, item.id === game.active_profile ? " (em uso)" : "")),
    button("Novo perfil", () => add_profile(null), { kind: "ghost", size: "small", icon: "plus" }),
  );

  const in_use = profile.id === game.active_profile;
  return h(
    "div",
    { class: "stack" },
    card("Perfis de inicialização", "Cada perfil guarda argumentos, variáveis e ajustes do Windows para este jogo.", chips),
    card(
      profile.name,
      in_use ? "Este é o perfil usado ao clicar em Jogar." : "Edite e depois escolha usar este perfil.",
      h(
        "div",
        { class: "form" },
        h("div", { class: "pair" }, field("Nome do perfil", h("input", { type: "text", value: profile.name, maxlength: "40", onchange: (event) => ((profile.name = event.target.value), commit()) })), field("Prioridade do processo", select(labels.priority, profile.priority, (value) => ((profile.priority = value), commit())))),
        field("Argumentos de inicialização", h("input", { type: "text", value: profile.arguments, spellcheck: "false", placeholder: "-windowed -dx12", onchange: (event) => ((profile.arguments = event.target.value), commit()) }), "Passados ao executável como você digitar. Use aspas em valores com espaço."),
        field("Placa de vídeo usada", select(labels.gpu_preference, profile.gpu_preference, (value) => ((profile.gpu_preference = value), commit())), "Gravado nas configurações de gráficos do Windows ao iniciar o jogo."),
        toggle("Desativar otimizações de tela cheia", "Resolve engasgos e atraso de entrada em alguns jogos antigos.", profile.disable_fullscreen_optimizations, (value) => ((profile.disable_fullscreen_optimizations = value), commit())),
        toggle("Ignorar o escalonamento de DPI do Windows", "Evita imagem borrada em monitores com escala acima de 100%.", profile.high_dpi_aware, (value) => ((profile.high_dpi_aware = value), commit())),
        h("div", { class: "field" }, h("span", {}, "Variáveis de ambiente"), variables),
      ),
      { action: h("div", { class: "row-actions" }, button(in_use ? "Em uso" : "Usar este perfil", () => ((game.active_profile = profile.id), commit()), { kind: in_use ? "" : "primary", size: "small", disabled: in_use }), button("Duplicar", () => add_profile(profile), { size: "small" }), button("Excluir", remove_profile, { kind: "danger", size: "small", disabled: game.profiles.length === 1 })) },
    ),
  );
}

function render_general(game) {
  const commit = () => persist(game);
  const requirements = game.requirements;
  const number_input = (value, onchange) => h("input", { type: "number", min: "0", max: "128", value: String(value), onchange: (event) => onchange(Math.max(0, Math.min(128, Number.parseInt(event.target.value, 10) || 0))) });

  const change_executable = async () => {
    const executable = await dialog.open({ multiple: false, filters: [{ name: "Executáveis", extensions: ["exe"] }] });
    if (!executable) return;
    game.executable = executable;
    commit();
  };
  const change_directory = async () => {
    const directory = await dialog.open({ directory: true, title: "Pasta de trabalho" });
    if (!directory) return;
    game.working_directory = directory;
    commit();
  };
  const change_cover = async () => {
    const image = await dialog.open({ multiple: false, title: "Escolha a capa", filters: [{ name: "Imagens", extensions: ["png", "jpg", "jpeg", "webp"] }] });
    if (!image) return;
    Object.assign(game, await call("set_cover", { entryId: game.id, image }));
    state.covers = await invoke("game_covers");
    render();
  };
  const remove_cover = async () => {
    Object.assign(game, await call("clear_cover", { entryId: game.id }));
    state.covers = await invoke("game_covers");
    render();
  };
  const remove = async () => {
    const confirmed = await dialog.ask(`Remover "${game.name}" da biblioteca? Os arquivos do jogo e os backups de save continuam no disco.`, { title: "Remover da biblioteca", kind: "warning", okLabel: "Remover", cancelLabel: "Cancelar" });
    if (!confirmed) return;
    await call("remove_game", { entryId: game.id });
    state.overview.games = state.overview.games.filter((item) => item.id !== game.id);
    state.selected_game = null;
    render();
  };

  return h(
    "div",
    { class: "stack" },
    card(
      "Identificação",
      null,
      h(
        "div",
        { class: "form" },
        field("Nome", h("input", { type: "text", value: game.name, maxlength: "80", onchange: (event) => ((game.name = event.target.value), commit()) })),
        h("div", { class: "field" }, h("span", {}, "Capa"), h("small", {}, "PNG, JPG ou WebP de até 4 MB. Fica guardada só no seu PC."), h("div", { class: "row-actions" }, button("Escolher imagem", change_cover, { size: "small", icon: "image" }), game.cover && button("Remover capa", remove_cover, { kind: "ghost", size: "small" }))),
        h("div", { class: "field" }, h("span", {}, "Executável"), h("div", { class: "path" }, game.executable), h("div", {}, button("Trocar executável", change_executable, { size: "small" }))),
        h("div", { class: "field" }, h("span", {}, "Pasta de trabalho"), h("div", { class: "path" }, game.working_directory || "Pasta do executável"), h("div", {}, button("Escolher pasta", change_directory, { size: "small", icon: "folder" }))),
      ),
    ),
    card(
      "Requisitos do jogo",
      "Opcional. Informe os requisitos mínimos para o launcher comparar com o seu PC em Compatibilidade.",
      h(
        "div",
        { class: "form" },
        h("div", { class: "pair" }, field("VRAM mínima (GB)", number_input(requirements.min_vram_gb, (value) => ((requirements.min_vram_gb = value), commit()))), field("RAM mínima (GB)", number_input(requirements.min_ram_gb, (value) => ((requirements.min_ram_gb = value), commit())))),
        toggle("Exige ray tracing por hardware", null, requirements.needs_ray_tracing, (value) => ((requirements.needs_ray_tracing = value), commit())),
        toggle("Exige mesh shaders (DirectX 12 Ultimate)", null, requirements.needs_mesh_shaders, (value) => ((requirements.needs_mesh_shaders = value), commit())),
        toggle("Exige AVX2", null, requirements.needs_avx2, (value) => ((requirements.needs_avx2 = value), commit())),
      ),
    ),
    card("Remover da biblioteca", "Tira o jogo da lista. Os arquivos do jogo e os backups continuam no disco.", h("div", {}, button("Remover da biblioteca", remove, { kind: "danger" }))),
  );
}

function render_compatibility() {
  if (!state.inspection) return h("p", { class: "muted" }, "Analisando o executável…");
  const { report, checks } = state.inspection;
  return h(
    "div",
    { class: "stack" },
    card("Resultado", "Comparação do executável e dos requisitos com o seu PC.", check_list(checks), { flush: true }),
    report.readable &&
      card(
        "Executável",
        null,
        sheet([
          ["Arquitetura", report.architecture],
          ["Armazenamento",state.inspection.storage||"Tipo não informado",gigabytes(state.inspection.free_mb,1)+" GB livres"],
          ["API gráfica", report.graphics_apis.length ? report.graphics_apis.join(", ") : "Não identificada no executável principal"],
          ["Bibliotecas importadas", `${report.libraries.length}`, report.missing_libraries.length ? `${report.missing_libraries.length} não encontradas` : "Todas encontradas"],
          ["Tamanho", report.size_mb < 1 ? "Menos de 1 MB" : `${report.size_mb} MB`],
        ]),
        { flush: true },
      ),
  );
}

async function refresh_backups(game) {
  state.backups = await call("list_backups", { entryId: game.id });
  render();
}

function render_saves(game) {
  const commit = () => persist(game);
  const discover=async()=>{
    const paths=await call("discover_saves",{entryId:game.id});
    if(!paths.length)return toast("Nenhuma pasta nova encontrada nos locais conhecidos.");
    for(const path of paths){
      if(await dialog.ask("Confirme que esta pasta contém exclusivamente saves deste jogo antes de adicionar.\n\n"+path,{title:"Pasta candidata"})){
        game.save_directories.push(path);
        await persist(game);
      }
    }
  };
  const add_directory = async () => {
    const directory = await dialog.open({ directory: true, title: "Pasta onde o jogo grava os saves" });
    if (!directory || game.save_directories.includes(directory)) return;
    game.save_directories.push(directory);
    commit();
  };
  const create = async () => {
    const name = progressLabels[desk.category]+" · "+( document.getElementById("backup-name").value.trim() || `Backup de ${new Date().toLocaleDateString("pt-BR")}`);
    const details={progress:desk.category};
    for(const key of ["author","version","description"])details[key]=document.getElementById("save-"+key).value.trim();
    const backup = await call("create_backup", { entryId: game.id, name,details });
    toast(`Backup criado com ${backup.files} arquivos.`, "success");
    await refresh_backups(game);
  };
  const restore = async (backup) => {
    const confirmed = await dialog.ask(`Restaurar "${backup.name}"? Os saves atuais são guardados antes num backup automático.`, { title: "Restaurar backup", kind: "warning", okLabel: "Restaurar", cancelLabel: "Cancelar" });
    if (!confirmed) return;
    await call("restore_backup", { entryId: game.id, backupId: backup.id });
    toast("Backup restaurado.", "success");
    await refresh_backups(game);
  };
  const remove = async (backup) => {
    const confirmed = await dialog.ask(`Excluir o backup "${backup.name}"? Isso não pode ser desfeito.`, { title: "Excluir backup", kind: "warning", okLabel: "Excluir", cancelLabel: "Cancelar" });
    if (!confirmed) return;
    await call("delete_backup", { entryId: game.id, backupId: backup.id });
    await refresh_backups(game);
  };
  const export_archive = async (backup) => {
    const destination = await dialog.save({ defaultPath: `${game.name} - ${backup.name}.zip`.replace(/[\\/:*?"<>|]/g, " "), filters: [{ name: "Arquivo zip", extensions: ["zip"] }] });
    if (!destination) return;
    await call("export_backup", { entryId: game.id, backupId: backup.id, destination });
    toast("Backup exportado.", "success");
  };
  const import_archive = async () => {
    const archive = await dialog.open({ multiple: false, filters: [{ name: "Arquivo zip", extensions: ["zip"] }] });
    if (!archive) return;
    await call("import_backup", { entryId: game.id, archive });
    toast("Backup importado. Restaure quando quiser usar.", "success");
    await refresh_backups(game);
  };

  const has_directories = game.save_directories.length > 0;
  const directories = has_directories
    ? game.save_directories.map((directory, index) => h("div", { class: "list-row" }, h("div", { class: "path" }, directory), h("div", { class: "row-actions" }, button("Abrir", () => call("reveal_directory", { path: directory }), { size: "small", icon: "folder" }), button("Remover", () => (game.save_directories.splice(index, 1), commit()), { kind: "ghost", size: "small" }))))
    : h("div", { class: "list-row" }, h("p", {}, "Nenhuma pasta definida. Aponte a pasta onde este jogo grava os saves para poder fazer backup."), h("span"));

  const filtered=state.backups.filter(b=>!desk.filter || desk.filter==="all" || String(b.details?.progress??8)===desk.filter);
  const backups = filtered.length
    ? h(
        "table",
        { class: "table" },
        h("thead", {}, h("tr", {}, ["Nome", "Criado em", "Arquivos", "Tamanho", ""].map((title) => h("th", {}, title)))),
        h(
          "tbody",
          {},
          filtered.map((backup) =>
            h(
              "tr",
              {},
              h("td", { class: "wrap" }, h("details",{},h("summary",{},backup.name),h("p",{class:"path"},[backup.details?.author,backup.details?.version,backup.details?.description,backup.details?.license,backup.details?.source||(backup.imported?"ZIP local":"Local")].filter(Boolean).join(" · ")+" · "+(game.profiles.find(p=>p.id===backup.profile)?.name||"—")+" · "+(backup.checksum||"Sem SHA-256"))), backup.automatic && h("span", { class: "badge", style: "margin-left:8px" }, "automático")),
              h("td", {}, date_time(backup.created_at)),
              h("td", {}, backup.files),
              h("td", {}, `${(backup.bytes / 1048576).toFixed(1)} MB`),
              h("td", {}, h("div", { class: "row-actions" }, button("Restaurar", () => restore(backup), { size: "small" }), button("Exportar", () => export_archive(backup), { kind: "ghost", size: "small" }), button("Excluir", () => remove(backup), { kind: "danger", size: "small" }))),
            ),
          ),
        ),
      )
    : h("div", { class: "list-row" }, h("p", {}, "Nenhum backup ainda."), h("span"));

  return h(
    "div",
    { class: "stack" },
    card("Progresso do próximo backup","Escolha uma etapa antes de criar a cópia.",h("div",{class:"row-actions"},art(["summit","station","station","summit","station","city","city","city","archive"][desk.category]),select(Object.fromEntries(progressLabels.entries()),String(desk.category),v=>{desk.category=Number(v);render()}))),
    h("div",{class:"row-actions"},[["author","Autor"],["version","Versão do jogo"],["description","Descrição"]].map(([key,label])=>field(label,h("input",{id:"save-"+key,type:"text",maxlength:key==="description"?120:32})))),
    packagePanel(game),
    card("Pastas de save", "Onde este jogo grava o seu progresso.", directories, { flush: true, action: h("div",{class:"row-actions"},button("Detectar",discover,{size:"small"}),button("Adicionar pasta", add_directory, { size: "small", icon: "plus" })) }),
    card(null, null, toggle("Fazer backup automático ao fechar o jogo", "Guarda os cinco mais recentes.", game.automatic_backup, (value) => ((game.automatic_backup = value), commit()))),
    field("Filtrar progresso",select({all:"Todos",...Object.fromEntries(progressLabels.entries())},desk.filter||"all",v=>{desk.filter=v;render()})),
    card("Backups", "Cópias dos seus saves guardadas pelo launcher.", backups, {
      flush: true,
      action: h("div", { class: "row-actions" }, h("input", { type: "text", id: "backup-name", placeholder: "Nome do backup (opcional)", maxlength: "34", style: "width:230px" }), button("Criar backup", create, { kind: "primary", size: "small", disabled: !has_directories }), button("Importar .zip", import_archive, { size: "small", disabled: !has_directories })),
    }),
  );
}

function render_sessions(game) {
  if (!game.sessions.length) return card("Sessões", null, h("p", { class: "muted" }, "As sessões iniciadas pelo launcher aparecem aqui, com duração e uso de CPU, GPU e memória."));
  const percent = (value) => (value === null ? "–" : `${Math.round(value)}%`);
  return card(
    "Sessões",
    "As 20 mais recentes. FPS de apresentação da cadeia principal. 1% low usa o tempo médio dos 1% de intervalos mais lentos.",
    h(
      "table",
      { class: "table" },
      h("thead", {}, h("tr", {}, ["Início", "Duração", "Perfil", "CPU média", "GPU média", "Pico de RAM", "Pico de VRAM", "Saída"].map((title) => h("th", {}, title)))),
      h(
        "tbody",
        {},
        game.sessions.map((session) =>
          h(
            "tr",
            {},
            h("td", {}, date_time(session.started_at)),
            h("td", {}, duration(session.duration_seconds)),
            h("td", {class:"wrap"}, session.profile_name,h("p",{class:"muted"},session.config_id?.slice(0,8)||"Original"),
              session.frames?h("p",{},session.frames.fps.toFixed(1)+" FPS · "+session.frames.frame_ms.toFixed(2)+" ms · 1% low "+session.frames.low.toFixed(1)+" FPS"):session.frame_note),
            h("td", {}, percent(session.average_cpu_percent)),
            h("td", {}, percent(session.average_gpu_percent)),
            h("td", {}, memory_amount(session.peak_memory_mb)),
            h("td", {}, session.peak_vram_mb === null ? "–" : `${gigabytes(session.peak_vram_mb, 1)} GB`),
            h("td", {}, session.exit_code === 0 ? "normal" : `0x${(session.exit_code >>> 0).toString(16).toUpperCase().padStart(8, "0")}`),
          ),
        ),
      ),
    ),
    { flush: true },
  );
}

function render_game(game) {
  const tabs = [
    ["profiles", "Perfis"],
    ["general", "Geral"],
    ["compatibility", "Compatibilidade"],
    ["saves", "Saves"],
    ["sessions", "Sessões"],
  ];
  const tab_content = { profiles: () => render_profiles(game), general: () => render_general(game), compatibility: render_compatibility, saves: () => render_saves(game), sessions: () => h("div",{class:"stack"},comparison(game),render_sessions(game)) };
  return [
    h("div", { style: "margin-bottom:14px" }, button("Biblioteca", () => ((state.selected_game = null), render()), { kind: "ghost", size: "small", icon: "back" })),
    hero(game, null, [play_button(game)]),
    h(
      "div",
      { class: "tabs", role: "tablist" },
      tabs.map(([id, title]) => h("button", { class: "tab", role: "tab", "aria-selected": String(state.game_tab === id), onclick: () => ((state.game_tab = id), render(), load_game_tab()) }, title)),
    ),
    tab_content[state.game_tab](),
  ];
}

function render_library() {
  const games = state.overview.games;
  const game = selected_game();
  if (game) return render_game(game);

  const head = h(
    "div",
    { class: "head" },
    h("div", {}, h("h1", {}, "Biblioteca"), h("p", { class: "lead" }, games.length ? `${games.length} jogo(s) adicionados por você.` : "Os jogos que você adicionar aparecem aqui.")),
    h(
      "div",
      { class: "head-actions" },
      games.length > 0 && h("div", { class: "search" }, icon("search"), h("input", { type: "search", placeholder: "Buscar jogo", value: state.search, "aria-label": "Buscar jogo", oninput: (event) => ((state.search = event.target.value), render_grid()) })),
      button("Adicionar jogo", add_game, { kind: "primary", icon: "plus" }),
    ),
  );
  if (!games.length) {
    return [head, h("div", { class: "empty" }, art("empty",156), h("h2", {}, "Nenhum jogo ainda"), h("p", {}, "Adicione o executável de um jogo instalado no seu PC. O launcher não baixa nem distribui jogos: ele organiza e inicia o que você já tem."), button("Adicionar jogo", add_game, { kind: "primary", icon: "plus" }))];
  }
  return [head, h("div", { class: "grid", id: "game-grid" }, game_cards())];
}

function game_cards() {
  const query = state.search.trim().toLowerCase();
  const running = state.overview.running?.entry_id;
  const cards = state.overview.games
    .filter((game) => game.name.toLowerCase().includes(query))
    .sort((left, right) => (right.last_played ?? right.added_at) - (left.last_played ?? left.added_at))
    .map((game) => {
      const art = cover(game);
      if (running === game.id) art.append(h("span", { class: "badge good game-card-running" }, "Em execução"));
      return h("button", { class: "game-card", "data-game": game.id, onclick: () => open_game(game.id) }, art, h("b", {}, game.name), h("small", {}, game.play_seconds ? `${duration(game.play_seconds)} jogados` : "Nunca iniciado"));
    });
  if (!query) cards.push(h("button", { class: "game-card add", onclick: add_game }, h("div", { class: "cover" }, h("div", {}, icon("plus"), "Adicionar jogo"))));
  if (!cards.length) return h("p", { class: "muted" }, "Nenhum jogo com esse nome.");
  return cards;
}

function render_grid() {
  const grid = document.getElementById("game-grid");
  if (grid) grid.replaceChildren(...[game_cards()].flat());
}

async function change_tweak(tweak, apply) {
  if (apply && tweak.requires_admin) {
    const confirmed = await dialog.ask(`"${tweak.title}" altera uma configuração do sistema e o Windows vai pedir permissão de administrador.${tweak.requires_restart ? " Só vale depois de reiniciar o PC." : ""}`, { title: "Aplicar ajuste", kind: "info", okLabel: "Continuar", cancelLabel: "Cancelar" });
    if (!confirmed) return;
  }
  state.tweaks = await call(apply ? "apply_tweak" : "revert_tweak", { id: tweak.id });
  state.applied_tweaks = await invoke("applied_tweaks");
  toast(apply ? `${tweak.title}: aplicado.` : `${tweak.title}: revertido.`, "success");
  render();
}

let optimizationMode="Equilibrado";
const modes={"Equilibrado":null,"Desempenho máximo":["game_mode","power_plan","background_recording","gpu_preference"],"Baixa latência":["game_mode","background_recording","power_plan"],"Baixa VRAM":["background_recording","gpu_preference"],"Cloud Gaming":["background_recording","game_mode"],"Personalizado":[]};
async function apply_recommended() {
  const pending = state.tweaks.filter((tweak) => (modes[optimizationMode]?.includes(tweak.id) ?? tweak.recommended) && tweak.available && !tweak.applied && !tweak.requires_admin);
  if (!pending.length) return toast("Nada pendente: os ajustes recomendados sem administrador já estão ativos.");
  const confirmed = await dialog.ask(`Aplicar ${pending.length} ajuste(s)?\n\n${pending.map((tweak) => `• ${tweak.title}`).join("\n")}\n\nOs valores atuais são guardados e você pode reverter cada um.`, { title: "Aplicar ajustes recomendados", kind: "info", okLabel: "Aplicar", cancelLabel: "Cancelar" });
  if (!confirmed) return;
  for (const tweak of pending) state.tweaks = await call("apply_tweak", { id: tweak.id });
  state.applied_tweaks = await invoke("applied_tweaks");
  toast("Ajustes recomendados aplicados.", "success");
  render();
}

async function revert_all() {
  if (!state.applied_tweaks.length) return toast("O launcher não alterou nada neste PC.");
  const confirmed = await dialog.ask("Reverter todos os ajustes que o launcher aplicou e restaurar os valores anteriores?", { title: "Reverter ajustes", kind: "warning", okLabel: "Reverter", cancelLabel: "Cancelar" });
  if (!confirmed) return;
  for (const id of [...state.applied_tweaks]) state.tweaks = await call("revert_tweak", { id });
  state.applied_tweaks = await invoke("applied_tweaks");
  toast("Ajustes revertidos.", "success");
  render();
}

function render_optimizer() {
  const active = state.tweaks.filter((tweak) => tweak.applied).length;
  const row = (tweak) => {
    const by_launcher = state.applied_tweaks.includes(tweak.id);
    const action = by_launcher ? button("Reverter", () => change_tweak(tweak, false)) : tweak.applied ? h("span", { class: "badge good" }, icon("check"), "Ativo no sistema") : button("Aplicar", () => change_tweak(tweak, true), { kind: "primary", disabled: !tweak.available });
    return h(
      "div",
      { class: "list-row" },
      h(
        "div",
        {},
        h("h3", {}, tweak.title),
        h("p", {}, tweak.description),
        tweak.note && h("p", {}, tweak.note),
        tweak.current && h("dl", { class: "tweak-facts" },
          [["Estado atual", tweak.current], ["Alteração proposta", tweak.proposed], ["Benefício esperado", tweak.benefit], ["Efeitos colaterais", tweak.side_effects], ["Reinício", tweak.requires_restart ? "Necessário" : "Não precisa"], ["Reversão", "Valor anterior guardado; botão Reverter"]]
            .map(([term, value]) => h("div", {}, h("dt", {}, term), h("dd", {}, value)))),
        h("div", { class: "tags" }, tweak.recommended && h("span", { class: "badge brand" }, "Recomendado para o seu PC"), tweak.requires_admin && h("span", { class: "badge" }, "Pede administrador"), tweak.requires_restart && h("span", { class: "badge" }, "Pede reinício"), by_launcher && h("span", { class: "badge good" }, "Aplicado pelo launcher")),
      ),
      action,
    );
  };
  return [
    h(
      "div",
      { class: "head" },
      h("div", {}, h("h1", {}, "Otimização do Windows"), h("p", { class: "lead" }, "Cada ajuste só é aplicado quando você pede. O valor anterior fica guardado e volta com um clique.")),
      h("div", { class: "head-actions" }, button("Reverter tudo", revert_all), select(Object.fromEntries(Object.keys(modes).map(k=>[k,k])),optimizationMode,v=>{optimizationMode=v;render()}),optimizationMode!=="Personalizado" && button("Aplicar perfil",apply_recommended,{kind:"primary"})),
    ),
    card("Ajustes", `${active} de ${state.tweaks.length} ativos neste PC.`, state.tweaks.map(row), { flush: true }),
    card("Ajustes por jogo", "Prioridade do processo, otimizações de tela cheia, escala de DPI e GPU preferida são definidas em cada perfil de inicialização e aplicadas só ao executável daquele jogo.", h("div", {}, button("Abrir a biblioteca", () => navigate("library"), { size: "small" }))),
    card("Fora do escopo", "O launcher não desativa antivírus, firewall, SmartScreen, atualizações do Windows nem serviços do sistema.", null),
  ];
}

const charts = [
  { key: "cpu", title: "Processador", color: "#7c6cff", fill: "rgba(124,108,255,0.14)" },
  { key: "gpu", title: "Placa de vídeo", color: "#38bdf8", fill: "rgba(56,189,248,0.13)" },
  { key: "memory", title: "Memória", color: "#4ade80", fill: "rgba(74,222,128,0.12)" },
  { key: "vram", title: "Memória de vídeo", color: "#fbbf24", fill: "rgba(251,191,36,0.12)" },
];

function draw_charts() {
  if (state.view !== "performance" || !state.sample) return;
  const readings = gauge_readings(state.sample);
  for (const chart of charts) {
    const container = document.getElementById(`chart-${chart.key}`);
    if (!container) continue;
    const reading = readings[chart.key];
    container.querySelector("b").textContent = reading.text === null ? "indisponível" : `${reading.text} ${reading.unit.replace("/ ", "de ")}`;
    draw_series(container.querySelector("canvas"), state.history[chart.key], chart.color, chart.fill);
  }
  const sensors = document.getElementById("sensor-readout");
  if (sensors) {
    const s = state.sample;
    const missing = "indisponível";
    sensors.textContent = `CPU ${s.cpu_clock_mhz ? `${(s.cpu_clock_mhz / 1000).toFixed(2)} GHz efetivos` : missing} · GPU ${s.gpu_clock_mhz ? `${s.gpu_clock_mhz} MHz` : missing} · temperatura da GPU ${s.gpu_temperature_c != null ? `${Math.round(s.gpu_temperature_c)} °C` : missing} · consumo da GPU ${s.gpu_power_w != null ? `${s.gpu_power_w.toFixed(0)} W` : missing}`;
  }
  const process = document.getElementById("process-readout");
  if (!process) return;
  const sample = state.sample;
  process.textContent = sample.process_memory_mb === null ? "Inicie um jogo pela biblioteca para ver o uso só dele." : `O jogo está usando ${memory_amount(sample.process_memory_mb)} de RAM e ${Math.round(sample.process_cpu_percent ?? 0)}% do processador.`;
}

function render_performance() {
  return [
    h("div", { class: "head" }, h("div", {}, h("h1", {}, "Desempenho"), h("p", { class: "lead" }, "Uso do sistema nos últimos 90 segundos. As médias de cada sessão ficam na página do jogo, em Sessões."))),
    h(
      "div",
      { class: "stack" },
      h(
        "div",
        { class: "charts" },
        charts.map((chart) => h("div", { class: "card chart", id: `chart-${chart.key}` }, h("div", { class: "chart-head" }, h("span", { class: "muted" }, chart.title), h("b", {}, "–")), h("canvas", { "aria-hidden": "true" }))),
      ),
      h("div",{class:"alert"},icon("display"),h("span",{id:"frame-rate"},desk.fps||"Sem medição de FPS. Ative o PresentMon em Componentes.")),
      h("div",{class:"alert"},icon("cpu"),h("div",{},h("strong",{},"Frequência, temperatura e energia"),h("span",{id:"sensor-readout"},"Lendo sensores…"),h("small",{class:"muted",style:"display:block"},"Temperatura, clock e consumo da GPU vêm do nvidia-smi em placas NVIDIA. AMD e Intel exigem SDK do fabricante e aparecem como indisponíveis. Temperatura da CPU não é lida."))),
      h("div", { class: "alert" }, icon("performance"), h("div", {}, h("strong", {}, "Jogo em execução"), h("span", { id: "process-readout" }, ""))),
    ),
  ];
}

function exit_report(report) {
  const { diagnosis, session } = report;
  return card(
    `Última sessão: ${report.game_name}`,
    `${duration(session.duration_seconds)} de sessão, código ${diagnosis.code_hex}.`,
    h(
      "div",
      { class: `check ${diagnosis.crashed ? "error" : "ok"}` },
      h("span", { class: "check-mark" }, icon(diagnosis.crashed ? "alert" : "check")),
      h(
        "div",
        {},
        h("div", { class: "check-title" }, diagnosis.title, diagnosis.confidence && h("span", { class: "badge", style: "margin-left:8px" }, `confiança ${diagnosis.confidence}`)),
        h("div", { class: "check-detail" }, diagnosis.detail, diagnosis.faulting_module && ` Módulo onde a falha ocorreu: ${diagnosis.faulting_module}.`, diagnosis.suggestions.length > 0 && h("ul", {}, diagnosis.suggestions.map((suggestion) => h("li", {}, suggestion))), report.backup_note && h("div", { style: "margin-top:6px" }, report.backup_note)),
      ),
      h("span"),
    ),
    { flush: true },
  );
}

function render_diagnostics() {
  const vendor = state.overview.hardware.primary_gpu?.vendor;
  const driver_link = { nvidia: "nvidia_drivers", amd: "amd_drivers", intel: "intel_drivers" }[vendor];
  const rerun = async () => {
    await load_system_data();
    toast("Verificação refeita.", "success");
    render();
  };
  return [
    h("div", { class: "head" }, h("div", {}, h("h1", {}, "Diagnóstico"), h("p", { class: "lead" }, "Problemas do sistema que atrapalham jogos e a explicação da última vez que um jogo fechou.")), h("div", { class: "head-actions" }, button("Exportar JSON",async()=>{const file=await call("export_diagnostics");toast(file,"success");await call("reveal_directory",{path:await invoke("data_directory")})}),driver_link && button(`Drivers ${labels.vendor[vendor]}`, () => call("open_link", { key: driver_link }), { icon: "download" }), button("Verificar de novo", rerun, { icon: "refresh" }))),
    h(
      "div",
      { class: "stack" },
      state.last_exit ? exit_report(state.last_exit) : card("Última sessão", null, h("p", { class: "muted" }, "Quando um jogo iniciado pelo launcher fechar, o motivo aparece aqui. A compatibilidade de cada jogo fica na página dele.")),
      card("Verificação do sistema", null, check_list(state.checks), { flush: true }),
      card("Pressão de memória", state.background ? `RAM disponível: ${gigabytes(state.overview.hardware.memory.available_mb, 1)} de ${gigabytes(state.overview.hardware.memory.total_mb, 1)} GB. Processos que mais usam memória agora (só nomes; nada é enviado):` : "Lista os processos que mais ocupam RAM, para decidir o que fechar antes de jogar.",
        state.background ? h("table", { class: "table" }, h("tbody", {}, state.background.map((item) => h("tr", {}, h("td", {}, item.name), h("td", {}, memory_amount(item.memory_mb)))))) : null,
        { flush: Boolean(state.background), action: button("Analisar processos", async () => { state.background = await call("background_processes"); render(); }, { size: "small" }) }),
    ),
  ];
}

async function run_assistant() {
  if(!await dialog.ask("Cada PC tem direito a uma única análise por IA. Ela fica vinculada a este computador, inclusive depois de reinstalar o launcher ou o Windows.\n\nEnviar GPU, CPU, memória, tela, capacidades gráficas e um identificador anônimo do PC (hash, sem número de série) ao proxy e à Anthropic?",{title:"Autorizar a análise única"}))return;
  state.busy = true;
  render();
  try {
    state.analysis = await call("analyze_hardware", { useAssistant: true });
    if (state.analysis.note) toast(`${state.analysis.note} Mostrando a análise local.`, "error");
  } finally {
    state.busy = false;
    render();
  }
}

function render_assistant() {
  const analysis = state.analysis;
  const configured = state.overview.proxy_configured;
  const from_assistant = analysis.source === "ai";
  return [
    h(
      "div",
      { class: "head" },
      h("div", {}, h("h1", {}, "Análise por IA"), h("p", { class: "lead" }, "A IA lê só a ficha técnica do seu hardware e escolhe entre opções fechadas: componente, preset e parâmetros permitidos. Ela não conversa, não recebe texto seu e não vê seus arquivos.")),
      h("div", { class: "head-actions" }, from_assistant
        ? h("span", { class: "badge brand" }, icon("check"), `Análise única deste PC${analysis.analyzed_at ? ` · ${date_time(analysis.analyzed_at)}` : ""}`)
        : button(state.busy ? "Analisando…" : "Analisar com IA", run_assistant, { kind: "primary", icon: "assistant", disabled: !configured || state.busy })),
    ),
    h(
      "div",
      { class: "stack" },
      !configured && h("div", { class: "alert" }, icon("about"), h("div", {}, h("strong", {}, "IA não configurada nesta compilação"), "O launcher está usando as regras locais, que funcionam sem internet.")),
      h("div",{class:"row-actions"},art("analysis",130),button("Aplicar em Configurações gráficas",()=>navigate("graphics"),{kind:"primary"}),button("Ver presets gráficos",()=>navigate("presets"))),
      card("Configuração sugerida", `Confiança ${({low:"baixa",medium:"média",high:"alta"})[analysis.confidence]??"—"}. Estimativas de FPS não são exibidas: nenhuma medição foi feita.`, analysis_readout(analysis), { action: h("span", { class: `badge ${from_assistant ? "brand" : ""}` }, from_assistant ? "Análise da IA" : "Regras locais") }),
      analysis.alternatives?.length>0 && card("Componentes alternativos","Também passaram na verificação de compatibilidade deste PC.",h("ul",{class:"reasons"},analysis.alternatives.map(id=>{
        const c=runtime.inventory?.components.find(item=>item.id===id);
        const status=runtime.inventory?.compatibility.find(item=>item.component===id)?.status;
        return h("li",{},h("b",{},c?.name??id),compatibility_labels[status]?.[0]??"");
      })),{flush:true}),
      h(
        "div",
        { class: "columns" },
        card("Por que essa configuração", null, h("ul", { class: "reasons" }, analysis.reason_codes.map((code) => labels.reason[code]).filter(Boolean).map(([title, detail]) => h("li", {}, h("b", {}, title), detail))), { flush: true }),
        h(
          "div",
          { class: "stack" },
          card("Ajustes do Windows sugeridos", null, h("ul", { class: "reasons" }, analysis.recommended_tweaks.map((id) => state.tweaks.find((tweak) => tweak.id === id)).filter(Boolean).map((tweak) => h("li", {}, h("b", {}, tweak.title), tweak.applied ? "Já ativo." : "Ainda não aplicado."))), { flush: true, action: button("Abrir otimização", () => navigate("optimizer"), { size: "small" }) }),
          card("O que é enviado", null, h("p", { class: "muted" }, "O proxy recebe GPU, driver, APIs gráficas, CPU, RAM, tela, tipo de sistema e opções permitidas. Ele remove os nomes livres antes da consulta ao modelo. Nenhum nome de usuário, arquivo ou jogo.")),
        ),
      ),
    ),
  ];
}

async function check_update() {
  state.update = await call("check_update");
  if (state.update.configured && !state.update.available_version) toast("O launcher já está na versão mais recente.", "success");
  render();
}

async function install_update() {
  const confirmed = await dialog.ask(`Instalar a versão ${state.update.available_version}? O launcher fecha e abre de novo.`, { title: "Atualizar o launcher", kind: "info", okLabel: "Instalar", cancelLabel: "Agora não" });
  if (!confirmed) return;
  toast("Baixando a atualização…");
  await call("install_update",{version:state.update.available_version});
}

function render_save_library() {
  const games = state.overview.games;
  const head = h("div", {class:"head"}, h("div", {}, h("h1", {}, "Saves"),
    h("p", {class:"lead"}, "Escolha um jogo para importar, organizar ou restaurar seu progresso.")));
  if (!games.length) return [head, h("div", {class:"empty"}, art("archive",156),
    h("h2", {}, "Adicione um jogo para começar"),
    button("Adicionar jogo", add_game, {kind:"primary", icon:"plus"}))];
  return [head, h("div", {class:"stack"}, games.map(game => {
    const count = game.save_directories.length;
    const folders = count ? count + " pasta(s)" : "Pasta a configurar";
    return card(game.name, folders + " · Backup automático " + (game.automatic_backup ? "ativo" : "desativado"),
      h("div", {}, button(count ? "Gerenciar saves" : "Configurar pastas", () => {
        state.game_tab = "saves";
        return open_game(game.id);
      }, {icon:"folder"})));
  }))];
}

function preference(key, fallback) {
  try { return window.localStorage.getItem("hunit." + key) ?? fallback; }
  catch { return fallback; }
}

function save_preference(key, value) {
  try { window.localStorage.setItem("hunit." + key, value); }
  catch { toast("Não foi possível guardar a preferência.", "error"); render(); }
}

function render_about() {
  const update = state.update;
  const configured = state.overview.update_configured;
  const reveal_data = async () => call("reveal_directory", { path: await invoke("data_directory") });
  const mark = h("div");
  mark.append(h("img",{src:"assets/symbol.png",width:78,alt:""}));
  const link = (text, key, icon_name) => button(text, () => call("open_link", { key }), { icon: icon_name });
  return [
    h("div", { class: "head" }, h("div", {}, h("h1", {}, "Configurações"))),
    card("Interface", "Preferências deste usuário no launcher.",
      h("div", {class:"stack"},
        h("label", {}, "Idioma ", select({"pt-BR":"Português (Brasil)", en:"English"}, language, value => {
          save_preference("language", value);
          window.location.reload();
        })),
        h("label", {}, "Página inicial ", select(Object.fromEntries(views), preference("start","home"),
          id => save_preference("start", id))),
        toggle("Reduzir movimento", "Desativa animações e transições. A preferência do Windows também é respeitada.",
          preference("motion","auto") === "reduce", enabled => {
            save_preference("motion", enabled ? "reduce" : "auto");
            document.documentElement.classList.toggle("reduce-motion", enabled);
          }))),
    h(
      "div",
      { class: "stack" },
      card(null, null, h("div", { style: "display:flex;gap:18px;align-items:center" }, mark.firstChild, h("div", {}, h("h2", { style: "font-size:20px" }, "H-Unit Launcher"), h("p", { class: "muted" }, `Versão ${state.overview.version}. Organiza, otimiza e inicia jogos que você já tem instalados. Não baixa nem distribui jogos.`), h("div", { class: "row-actions", style: "margin-top:14px" }, link("Discord", "discord", "chat"), link("Código no GitHub", "repository", "code"), link("Relatar um problema", "issues", "alert"))))),
      card(
        "Atualização",
        configured ? "As versões novas chegam pelo GitHub Releases, assinadas." : "Canal de atualização não configurado nesta compilação.",
        h("div", { class: "stack" }, update?.available_version && h("div", { class: "alert" }, icon("download"), h("div", {}, h("strong", {}, `Versão ${update.available_version} disponível`), update.notes ?? "",update.size&&h("p",{},(update.size/1048576).toFixed(2)+" MiB"),h("p",{id:"download-progress"}))), h("div", { class: "row-actions" }, button("Procurar atualização", check_update, { icon: "refresh", disabled: !configured }), update?.available_version && button("Instalar agora", install_update, { kind: "primary", icon: "download" }), link("Todas as versões", "releases", "code"))),
      ),
      card("Seus dados", "Biblioteca, perfis, capas, backups de save e o registro dos ajustes ficam numa pasta local do seu usuário.", h("div", {}, button("Abrir pasta de dados", reveal_data, { icon: "folder" }))),
    ),
  ];
}

const renderers = { saves:render_save_library, builds:render_components, graphics:render_graphics, presets:render_presets_library, dxvk:renderStudio, "local-builds":renderStudio, home: render_home, library: render_library, optimizer: render_optimizer, performance: render_performance, diagnostics: render_diagnostics, assistant: render_assistant, about: render_about };

function render() {
  if (!state.overview) return;
  build_rail();
  const content = renderers[state.view]();
  document.getElementById("view").replaceChildren(...[content].flat(Infinity).filter(Boolean));
  draw_charts();
}

async function load_system_data() {
  [state.checks, state.tweaks, state.applied_tweaks, state.analysis] = await Promise.all([invoke("system_checks"), invoke("list_tweaks"), invoke("applied_tweaks"), invoke("analyze_hardware", { useAssistant: false })]);
}

function push_history(key, value) {
  const series = state.history[key];
  series.push(value ?? 0);
  if (series.length > history_length) series.shift();
}

function on_sample(sample) {
  state.sample = sample;
  push_history("cpu", sample.cpu_percent);
  push_history("gpu", sample.gpu_percent);
  push_history("memory", sample.memory_total_mb ? (sample.memory_used_mb / sample.memory_total_mb) * 100 : 0);
  push_history("vram", sample.vram_used_mb !== null && sample.vram_total_mb ? (sample.vram_used_mb / sample.vram_total_mb) * 100 : 0);
  update_statusbar();
  draw_charts();
}

function on_start(running) {
  state.overview.running = running;
  update_session();
  render();
}

async function on_exit(report) {
  desk.fps=null;
  state.last_exit = report;
  state.overview = await invoke("overview");
  if (state.selected_game === report.entry_id && state.game_tab === "saves") state.backups = await invoke("list_backups", { entryId: report.entry_id });
  if (report.diagnosis.crashed) {
    state.view = "diagnostics";
    toast(`${report.game_name} fechou com erro. Veja o diagnóstico.`, "error");
  } else {
    toast(`${report.game_name} encerrado após ${duration(report.session.duration_seconds)}.`);
  }
  update_session();
  render();
}

function bind_window_controls() {
  document.getElementById("window-minimize").addEventListener("click", () => app_window.minimize());
  document.getElementById("window-maximize").addEventListener("click", () => app_window.toggleMaximize());
  document.getElementById("window-close").addEventListener("click", () => app_window.close());
}

async function start() {
  bind_window_controls();
  const initial = preference("start", "home");
  state.view = views.some(([id]) => id === initial) ? initial : "home";
  document.documentElement.classList.toggle("reduce-motion", preference("motion","auto") === "reduce");
  invoke("catalog",{refresh:false}).then(data=>{
    desk.catalog=data;
    if(["presets","builds"].includes(state.view)) render();
    return invoke("catalog",{refresh:true});
  }).then(data=>{desk.catalog=data;if(["presets","builds"].includes(state.view))render()}).catch(e=>toast(String(e),"error"));
  build_statusbar();
  document.addEventListener("contextmenu", (event) => event.preventDefault());
  state.overview = await invoke("overview");
  build_rail();
  document.getElementById("view").replaceChildren(h("p", { class: "muted" }, "Lendo o hardware…"));
  [state.covers] = await Promise.all([invoke("game_covers"), load_system_data()]);
  desk.inventory=await invoke("package_action",{action:"list",id:"",entryId:null,path:null}).catch(()=>null);
  load_components();
  await listen("package-progress",({payload})=>{const bar=document.getElementById("package-progress");if(bar)bar.value=payload});
  await listen("component-progress",({payload})=>{
    if(!runtime.pending)return;
    runtime.progress=payload;
    if(state.view==="builds")render();
  });
  await listen("frame-rate",({payload:[pid,fps]})=>{
    if(state.overview.running?.process_id!==pid)return;
    desk.fps=fps.toFixed(1)+" FPS · "+(1000/fps).toFixed(2)+" ms · PresentMon";
    const label=document.getElementById("frame-rate");if(label)label.textContent=desk.fps;
  });
  await listen("update-progress",({payload:[done,total]})=>{
    const label=document.getElementById("download-progress");
    if(label) label.textContent=(done/1048576).toFixed(1)+" MiB"+(total?" / "+(total/1048576).toFixed(1)+" MiB":"");
  });
  await listen("performance_sample", (event) => on_sample(event.payload));
  await listen("game_started", (event) => on_start(event.payload));
  await listen("game_exited", (event) => on_exit(event.payload));
  render();
  update_session();
}

start().catch((error) => {
  document.getElementById("view").replaceChildren(h("div", { class: "empty" }, h("h2", {}, "O launcher não conseguiu iniciar"), h("p", {}, String(error))));
});
