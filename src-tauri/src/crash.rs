//! Crash analysis from a runtime's own output and crash report. Every cause and fix below
//! comes from the projects' troubleshooting guides: LarpCity `docs/troubleshooting-and-crashes.md`
//! (sections 1 to 3) and Clancy's README "Troubleshooting" and its copy of that guide. The
//! crash addresses are the title's own (retail image `b99f876b74d4a77f`), the same under every
//! larp-based layer.

use serde::Serialize;
use std::fs;
use std::path::Path;

/// The title build whose crash addresses the guides document.
const documented_image: &str = "-image-b99f876b74d4a77f";
/// Exact size of `data\ttdb\graphics\ttdb_graphics.ttpf` in a complete copy (LarpCity §3).
const ttdb_graphics_bytes: u64 = 34_411_776;
const larp_guide: &str = "LarpCity · docs/troubleshooting-and-crashes.md";
const clancy_guide: &str =
    "Clancy · README (Troubleshooting) e docs/troubleshooting-and-crashes.md";
const evidence_limit: usize = 4;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Finding {
    pub id: &'static str,
    /// error, warn or info.
    pub severity: &'static str,
    pub title: String,
    pub cause: String,
    pub fixes: Vec<String>,
    /// Lines of the log or crash report that led here.
    pub evidence: Vec<String>,
    pub source: &'static str,
}

pub struct Context<'a> {
    pub code: i64,
    /// Adapter id of the compatibility layer, when the game ran through one.
    pub adapter: Option<&'a str>,
    pub lines: &'a [String],
    /// Text of `crashes.log` written during this session.
    pub crash_report: Option<&'a str>,
    /// Folder of the title's executable.
    pub game_folder: Option<&'a Path>,
    /// Graphics vendor of the primary GPU (nvidia, amd, intel).
    pub vendor: Option<&'a str>,
}

/// `unhandled exception 0x80000003 at larp-image-b99f876b74d4a77f.dll+0x2279daa`
#[derive(Debug, PartialEq)]
pub struct Exception {
    pub code: u32,
    pub module: String,
    pub offset: u64,
    pub line: String,
}

fn hex(text: &str) -> Option<u64> {
    let digits: String = text
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    (!digits.is_empty() && digits.len() <= 16)
        .then(|| u64::from_str_radix(&digits, 16).ok())
        .flatten()
}

pub fn parse_exception(line: &str) -> Option<Exception> {
    let lower = line.to_ascii_lowercase();
    let at = lower.find("unhandled exception ")?;
    let rest = &line[at + "unhandled exception ".len()..];
    let code = hex(rest.split_whitespace().next()?)? as u32;
    let place = rest.split(" at ").nth(1)?.split_whitespace().next()?;
    let (module, offset) = place.rsplit_once('+')?;
    Some(Exception {
        code,
        module: module.to_string(),
        offset: hex(offset)?,
        line: line.trim().to_string(),
    })
}

/// The last exception named in the crash report, else in the log.
fn last_exception(context: &Context) -> Option<Exception> {
    context
        .crash_report
        .and_then(|report| report.lines().rev().find_map(parse_exception))
        .or_else(|| context.lines.iter().rev().find_map(|l| parse_exception(l)))
}

fn clip(line: &str) -> String {
    let line = line.trim();
    match line.char_indices().nth(300) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

fn matching(lines: &[String], needles: &[&str]) -> Vec<String> {
    let needles: Vec<String> = needles.iter().map(|n| n.to_ascii_lowercase()).collect();
    let mut found: Vec<String> = lines
        .iter()
        .rev()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            needles.iter().any(|n| lower.contains(n.as_str()))
        })
        .take(evidence_limit)
        .map(|l| clip(l))
        .collect();
    found.reverse();
    found
}

fn finding(
    id: &'static str,
    severity: &'static str,
    title: &str,
    cause: &str,
    fixes: &[&str],
    evidence: Vec<String>,
    source: &'static str,
) -> Finding {
    Finding {
        id,
        severity,
        title: title.to_string(),
        cause: cause.to_string(),
        fixes: fixes.iter().map(|f| f.to_string()).collect(),
        evidence,
        source,
    }
}

fn source_for(adapter: Option<&str>) -> &'static str {
    if adapter == Some("clancy") {
        clancy_guide
    } else {
        larp_guide
    }
}

/// Fixes for a crash address of the documented title build (LarpCity §3).
fn offset_finding(context: &Context, exception: &Exception) -> Finding {
    let evidence = vec![clip(&exception.line)];
    let source = source_for(context.adapter);
    match exception.offset {
        0x3e4_2541 => {
            let mut evidence = evidence;
            if let Some(folder) = context.game_folder {
                let file = folder.join(r"data\ttdb\graphics\ttdb_graphics.ttpf");
                evidence.push(match fs::metadata(&file) {
                    Err(_) => "Verificado agora: data\\ttdb\\graphics\\ttdb_graphics.ttpf não existe na pasta do jogo.".into(),
                    Ok(m) if m.len() != ttdb_graphics_bytes => format!(
                        "Verificado agora: ttdb_graphics.ttpf tem {} bytes; o esperado é 34.411.776.",
                        m.len()
                    ),
                    Ok(_) => "Verificado agora: ttdb_graphics.ttpf existe com o tamanho esperado.".into(),
                });
            }
            finding(
                "ttdb-graphics",
                "error",
                "Falta um arquivo de texturas do jogo (+0x3e42541)",
                "A pasta do jogo não tem data\\ttdb\\graphics\\ttdb_graphics.ttpf (34.411.776 bytes). Cópias incompletas às vezes trazem só os outros arquivos .ttpf de data\\ttdb, e o jogo para ao procurar uma textura ao entrar no mundo.",
                &[
                    "Restaure data\\ttdb\\graphics\\ttdb_graphics.ttpf a partir de uma cópia completa do jogo.",
                    "Confira na Biblioteca se o executável aponta para a pasta completa do jogo.",
                ],
                evidence,
                source,
            )
        }
        0x247_af2d => finding(
            "resolution-ui-pool",
            "error",
            "Resolução fora das suportadas (+0x247af2d)",
            "Em versões antigas da camada, mudar a resolução para longe da nativa do perfil (3840x2160 no Series X, 1920x1080 no Series S) estoura a reserva de interface do jogo logo na abertura. Versões atuais corrigem isso para 2560x1440, 1920x1080, 1664x936, 1280x720, 3440x1440 e 5120x1440.",
            &[
                "Atualize a camada em Builds e componentes.",
                "Em Configurações gráficas, use Resolução Nativa ou uma das resoluções suportadas.",
                "Para pesar menos, mantenha a resolução e baixe o modo do upscaling (Qualidade, Equilibrado ou Desempenho).",
                "Em ultrawide, use 3440x1440 ou 5120x1440, sem outro mod de ultrawide ao mesmo tempo.",
            ],
            evidence,
            source,
        ),
        0x247_3e88 => finding(
            "alias-pool",
            "error",
            "Reserva de render targets cheia (+0x2473e88)",
            "Os render targets de uma etapa passaram da reserva que a camada dá ao jogo (2 GiB em versões antigas). Foi visto no Series X em 3840x2160 com upscaling nativo e todas as opções não testadas em ultra.",
            &[
                "Atualize a camada: a correção entrou no LarpCity v1.3.1-rc.3.",
                "Numa versão antiga, use o upscaling em Qualidade ou Equilibrado.",
                "Volte os ajustes marcados como não testados para Padrão do jogo.",
            ],
            evidence,
            source,
        ),
        0x221_9650 => finding(
            "boot-2219650",
            "error",
            "Falha nas telas de abertura (+0x2219650)",
            "Visto no perfil Series S com saída nativa 1920x1080 e upscaling nativo (DLAA). Numa Intel Arc 140V com upscaling padrão, a causa ainda não é conhecida.",
            &[
                "Se o upscaling estiver em Nativo, use Qualidade ou Desempenho.",
                "Ou inicie com o perfil Series X.",
                "Se continuar, copie o relatório do console e envie ao projeto da camada.",
            ],
            evidence,
            source,
        ),
        0x223_7178 | 0x223_7320 => {
            let mut evidence = evidence;
            if let Some(folder) = context.game_folder {
                evidence.push(if folder.join("appdata0.rpf").is_file() {
                    "Verificado agora: appdata0.rpf está na mesma pasta do executável.".into()
                } else {
                    "Verificado agora: appdata0.rpf não está na mesma pasta do executável.".into()
                });
            }
            finding(
                "package-mount",
                "error",
                "Arquivos do jogo não montados (+0x2237178)",
                "O jogo não conseguiu montar os pacotes: appdata0.rpf está faltando, corrompido, renomeado (por exemplo \"appdata0 (1).rpf\") ou o executável está numa pasta acima dos arquivos .rpf.",
                &[
                    "Deixe game_scarlett_master.exe na mesma pasta de appdata0.rpf e dos outros arquivos .rpf.",
                    "Restaure appdata0.rpf de uma cópia completa se ele estiver faltando ou renomeado.",
                ],
                evidence,
                source,
            )
        }
        0x1ce_6e13 | 0x29d_efb1 => finding(
            "rpf-truncated",
            "error",
            "Arquivo .rpf incompleto (+0x1ce6e13)",
            "Um arquivo .rpf do jogo está truncado ou preenchido com zeros (por exemplo story000_restofworld.rpf, levels.rpf ou packs.rpf). Uma cópia ou extração interrompida deixa o arquivo menor ou com dados zerados mesmo no tamanho certo.",
            &[
                "Compare o tamanho dos arquivos .rpf com a sua cópia original.",
                "Se o tamanho bater, compare o SHA-256: Get-FileHash -Algorithm SHA256 -LiteralPath '<arquivo.rpf>'.",
                "Copie de novo os arquivos que não baterem.",
            ],
            evidence,
            source,
        ),
        0x4dc_bc9d => finding(
            "audio-device",
            "error",
            "Saída de áudio não configurada (+0x4dcbc9d)",
            "O jogo não conseguiu preparar o dispositivo de reprodução padrão (ele usa o som espacial do Windows) e travou o próprio áudio. Versões novas da camada corrigem isso e seguem sem som.",
            &[
                "Atualize a camada em Builds e componentes.",
                "Em Configurações > Sistema > Som > seu dispositivo > Som espacial, escolha Windows Sonic for Headphones uma vez; depois pode voltar para Desativado.",
            ],
            evidence,
            source,
        ),
        0x227_9daa => {
            let mut evidence = evidence;
            evidence.extend(matching(context.lines, &["pool budget lowered", "card memory"]));
            finding(
                "stream-deadlock",
                "error",
                "Streaming travado por falta de orçamento (+0x2279daa)",
                "O jogo pausou para carregar uma cena com a reserva de streaming cheia, porque o orçamento ficou bem abaixo do que ele espera (perto de 4000 MB no Series S e 6000 MB no Series X). Acontece em placas de 6 e 8 GB com orçamento manual baixo.",
                &[
                    "Em Configurações gráficas, deixe o orçamento de streaming automático (0). Nunca abaixo do automático.",
                    "Em placas de 6 a 8 GB, use Series S e texturas um nível abaixo, em vez de baixar o orçamento.",
                    "Se a placa ainda tiver VRAM livre, suba o orçamento algumas centenas de MB acima do automático.",
                    "Com 16 GB de RAM, deixe o arquivo de paginação com 16 GB ou mais num SSD.",
                ],
                evidence,
                source,
            )
        }
        0x221_5c35 | 0x23c_f683 => finding(
            "watchdog",
            "error",
            "Jogo parado por 30 segundos (+0x2215c35)",
            "O vigia do próprio jogo encerrou a sessão depois de cerca de 30 segundos sem progresso. O endereço mostra onde ele disparou; as linhas anteriores do log mostram o que estava parado.",
            &[
                "Se o log mostra compilação de pipelines, abra de novo: o que já foi compilado fica no cache.",
                "Se repetir, copie o relatório do console e envie ao projeto da camada.",
            ],
            evidence,
            source,
        ),
        0x56_edab => finding(
            "image-56edab",
            "error",
            "Leitura inválida no jogo (+0x56edab)",
            "Falha conhecida em RX 6600, RX 9070 XT e RTX 3060; a causa ainda está sendo investigada pelo LarpCity (issue 2801).",
            &["Copie o relatório do console e anexe à issue 2801 do LarpCity, com a versão da camada e o momento da falha."],
            evidence,
            larp_guide,
        ),
        offset => finding(
            "offset-unknown",
            "warn",
            &format!("Endereço de falha não catalogado (+0x{offset:x})"),
            "O jogo parou num endereço que os guias das camadas ainda não descrevem.",
            &["Copie o relatório do console e envie ao projeto da camada, com o perfil (Series S ou X) e o que você estava fazendo."],
            evidence,
            source,
        ),
    }
}

fn nvidia_heap_fix(adapter: Option<&str>) -> &'static str {
    match adapter {
        Some("clancy") => "NVIDIA: na pasta do Clancy, clique com o botão direito em nvidia-shader-heap.cmd > Executar como administrador (uma vez; repita depois de atualizar o driver).",
        Some("larpcity") | Some("larp-amd") => "NVIDIA: num PowerShell de administrador, rode larp.exe nv-profile --mb 2048 (1024 em placas de 8 GB), na pasta bin da camada.",
        _ => "NVIDIA: aumente o heap de shaders do driver para 2048 MB, como a documentação da camada explica.",
    }
}

pub fn analyze(context: &Context) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    let code = context.code as u32;
    let lines = context.lines;
    let source = source_for(context.adapter);
    let runtime = context.adapter.is_some();

    if let Some(exception) = last_exception(context) {
        let module = exception.module.to_ascii_lowercase();
        if module.contains(documented_image) {
            found.push(offset_finding(context, &exception));
        } else if module.starts_with("amdxc64") {
            found.push(finding(
                "amd-compiler",
                "error",
                "Falha no compilador de shaders da AMD",
                "O amdxc64.dll, compilador de shaders do driver AMD, caiu ao compilar um shader. Aconteceu em drivers de RDNA 3 e 4 com dois shaders do jogo.",
                &[
                    "Atualize a camada para a versão mais nova do canal AMD em Builds e componentes.",
                    "Apague a pasta cache da camada (Builds e componentes > pasta de dados) para recompilar os shaders.",
                    "Use o perfil Series S.",
                ],
                vec![clip(&exception.line)],
                larp_guide,
            ));
        } else if runtime && !module.contains("-image-") {
            let driver = if module.starts_with("nv") {
                Some("NVIDIA")
            } else if module.starts_with("amd") || module.starts_with("ati") {
                Some("AMD")
            } else if module.starts_with("igx")
                || module.starts_with("igd")
                || module.starts_with("igc")
            {
                Some("Intel")
            } else {
                None
            };
            if let Some(vendor) = driver {
                found.push(Finding {
                    id: "driver-module",
                    severity: "error",
                    title: format!("Falha dentro do driver {vendor}"),
                    cause: format!(
                        "A exceção aconteceu em {}, que é do driver de vídeo {vendor}.",
                        exception.module
                    ),
                    fixes: vec![
                        "Atualize ou reinstale o driver de vídeo.".into(),
                        "Remova overclock e undervolt da GPU.".into(),
                    ],
                    evidence: vec![clip(&exception.line)],
                    source: "Windows",
                });
            }
        } else if module.contains("-image-") {
            found.push(finding(
                "image-build",
                "warn",
                "Falha numa build do jogo sem endereços catalogados",
                "Os endereços dos guias valem para a build b99f876b74d4a77f do jogo; esta falha veio de outra build.",
                &["Copie o relatório do console e envie ao projeto da camada."],
                vec![clip(&exception.line)],
                source,
            ));
        }
    }

    if runtime {
        let unsupported = matching(lines, &["host device: unsupported gpu"]);
        if code == 78 || !unsupported.is_empty() {
            found.push(finding(
                "gpu-unsupported",
                "error",
                "Placa de vídeo sem um recurso obrigatório",
                "A camada recusou a GPU: falta SV_Barycentrics, mesh shaders (Shader Model 6.6) ou ray tracing DirectX (DXR). Não há como contornar SV_Barycentrics nem mesh shaders.",
                &[
                    "Confira em Builds e componentes quais camadas são compatíveis com esta placa.",
                    "Atualize o driver de vídeo e confira se o jogo está na placa dedicada.",
                ],
                unsupported,
                larp_guide,
            ));
        }
        let no_device = matching(
            lines,
            &["no usable d3d12 device", "host device: no d3d12 device"],
        );
        if !no_device.is_empty() {
            found.push(finding(
                "no-d3d12-device",
                "error",
                "Nenhuma GPU D3D12 utilizável",
                "A camada não conseguiu criar o dispositivo Direct3D 12. O motivo aparece entre colchetes na linha do log (por exemplo, sem enhanced barriers).",
                &[
                    "Atualize o driver de vídeo.",
                    "No perfil do jogo, escolha GPU de alto desempenho para usar a placa dedicada.",
                    "Em Builds e componentes, confira se o Agility SDK (D3D12Core.dll) está instalado ao lado da camada.",
                ],
                no_device,
                source,
            ));
        }
        let water = matching(lines, &["no host copy of the texture"]);
        if !water.is_empty() {
            found.push(finding(
                "watertarget",
                "error",
                "Textura sem cópia na GPU (WaterTarget)",
                "A camada não conseguiu criar uma cópia de textura que o jogo lê de volta. Isso não prova falta de VRAM: em notebooks costuma ser a GPU integrada, e em placas de 6 a 8 GB, VRAM no limite.",
                &[
                    "No perfil do jogo, escolha GPU de alto desempenho.",
                    "Em placas de 6 a 8 GB, use Series S com o orçamento de streaming automático e texturas mais baixas.",
                    "Feche programas que usam muita VRAM (navegador, Wallpaper Engine, overlays).",
                    "Deixe o arquivo de paginação gerenciado pelo sistema num SSD.",
                ],
                water,
                larp_guide,
            ));
        }
        let shaders = matching(lines, &["no replacement shaders"]);
        if !shaders.is_empty() {
            found.push(finding(
                "no-shader-replace",
                "error",
                "Pasta de shaders substitutos ausente",
                "A camada rodou fora da pasta completa dela e não achou a pasta shader-replace.",
                &["Em Builds e componentes, verifique a integridade da camada ou reinstale a versão ativa."],
                shaders,
                larp_guide,
            ));
        }
        let ngx = matching(lines, &["no ngx core"]);
        if !ngx.is_empty() {
            found.push(finding(
                "no-ngx",
                "warn",
                "DLSS indisponível nesta placa",
                "O DLSS e a geração de quadros DLSS precisam do NVIDIA NGX, que não existe fora das placas NVIDIA RTX.",
                &["Em Configurações gráficas, use upscaling FSR e geração de quadros FSR ou MVFG."],
                ngx,
                larp_guide,
            ));
        }
        let audio = matching(lines, &["found no audio output"]);
        if !audio.is_empty() {
            found.push(finding(
                "no-audio-output",
                "warn",
                "Jogo sem saída de áudio",
                "O jogo não conseguiu usar o dispositivo de reprodução padrão e seguiu sem som.",
                &["Em Configurações > Sistema > Som > seu dispositivo > Som espacial, escolha Windows Sonic for Headphones uma vez; depois pode voltar para Desativado."],
                audio,
                larp_guide,
            ));
        }
        let sdr = matching(lines, &["unexpected sdr mode"]);
        if !sdr.is_empty() {
            found.push(finding(
                "ultrawide-conflict",
                "error",
                "Dois ajustes de ultrawide ao mesmo tempo",
                "A camada ajusta o modo de tela sozinha em 3440x1440 e 5120x1440, e outro mod (como o VI-Ultrawide) já tinha mudado esse modo.",
                &["Use a resolução ultrawide da camada ou o mod, não os dois."],
                sdr,
                larp_guide,
            ));
        }
        let safe = matching(lines, &["safe mode"]);
        if !safe.is_empty() {
            found.push(finding(
                "safe-mode",
                "info",
                "Esta sessão abriu em modo de segurança",
                "A sessão anterior terminou sem fechar direito, então a camada abriu uma vez com mods, geração de quadros e caches extras desligados.",
                &["Se o jogo abriu bem assim, a próxima abertura volta ao normal. Se a falha se repetir no modo normal, ela tem relação com um desses itens."],
                safe,
                larp_guide,
            ));
        }
    }

    match code {
        0x887A_0005 | 0x887A_0006 if runtime => {
            let mut fixes = Vec::new();
            if context.vendor.is_none_or(|v| v == "nvidia") {
                fixes.push(nvidia_heap_fix(context.adapter).to_string());
                fixes.push("NVIDIA: ative o Resizable BAR na BIOS e o agendamento de GPU acelerado por hardware no Windows.".to_string());
            }
            fixes.push("Use o perfil Series S e texturas um nível abaixo.".to_string());
            fixes.push("Deixe o orçamento de streaming automático (0).".to_string());
            fixes.push("Depois de atualizar o driver ou a camada, apague a pasta cache da camada.".to_string());
            found.push(Finding {
                id: "device-removed",
                severity: "error",
                title: if code == 0x887A_0005 {
                    "GPU removida (0x887A0005)".into()
                } else {
                    "GPU travada (0x887A0006)".into()
                },
                cause: "O driver de vídeo reiniciou ou parou de responder. Em placas NVIDIA, quase sempre é o heap de shaders padrão de 512 MB que enche depois da tela de carregamento, com mais de 2.200 pipelines de ray tracing e compute.".into(),
                fixes,
                evidence: matching(lines, &["0x887a0005", "0x887a0006", "device removed", "device lost", "device hung"]),
                source,
            });
        }
        0xCFFF_FFFF if runtime => found.push(finding(
            "hang-killed",
            "error",
            "O Windows encerrou o jogo travado",
            "O jogo parou de responder e foi fechado (\"não está respondendo\"). É travamento, não crash, então não há endereço de falha.",
            &[
                "Na próxima vez, espere cerca de 30 segundos antes de fechar: o vigia do jogo pode encerrar sozinho e deixar o endereço.",
                "Copie o relatório do console com as últimas linhas e diga o que estava fazendo e se o som continuou.",
            ],
            lines.iter().rev().take(3).rev().map(|l| clip(l)).collect(),
            larp_guide,
        )),
        _ => {}
    }

    // A failure nothing above explains: show the last error lines of the log.
    let crashed = !matches!(code, 0 | 0xC000_013A | 0x4001_0004);
    if crashed && found.iter().all(|f| f.severity != "error") {
        let errors: Vec<String> = lines
            .iter()
            .rev()
            .filter(|l| crate::console::level(l) == "error")
            .take(5)
            .map(|l| clip(l))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if !errors.is_empty() {
            found.push(finding(
                "log-errors",
                "warn",
                "Últimos erros do log",
                "O fechamento não bate com nenhum caso documentado; estas são as últimas linhas de erro da sessão.",
                &["Copie o relatório do console e envie ao projeto da camada, com o que você estava fazendo."],
                errors,
                "Log da sessão",
            ));
        }
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|f| seen.insert(f.id));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|l| l.to_string()).collect()
    }

    fn context<'a>(code: i64, lines: &'a [String], report: Option<&'a str>) -> Context<'a> {
        Context {
            code,
            adapter: Some("larpcity"),
            lines,
            crash_report: report,
            game_folder: None,
            vendor: Some("nvidia"),
        }
    }

    #[test]
    fn exceptions_are_read_from_report_lines() {
        let e = parse_exception(
            "#0 larp: unhandled exception 0x80000003 at larp-image-b99f876b74d4a77f.dll+0x2279daa",
        )
        .unwrap();
        assert_eq!(e.code, 0x8000_0003);
        assert_eq!(e.module, "larp-image-b99f876b74d4a77f.dll");
        assert_eq!(e.offset, 0x227_9daa);
        assert!(
            parse_exception("clancy: unhandled exception 0xC0000005 at amdxc64.dll+0x1a2b")
                .is_some()
        );
        assert!(parse_exception("nothing here").is_none());
        assert!(parse_exception("unhandled exception soon").is_none());
    }

    #[test]
    fn documented_offsets_map_to_their_causes() {
        let log = lines(&[
            "INFO streamed memory: the title's pool budget lowered from 3977 MB to 2400 MB",
        ]);
        let report = "clancy: unhandled exception 0x80000003 at clancy-image-b99f876b74d4a77f.dll+0x2279daa\n";
        let mut c = context(-2147483645, &log, Some(report));
        c.adapter = Some("clancy");
        let found = analyze(&c);
        assert_eq!(found[0].id, "stream-deadlock");
        assert_eq!(found[0].source, clancy_guide);
        assert_eq!(
            found[0].evidence.len(),
            2,
            "the exception and the budget line"
        );
        for (offset, id) in [
            ("0x3e42541", "ttdb-graphics"),
            ("0x2237320", "package-mount"),
            ("0x29defb1", "rpf-truncated"),
            ("0x4dcbc9d", "audio-device"),
            ("0x23cf683", "watchdog"),
            ("0x1234", "offset-unknown"),
        ] {
            let report = format!(
                "larp: unhandled exception 0x80000003 at larp-image-b99f876b74d4a77f.dll+{offset}"
            );
            assert_eq!(
                analyze(&context(-2147483645, &[], Some(&report)))[0].id,
                id,
                "{offset}"
            );
        }
        // Another build of the title: the addresses do not apply.
        let other =
            "larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2279daa";
        assert_eq!(
            analyze(&context(-2147483645, &[], Some(other)))[0].id,
            "image-build"
        );
    }

    #[test]
    fn missing_game_files_are_checked_on_disk() {
        let folder = std::env::temp_dir().join(crate::library::new_identifier());
        fs::create_dir_all(folder.join(r"data\ttdb\graphics")).unwrap();
        fs::write(
            folder.join(r"data\ttdb\graphics\ttdb_graphics.ttpf"),
            [0u8; 10],
        )
        .unwrap();
        let report =
            "larp: unhandled exception 0x80000003 at larp-image-b99f876b74d4a77f.dll+0x3e42541";
        let mut c = context(-2147483645, &[], Some(report));
        c.game_folder = Some(&folder);
        let found = analyze(&c);
        assert!(
            found[0].evidence[1].contains("tem 10 bytes"),
            "{:?}",
            found[0].evidence
        );
        let report =
            "larp: unhandled exception 0x80000003 at larp-image-b99f876b74d4a77f.dll+0x2237178";
        c.crash_report = Some(report);
        assert!(analyze(&c)[0].evidence[1].contains("não está"));
        fs::write(folder.join("appdata0.rpf"), b"x").unwrap();
        assert!(analyze(&c)[0].evidence[1].contains("está na mesma pasta"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn log_lines_and_exit_codes_explain_the_rest() {
        let log = lines(&[
            "ERROR larp::gpu: host device: unsupported GPU: no mesh shaders",
            "WARN larp::dlss: DLSS not there: no NGX core",
        ]);
        let found = analyze(&context(78, &log, None));
        assert!(found
            .iter()
            .any(|f| f.id == "gpu-unsupported" && f.evidence.len() == 1));
        assert!(found.iter().any(|f| f.id == "no-ngx"));

        let removed = analyze(&context(-2005270523, &[], None));
        assert_eq!(removed[0].id, "device-removed");
        assert!(removed[0].fixes[0].contains("nv-profile"));
        let mut clancy = context(-2005270523, &[], None);
        clancy.adapter = Some("clancy");
        assert!(analyze(&clancy)[0].fixes[0].contains("nvidia-shader-heap.cmd"));
        let mut amd = context(-2005270523, &[], None);
        amd.vendor = Some("amd");
        assert!(!analyze(&amd)[0]
            .fixes
            .iter()
            .any(|f| f.starts_with("NVIDIA")));

        let log = lines(&["INFO starting", "ERROR something broke", "INFO bye"]);
        let unexplained = analyze(&context(1, &log, None));
        assert_eq!(unexplained[0].id, "log-errors");
        assert_eq!(unexplained[0].evidence, ["ERROR something broke"]);
        assert!(
            analyze(&context(0, &log, None)).is_empty(),
            "a clean exit has nothing to explain"
        );

        let mut plain = context(-2005270523, &[], None);
        plain.adapter = None;
        assert!(
            analyze(&plain).is_empty(),
            "no layer: the exit code diagnosis covers it"
        );
    }
}
