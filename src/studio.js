const progressLabels = ["Novo jogo","Pós-prólogo","Início da campanha","25%","50%","75%","Campanha concluída","100%","Personalizado"];
const art = (id, width=100) => h("img",{src:"assets/"+id+".webp",width,alt:"",class:"art"});
const desk = { game:null, data:null, pending:false, category:8, catalog:null };

async function studioAction(action, path=null, settings=null) {
  const entryId = desk.game;
  if (desk.pending || !entryId) return;
  desk.pending=true;
  render();
  try {
    desk.data=await call("studio_action",{entryId,action,path,settings});
    if (action==="activate") state.overview=await invoke("overview");
    if(action!=="list") toast(action==="verify"?"SHA-256 confirmado.":"Perfil atualizado.","success");
  } catch { desk.data=null; }
  finally { desk.pending=false; render(); }
}

function chooseGame(id){
  desk.game=id;
  desk.data=null;
  studioAction("list");
}

async function managePackage(item,action,game){
  if(desk.packageBusy)return;
  const confirm={
    download:game?"Baixar o save e verificar a compatibilidade com o executável? Os saves atuais só mudam ao restaurar.":"Baixar a versão oficial do GitHub e verificar o SHA-256 antes de instalar?",
    activate:"Iniciar o PresentMon junto com os próximos jogos? Ele mede apresentações pelo ETW, sem registrar entradas do teclado ou mouse. A preferência vale para toda a biblioteca.",
    remove:"Desinstalar esta versão do componente? Os registros de sessões serão mantidos."
  };
  if(confirm[action] && !await dialog.ask(confirm[action],{title:item.name+" "+item.version}))return;
  let path=null;
  if(action==="import"){
    path=await dialog.open({filters:[{name:"PresentMon x64",extensions:["exe"]}]});
    if(!path)return;
  }
  desk.packageBusy=true;
  render();
  try{
    desk.inventory=await call("package_action",{id:item.id,action,entryId:game?.id??null,path});
    if(game && selected_game()?.id===game.id)await refresh_backups(game);
    toast(({download:game?"Save disponível nos backups.":"Componente instalado.",activate:"Captura ativada para a próxima sessão.",disable:"Captura desativada.",remove:"Versão removida.",verify:"SHA-256 confirmado.",import:"Versão local verificada e instalada."})[action],"success");
  }finally{desk.packageBusy=false;render()}
}

function packagePanel(game=null){
  const items=(desk.catalog?.packages||[]).filter(p=>p.kind===(game?"save":"presentmon"));
  const inventory=desk.inventory;
  const versions=items.map((p,i)=>{
    const installed=inventory?.installed.includes(p.id);
    const active=inventory?.tools.active===p.sha256;
    const action=(label,key,primary=false)=>button(label,()=>managePackage(p,key,game),{size:"small",kind:primary?"primary":"",disabled:desk.packageBusy||!!state.overview.running||!!game&&!game.save_directories.length});
    return h("div",{class:"list-row"},h("div",{},h("h3",{},p.name+" "+p.version),
        h("p",{},p.author+" · "+p.license+" · "+(p.bytes/1048576).toFixed(2)+" MiB · "+p.updated),
        h("div",{class:"tags"},h("span",{class:"badge "+(active?"good":"")},active?"Ativo":installed?"Instalado":p.stability),
          !game && !i && h("span",{class:"badge brand"},"Recomendado para captura x64"),game && h("span",{class:"badge"},progressLabels[p.progress])),
        h("details",{},h("summary",{},"Requisitos e origem"),[p.description,p.requirements,p.known_issues,p.url,p.changelog,"SHA-256 "+p.sha256].map(t=>h("p",{class:"path"},t)))),
      h("div",{class:"row-actions"},game?action("Importar","download",true):installed?
        [action("Verificar","verify"),action(active?"Desativar":"Ativar",active?"disable":"activate",!active),action("Remover","remove")]:
        [action("Importar","import"),action("Instalar","download",true)]));
  });
  const history=inventory?.tools.history||[];
  return card(game?"Saves do catálogo":"Captura de desempenho",game?"A versão é conferida pelo SHA-256 do jogo antes de importar.":"O PresentMon é opcional. Instale uma versão e ative a captura para medir FPS, tempo por quadro e 1% low.",
    [desk.packageBusy && h("progress",{id:"package-progress",max:100,"aria-label":"Transferindo"}),
    versions.length?versions:h("p",{class:"muted"},game?"Nenhum save com autorização de distribuição neste catálogo.":"Catálogo indisponível."),
    !game&&history.length>0&&h("details",{},h("summary",{},"Histórico de componentes"),history.map(row=>{
      const [at,action,id]=row.split(" · ");
      return h("p",{},date_time(Number(at))+" · "+({download:"Instalação",import:"Importação",verify:"Verificação",activate:"Ativação",disable:"Desativação",remove:"Remoção"})[action]+" · "+id);
    }))]);
}

function comparison(game){
  const samples=game.sessions.filter(s=>s.frames);
  if(samples.length<2)return null;
  const current=samples[0],previous=samples[1];
  const diff=current.frames.fps-previous.frames.fps;
  return card("Duas últimas capturas","Os jogos podem ter passado por cenas diferentes. A comparação não isola o efeito do preset.",
    [h("h3",{},(diff>0?"+":"")+diff.toFixed(1)+" FPS em média"),
    [current,previous].map(s=>h("p",{},date_time(s.started_at)+" · "+s.profile_name+" · "+(s.config_id?.slice(0,8)||"Original")+" · "+s.frames.fps.toFixed(1)+" FPS · "+s.frames.frame_ms.toFixed(2)+" ms · 1% low "+s.frames.low.toFixed(1)+" FPS"))]);
}

function renderStudio(){
  const {games,hardware}=state.overview;
  const game=game_by_id(desk.game) || games[0];
  const title=state.view==="local-builds"?"Builds locais do jogo":"Presets DXVK";
  if(!game && state.view==="local-builds") return h("div",{class:"stack"},h("div",{class:"head"},h("h1",{},title),button("Adicionar jogo",add_game,{kind:"primary"})),packagePanel(),card("Builds locais","Adicione um jogo para registrar versões e acompanhar alterações.",art("gpu",150)));
  if(!game) return [h("div",{class:"head"},h("h1",{},title),button("Adicionar jogo",add_game,{kind:"primary"})),
      h("div",{class:"stack"},h("p",{class:"lead"},"Adicione um jogo com DXVK para aplicar um preset ou criar uma configuração personalizada. Os valores indicam limites, não desempenho medido."),
      h("div",{class:"preset-grid"},desk.catalog?.entries.map(p=>h("article",{class:"preset",style:"cursor:default"},art(p.art),h("b",{},p.name),h("span",{},"Até "+p.settings.fps+" FPS"),h("small",{},p.description)))) )];
  if(game.id!==desk.game && !desk.pending) queueMicrotask(()=>chooseGame(game.id));
  const selector=select(Object.fromEntries(games.map(g=>[g.id,g.name])),game.id,chooseGame);
  selector.disabled=desk.pending;
  const head=h("div",{class:"head"},h("h1",{},title),selector);
  if(desk.pending || game.id!==desk.game) return [head,h("progress",{"aria-label":"Verificando arquivos"})];
  if(!desk.data) return [head,button("Recarregar",()=>chooseGame(game.id))];
  const profile=game.profiles.find(p=>p.id===game.active_profile);
  const switchProfile=select(Object.fromEntries(game.profiles.map(p=>[p.id,p.name])),profile.id,async id=>{
    game.active_profile=id;
    await persist(game);
    chooseGame(game.id);
  });
  head.append(switchProfile);
  const history=desk.data.profiles[profile.id] || [];
  if(state.view==="local-builds"){
    const add=async()=>{
      const path=await dialog.open({filters:[{name:"Build Windows",extensions:["exe"]}]});
      if(path) studioAction("import",path);
    };
    return [head,h("div",{class:"stack"},
      card("Executável ativo",game.executable,h("div",{class:"row-actions"},button("Inspecionar compatibilidade",()=>{state.game_tab="compatibility";open_game(game.id)}),button("Importar .exe",add,{kind:"primary",icon:"plus"}))),
      packagePanel(),
      card("Versões locais","Importe apenas builds de confiança. O hash detecta mudanças posteriores. Remover da lista mantém os arquivos no disco.",
        desk.data.builds.length ? desk.data.builds.map(b=>h("div",{class:"list-row"},
          h("div",{class:"path",title:b.sha256},h("b",{},b.path),h("p",{},b.architecture+" · "+date_time(b.added)+" · SHA-256 "+b.sha256.slice(0,12))),
          h("div",{class:"row-actions"},button("Verificar",()=>studioAction("verify",b.path)),b.path===game.executable?h("span",{class:"badge good"},"Ativa"):[button("Ativar",()=>studioAction("activate",b.path)),button("Remover",()=>studioAction("remove",b.path),{kind:"ghost"})]))) : h("p",{},"Importe uma versão para registrar o SHA-256 e alternar entre builds.")),
      card("DXVK · adaptador de configuração","D3D10/11 via DXGI • Requer DXVK já instalado e Vulkan compatível. A presença do runtime não foi verificada.",
        h("div",{class:"row-actions"},art("gpu",116),button("Configurar perfil",()=>navigate("dxvk")))),
      card("Adaptadores detectados",null,hardware.gpus.map(g=>h("p",{},g.name+" · "+g.driver_version+" · Vulkan "+(g.vulkan||"não confirmado")+" · Compartilhada "+gigabytes(g.shared_memory_mb||0,1)+" GB · Saldo DXGI do launcher "+(g.dxgi_budget_mb==null?"indisponível":gigabytes(g.dxgi_budget_mb,1)+" GB")+" · VRAM "+gigabytes(g.vram_mb,1)+" GB · D3D12 FL12 "+(g.direct3d12?"✓":"—")+" · Mesh shaders "+(g.mesh_shaders?"✓":"—")+" · RT "+(g.ray_tracing?"✓":"—"))))
    )];
  }
  const gpu=hardware.primary_gpu;
  const gb=(gpu?.vram_mb||0)/1024;
  const band=[64,48,32,24,20,16,12,10,8,6,4].find(n=>gb>=n-0.12);
  const hz=Math.max(24,Math.min(360,hardware.display.refresh_hz||60));
  const suggested=state.analysis.preset??(hardware.memory.total_mb<8100?"Low RAM":!gpu||gpu.integrated||gb<5?"Low VRAM":({entrada:"Performance",intermediario:"Balanced",alto:"Quality",entusiasta:"Ultra Quality"})[state.analysis.tier]);
  const apply=async(settings)=>{
    if(await dialog.ask("Usar no perfil "+profile.name+"? O launcher aponta DXVK_CONFIG_FILE para uma cópia ao iniciar o jogo. O original é preservado.",{title:"Aplicar configuração DXVK"})) studioAction("apply",null,settings);
  };
  const controls=h("div",{class:"row-actions"},
    button("Reverter",()=>studioAction("rollback"),{disabled:!history.length}),
    button("Usar original",async()=>{if(await dialog.ask("Limpar o histórico deste perfil e voltar ao original?")) studioAction("disable")},{disabled:!history.length}));
  const settingsText=s=>s.fps+" FPS · VSync "+({"-1":"do jogo",0:"off",1:"on"})[s.sync]+" · Fila "+(s.latency||"padrão");
  const custom={fps:Math.min(hz,state.analysis.frame_rate_target),sync:-1,latency:0};
  const choices=desk.catalog?.entries || [];
  const recommended=choices.find(p=>p.name===suggested);
  const proposed=recommended && {...recommended.settings,fps:Math.min(recommended.settings.fps,hz,state.analysis.frame_rate_target)};
  return [head,h("div",{class:"stack"},
    card(profile.name+" · DXVK",history.length?settingsText(history.at(-1).settings):"Configuração original",
      [h("p",{},(band?"Faixa de "+band+" GB":"VRAM baixa ou desconhecida")+" · "+hz+" Hz · Sugestão "+suggested+" · "+(state.analysis.source==="ai"?"IA":"Regras locais")),
       h("p",{},"Apenas para jogos D3D10/11 com DXVK instalado. São limites de FPS, não medições. A qualidade de imagem continua sob controle do jogo."),
       proposed && button("Aplicar sugestão · "+settingsText(proposed),()=>apply(proposed),{kind:"primary"}),
       history.length>0 && h("details",{},h("summary",{},"Histórico"),history.slice().reverse().map(r=>h("p",{title:r.sha256},date_time(r.created)+" · "+settingsText(r.settings))))],{action:controls}),
    card("Custom","Ajuste a sugestão antes de aplicar. Fila menor pode reduzir a fluidez.",h("div",{class:"row-actions"},
      field("FPS",h("input",{type:"number",min:24,max:360,value:custom.fps,oninput:e=>custom.fps=Number(e.target.value)})),
      field("VSync",select({"-1":"Jogo",0:"Off",1:"On"},"-1",v=>custom.sync=Number(v))),
      field("Fila",select({0:"Padrão",1:"1",2:"2",3:"3"},"0",v=>custom.latency=Number(v))),
      button("Aplicar",()=>apply(custom),{kind:"primary"}))),
    h("div",{class:"preset-grid"},choices.map(p=>{
      const s={...p.settings,fps:Math.min(p.settings.fps,hz)};
      return h("button",{class:"preset"+(p.name===suggested?" picked":""),onclick:()=>apply(s)},
        art(p.art),h("b",{},p.name,p.name===suggested?" · Sugerido":""),h("span",{},settingsText(s)),h("small",{},p.description));
    })),
    h("p",{class:"muted"},desk.catalog?"Catálogo "+desk.catalog.version+" · "+desk.catalog.origin:"Carregando catálogo…")
  )];
}
