// Console: the runtime's whole output while the game runs, and the analysis of each exit
// (what happened, the cause and how to fix it), from src-tauri/src/console.rs and crash.rs.
const console_state = { snapshot: null, lines: [], last_seq: -1, filter: "all", query: "", follow: true, history: null, viewing: null, loading: false };
const console_cap = 20000;
const console_shown = 1500;
const console_filters = [["all", "Tudo"], ["problems", "Erros e avisos"], ["runtime", "Saída da camada"], ["launcher", "Launcher e análise"]];
// Runtimes print their whole log (INFO included) on stderr: the tag names the stream, not a level.
const console_sources = { stdout: "stdout", stderr: "stderr", launcher: "launcher", crash: "crashes.log", analysis: "análise" };

function console_clock(ms) {
  const s = Math.floor(ms / 1000);
  const pad = (n, w = 2) => String(n).padStart(w, "0");
  return `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}.${pad(ms % 1000, 3)}`;
}

function console_date(seconds) {
  return new Date(seconds * 1000).toLocaleString(language === "en" ? "en-US" : "pt-BR", { dateStyle: "short", timeStyle: "short" });
}

function console_apply(snapshot, viewing = null) {
  console_state.snapshot = snapshot;
  console_state.lines = snapshot.lines;
  console_state.last_seq = snapshot.lines.at(-1)?.seq ?? -1;
  console_state.viewing = viewing;
  console_state.follow = true;
}

async function console_refresh() {
  console_apply(await invoke("console_snapshot"));
}

async function console_load_history() {
  console_state.history = await invoke("console_history").catch(() => []);
}

/// A new session starts: forget the old lines before its first batch arrives.
function console_reset() {
  console_state.lines = [];
  console_state.last_seq = -1;
  console_state.viewing = null;
  console_state.history = null;
  console_refresh().then(() => state.view === "console" && render()).catch(() => {});
}

function console_receive(batch) {
  if (console_state.viewing) return;
  const fresh = batch.filter((line) => line.seq > console_state.last_seq);
  if (!fresh.length) return;
  console_state.lines.push(...fresh);
  console_state.last_seq = fresh.at(-1).seq;
  if (console_state.lines.length > console_cap) console_state.lines.splice(0, console_state.lines.length - console_cap);
  if (console_state.snapshot) console_state.snapshot.total = Math.max(console_state.snapshot.total, console_state.last_seq + 1);
  if (state.view === "console") console_fill(document.getElementById("console-log"), fresh);
}

function console_match(line) {
  const filter = console_state.filter;
  if (filter === "problems" && !["error", "warn"].includes(line.level)) return false;
  if (filter === "runtime" && !["stdout", "stderr", "crash"].includes(line.source)) return false;
  if (filter === "launcher" && !["launcher", "analysis"].includes(line.source)) return false;
  const query = console_state.query.trim().toLowerCase();
  return !query || line.text.toLowerCase().includes(query);
}

// Log rows are built without h(): runtime text is shown as printed, never translated.
function console_row(line) {
  const row = document.createElement("div");
  row.className = `console-line lv-${line.level} src-${line.source}`;
  const time = document.createElement("span");
  time.className = "console-time";
  time.textContent = console_clock(line.at_ms);
  const tag = document.createElement("span");
  tag.className = "console-tag";
  tag.textContent = tr(console_sources[line.source] ?? line.source);
  const text = document.createElement("span");
  text.className = "console-text";
  text.textContent = line.text;
  row.append(time, tag, text);
  return row;
}

function console_count_text() {
  const shown = console_state.lines.filter(console_match).length;
  const total = console_state.snapshot?.total ?? console_state.lines.length;
  return `${shown.toLocaleString()} ${tr("de")} ${total.toLocaleString()} ${tr("linhas")}`;
}

function console_count() {
  const element = document.getElementById("console-count");
  if (element) element.textContent = console_count_text();
}

/// Fills the log with every matching line (batch null) or appends a new batch.
function console_fill(log, batch = null) {
  if (!log) return;
  const rows = (batch ?? console_state.lines).filter(console_match);
  if (batch === null) {
    log.replaceChildren(...rows.slice(-console_shown).map(console_row));
    if (!rows.length) {
      const empty = document.createElement("div");
      empty.className = "console-empty";
      empty.textContent = tr(console_state.lines.length ? "Nenhuma linha com esse filtro." : "Nada ainda. Quando você iniciar um jogo pelo launcher, a saída da camada aparece aqui em tempo real.");
      log.append(empty);
    }
  } else if (rows.length) {
    log.querySelector(".console-empty")?.remove();
    log.append(...rows.map(console_row));
    while (log.childElementCount > console_shown) log.firstElementChild.remove();
  }
  console_count();
  if (console_state.follow) log.scrollTop = log.scrollHeight;
}

async function console_copy() {
  const text = await call("console_report", { name: console_state.viewing });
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
  toast("Relatório copiado, sem o nome do usuário do Windows.", "success");
}

async function console_pick(name) {
  try {
    if (name) console_apply(await call("console_load", { name }), name);
    else await console_refresh();
  } catch {
    /* toast already shown */
  } finally {
    render();
  }
}

function finding_view(finding) {
  const mark = { error: "error", warn: "warning", info: "info" }[finding.severity] ?? "info";
  return h(
    "div",
    { class: `finding ${finding.severity}` },
    h("div", { class: "finding-head" }, icon(mark), h("strong", {}, finding.title)),
    h("p", { class: "finding-cause" }, finding.cause),
    finding.fixes.length > 0 && h("div", {}, h("div", { class: "finding-label" }, "Como corrigir"), h("ol", { class: "finding-fixes" }, finding.fixes.map((fix) => h("li", {}, fix)))),
    finding.evidence.length > 0 && h("div", {}, h("div", { class: "finding-label" }, "No log"), h("pre", { class: "finding-evidence" }, finding.evidence.join("\n"))),
    h("div", { class: "finding-source" }, `Fonte: ${finding.source}`),
  );
}

function console_session_card(snapshot) {
  const session = snapshot?.session;
  const code = session?.exit_code;
  const status = !session ? "Nenhuma sessão ainda" : session.running ? "Em execução" : `Encerrado · código ${code} (0x${((code ?? 0) >>> 0).toString(16).toUpperCase().padStart(8, "0")})`;
  const history = console_state.history ?? [];
  const picker = h(
    "select",
    { "aria-label": "Sessão", onchange: (event) => console_pick(event.target.value) },
    h("option", { value: "", selected: !console_state.viewing }, "Sessão atual"),
    history.filter((item) => item.name !== snapshot?.session?.log || console_state.viewing).map((item) => h("option", { value: item.name, selected: console_state.viewing === item.name }, `${console_date(item.started_at)} · ${item.title || item.name}`)),
  );
  return card(
    session ? session.game_name : "Console",
    session ? `${session.runtime ?? "Executável direto"} · ${console_date(session.started_at)}` : "Saída do jogo e da camada, sessão por sessão.",
    h("div", { class: "console-session" }, h("span", { class: `badge ${session?.running ? "live" : ""}` }, status), session?.exit_title && h("span", { class: "muted" }, session.exit_title), h("span", { class: "spacer" }), picker),
    {},
  );
}

function console_findings(snapshot) {
  if (console_state.viewing) return null;
  const session = snapshot?.session;
  const findings = snapshot?.findings ?? [];
  if (findings.length) {
    return card("O que aconteceu", "Comparado com os casos documentados pelas próprias camadas.", h("div", { class: "findings" }, findings.map(finding_view)));
  }
  const ended = session && !session.running && ![0, 3221225786, 1073807364].includes((session.exit_code ?? 0) >>> 0);
  return ended
    ? card("O que aconteceu", null, h("p", { class: "muted" }, "Nenhum caso documentado bate com este fechamento. Use Copiar relatório e envie ao projeto da camada, com o que você estava fazendo."))
    : null;
}

function render_console() {
  if (!console_state.snapshot && !console_state.loading) {
    console_state.loading = true;
    console_refresh()
      .catch((error) => toast(error, "error"))
      .finally(() => {
        console_state.loading = false;
        if (state.view === "console") render();
      });
  }
  if (console_state.history === null) {
    console_state.history = [];
    console_load_history().then(() => state.view === "console" && render());
  }
  const snapshot = console_state.snapshot;
  const log = h("div", {
    class: "console-log",
    id: "console-log",
    role: "log",
    "aria-live": "off",
    onscroll: (event) => {
      const element = event.currentTarget;
      console_state.follow = element.scrollTop + element.clientHeight >= element.scrollHeight - 24;
      document.getElementById("console-end")?.classList.toggle("hidden", console_state.follow);
    },
  });
  console_fill(log);
  requestAnimationFrame(() => {
    if (console_state.follow) log.scrollTop = log.scrollHeight;
  });
  const search = h("input", {
    type: "search",
    placeholder: "Buscar no log",
    value: console_state.query,
    oninput: (event) => {
      console_state.query = event.target.value;
      console_fill(document.getElementById("console-log"));
    },
  });
  return [
    h(
      "div",
      { class: "head" },
      h("div", {}, h("h1", {}, "Console"), h("p", { class: "lead" }, "Tudo o que a camada imprime enquanto o jogo roda. Quando o jogo fecha com erro, a análise mostra o que aconteceu, a causa e como corrigir.")),
      h("div", { class: "head-actions" }, button("Copiar relatório", console_copy, { icon: "copy", disabled: !snapshot?.session }), button("Pasta de logs", () => call("console_reveal"), { icon: "folder" })),
    ),
    h(
      "div",
      { class: "stack" },
      console_session_card(snapshot),
      console_findings(snapshot),
      card(
        null,
        null,
        [
          h(
            "div",
            { class: "console-toolbar" },
            h("div", { class: "tabs", role: "tablist" }, console_filters.map(([id, title]) => h("button", { class: "tab", role: "tab", "aria-selected": String(console_state.filter === id), onclick: () => ((console_state.filter = id), render()) }, title))),
            search,
            h("span", { class: "muted console-count", id: "console-count" }, console_count_text()),
            h("button", {
              class: `button small ${console_state.follow ? "hidden" : ""}`,
              id: "console-end",
              onclick: () => {
                console_state.follow = true;
                const element = document.getElementById("console-log");
                element.scrollTop = element.scrollHeight;
                document.getElementById("console-end").classList.add("hidden");
              },
            }, "Ir para o fim"),
          ),
          log,
        ],
        { flush: true },
      ),
    ),
  ];
}
