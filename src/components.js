// Builds and components: authorized compatibility runtimes from the signed catalog.
const runtime = { inventory: null, progress: null, integrity: {}, pending: false, versions: {} };

const compatibility_labels = {
  compatible: ["Compatível", "good"],
  experimental: ["Experimental", "warn"],
  unknown: ["Indeterminado", ""],
  incompatible: ["Incompatível", "bad"],
};
const vendor_labels = { tested: "testado", experimental: "experimental", unverified: "não verificado", unsupported: "sem suporte" };
const stage_labels = { download: "Baixando", verify: "Verificando SHA-256", extract: "Extraindo", done: "Concluído", "dependency:powershell7": "Baixando PowerShell 7", "dependency:powershell7:extract": "Instalando PowerShell 7", "shader-replace": "Baixando e verificando shaders" };
const check_marks = { ok: "ok", warn: "warning", fail: "error", unknown: "info" };

async function load_components() {
  try {
    runtime.inventory = await invoke("components");
  } catch (error) {
    runtime.inventory = null;
    toast(error, "error");
  }
  if (["builds", "graphics", "home", "library"].includes(state.view)) render();
  else if (state.overview) {
    build_rail();
    render_inspector();
    update_titlebar_status();
  }
}

function bytes_text(bytes) {
  if (bytes >= 1 << 30) return `${(bytes / (1 << 30)).toFixed(2)} GiB`;
  return `${(bytes / (1 << 20)).toFixed(1)} MiB`;
}

function resources_text(resources) {
  const parts = [];
  if (resources.vram_mb != null) parts.push(`VRAM ${gigabytes(resources.vram_mb, 1)} GB`);
  if (resources.ram_mb != null) parts.push(`RAM ${gigabytes(resources.ram_mb, 1)} GB`);
  if (!parts.length) return resources.note || "Não documentado pelo projeto";
  return parts.join(" · ") + (resources.note ? ` · ${resources.note}` : "");
}

async function component_action(component, action, version = null, path = null) {
  const release = component.releases.find((item) => item.version === version) ?? component.releases.find((item) => item.channel === "stable") ?? component.releases[0];
  const questions = {
    install: `Baixar ${component.name} ${release.version} (${bytes_text(release.bytes)}) de ${new URL(component.releases[0].url).host}/${component.source}?${["victory-bogdy", "vodka-rdna"].includes(component.id) && !runtime.inventory?.powershell_available ? "\n\nSe o PowerShell 7 não estiver instalado, o H-Unit também baixa uma cópia portátil oficial e verificada, sem alterar o Windows." : component.id === "vodka-rdna" ? "\n\nO H-Unit também instala os shaders oficiais do VODKA e confere os arquivos antes de iniciar." : ""}\n\nO arquivo só é extraído se o SHA-256 bater com o catálogo. Nada é executado até você iniciar um jogo.`,
    update: `Instalar a versão mais recente de ${component.name}? A versão atual fica guardada para voltar com Rollback.`,
    remove: `Remover ${component.name} ${version}? Configurações gravadas dentro desta pasta também saem. Saves e caches fora dela continuam.`,
    rollback: `Voltar ${component.name} para a versão instalada anterior?`,
    "repair-shaders": "Baixar os shaders oficiais do VODKA, validar o SHA-256 do pacote e corrigir a pasta shader-replace desta versão?",
  };
  if (questions[action] && !(await dialog.ask(questions[action], { title: component.name, kind: action === "remove" ? "warning" : "info" }))) return;
  if (action === "import") {
    // Only the package formats this component publishes: offering .exe for a zip release
    // made players pick the project's installer, which never matches the catalog.
    const extensions = [...new Set(component.releases.map((item) => item.format === "zip-split" ? "zip" : item.format))];
    path = await dialog.open({ multiple: false, title: `Arquivo de ${component.name}`, filters: [{ name: `Pacote do ${component.name} (${extensions.map((item) => `.${item}`).join(", ")})`, extensions }] });
    if (!path) return;
  }
  runtime.pending = true;
  runtime.progress = { id: component.id, version: version ?? release.version, stage: ["install", "update", "dependency"].includes(action) ? "download" : "verify", done: 0, total: 1 };
  render();
  try {
    runtime.inventory = await call("component_action", { action, id: component.id, version, path });
    const done = { install: "Instalado e verificado.", import: "Arquivo local verificado e instalado.", update: "Atualizado.", activate: "Versão ativada.", rollback: "Versão anterior ativada.", remove: "Versão removida.", dependency: "Dependência instalada e verificada.", "repair-shaders": "Shaders instalados e verificados." };
    if (done[action]) toast(`${component.name}: ${done[action]}`, "success");
  } catch (error) {
    toast(error, "error");
    runtime.inventory = await invoke("components").catch(() => runtime.inventory);
  } finally {
    runtime.pending = false;
    runtime.progress = null;
    render();
  }
}

async function verify_component(component, version) {
  runtime.integrity[`${component.id}@${version}`] = "checking";
  render();
  try {
    runtime.integrity[`${component.id}@${version}`] = await call("component_verify", { id: component.id, version });
  } catch {
    delete runtime.integrity[`${component.id}@${version}`];
  }
  render();
}

function integrity_line(component, version) {
  const report = runtime.integrity[`${component.id}@${version}`];
  if (!report) return null;
  if (report === "checking") return h("p", { class: "muted" }, "Conferindo SHA-256 dos arquivos…");
  const problems = [...report.missing.map((path) => `ausente: ${path}`), ...report.modified.map((path) => `alterado: ${path}`)];
  return h(
    "div",
    { class: `check ${report.ok ? "ok" : "error"}` },
    h("span", { class: "check-mark" }, icon(report.ok ? "check" : "alert")),
    h(
      "div",
      {},
      h("div", { class: "check-title" }, report.ok ? `${report.checked} arquivos íntegros` : `${problems.length} problema(s) em ${report.checked} arquivos`),
      h("div", { class: "check-detail" }, problems.slice(0, 8).join(" · "), report.settings_changed.length ? ` Configurações alteradas (esperado): ${report.settings_changed.join(", ")}.` : ""),
    ),
    h("span"),
  );
}

function progress_bar(component) {
  const progress = runtime.progress;
  if (!progress || progress.id !== component.id) return null;
  const percent = progress.total ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : 0;
  return h(
    "div",
    { class: "progress-line" },
    h("span", {}, `${stage_labels[progress.stage] ?? progress.stage} ${progress.version} · ${percent}%`, progress.stage === "download" ? ` · ${bytes_text(progress.done)} de ${bytes_text(progress.total)}` : ""),
    h("progress", { max: 100, value: percent, "aria-label": "Progresso" }),
    progress.stage === "download" && button("Cancelar", () => invoke("component_action", { action: "cancel", id: component.id, version: null, path: null }), { size: "small", kind: "ghost" }),
  );
}

function requirement_rows(compatibility) {
  return compatibility.checks.map((check) =>
    h(
      "div",
      { class: `check ${check_marks[check.status]}` },
      h("span", { class: "check-mark" }, icon(check.status === "ok" ? "check" : check.status === "unknown" ? "info" : "alert")),
      h("div", {}, h("div", { class: "check-title" }, check.label), h("div", { class: "check-detail" }, `Exigido: ${check.required} · Medido: ${check.measured}`)),
      h("span"),
    ),
  );
}

function component_card(component, compatibility, inventory) {
  const installed = inventory.installed.filter((item) => item.component === component.id);
  const active = inventory.active[component.id];
  const [status_text, status_kind] = compatibility_labels[compatibility.status];
  const latest = component.releases.find((item) => item.channel === "stable") ?? component.releases[0];
  const busy = runtime.pending || inventory.busy || Boolean(state.overview.running);
  const choice = runtime.versions[component.id] ?? latest.version;
  const recommended = inventory.recommended === component.id;
  const dependencies = active ? inventory.dependency_status[`${component.id}@${active}`] ?? [] : [];
  const missing_dependencies = dependencies.filter((item) => item.required && !item.installed);

  const version_rows = installed.map((item) => {
    const is_active = item.version === active;
    const shader_ok = component.id !== "vodka-rdna" || inventory.shader_replacements?.[`${component.id}@${item.version}`] === true;
    return h(
      "div",
      { class: "list-row" },
      h(
        "div",
        {},
        h("b", {}, `${component.name} ${item.version}`),
        h("p", {}, `${item.files} arquivos · ${bytes_text(item.bytes)} · ${item.origin === "import" ? "importado" : "baixado"} em ${date_time(item.installed_at)}`),
        component.id === "vodka-rdna" && !shader_ok && h("div", { class: "check warning" }, h("span", { class: "check-mark" }, icon("alert")), h("div", {}, h("div", { class: "check-title" }, "Pasta shader-replace ausente ou incompleta"), h("div", { class: "check-detail" }, "Baixe e valide o pacote de shaders oficial para usar esta versão.")), button("Corrigir shaders", () => component_action(component, "repair-shaders", item.version), { size: "small", kind: "primary", disabled: busy })),
        integrity_line(component, item.version),
      ),
      h(
        "div",
        { class: "row-actions" },
        is_active ? h("span", { class: "badge good" }, "Ativa") : button("Ativar", () => component_action(component, "activate", item.version), { size: "small", disabled: busy }),
        button("Verificar", () => verify_component(component, item.version), { size: "small", disabled: busy }),
        button("Abrir pasta", () => call("component_action", { action: "reveal", id: component.id, version: item.version, path: null }), { size: "small", kind: "ghost" }),
        button("Remover", () => component_action(component, "remove", item.version), { size: "small", kind: "danger", disabled: busy }),
      ),
    );
  });

  const release_options = Object.fromEntries(component.releases.map((release) => [release.version, `${release.version} · ${release.channel === "stable" ? "estável" : "pré-lançamento"} · ${release.published} · ${bytes_text(release.bytes)}`]));
  const newer_available = active && latest.version !== active && !installed.some((item) => item.version === latest.version);

  return card(
    h("span", { class: "title-line" }, component.name, h("span", { class: `badge ${status_kind}` }, status_text), recommended && h("span", { class: "badge brand" }, "Recomendado para este PC")),
    `${component.developer} · ${component.license} · ${new URL(component.releases[0].url).host}/${component.source}${component.based_on ? ` · derivado de ${component.based_on}` : ""}`,
    h(
      "div",
      { class: "stack" },
      h("p", {}, component.description),
      h(
        "div",
        { class: "tags" },
        ["nvidia", "amd", "intel"].map((vendor) => h("span", { class: `badge ${component.vendors[vendor] === "tested" ? "good" : component.vendors[vendor] === "unsupported" ? "bad" : ""}` }, `${labels.vendor[vendor]}: ${vendor_labels[component.vendors[vendor]]}`)),
        h("span", { class: "badge" }, component.stability === "stable" ? "Estável" : component.stability === "prerelease" ? "Pré-lançamento" : "Experimental"),
        h("span", { class: `badge ${latest.channel === "stable" ? "" : "warn"}` }, `${latest.channel === "stable" ? "Versão estável" : "Sem versão estável · pré-lançamento"} · ${latest.published}`),
      ),
      sheet([
        ["Requisitos mínimos", resources_text(component.minimum)],
        ["Recomendado", resources_text(component.recommended)],
        ["Consumo estimado", component.usage.vram_mb == null && component.usage.ram_mb == null ? component.usage.note || "Não medido. O launcher não publica estimativa sem medição." : resources_text(component.usage)],
        ["Arquitetura", `x64 · D3D12 ${component.requirements.feature_level.replace("_", ".")} · SM ${component.requirements.shader_model}${component.requirements.x86_64_v3 ? " · x86-64-v3" : component.requirements.avx2 ? " · AVX2" : ""}`],
      ]),
      component.features.length > 0 && h("details", {}, h("summary", {}, "Características técnicas"), h("ul", {}, component.features.map((item) => h("li", {}, item)))),
      component.known_issues.length > 0 && h("details", {}, h("summary", {}, "Problemas conhecidos"), h("ul", {}, component.known_issues.map((item) => h("li", {}, item)))),
      h("details", { open: compatibility.status !== "compatible" }, h("summary", {}, `Compatibilidade com ${compatibility.gpu || "este PC"}`), h("div", { class: "flush-list" }, requirement_rows(compatibility))),
      progress_bar(component),
      installed.length > 0 && h("div", { class: "flush-list" }, version_rows),
      missing_dependencies.map((item) => {
        const dependency = inventory.dependencies.find((entry) => entry.id === item.id);
        return h("div", { class: "check warning" }, h("span", { class: "check-mark" }, icon("alert")), h("div", {}, h("div", { class: "check-title" }, `${dependency?.name ?? item.id} ausente`), h("div", { class: "check-detail" }, "Instale para iniciar este port.")), button("Instalar", () => component_action(component, "dependency", active, item.id), { size: "small", disabled: busy }));
      }),
      h(
        "div",
        { class: "row-actions" },
        select(release_options, choice, (value) => (runtime.versions[component.id] = value)),
        button(installed.some((item) => item.version === choice) ? "Instalada" : ["victory-bogdy", "vodka-rdna"].includes(component.id) && !inventory.powershell_available ? "Instalar + PowerShell 7" : "Instalar", () => component_action(component, "install", choice), { kind: installed.length ? "" : "primary", size: "small", icon: "download", disabled: busy || installed.some((item) => item.version === choice) || compatibility.status === "incompatible" }),
        button("Importar arquivo", () => component_action(component, "import"), { size: "small", disabled: busy }),
        newer_available && button(`Atualizar para ${latest.version}`, () => component_action(component, "update"), { size: "small", kind: "primary", disabled: busy }),
        installed.length > 1 && button("Rollback", () => component_action(component, "rollback"), { size: "small", disabled: busy }),
        button("Notas da versão", () => call("open_component_link", { id: component.id, version: choice }), { size: "small", kind: "ghost" }),
      ),
      compatibility.status === "incompatible" && h("p", { class: "muted" }, "Instalação bloqueada: um requisito obrigatório falhou na medição deste PC. Importação de arquivo local continua possível para testes em outro hardware."),
    ),
  );
}

function hardware_strip() {
  const { hardware } = state.overview;
  const gpu = hardware.primary_gpu;
  if (!gpu) return card("Hardware", null, h("p", { class: "muted" }, "Nenhuma GPU Direct3D detectada."));
  const caps = gpu.caps ?? {};
  const value = (item, fallback = "sem resposta") => (item === null || item === undefined ? fallback : String(item));
  const others = hardware.gpus.length > 1 ? ` · ${hardware.gpus.length} adaptadores` : "";
  return card(
    "Capacidades medidas",
    `${gpu.name} · driver ${gpu.driver_version || "?"}${others}. Medido pelo runtime D3D12 do Windows, não pelo nome comercial.`,
    h(
      "dl",
      { class: "readout" },
      [
        ["Nível D3D12", value(caps.feature_level).replace("_", ".")],
        ["Shader Model", value(caps.shader_model)],
        ["Binding tier", value(caps.resource_binding_tier)],
        ["Enhanced barriers", caps.enhanced_barriers == null ? "sem resposta" : caps.enhanced_barriers ? "sim" : "não"],
        ["Waves", caps.wave_lane_min == null ? "sem resposta" : `${caps.wave_lane_min}–${caps.wave_lane_max} lanes`],
        ["Mesh shaders", caps.mesh_shader_tier == null ? "sem resposta" : caps.mesh_shader_tier ? `tier ${caps.mesh_shader_tier}` : "não"],
        ["Ray tracing", caps.raytracing_tier == null ? "sem resposta" : caps.raytracing_tier === "0" ? "não" : `DXR ${caps.raytracing_tier}`],
        ["VRAM", `${gigabytes(gpu.vram_mb, 1)} GB dedicada · ${gigabytes(gpu.shared_memory_mb || 0, 1)} GB compartilhada`],
        ["CPU", `${hardware.cpu.x86_64_v3 ? "x86-64-v3" : hardware.cpu.avx2 ? "AVX2" : "sem AVX2"} · ${hardware.cpu.logical_cores} threads`],
        ["Ambiente", hardware.system.cloud_instance ? "Instância de nuvem" : hardware.system.virtual_machine ? "Máquina virtual" : "Físico"],
      ].map(([term, text]) => h("div", {}, h("dt", {}, term), h("dd", {}, text))),
    ),
  );
}

function history_card(inventory) {
  if (!inventory.history.length) return null;
  const names = { download: "Instalação", import: "Importação", activate: "Ativação", update: "Atualização", rollback: "Rollback", remove: "Remoção" };
  return card(
    "Histórico de alterações",
    null,
    h(
      "details",
      {},
      h("summary", {}, `${inventory.history.length} registro(s)`),
      inventory.history.map((row) => {
        const [at, action, id, version] = row.split(" · ");
        return h("p", {}, `${date_time(Number(at))} · ${names[action] ?? action} · ${id} ${version}`);
      }),
    ),
  );
}

function render_components() {
  const inventory = runtime.inventory;
  const head = h(
    "div",
    { class: "head" },
    h("div", {}, h("h1", {}, "Builds e componentes"), h("p", { class: "lead" }, "Camadas de compatibilidade para Windows. Cada download é conferido por SHA-256 antes de extrair.")),
    h("div", { class: "head-actions" }, button("Atualizar catálogo", refresh_catalog, { icon: "refresh", disabled: runtime.pending })),
  );
  if (!inventory) return [head, h("progress", { "aria-label": "Carregando catálogo" })];
  const ordered = inventory.compatibility.map((item) => [inventory.components.find((component) => component.id === item.component), item]).filter(([component]) => component)
    .sort(([left], [right]) => Number(right.id === state.selected_component) - Number(left.id === state.selected_component));
  return [
    head,
    h(
      "div",
      { class: "stack" },
      hardware_strip(),
      ordered.length ? ordered.map(([component, compatibility]) => component_card(component, compatibility, inventory)) : card("Catálogo", null, h("p", { class: "muted" }, "Nenhum componente autorizado neste catálogo.")),
      card("VIctory-Turing · NVIDIA", "Importe uma compilação local de confiança. O launcher cria um perfil separado na biblioteca, registra o SHA-256 do runtime e configura o modelo de console para sua GPU.",
        button("Vincular victory.exe",register_turing,{icon:"folder",disabled:runtime.pending})),
      card("Outros projetos", "Consulte o código e a documentação dos autores. O VIctory-Turing não publicou binários e o LARP-XMem é para Linux. O instalador Sixmoon 5 corresponde ao canal portátil acima.",
        h("div",{class:"row-actions"},[["victory-turing","VIctory-Turing"],["xmem-linux","LARP-XMem · Linux"],["sixmoon-upstream","Sixmoon 5 · GitHub"]].map(([key,label])=>button(label,()=>call("open_link",{key}),{size:"small"})))),
      history_card(inventory),
      card("Builds locais do jogo", "Registre executáveis do jogo que você já tem, confira o SHA-256 e alterne entre versões.", h("div", { class: "row-actions" }, button("Gerenciar builds locais", () => navigate("local-builds")), button("Configurações gráficas", () => navigate("graphics"), { kind: "ghost" }))),
      packagePanel(),
      h("p", { class: "muted" }, `Catálogo ${inventory.catalog_version} · ${inventory.catalog_origin}${desk.catalog?.note ? ` · ${desk.catalog.note}` : ""}. Nenhum arquivo de jogo é baixado ou distribuído: forneça sua própria cópia.`),
    ),
  ];
}

async function register_turing(){
  const pick=title=>dialog.open({title,multiple:false,filters:[{name:"Windows",extensions:["exe"]}]});
  const program=await pick("Selecione o victory.exe compilado do VIctory-Turing");
  if(!program)return;
  const title=await pick("Agora selecione o executável do jogo");
  if(!title)return;
  if(!await dialog.ask("O projeto não fornece um hash oficial desta compilação. Registre apenas um arquivo de confiança.\n\n"+program+"\n"+title,{title:"VIctory-Turing"}))return;
  const entry=await call("register_turing",{program,title});
  state.overview.games.push(entry);
  state.game_tab="profiles";
  await open_game(entry.id);
}
async function refresh_catalog() {
  try {
    desk.catalog = await call("catalog", { refresh: true });
    if (desk.catalog.note) toast(desk.catalog.note);
  } finally {
    await load_components();
  }
}
