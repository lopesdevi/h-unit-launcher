// Window shell: grouped sidebar, titlebar status, inspector with live telemetry and runtime state.
// Loaded before app.js; functions run after app.js defines state, h(), icon() and helpers.

const rail_groups = [
  ["Jogar", ["home", "setup", "library"]],
  ["Configurar", ["builds", "graphics", "presets", "assistant", "saves"]],
  ["Sistema", ["optimizer", "performance", "diagnostics", "console"]],
];

function rail_item(id, title) {
  const pending = id === "diagnostics" ? state.checks.filter((check) => check.level === "error" || check.level === "warning").length : 0;
  const updates = id === "builds" ? runtime_update_count() : 0;
  const count = pending || updates;
  return h(
    "button",
    { class: "rail-item", "data-view": id, title: tr(title), "aria-current": state.view === id ? "page" : null, onclick: () => navigate(id) },
    icon(id),
    h("span", {}, title),
    count > 0 && h("span", { class: "rail-count", title: pending ? `${pending} itens pedem atenção` : `${updates} versões novas` }, count),
  );
}

function build_rail() {
  const titles = Object.fromEntries(views);
  document.getElementById("rail-items").replaceChildren(...rail_groups.flatMap(([group, ids]) => [h("div", { class: "rail-group" }, group), ...ids.map((id) => rail_item(id, titles[id]))]));
  document.getElementById("rail-foot").replaceChildren(
    rail_item("about", titles.about),
    button("Discord", () => call("open_link", { key: "discord" }), { icon: "chat", kind: "ghost", size: "small", label: "Comunidade no Discord" }),
    h("div", { class: "rail-version" }, state.overview ? `v${state.overview.version}` : ""),
  );
  const crumb = document.getElementById("crumb");
  if (crumb) crumb.textContent = tr(titles[state.view] ?? "");
}

/// Installed components whose catalog has a newer stable release than the active one.
function runtime_update_count() {
  const inventory = runtime.inventory;
  if (!inventory) return 0;
  return Object.entries(inventory.active).filter(([id, version]) => {
    const component = inventory.components.find((item) => item.id === id);
    const latest = component?.releases.find((release) => release.channel === "stable");
    return latest && latest.version !== version && !inventory.installed.some((item) => item.component === id && item.version === latest.version);
  }).length;
}

function focus_game() {
  const games = state.overview?.games ?? [];
  return game_by_id(state.selected_game) ?? game_by_id(graphics.game) ?? [...games].sort((a, b) => (b.last_played ?? b.added_at) - (a.last_played ?? a.added_at))[0] ?? null;
}

function inspector_meter(key, name) {
  return h("div", { class: "meter", id: `meter-${key}` }, h("span", { class: "meter-name" }, name), h("div", { class: "meter-track" }, h("div", { class: "meter-fill" })), h("span", { class: "meter-value" }, "–"));
}

function render_inspector() {
  const panel = document.getElementById("inspector");
  if (!panel || !state.overview) return;
  const { hardware } = state.overview;
  const gpu = hardware.primary_gpu;
  const game = focus_game();
  const inventory = runtime.inventory;
  const bound = game && graphics.game === game.id ? graphics.view?.component : null;
  const component = inventory?.components.find((item) => item.id === bound);
  const active = bound ? inventory?.active[bound] : null;
  const session = game?.sessions?.[0];
  const analysis = state.analysis;
  panel.replaceChildren(
    h(
      "section",
      { class: "inspector-section" },
      h("h2", {}, icon("gpu"), "Sistema"),
      h("dl", { class: "kv" }, h("dt", {}, "GPU"), h("dd", { title: gpu?.name ?? "" }, gpu ? gpu.name : "não detectada"), h("dt", {}, "Driver"), h("dd", {}, gpu?.driver_version || "—"), h("dt", {}, "D3D12"), h("dd", {}, gpu?.caps ? `FL ${gpu.caps.feature_level?.replace("_", ".") ?? "?"} · SM ${gpu.caps.shader_model ?? "?"}` : "—")),
      inspector_meter("gpu", "GPU"),
      inspector_meter("vram", "VRAM"),
      inspector_meter("cpu", "CPU"),
      inspector_meter("memory", "RAM"),
      h("dl", { class: "kv", style: "margin-top:8px" }, h("dt", {}, "Clock CPU"), h("dd", { id: "inspector-clock" }, "–"), h("dt", {}, "Sensor GPU"), h("dd", { id: "inspector-sensor" }, "–")),
    ),
    h(
      "section",
      { class: "inspector-section" },
      h("h2", {}, icon("builds"), "Runtime"),
      game
        ? h("dl", { class: "kv" },
            h("dt", {}, "Jogo"), h("dd", { title: game.name }, game.name),
            h("dt", {}, "Componente"), h("dd", {}, component ? h("span", {}, h("span", { class: `state-dot ${active ? "ok" : "warn"}` }), component.name) : bound ? bound : "nenhum vinculado"),
            h("dt", {}, "Versão ativa"), h("dd", {}, active ?? "—"),
            h("dt", {}, "Preset"), h("dd", {}, graphics.game === game.id ? graphics.view?.preset || "—" : "—"))
        : h("p", { class: "muted" }, "Adicione um jogo para ver o runtime."),
      game && !bound && button("Configurar runtime", () => navigate("graphics"), { size: "small", icon: "graphics" }),
    ),
    h(
      "section",
      { class: "inspector-section" },
      h("h2", {}, icon("performance"), "Última sessão"),
      session
        ? h("dl", { class: "kv" },
            h("dt", {}, "Duração"), h("dd", {}, duration(session.duration_seconds)),
            h("dt", {}, "FPS"), h("dd", {}, session.frames ? `${session.frames.fps.toFixed(1)} · 1% ${session.frames.low.toFixed(1)}` : "sem captura"),
            h("dt", {}, "Pico VRAM"), h("dd", {}, session.peak_vram_mb == null ? "—" : `${session.peak_vram_mb} MB`),
            h("dt", {}, "Saída"), h("dd", {}, session.exit_code === 0 ? "0 · normal" : `0x${(session.exit_code >>> 0).toString(16).toUpperCase().padStart(8, "0")}`))
        : h("p", { class: "muted" }, "Nenhuma sessão registrada."),
    ),
    h(
      "section",
      { class: "inspector-section" },
      h("h2", {}, icon("assistant"), "Recomendação"),
      analysis
        ? h("dl", { class: "kv" },
            h("dt", {}, "Origem"), h("dd", {}, analysis.source === "ai" ? "IA · análise única" : "regras locais"),
            h("dt", {}, "Preset"), h("dd", {}, analysis.preset),
            h("dt", {}, "Perfil"), h("dd", {}, analysis.console_profile === "series-x" ? "Series X" : "Series S"),
            h("dt", {}, "Upscaling"), h("dd", {}, analysis.upscaler === "none" ? "nativo" : `${analysis.upscaler.toUpperCase()} · ${analysis.upscaler_mode}`))
        : h("p", { class: "muted" }, "Analisando…"),
    ),
  );
  update_inspector();
}

function update_inspector() {
  const sample = state.sample;
  if (!sample) return;
  const readings = gauge_readings(sample);
  const values = {
    gpu: readings.gpu.text === null ? "–" : `${readings.gpu.text}%`,
    vram: sample.vram_used_mb === null ? "–" : `${sample.vram_used_mb}/${sample.vram_total_mb} MB`,
    cpu: `${readings.cpu.text}%`,
    memory: `${gigabytes(sample.memory_used_mb, 1)}/${gigabytes(sample.memory_total_mb, 1)} GB`,
  };
  for (const key of Object.keys(values)) {
    const meter = document.getElementById(`meter-${key}`);
    if (!meter) continue;
    meter.querySelector(".meter-value").textContent = values[key];
    const fill = meter.querySelector(".meter-fill");
    fill.style.width = `${Math.min(100, readings[key].percent ?? 0)}%`;
    fill.classList.toggle("hot", (readings[key].percent ?? 0) >= 92);
  }
  const clock = document.getElementById("inspector-clock");
  if (clock) clock.textContent = sample.cpu_clock_mhz ? `${(sample.cpu_clock_mhz / 1000).toFixed(2)} GHz` : "–";
  const sensor = document.getElementById("inspector-sensor");
  if (sensor) sensor.textContent = sample.gpu_temperature_c != null ? `${Math.round(sample.gpu_temperature_c)} °C · ${sample.gpu_clock_mhz ?? "?"} MHz` : "sem sensor";
}

function update_titlebar_status() {
  const status = document.getElementById("titlebar-status");
  if (!status) return;
  const inventory = runtime.inventory;
  const updates = runtime_update_count();
  status.replaceChildren(...[
    h("span", {}, "catálogo ", h("b", {}, inventory ? `v${inventory.catalog_version}` : "…")),
    h("span", {}, "runtimes ", h("b", {}, inventory ? String(inventory.installed.length) : "…")),
    updates > 0 && h("span", {}, "atualizações ", h("b", {}, String(updates))),
    h("span", {}, "IA ", h("b", {}, state.analysis?.source === "ai" ? "feita" : "local")),
  ].filter(Boolean));
}

function inspector_preference() {
  try {
    return window.localStorage.getItem("hunit.inspector");
  } catch {
    return null;
  }
}

function toggle_inspector() {
  const win = document.getElementById("window");
  const wide = window.matchMedia("(min-width: 1600px)").matches;
  if (wide) {
    const collapsed = win.classList.toggle("inspector-collapsed");
    try { window.localStorage.setItem("hunit.inspector", collapsed ? "collapsed" : "open"); } catch { /* preference only */ }
  } else {
    win.classList.toggle("inspector-open");
  }
  sync_inspector_toggle();
  render_inspector();
}

function sync_inspector_toggle() {
  const win = document.getElementById("window");
  const wide = window.matchMedia("(min-width: 1600px)").matches;
  const visible = wide ? !win.classList.contains("inspector-collapsed") : win.classList.contains("inspector-open");
  document.getElementById("inspector-toggle")?.setAttribute("aria-pressed", String(visible));
}

function bind_window_controls() {
  const set = (id, name, handler) => {
    const element = document.getElementById(id);
    element.replaceChildren(icon(name));
    element.addEventListener("click", handler);
  };
  set("inspector-toggle", "panel", toggle_inspector);
  set("window-minimize", "minimize", () => app_window.minimize());
  set("window-maximize", "maximize", () => app_window.toggleMaximize());
  set("window-close", "close", () => app_window.close());
  if (inspector_preference() === "collapsed") document.getElementById("window").classList.add("inspector-collapsed");
  window.matchMedia("(min-width: 1600px)").addEventListener("change", sync_inspector_toggle);
  sync_inspector_toggle();
}
