// First steps for players without experience: the runtime recommended for this PC, the game
// build folder and Play. Also runs the automatic updates of the launcher and of the installed
// components, both on by default and both optional in Configurações.
const setup = { game: null, component: null, view: null, view_for: null, busy: null };

// Parameters passed on the command line: the only ones usable without a TitleId.
const start_keys = ["console_profile", "stream_budget_mb", "resolution"];

const auto_update_options = {
  launcher: ["Atualizar o launcher sozinho", "Ao abrir, baixa a versão nova assinada, instala e reinicia. Nunca durante um jogo."],
  components: ["Atualizar as camadas sozinho", "Ao abrir e a cada 6 horas, atualiza cada port ativo com a versão estável mais recente (ou pré-lançamento se não houver estável), confere o SHA-256 e mantém a anterior para rollback."],
  prune: ["Guardar só a versão anterior", "Depois de atualizar, apaga as versões baixadas mais antigas que a anterior. Arquivos importados por você ficam."],
};

function auto_update(kind) {
  return preference(`auto_update.${kind}`, "on") !== "off";
}

function auto_update_toggles() {
  return Object.entries(auto_update_options).map(([kind, [label, hint]]) =>
    toggle(label, hint, auto_update(kind), (enabled) => save_preference(`auto_update.${kind}`, enabled ? "on" : "off")),
  );
}

/// Whether this PC still needs the first steps (unknown while the inventory loads).
function setup_pending() {
  const inventory = runtime.inventory;
  if (!inventory || !state.overview) return false;
  return !Object.keys(inventory.active).length || !state.overview.games.length;
}

function setup_component(inventory) {
  const usable = inventory.compatibility.filter((item) => item.status !== "incompatible");
  const id = setup.component ?? inventory.recommended ?? usable[0]?.component;
  return {
    component: inventory.components.find((item) => item.id === id),
    compatibility: inventory.compatibility.find((item) => item.component === id),
    usable,
  };
}

function setup_game() {
  return game_by_id(setup.game) ?? state.overview.games[0] ?? null;
}

async function load_setup_view(game) {
  if (!game || setup.view_for === game.id) return;
  setup.view_for = game.id;
  setup.view = null;
  try {
    setup.view = await invoke("graphics_state", { entryId: game.id });
  } catch {
    setup.view = null;
  }
  if (state.view === "setup") render();
}

async function setup_pick_game(kind) {
  let executable;
  if (kind === "folder") {
    const folder = await dialog.open({ directory: true, multiple: false, title: "Pasta da build do jogo" });
    if (!folder) return;
    try {
      executable = await call("locate_game", { folder });
    } catch {
      return;
    }
  } else {
    executable = await dialog.open({ multiple: false, title: "Executável do jogo", filters: [{ name: "Executáveis", extensions: ["exe"] }] });
    if (!executable) return;
  }
  const existing = state.overview.games.find((game) => game.executable.toLowerCase() === executable.toLowerCase());
  let entry = existing;
  if (!entry) {
    try {
      entry = await call("add_game", { executable });
    } catch {
      return;
    }
    state.overview.games.push(entry);
  }
  setup.game = entry.id;
  setup.view_for = null;
  render();
}

async function setup_play(game, component) {
  setup.busy = "play";
  render();
  try {
    let view = await call("graphics_state", { entryId: game.id });
    if (view.component !== component.id) {
      view = await call("graphics_action", { entryId: game.id, action: "bind", component: component.id, preset: null, values: null, path: null });
    }
    if (!view.preset && view.recommended_preset) {
      const supported = new Set(view.parameters.filter((item) => item.supported).map((item) => item.id));
      const values = Object.fromEntries(Object.entries(view.recommended).filter(([key]) => supported.has(key) && (view.title_id || start_keys.includes(key))));
      view = await call("graphics_action", { entryId: game.id, action: "apply", component: null, preset: view.recommended_preset, values, path: null });
    }
    setup.view = view;
    setup.view_for = game.id;
    await launch(game.id);
  } catch {
    /* toast already shown */
  } finally {
    setup.busy = null;
    render();
  }
}

function setup_step(number, title, done, ...body) {
  return h(
    "section",
    { class: `card setup-step${done ? " done" : ""}` },
    h("div", { class: "setup-mark", "aria-hidden": "true" }, done ? icon("check") : String(number)),
    h("div", { class: "setup-body" }, h("h2", {}, title), ...body),
  );
}

function runtime_step(inventory) {
  const { component, compatibility, usable } = setup_component(inventory);
  if (!component) {
    return setup_step(1, "Camada de compatibilidade", false, h("p", {}, "Nenhuma camada do catálogo passou na verificação deste PC."), button("Ver os requisitos", () => navigate("builds")));
  }
  const active = inventory.active[component.id];
  const latest = component.releases.find((item) => item.channel === "stable") ?? component.releases[0];
  const [status_text, status_kind] = compatibility_labels[compatibility?.status ?? "unknown"];
  const busy = runtime.pending || inventory.busy || Boolean(state.overview.running);
  const chooser = usable.length > 1 && select(
    Object.fromEntries(usable.map((item) => [item.component, `${inventory.components.find((c) => c.id === item.component)?.name ?? item.component} · ${compatibility_labels[item.status][0]}${item.component === inventory.recommended ? " · recomendada" : ""}`])),
    component.id,
    (value) => {
      setup.component = value;
      render();
    },
  );
  if (chooser) chooser.disabled = busy;
  return setup_step(
    1,
    "Camada recomendada para o seu PC",
    Boolean(active),
    h("div", { class: "title-line" }, h("b", {}, component.name), h("span", { class: `badge ${status_kind}` }, status_text), component.id === inventory.recommended && h("span", { class: "badge brand" }, "Recomendado para este PC")),
    h("p", {}, component.description),
    compatibility?.gpu && h("p", { class: "muted" }, `Requisitos medidos via Direct3D 12 em ${compatibility.gpu}.`),
    progress_bar(component),
    h(
      "div",
      { class: "row-actions" },
      active
        ? h("span", { class: "badge good" }, `Instalada · versão ${active}`)
        : button(`Instalar ${component.name} ${latest.version} (${bytes_text(latest.bytes)})`, () => component_action(component, "install", latest.version), { kind: "primary", icon: "download", disabled: busy || compatibility?.status === "incompatible" }),
      chooser,
      button("Detalhes da camada", () => navigate("builds"), { kind: "ghost" }),
    ),
  );
}

function game_step(game) {
  const games = state.overview.games;
  const view = setup.view_for === game?.id ? setup.view : null;
  const chooser = games.length > 1 && select(Object.fromEntries(games.map((item) => [item.id, item.name])), game.id, (value) => {
    setup.game = value;
    setup.view_for = null;
    render();
  });
  return setup_step(
    2,
    "Onde está o jogo",
    Boolean(game),
    game
      ? [
          h("p", {}, h("b", {}, game.name)),
          h("p", { class: "path" }, game.executable),
          view && (view.title_id ? h("p", { class: "muted" }, `TitleId ${view.title_id} encontrado no MicrosoftGame.config: os ajustes gráficos podem ser gravados.`) : h("div", { class: "alert" }, icon("alert"), h("span", {}, "Sem MicrosoftGame.config com TitleId nesta pasta. O jogo abre com perfil de console e orçamento, mas os ajustes do settings.ini ficam de fora."))),
        ]
      : h("p", {}, "Mostre a pasta da build que você já tem. O launcher acha o executável pelo MicrosoftGame.config. Nenhum arquivo do jogo é baixado ou enviado."),
    h("div", { class: "row-actions" }, button(game ? "Trocar a pasta" : "Escolher a pasta do jogo", () => setup_pick_game("folder"), { kind: game ? "" : "primary", icon: "folder" }), button("Escolher o .exe", () => setup_pick_game("file"), { kind: "ghost" }), chooser),
  );
}

function play_step(inventory, game) {
  const { component } = setup_component(inventory);
  const ready = Boolean(component && inventory.active[component.id] && game);
  const view = game && setup.view_for === game.id ? setup.view : null;
  const values = view?.preset ? view.values : view?.recommended ?? {};
  const running = state.overview.running;
  const budget = values.stream_budget_mb;
  const rows = view && [
    ["Preset", view.preset ? `${view.preset} (em uso)` : view.recommended_preset ?? "—"],
    ["Perfil de console", value_text(values.console_profile ?? "series-s")],
    ["Orçamento de streaming", !budget || budget === "0" ? "Automático" : `${budget} MB`],
    ["Upscaling", values.upscaler ? `${value_text(values.upscaler)}${values.upscaler_mode ? ` · ${value_text(values.upscaler_mode)}` : ""}` : "Padrão do jogo"],
    ["Texturas", values.texture_quality ? value_text(values.texture_quality) : "Padrão do jogo"],
    ["Geração de quadros", values.frame_generation ? value_text(values.frame_generation) : "Padrão do jogo"],
  ];
  return setup_step(
    3,
    "Jogar",
    false,
    !ready && h("p", { class: "muted" }, "Conclua os passos acima para liberar o botão."),
    ready && h("p", {}, view?.preset ? "A configuração deste jogo já está aplicada." : "Ao jogar pela primeira vez, o launcher aplica a configuração recomendada para o seu hardware e guarda uma cópia do arquivo anterior."),
    rows && sheet(rows),
    h(
      "div",
      { class: "row-actions" },
      running && game && running.entry_id === game.id
        ? button("Encerrar", stop_running_game, { kind: "danger", size: "large", icon: "stop" })
        : button(view?.preset ? "Jogar" : "Aplicar e jogar", () => setup_play(game, component), { kind: "primary", size: "large", icon: "play", disabled: !ready || Boolean(running) || Boolean(setup.busy) || runtime.pending }),
      ready && button("Ajustar tudo", () => {
        navigate("graphics");
        choose_graphics_game(game.id);
      }, { icon: "graphics" }),
    ),
  );
}

function render_setup() {
  const head = h("div", { class: "head" }, h("div", {}, h("h1", {}, "Primeiros passos"), h("p", { class: "lead" }, "A camada certa para o seu PC, a pasta do jogo e Jogar. Depois disso, launcher e camadas se atualizam sozinhos.")));
  const inventory = runtime.inventory;
  if (!inventory) return [head, h("progress", { "aria-label": "Carregando" })];
  const game = setup_game();
  if (game && setup.view_for !== game.id) queueMicrotask(() => load_setup_view(game));
  return [
    head,
    h(
      "div",
      { class: "stack setup" },
      runtime_step(inventory),
      game_step(game),
      play_step(inventory, game),
      card("Atualizações automáticas", "Você recebe as versões novas sem fazer nada. Desligue aqui se preferir atualizar à mão.", h("div", { class: "stack" }, auto_update_toggles())),
    ),
  ];
}

function setup_teaser() {
  return h(
    "section",
    { class: "card setup-teaser" },
    h("div", { class: "setup-mark", "aria-hidden": "true" }, icon("setup")),
    h("div", { class: "setup-body" }, h("h2", {}, "Comece em três passos"), h("p", {}, "O launcher mostra a camada recomendada para o seu hardware, instala, acha o jogo pela pasta e aplica a configuração certa. Você só clica em Jogar.")),
    button("Começar", () => navigate("setup"), { kind: "primary", size: "large", icon: "play" }),
  );
}

async function prune_versions(component) {
  const inventory = runtime.inventory;
  const active = inventory.active[component.id];
  const older = inventory.installed
    .filter((item) => item.component === component.id && item.version !== active && item.origin === "download")
    .sort((left, right) => right.installed_at - left.installed_at)
    .slice(1);
  for (const item of older) {
    try {
      runtime.inventory = await invoke("component_action", { action: "remove", id: component.id, version: item.version, path: null });
    } catch {
      /* in use or already gone: try again after the next update */
    }
  }
}

let auto_update_timer = null;

/// Launcher first (it restarts), then every active component with a newer catalog release.
/// A newer version that is installed but not active was left on purpose (rollback) and stays.
async function run_auto_updates(first) {
  if (!state.overview || state.overview.running || runtime.pending) return;
  if (first && auto_update("launcher") && state.overview.update_configured) {
    try {
      const status = await invoke("check_update");
      state.update = status;
      if (status.available_version && !state.overview.running) {
        toast(`Atualizando o launcher para a versão ${status.available_version}. Ele reinicia sozinho.`);
        await invoke("install_update", { version: status.available_version });
        return;
      }
    } catch {
      /* offline: try again on the next start */
    }
  }
  if (!auto_update("components")) return;
  try {
    desk.catalog = await invoke("catalog", { refresh: true });
  } catch {
    /* keep the cached catalog */
  }
  await load_components();
  const inventory = runtime.inventory;
  if (!inventory) return;
  for (const [id, active] of Object.entries(inventory.active)) {
    const component = inventory.components.find((item) => item.id === id);
    const latest = component?.releases.find((item) => item.channel === "stable") ?? component?.releases[0];
    if (!latest || latest.version === active) continue;
    if (runtime.inventory.installed.some((item) => item.component === id && item.version === latest.version)) continue;
    if (state.overview.running || runtime.pending) return;
    runtime.pending = true;
    runtime.progress = { id, version: latest.version, stage: "download", done: 0, total: 1 };
    render();
    try {
      runtime.inventory = await invoke("component_action", { action: "update", id, version: null, path: null });
      toast(`${component.name} atualizado para ${latest.version}. A versão anterior ficou para rollback.`, "success");
      if (auto_update("prune")) await prune_versions(component);
    } catch (error) {
      toast(`${component.name}: a atualização automática falhou (${error}). Tente em Builds e componentes.`, "error");
    } finally {
      runtime.pending = false;
      runtime.progress = null;
      render();
    }
  }
}

function schedule_auto_updates() {
  run_auto_updates(true);
  clearInterval(auto_update_timer);
  auto_update_timer = setInterval(() => run_auto_updates(false), 6 * 3600 * 1000);
}
