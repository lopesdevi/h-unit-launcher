// Graphics settings per game: compatibility runtime, presets, custom values, history and
// the runtime's own save folders.
const graphics = { game: null, view: null, pending: false, draft: null };

const value_labels = {
  "series-s": "Series S", "series-x": "Series X", native: "Nativa", game: "Padrão do jogo", off: "Desligado", on: "Ligado",
  fsr: "FSR", dlss: "DLSS", xess: "XeSS", mvfg: "MVFG (da camada)", ultra_quality: "Ultra qualidade", quality: "Qualidade", balanced: "Equilibrado",
  performance: "Desempenho", ultra_performance: "Ultra desempenho", low: "Baixo", medium: "Médio", high: "Alto", ultra: "Ultra",
  boost: "Ligado + Boost", borderless: "Tela cheia sem bordas", windowed: "Janela", "2x": "2x", "3x": "3x", "4x": "4x", "5x": "5x", "6x": "6x",
};

async function graphics_call(action, extra = {}) {
  if (graphics.pending || !graphics.game) return;
  graphics.pending = true;
  render();
  try {
    graphics.view = await call("graphics_action", { entryId: graphics.game, action, component: null, preset: null, values: null, path: null, ...extra });
    if (["use_runtime_saves", "import_saves"].includes(action)) state.overview = await invoke("overview");
    const done = { bind: "Componente definido para o jogo.", apply: "Configuração aplicada e conferida no arquivo.", restore: "Configuração anterior restaurada.", use_runtime_saves: "Pastas de save do componente configuradas.", import_saves: "Saves importados como backup. Restaure na aba Saves." };
    if (done[action]) toast(done[action], "success");
    graphics.draft = null;
  } catch {
    /* toast already shown */
  } finally {
    graphics.pending = false;
    render();
  }
}

async function choose_graphics_game(id) {
  graphics.game = id;
  graphics.view = null;
  graphics.draft = null;
  render();
  try {
    graphics.view = await call("graphics_state", { entryId: id });
  } finally {
    render();
  }
}

function value_text(value) {
  return value_labels[value] ?? value;
}

function values_summary(values) {
  const entries = Object.entries(values ?? {});
  if (!entries.length) return "Sem valores";
  return entries.map(([key, value]) => `${graphics.view?.parameters.find((p) => p.id === key)?.label ?? key}: ${value_text(value)}`).join(" · ");
}

async function apply_values(preset, values) {
  const view = graphics.view;
  const supported = Object.fromEntries(Object.entries(values).filter(([key]) => view.parameters.find((p) => p.id === key)?.supported));
  const skipped = Object.keys(values).filter((key) => !(key in supported));
  const message = [
    `Aplicar "${preset}" ao perfil de inicialização em uso?`,
    view.settings_file ? `O launcher guarda uma cópia de ${view.settings_file} antes de alterar só as chaves documentadas.` : "Sem TitleId conhecido: só os parâmetros de inicialização serão usados.",
    skipped.length ? `Não suportado por este componente (ignorado): ${skipped.join(", ")}.` : "",
  ].filter(Boolean).join("\n\n");
  if (!(await dialog.ask(message, { title: "Aplicar configuração gráfica" }))) return;
  await graphics_call("apply", { preset, values: supported });
}

function parameter_control(parameter, draft) {
  const current = draft[parameter.id];
  if (parameter.id === "frame_rate" && graphics.view?.frame_rates?.length) {
    const rates = { "": "Não definir", 0: "O maior aceito", ...Object.fromEntries(graphics.view.frame_rates.map((rate) => [rate, `${rate} FPS`])) };
    const control = select(rates, current ?? "", (value) => {
      if (value === "") delete draft[parameter.id];
      else draft[parameter.id] = String(value);
    });
    control.disabled = !parameter.supported;
    return control;
  }
  if (parameter.range) {
    return h("input", { type: "number", min: parameter.range[0], max: parameter.range[1], value: current ?? "", placeholder: "não definir", disabled: !parameter.supported, oninput: (event) => {
      const text = event.target.value.trim();
      if (text === "") delete draft[parameter.id];
      else draft[parameter.id] = String(Math.max(parameter.range[0], Math.min(parameter.range[1], Number.parseInt(text, 10) || 0)));
    } });
  }
  const options = { "": "Não definir", ...Object.fromEntries(parameter.options.map((option) => [option, value_text(option)])) };
  const control = select(options, current ?? "", (value) => {
    if (value === "") delete draft[parameter.id];
    else draft[parameter.id] = value;
  });
  control.disabled = !parameter.supported;
  return control;
}

function parameter_hint(view, parameter) {
  const recommended = view.recommended?.[parameter.id];
  const written = parameter.written_as.length ? `grava ${parameter.written_as.join(" / ")}` : "";
  return recommended === undefined ? written : `Recomendado: ${value_text(recommended)}${written ? ` · ${written}` : ""}`;
}

function custom_editor(view) {
  if (!graphics.draft) graphics.draft = { ...view.values };
  const draft = graphics.draft;
  const supported = view.parameters.filter((p) => p.supported);
  const unsupported = view.parameters.filter((p) => !p.supported);
  const groups = (view.groups ?? [["all", "Ajustes"]])
    .map(([id, label]) => [label, supported.filter((p) => !view.groups || p.group === id)])
    .filter(([, items]) => items.length);
  return card(
    "Todos os ajustes",
    "Escolha cada valor ou use Padrão do jogo para devolver o controle ao menu do jogo. Só aparecem os ajustes que esta camada documenta; os marcados como não testados vêm da página Untested do próprio projeto.",
    [
      groups.map(([label, items]) =>
        h(
          "div",
          { class: "param-group" },
          h("h3", {}, label),
          h("div", { class: "param-grid" }, items.map((parameter) => field([parameter.label, parameter.untested && " · não testado pelo projeto"], parameter_control(parameter, draft), parameter_hint(view, parameter)))),
        ),
      ),
      unsupported.length > 0 && h("p", { class: "muted" }, `Não suportado por este componente: ${unsupported.map((p) => p.label).join(", ")}.`),
      h(
        "div",
        { class: "row-actions" },
        button("Aplicar valores", () => apply_values("Custom", { ...draft }), { kind: "primary", disabled: graphics.pending }),
        button("Preencher com o recomendado", () => { graphics.draft = { ...draft, ...view.recommended }; render(); }, { disabled: !Object.keys(view.recommended ?? {}).length }),
        button("Descartar edição", () => { graphics.draft = null; render(); }, { kind: "ghost" }),
      ),
    ],
  );
}

function runtime_binding(view, inventory) {
  const installed = new Set((inventory?.installed ?? []).map((item) => item.component));
  const components = inventory?.components ?? [];
  const status = Object.fromEntries((inventory?.compatibility ?? []).map((item) => [item.component, item.status]));
  // A game bound before its component left the catalog keeps the id: show it, or the select
  // falls back to "Sem componente" while Play still fails.
  const retired = view.component_retired ? { [view.component]: `${view.component_name ?? view.component} · saiu do catálogo` } : {};
  const options = { "": "Sem componente (executável direto ou DXVK)", ...retired, ...Object.fromEntries(components.map((c) => [c.id, `${c.name}${installed.has(c.id) ? ` · ${inventory.active[c.id] ?? ""}` : " · não instalado"} · ${compatibility_labels[status[c.id]]?.[0] ?? ""}`])) };
  const control = select(options, view.component ?? "", (value) => graphics_call("bind", { component: value || null }));
  control.disabled = graphics.pending || Boolean(state.overview.running);
  const recommended = inventory?.recommended;
  return card(
    "Componente de compatibilidade",
    "O jogo é iniciado pelo componente escolhido, com dados e cache isolados por componente.",
    h(
      "div",
      { class: "stack" },
      h("div", { class: "row-actions" }, control, recommended && recommended !== view.component && button(`Usar o recomendado (${components.find((c) => c.id === recommended)?.name ?? recommended})`, () => graphics_call("bind", { component: recommended }), { size: "small" })),
      view.component_retired && h("div", { class: "alert" }, icon("alert"), h("span", {}, `${view.component_name ?? view.component} saiu do catálogo do launcher, e este jogo não inicia com ele. Escolha outro componente acima.`)),
      view.component && !view.component_retired && !installed.has(view.component) && h("div", { class: "alert" }, icon("alert"), h("span", {}, "Instale e ative este componente em Builds e componentes antes de jogar.")),
      view.component && !view.component_retired && sheet([
        ["TitleId", view.title_id ?? "Não encontrado no MicrosoftGame.config", view.title_id ? null : "Sem ele o settings.ini não é localizado; parâmetros de inicialização continuam valendo."],
        ["settings.ini", view.settings_file ?? "—"],
        ["Dados do componente", view.data_dir ?? "—"],
        ["FPS aceitos pelo componente", view.frame_rates.join(", ") || "—"],
      ]),
    ),
  );
}

function preset_cards(view, catalog) {
  const presets = (catalog?.graphics ?? []).filter((preset) => preset.kind === "preset");
  return h(
    "div",
    { class: "preset-grid" },
    presets.map((preset) => {
      const picked = preset.name === view.recommended_preset;
      const values = { ...preset.values, ...(picked ? view.recommended : {}) };
      return h(
        "button",
        { class: `preset${picked ? " picked" : ""}${view.preset === preset.name ? " active" : ""}`, onclick: () => apply_values(preset.name, picked ? view.recommended : { ...view.recommended, ...preset.values }), disabled: graphics.pending || !view.component },
        art(preset.art),
        h("b", {}, preset.name, picked ? " · Recomendado" : "", view.preset === preset.name ? " · Em uso" : ""),
        h("span", {}, preset.goal),
        h("small", {}, `${preset.description} ${preset.limitations}`),
        h("small", { class: "muted" }, values_summary(values)),
      );
    }),
  );
}

function history_panel(view) {
  if (!view.history.length) return null;
  return card(
    "Histórico do perfil",
    "Cada aplicação guarda o arquivo anterior. Restaurar desfaz a última.",
    [
      view.history.slice().reverse().map((revision) => h("div", { class: "list-row" }, h("div", {}, h("b", {}, `${revision.preset || "Custom"} · ${date_time(revision.created)}`), h("p", { class: "path" }, values_summary(revision.values)), revision.writes.map((write) => h("p", { class: "path" }, `${write.file}${write.backup ? " · cópia guardada" : " · arquivo novo"}`))), h("span"))),
      h("div", { class: "row-actions" }, button("Restaurar a anterior", async () => { if (await dialog.ask("Restaurar o arquivo anterior? O conteúdo atual também é guardado antes.", { title: "Restaurar configuração" })) graphics_call("restore"); }, { disabled: graphics.pending })),
    ],
    { flush: false },
  );
}

function saves_panel(view, game) {
  if (!view.component || view.component_retired) return null;
  const using = view.runtime_save_dirs.length > 0 && view.runtime_save_dirs.every((dir) => game.save_directories.includes(dir));
  return card(
    "Saves do componente",
    "As camadas guardam o progresso em saves e storage, que precisam ser copiadas juntas.",
    h(
      "div",
      { class: "stack" },
      view.runtime_save_dirs.length ? view.runtime_save_dirs.map((dir) => h("p", { class: "path" }, dir)) : h("p", { class: "muted" }, "Sem TitleId, as pastas não podem ser definidas."),
      h("div", { class: "row-actions" }, using ? h("span", { class: "badge good" }, "Em uso na aba Saves") : button("Usar estas pastas na aba Saves", () => graphics_call("use_runtime_saves"), { disabled: graphics.pending || !view.runtime_save_dirs.length }), button("Abrir aba Saves", () => { state.game_tab = "saves"; open_game(game.id); }, { kind: "ghost" })),
      view.existing_saves.length > 0 && h("div", {}, h("b", {}, "Saves encontrados em locais conhecidos"), view.existing_saves.map((path) => h("div", { class: "list-row" }, h("p", { class: "path" }, path), button("Importar como backup", async () => { if (await dialog.ask(`Copiar saves e storage de\n${path}\npara a biblioteca de backups? Os originais não são alterados.`, { title: "Importar saves" })) graphics_call("import_saves", { path }); }, { size: "small", disabled: graphics.pending || !using })))),
      view.existing_saves.length > 0 && !using && h("p", { class: "muted" }, "Defina as pastas do componente antes de importar."),
    ),
  );
}

function render_graphics() {
  const games = state.overview.games;
  const head = h("div", { class: "head" }, h("div", {}, h("h1", {}, "Configurações gráficas"), h("p", { class: "lead" }, "Escolha o componente do jogo e aplique presets. O launcher só grava chaves documentadas por cada projeto e guarda o arquivo anterior.")));
  if (!games.length) return [head, h("div", { class: "empty" }, art("gpu", 156), h("h2", {}, "Adicione um jogo primeiro"), h("p", {}, "Aponte o executável do título (por exemplo game_scarlett_master.exe) que você já tem."), button("Adicionar jogo", add_game, { kind: "primary", icon: "plus" }))];
  const game = game_by_id(graphics.game) ?? games[0];
  if (graphics.game !== game.id) {
    queueMicrotask(() => choose_graphics_game(game.id));
    return [head, h("progress", { "aria-label": "Carregando" })];
  }
  const selector = select(Object.fromEntries(games.map((item) => [item.id, item.name])), game.id, choose_graphics_game);
  selector.disabled = graphics.pending;
  head.append(h("div", { class: "head-actions" }, selector));
  const view = graphics.view;
  if (!view) return [head, h("progress", { "aria-label": "Carregando" })];
  const profile = game.profiles.find((item) => item.id === game.active_profile);
  // Presets and settings need a component the catalog still has.
  const usable = view.component && !view.component_retired;
  return [
    head,
    h(
      "div",
      { class: "stack" },
      runtime_binding(view, runtime.inventory),
      usable && card(
        `Perfil "${profile?.name ?? ""}"`,
        view.preset ? `Em uso: ${view.preset} · ${values_summary(view.values)}` : "Nenhuma configuração aplicada pelo launcher neste perfil.",
        h("div", { class: "stack" },
          h("p", {}, `Sugestão local: ${view.recommended_preset ?? "—"} com o perfil de memória ${view.vram_profile ?? "não definido"}. ${state.analysis?.source === "ai" ? "A análise por IA está ativa na página Análise por IA." : "Use Análise por IA para uma segunda opinião."}`),
          h("div", { class: "row-actions" }, button("Aplicar recomendação", () => apply_values(view.recommended_preset ?? "Recomendado", view.recommended), { kind: "primary", disabled: graphics.pending || !view.recommended_preset })),
        ),
      ),
      usable && preset_cards(view, desk.catalog),
      usable && custom_editor(view),
      usable && Object.keys(view.current_settings).length > 0 && card("settings.ini atual", "Leitura do arquivo que o componente usa, incluindo chaves alteradas pelo menu do jogo.", h("details", {}, h("summary", {}, `${Object.keys(view.current_settings).length} chave(s)`), h("dl", { class: "sheet" }, Object.entries(view.current_settings).map(([key, value]) => h("div", { class: "sheet-row" }, h("dt", {}, key), h("dd", {}, value)))))),
      view.component && history_panel(view),
      saves_panel(view, game),
    ),
  ];
}

function render_presets_library() {
  const catalog = desk.catalog;
  const presets = (catalog?.graphics ?? []).filter((preset) => preset.kind === "preset");
  const profiles = (catalog?.graphics ?? []).filter((preset) => preset.kind === "vram").sort((a, b) => a.vram_gb - b.vram_gb);
  const vram = state.overview.hardware.primary_gpu?.vram_mb ?? 0;
  const band = profiles.filter((profile) => profile.vram_gb <= vram / 1024 + 0.25).at(-1);
  return [
    h("div", { class: "head" }, h("div", {}, h("h1", {}, "Presets"), h("p", { class: "lead" }, "Presets adaptados ao hardware. Valores são pontos de partida, não medições de desempenho.")), h("div", { class: "head-actions" }, button("Aplicar a um jogo", () => navigate("graphics"), { kind: "primary" }), button("Presets DXVK", () => navigate("dxvk")))),
    h(
      "div",
      { class: "stack" },
      h("div", { class: "preset-grid" }, presets.map((preset) => h("article", { class: "preset", style: "cursor:default" }, art(preset.art), h("b", {}, preset.name), h("span", {}, preset.goal), h("small", {}, preset.description), h("small", {}, `Requisitos: ${preset.requirements}`), h("small", {}, `Limitações: ${preset.limitations}`), h("small", { class: "muted" }, Object.entries(preset.values).map(([k, v]) => `${k}=${v}`).join(" · "))))),
      card(
        "Perfis por memória de vídeo",
        band ? `Este PC: ${gigabytes(vram, 1)} GB → perfil ${band.name}.` : "VRAM não identificada.",
        h(
          "table",
          { class: "table" },
          h("thead", {}, h("tr", {}, ["VRAM", "Perfil", "Orçamento", "Observação"].map((title) => h("th", {}, title)))),
          h("tbody", {}, profiles.map((profile) => h("tr", { class: profile === band ? "picked" : "" }, h("td", {}, profile.name), h("td", {}, value_text(profile.values.console_profile ?? "—")), h("td", {}, profile.values.stream_budget_mb === "0" || !profile.values.stream_budget_mb ? "Automático" : `${profile.values.stream_budget_mb} MB`), h("td", { class: "wrap" }, profile.limitations)))),
        ),
        { flush: true },
      ),
      h("p", { class: "muted" }, "Fontes: tabelas de VRAM do LarpCity, larp-amd e MiniXS e código de recomendação do VODKA, registradas em docs/research/compat-layers.md."),
    ),
  ];
}
