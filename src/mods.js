// Curated discovery links from PortWatch. H-Unit keeps mod files under user control:
// this view never downloads, extracts or loads third-party code into a game process.
const mod_sources = [
  { id: "mfg-unlocker", name: "MFG Unlocker", category: "Gráficos", repo: "dashdogy/MFG-Unlocker", summary: "Mod comunitário para DLSS Multi Frame Generation (até 6x, conforme GPU, runtime e jogo) e XeMFG experimental. Exige compatibilidade específica do jogo; não é instalação universal para ports.", license: "MIT + componentes de terceiros" },
  { id: "safeexit", name: "SafeExit", category: "Correções", repo: "hamzahadu/SafeExit", summary: "Proteção ao fechar e saída limpa, com foco no VODKA.", license: "MIT" },
  { id: "rotating-quicksave", name: "Rotating Quicksave & Autosave", category: "Saves", repo: "JiggsNephron/rotating-quicksave", summary: "Quicksave e histórico rotativo de saves; o autor cita suporte a VODKA e LarpCity.", license: "GPL-3.0" },
  { id: "save-to-anything", name: "GTA 6 Save to Anything", category: "Saves", repo: "Noamb15/gta6-save-to-anything", summary: "Ferramenta independente para conversão e organização de saves entre formatos compatíveis.", license: "MIT" },
  { id: "x3gps", name: "x3GPS", category: "Correções", repo: "Alexr03/x3GPS", summary: "Ajustes de navegação GPS; consulte as versões e os ports testados pelo autor.", license: "MIT" },
  { id: "hdr-larp", name: "HDR LARP", category: "Gráficos", repo: "sov87/hdr-larp", summary: "Complemento HDR para LarpCity e derivados, com dependência externa do ReShade.", license: "GPL-3.0" },
  { id: "wheel-bridge", name: "Wheel Bridge", category: "Controles", repo: "maruyamajin/wheel-bridge", summary: "Ponte experimental para volantes; requer o runtime e o carregador indicados pelo autor.", license: "GPL-3.0" },
  { id: "controller-icons", name: "GTA VI Controller Icons", category: "Interface", repo: "thyaguster/gta-vi-controller-icons-mod", summary: "Ícones de controle; confirme no projeto quais versões e componentes são necessários.", license: "Não confirmado" },
  { id: "show-me-the-logos", name: "Show Me The Logos", category: "Interface", repo: "rubidadium/show-me-the-logos", summary: "Ajuste visual de logos de distritos; consulte os requisitos e a licença no repositório.", license: "Não informada" },
];
const mod_category = { all: "Todas", fixes: "Correções", saves: "Saves", graphics: "Gráficos", controls: "Controles", ui: "Interface", mine: "Minha lista" };
const mod_category_id = { Correções: "fixes", Saves: "saves", Gráficos: "graphics", Controles: "controls", Interface: "ui" };
let mod_filter = "all";
let mod_search = "";

function saved_mods() {
  try {
    const items = JSON.parse(window.localStorage.getItem("hunit.mods") || "[]");
    return Array.isArray(items) ? items.filter((item) => item && typeof item.name === "string" && typeof item.repo === "string") : [];
  } catch { return []; }
}

function save_mod_reference(item) {
  const items = saved_mods();
  if (!items.some((saved) => saved.repo.toLowerCase() === item.repo.toLowerCase())) {
    items.unshift({ name: item.name, repo: item.repo });
    window.localStorage.setItem("hunit.mods", JSON.stringify(items.slice(0, 50)));
  }
  mod_filter = "mine";
  render();
  toast("Projeto salvo na sua lista.", "success");
}

function add_mod_reference(event) {
  event.preventDefault();
  const form = event.currentTarget;
  const name = form.elements.mod_name.value.trim();
  const repo = form.elements.mod_repo.value.trim().replace(/^https:\/\/github\.com\//i, "").replace(/\/$/, "");
  if (!name || name.length > 64 || !/^[A-Za-z0-9_.-]{1,39}\/[A-Za-z0-9_.-]{1,100}$/.test(repo) || repo.includes("..")) {
    toast("Informe um nome e um repositório GitHub no formato autor/projeto.", "error");
    return;
  }
  const items = saved_mods();
  if (items.some((item) => item.repo.toLowerCase() === repo.toLowerCase())) {
    toast("Esse projeto já está na sua lista.");
    return;
  }
  items.unshift({ name, repo });
  window.localStorage.setItem("hunit.mods", JSON.stringify(items.slice(0, 50)));
  mod_filter = "mine";
  mod_search = "";
  render();
  toast("Referência adicionada à sua lista.", "success");
}

function mod_card(item, custom = false) {
  const category = custom ? "Minha lista" : item.category;
  return card(
    h("span", { class: "title-line" }, item.name, h("span", { class: "badge" }, category)),
    item.repo,
    h("div", { class: "stack" },
      h("p", {}, item.summary || "Referência adicionada por você."),
      h("div", { class: "tags" }, h("span", { class: "badge" }, `Licença: ${item.license || "confira com o autor"}`), h("span", { class: "badge warn" }, "Compatibilidade não verificada pelo H-Unit")),
      h("div", { class: "row-actions" },
        button("Abrir projeto do autor", () => invoke("open_mod_source", { repository: item.repo }), { icon: "external", size: "small", kind: "primary" }),
        button("Consultar PortWatch", () => invoke("open_link", { key: "portwatch_mods" }), { size: "small", kind: "ghost" }),
        !custom && !saved_mods().some((entry) => entry.repo.toLowerCase() === item.repo.toLowerCase()) && button("Guardar na minha lista", () => save_mod_reference(item), { size: "small" }),
        !custom && saved_mods().some((entry) => entry.repo.toLowerCase() === item.repo.toLowerCase()) && h("span", { class: "badge good" }, "Na sua lista"),
        custom && button("Remover da lista", () => { window.localStorage.setItem("hunit.mods", JSON.stringify(saved_mods().filter((entry) => entry.repo !== item.repo))); render(); }, { size: "small", kind: "danger" }),
      ),
    ),
  );
}

function render_mods() {
  const custom = saved_mods();
  const all = [
    ...mod_sources.filter((item) => !custom.some((saved) => saved.repo.toLowerCase() === item.repo.toLowerCase())).map((item) => ({ ...item, category_id: mod_category_id[item.category] })),
    ...custom.map((item) => ({ ...item, category: "Minha lista", category_id: "mine", summary: "Referência adicionada por você; verifique a origem, os requisitos e a licença." })),
  ];
  const visible = all.filter((item) => (mod_filter === "all" || item.category_id === mod_filter) && `${item.name} ${item.repo} ${item.summary}`.toLocaleLowerCase().includes(mod_search.toLocaleLowerCase()));
  const filters = h("div", { class: "mod-filters" },
    select(Object.fromEntries(Object.entries(mod_category).filter(([key]) => key !== "mine" || custom.length)), mod_filter, (value) => { mod_filter = value; render(); }),
    h("input", { type: "search", value: mod_search, placeholder: "Buscar projeto ou autor", "aria-label": "Buscar mods", oninput: (event) => {
      const cursor = event.target.selectionStart;
      mod_search = event.target.value;
      render();
      const next = document.querySelector('.mod-filters input[type="search"]');
      next?.focus();
      if (cursor !== null) next?.setSelectionRange(cursor, cursor);
    } }),
  );
  const form = h("form", { class: "mod-add-form", onsubmit: add_mod_reference },
    h("label", {}, "Nome", h("input", { name: "mod_name", maxlength: 64, required: true, placeholder: "Nome do projeto" })),
    h("label", {}, "Repositório GitHub", h("input", { name: "mod_repo", required: true, placeholder: "autor/projeto ou URL do GitHub" })),
    button("Adicionar referência", () => {}, { kind: "primary", icon: "plus" }),
  );
  const intro = card("Descobrir mods", "Projetos referenciados pelo PortWatch, organizados para consulta. Abra a página do autor para ver código, dependências, licença, versões e instruções atualizadas.",
    h("div", { class: "stack" }, h("p", { class: "mod-safety-note" }, "O H-Unit não baixa nem injeta mods nesta versão. A compatibilidade varia por port e versão; confirme no projeto e no PortWatch antes de instalar manualmente."),
      h("div", { class: "row-actions" }, button("Abrir catálogo completo do PortWatch", () => invoke("open_link", { key: "portwatch_mods" }), { kind: "primary", icon: "external" })), filters,
      visible.length ? h("div", { class: "mod-grid" }, visible.map((item) => mod_card(item, item.category_id === "mine"))) : h("p", { class: "muted" }, "Nenhum projeto corresponde à busca."),
    ));
  return [h("div", { class: "head" }, h("div", {}, h("h1", {}, "Mods"), h("p", { class: "lead" }, "Descubra projetos comunitários e guarde referências na sua lista."))), intro,
    card("Adicionar projeto à sua lista", "Salva apenas uma referência ao repositório; não instala nem baixa arquivos.", form)];
}
