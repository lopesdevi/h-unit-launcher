// Bench: each session's use of processor, card and memory, second by second, and what the layer
// logged about frames and memory (src-tauri/src/bench.rs). One package per session for the team.
const bench = { list: null, loading: false, selected: null, detail: null, detail_loading: false };
const bench_charts = new Map();

function bench_visible() {
  return state.view === "library" && state.library_mode === "bench" && !selected_game();
}

function bench_percent(value) {
  return value === null || value === undefined ? "–" : `${Math.round(value)}%`;
}

function bench_gb(megabytes) {
  return megabytes === null || megabytes === undefined ? "–" : `${(megabytes / 1024).toFixed(1)} GB`;
}

function bench_median(values) {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

function bench_pressured(memory) {
  return memory.over_target_samples > 0 || memory.at_budget_samples > 0 || memory.window_refused > 0 || memory.level >= 2;
}

async function bench_refresh(name = null) {
  bench.loading = true;
  try {
    bench.list = await invoke("bench_list");
  } catch (error) {
    bench.list = [];
    toast(error, "error");
  }
  bench.loading = false;
  const wanted = name ?? bench.selected;
  const pick = bench.list.some((item) => item.name === wanted) ? wanted : bench.list[0]?.name ?? null;
  if (pick) await bench_select(pick, false);
  else Object.assign(bench, { selected: null, detail: null });
  if (bench_visible()) render();
}

async function bench_select(name, redraw = true) {
  Object.assign(bench, { selected: name, detail: null, detail_loading: true });
  if (redraw && bench_visible()) render();
  try {
    bench.detail = await invoke("bench_load", { name });
  } catch (error) {
    toast(error, "error");
  }
  bench.detail_loading = false;
  if (redraw && bench_visible()) render();
}

async function bench_clipboard(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const area = h("textarea", { class: "visually-hidden" });
    area.value = text;
    document.body.append(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
}

async function bench_export(record) {
  const stamp = new Date(record.started_at * 1000).toISOString().slice(0, 16).replace(/[:T]/g, "-");
  const destination = await dialog.save({
    defaultPath: `H-Unit bench ${record.game_name} ${stamp}.zip`.replace(/[\\/:*?"<>|]/g, " "),
    filters: [{ name: "Arquivo zip", extensions: ["zip"] }],
  });
  if (!destination) return;
  await call("bench_export", { name: record.name, destination });
  toast("Pacote exportado sem o nome do usuário do Windows. Envie o .zip para a equipe do H-Unit.", "success");
}

async function bench_copy(record) {
  await bench_clipboard(await call("bench_summary", { name: record.name }));
  toast("Resumo copiado. Cole junto com o pacote quando falar com a equipe.", "success");
}

function bench_open_console(record) {
  state.view = "console";
  render();
  console_pick(record.log);
}

/// The layer's own frame rate, from its `times between presents` windows.
function bench_layer_fps(layer) {
  const median = bench_median(layer.pacing.map((p) => p.median_ms));
  return median ? 1000 / median : null;
}

function bench_sessions() {
  return h(
    "div",
    { class: "card bench-list", role: "list", "aria-label": "Sessões gravadas" },
    bench.list.map((item) => {
      const active = item.name === bench.selected;
      const notable = item.findings.find((f) => f.severity === "error") ?? item.findings.find((f) => f.severity === "warn");
      return h(
        "button",
        { class: `bench-item ${active ? "active" : ""}`, role: "listitem", "aria-current": active ? "true" : null, onclick: () => bench_select(item.name) },
        h("span", { class: "bench-item-top" }, h("b", {}, item.game_name), h("span", { class: "muted" }, duration(item.duration_seconds))),
        h("span", { class: "bench-item-meta" }, `${date_time(item.started_at)} · ${item.runtime ?? "Executável direto"}`),
        h("span", { class: "bench-item-meta" }, `CPU ${bench_percent(item.summary.cpu?.mean)} · GPU ${bench_percent(item.summary.gpu?.mean)} · VRAM ${bench_gb(item.summary.vram_mb?.max)}`),
        notable
          ? h("span", { class: `badge ${notable.severity === "error" ? "bad" : "warn"}`, title: notable.title }, notable.title)
          : item.crashed && h("span", { class: "badge bad", title: item.exit_title }, item.exit_title),
      );
    }),
  );
}

function bench_stats(record) {
  const s = record.summary;
  const layer_fps = bench_layer_fps(record.layer);
  const fps = s.fps
    ? [`${s.fps.mean.toFixed(1)} FPS`, `PresentMon · 5% lentos ${s.fps.low.toFixed(1)}`]
    : layer_fps
    ? [`${layer_fps.toFixed(1)} FPS`, "mediana da camada"]
    : ["–", "sem medição"];
  const share = (value) => `${Math.round(value * 100)}% da sessão`;
  const of_total = (used, total) => `${(used / 1024).toFixed(1)} / ${bench_gb(total)}`;
  return h(
    "div",
    { class: "stats" },
    stat("cpu", "CPU do PC", s.cpu ? `${bench_percent(s.cpu.mean)} · p95 ${bench_percent(s.cpu.p95)}` : "–", s.cpu ? `95% ou mais em ${share(s.cpu_saturated)}` : "sem amostras"),
    stat("cpu", "CPU do jogo", s.cpu_game ? bench_percent(s.cpu_game.mean) : "–", s.cpu_game ? `pico ${bench_percent(s.cpu_game.max)} do total` : "sem amostras"),
    stat("gpu", "GPU", s.gpu ? bench_percent(s.gpu.mean) : "–", s.gpu ? `p95 ${bench_percent(s.gpu.p95)}` : "contador indisponível"),
    stat("display", "VRAM (placa inteira)", s.vram_mb ? of_total(s.vram_mb.max, s.vram_total_mb) : "–", s.vram_mb ? `pico · 95% ou mais em ${share(s.vram_full)}` : "contador indisponível"),
    stat("memory", "RAM do PC", s.ram_mb ? of_total(s.ram_mb.max, s.ram_total_mb) : "–", s.ram_game_mb ? `pico · jogo até ${bench_gb(s.ram_game_mb.max)}` : "pico"),
    stat("performance", "FPS", fps[0], fps[1]),
  );
}

function bench_chart(key, title, value, chart) {
  bench_charts.set(key, chart);
  return h(
    "div",
    { class: "card chart" },
    h("div", { class: "chart-head" }, h("span", { class: "muted" }, title), h("b", {}, value)),
    h("canvas", { id: `bench-chart-${key}`, "aria-hidden": "true" }),
    chart.legend && h("div", { class: "chart-legend" }, chart.legend.map(([color, label]) => h("span", {}, h("i", { style: `background:${color}` }), label))),
  );
}

function bench_timeline(record, samples) {
  bench_charts.clear();
  const s = record.summary;
  const span = Math.max(record.duration_seconds, samples.at(-1)?.t ?? 0, 1);
  // A frame that waited for a pipeline compile also shows a translator wait (the translator
  // threads compile): mark it as a compile, not as processor contention.
  const kinds = [["#60a5fa", "travada compilando shader"], ["#f87171", "travada esperando tradução"], ["rgba(251,191,36,0.7)", "outra travada"]];
  const kind_of = (hitch) => (hitch.pso_wait_ms > 0 ? 0 : hitch.thin_wait_ms >= 10 ? 1 : 2);
  const hitches = record.layer.hitches.map((hitch) => ({ t: hitch.at_ms / 1000, color: kinds[kind_of(hitch)][0] }));
  const present = new Set(record.layer.hitches.map(kind_of));
  const legend_hitches = kinds.filter((_, index) => present.has(index));
  const vram_total = s.vram_total_mb || 1;
  let fps_points = samples.filter((sample) => sample.fps !== null).map((sample) => [sample.t, sample.fps]);
  let fps_source = "PresentMon";
  if (!fps_points.length && record.layer.pacing.length) {
    fps_points = record.layer.pacing.map((p) => [p.at_ms / 1000, 1000 / p.median_ms]);
    fps_source = "mediana da camada";
  }
  const fps_max = Math.max(60, Math.ceil(Math.max(0, ...fps_points.map(([, fps]) => fps)) * 1.1));
  return h(
    "div",
    { class: "charts" },
    bench_chart("cpu", "Processador", s.cpu ? `${bench_percent(s.cpu.mean)} média` : "–", {
      span, max: 100, marks: hitches,
      lines: [
        { color: "#7c6cff", points: samples.map((sample) => [sample.t, sample.cpu]) },
        { color: "#c4b5fd", points: samples.map((sample) => [sample.t, sample.cpu_game]) },
      ],
      legend: [["#7c6cff", "PC inteiro"], ["#c4b5fd", "jogo"], ...legend_hitches],
    }),
    bench_chart("gpu", "Placa de vídeo", s.gpu ? `${bench_percent(s.gpu.mean)} média` : "indisponível", {
      span, max: 100, marks: [],
      lines: [{ color: "#38bdf8", points: samples.map((sample) => [sample.t, sample.gpu]) }],
    }),
    bench_chart("vram", "Memória de vídeo", s.vram_mb ? `pico de ${bench_gb(s.vram_mb.max)}` : "indisponível", {
      span, max: 100, marks: [],
      lines: [{ color: "#fbbf24", points: samples.map((sample) => [sample.t, sample.vram_mb === null ? null : (sample.vram_mb / vram_total) * 100]) }],
      legend: [["#fbbf24", `% de ${bench_gb(s.vram_total_mb)}`]],
    }),
    bench_chart("fps", "Quadros por segundo", fps_points.length ? fps_source : "sem medição", {
      span, max: fps_max, marks: hitches,
      lines: [{ color: "#4ade80", points: fps_points }],
      legend: [["#4ade80", `FPS (escala até ${fps_max})`], ...legend_hitches],
    }),
  );
}

function draw_bench_timeline(canvas, { span, max, lines, marks }) {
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
  const x = (t) => (Math.min(span, Math.max(0, t)) / span) * (width - 1);
  const y = (value) => height - 1 - (Math.min(max, Math.max(0, value)) / max) * (height - 2);
  for (const mark of marks) {
    const px = Math.round(x(mark.t)) + 0.5;
    context.strokeStyle = mark.color;
    context.beginPath();
    context.moveTo(px, height);
    context.lineTo(px, height - 9);
    context.stroke();
  }
  for (const line of lines) {
    context.beginPath();
    let open = false;
    for (const [t, value] of line.points) {
      if (value === null || value === undefined || !Number.isFinite(value)) {
        open = false;
        continue;
      }
      if (open) context.lineTo(x(t), y(value));
      else context.moveTo(x(t), y(value));
      open = true;
    }
    context.strokeStyle = line.color;
    context.lineWidth = 1.5;
    context.lineJoin = "round";
    context.stroke();
  }
}

function bench_draw() {
  if (!bench_visible()) return;
  for (const [key, chart] of bench_charts) {
    const canvas = document.getElementById(`bench-chart-${key}`);
    if (canvas) draw_bench_timeline(canvas, chart);
  }
}

/// How long the layer stopped precompiling shaders for lack of free memory.
function bench_preload(layer) {
  const pauses = layer.preload_pauses ?? [];
  if (!pauses.length) return "sem pausa registrada";
  const end = layer.last_ms ?? 0;
  const total = pauses.reduce((sum, p) => sum + Math.max(0, (p.to_ms ?? end) - p.from_ms), 0) / 1000;
  const clock = (ms) => `${Math.floor(ms / 60000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;
  const length = total >= 60 ? `${Math.floor(total / 60)} min ${String(Math.round(total % 60)).padStart(2, "0")} s` : `${Math.round(total)} s`;
  return `pausada por falta de RAM: ${length}, a partir de ${clock(pauses[0].from_ms)}`;
}

function bench_layer_sheet(layer) {
  if (!layer.hitch_count && !layer.memory.length && !layer.pacing.length && layer.translator_threads === null) return null;
  const median = bench_median(layer.pacing.map((p) => p.median_ms));
  const worst = layer.memory.reduce((top, m) => ((m.card_mb ?? 0) > (top?.card_mb ?? 0) ? m : top), null);
  return card(
    "Log da camada",
    "O que a própria camada registrou sobre quadros e memória.",
    sheet([
      ["Travadas registradas", String(layer.hitch_count), `${layer.world_hitch_count} durante o jogo: ${layer.compile_hitch_count ?? 0} compilando shader, ${layer.translator_hitch_count} esperando a tradução de listas`],
      ...((layer.compile_hitch_count ?? 0) > 0 ? [["Compilando shader", `${((layer.compile_hitch_ms ?? 0) / 1000).toFixed(1)} s travado`, `${layer.compile_hitch_paused ?? 0} com a pré-compilação pausada · ${layer.shader_stalls ?? 0} compilações no meio do desenho, a mais longa de ${layer.shader_stall_longest_ms ?? 0} ms`]] : []),
      ["Pré-compilação de shaders", bench_preload(layer), layer.lowest_free_mb == null ? null : `menor RAM livre registrada: ${layer.lowest_free_mb} MB`],
      ["Quadro mediano", median ? `${median.toFixed(1)} ms (${(1000 / median).toFixed(1)} FPS)` : "não registrado", median ? `${layer.pacing.length} janelas medidas` : null],
      ["Threads de tradução de listas", layer.translator_threads === null ? "não registrado" : String(layer.translator_threads)],
      ["Memória da placa no pior resumo", worst ? `${worst.card_mb ?? "?"} de ${worst.budget_mb ?? "?"} MB de orçamento` : "não registrado", layer.memory.length ? `${layer.memory.filter(bench_pressured).length} de ${layer.memory.length} resumos com pressão` : null],
      ["Estimativa da camada", layer.config_fit ?? "não registrada"],
      ["Erros e avisos no log", `${layer.errors} erros, ${layer.warnings} avisos`],
    ]),
    { flush: true },
  );
}

function bench_machine_sheet(record) {
  const m = record.machine;
  const variables = record.environment.map((v) => (v.value === null ? `${v.name} (valor oculto)` : `${v.name}=${v.value}`));
  return card(
    "PC e perfil",
    "Vai no pacote do jogo como está aqui.",
    sheet([
      ["Processador", m.cpu || "não identificado", `${m.physical_cores} núcleos, ${m.logical_cores} threads`],
      ["Memória", `${bench_gb(m.ram_mb)} de RAM`, `${bench_gb(m.commit_limit_mb)} com o arquivo de paginação`],
      ["Placa de vídeo", m.gpu ?? "não detectada", `${bench_gb(m.vram_mb)} · driver ${m.driver ?? "?"}${m.dxgi_budget_mb ? ` · orçamento DXGI ${bench_gb(m.dxgi_budget_mb)}` : ""}`],
      ["Windows", m.windows || "–", `build ${m.windows_build}${m.laptop ? " · notebook" : ""}`],
      ["Tela", m.display],
      ["Perfil", record.profile_name, variables.length ? variables.join(", ") : "sem variáveis de ambiente"],
    ]),
    { flush: true },
  );
}

function bench_detail() {
  if (!bench.detail) {
    return h("div", { class: "bench-detail" }, card(null, null, h("p", { class: "muted" }, bench.detail_loading ? "Lendo a sessão…" : "Escolha uma sessão.")));
  }
  const { record, samples, log_saved } = bench.detail;
  const code = `0x${(record.exit_code >>> 0).toString(16).toUpperCase().padStart(8, "0")}`;
  const status = record.forced_stop ? ["warn", "Encerrado pelo launcher"] : record.crashed ? ["bad", `${record.exit_title} · ${code}`] : ["good", record.exit_title];
  return h(
    "div",
    { class: "bench-detail stack" },
    card(
      record.game_name,
      `${record.runtime ?? "Executável direto"} · ${date_time(record.started_at)} · ${duration(record.duration_seconds)} · perfil ${record.profile_name}`,
      h(
        "div",
        { class: "stack" },
        h("div", { class: "tags" }, h("span", { class: `badge ${status[0]}` }, status[1]), h("span", { class: "badge" }, `uma amostra a cada ${record.interval_seconds} s`), h("span", { class: "badge" }, `${samples.length} amostras`)),
        h(
          "div",
          { class: "row-actions" },
          button("Exportar pacote", () => bench_export(record), { kind: "primary", icon: "download" }),
          button("Copiar resumo", () => bench_copy(record), { icon: "copy" }),
          log_saved && button("Abrir no Console", () => bench_open_console(record), { icon: "console" }),
          button("Discord", () => call("open_link", { key: "discord" }), { kind: "ghost", icon: "chat" }),
        ),
        h("p", { class: "muted" }, "O pacote leva o resumo, o consumo segundo a segundo (consumo.csv), o log completo da camada, as linhas de erro e a análise. O nome do usuário do Windows sai de todos os arquivos. Nada é enviado sozinho: você escolhe para quem mandar."),
      ),
    ),
    bench_stats(record),
    bench_timeline(record, samples),
    record.findings.length
      ? card("O que o launcher encontrou", "Gargalos e falhas reconhecidos no log da camada e no consumo da sessão.", h("div", { class: "findings" }, record.findings.map(finding_view)))
      : card("O que o launcher encontrou", null, h("p", { class: "muted" }, "Nenhum gargalo conhecido nesta sessão. Se algo estranho aconteceu, exporte o pacote mesmo assim: a equipe vê o consumo e o log completo.")),
    h("div", { class: "columns" }, bench_layer_sheet(record.layer), bench_machine_sheet(record)),
  );
}

function render_bench_library() {
  if (bench.list === null && !bench.loading) bench_refresh();
  const head = h(
    "div",
    { class: "head" },
    h("div", {}, h("h1", {}, "Bench"), h("p", { class: "lead" }, "Cada sessão iniciada pelo launcher grava o consumo segundo a segundo e o que a camada registrou. Exporte o pacote de uma sessão e envie para a equipe do H-Unit ver onde o PC trava.")),
    h("div", { class: "head-actions" }, button("Atualizar", () => bench_refresh(), { icon: "refresh", disabled: bench.loading }), button("Abrir pasta", () => call("bench_reveal"), { icon: "folder" })),
  );
  if (bench.list === null) return [library_toolbar(), head, h("p", { class: "muted" }, "Lendo as sessões gravadas…")];
  if (!bench.list.length) {
    return [
      library_toolbar(),
      head,
      h("div", { class: "empty" }, art("analysis", 130), h("h2", {}, "Nenhuma sessão gravada ainda"), h("p", {}, "Jogue pelo launcher: quando o jogo fechar, a sessão aparece aqui com CPU, GPU, VRAM, RAM, FPS e as travadas que a camada registrou.")),
    ];
  }
  return [library_toolbar(), head, h("div", { class: "bench-layout" }, bench_sessions(), bench_detail())];
}

window.addEventListener?.("resize", () => bench_draw());
