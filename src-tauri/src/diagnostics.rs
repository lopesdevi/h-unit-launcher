use crate::hardware::HardwareProfile;
use crate::library::GameEntry;
use crate::optimizer;
use crate::process::{is_process_running, powershell_literal, run_hidden};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const largest_inspected_executable: u64 = 1_500_000_000;

#[derive(Serialize, Clone, Debug)]
pub struct Check {
    pub level: &'static str,
    pub title: String,
    pub detail: String,
    pub link: Option<&'static str>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ExecutableReport {
    pub readable: bool,
    pub architecture: String,
    pub graphics_apis: Vec<String>,
    pub libraries: Vec<String>,
    pub missing_libraries: Vec<String>,
    pub size_mb: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct ExitDiagnosis {
    pub code: i64,
    pub code_hex: String,
    pub crashed: bool,
    pub title: String,
    pub detail: String,
    pub suggestions: Vec<String>,
    pub faulting_module: Option<String>,
    /// alta: documented by the runtime project; média: known Windows code; baixa: generic.
    pub confidence: &'static str,
}

pub const links: &[(&str, &str)] = &[
    ("portwatch_mods", "https://portwatch-vi.xyz/mods/"),
    (
        "visual_runtime_x64",
        "https://aka.ms/vs/17/release/vc_redist.x64.exe",
    ),
    (
        "visual_runtime_x86",
        "https://aka.ms/vs/17/release/vc_redist.x86.exe",
    ),
    (
        "directx_runtime",
        "https://www.microsoft.com/download/details.aspx?id=35",
    ),
    (
        "nvidia_drivers",
        "https://www.nvidia.com/Download/index.aspx",
    ),
    ("amd_drivers", "https://www.amd.com/support"),
    (
        "intel_drivers",
        "https://www.intel.com/content/www/us/en/download-center/home.html",
    ),
    (
        "victory-turing",
        "https://github.com/AirKyzzZ/VIctory-Turing",
    ),
    (
        "xmem-linux",
        "https://git.gtahub.st/github/DekompileDisDih--larp-xmem",
    ),
    ("sixmoon-upstream", "https://github.com/srmooon/sixmoon5"),
    ("discord", "https://discord.gg/MdR9PNvuzJ"),
    ("repository", "https://github.com/lopesdevi/h-unit-launcher"),
    (
        "releases",
        "https://github.com/lopesdevi/h-unit-launcher/releases",
    ),
    (
        "issues",
        "https://github.com/lopesdevi/h-unit-launcher/issues",
    ),
];

fn check(level: &'static str, title: &str, detail: String) -> Check {
    Check {
        level,
        title: title.to_string(),
        detail,
        link: None,
    }
}

fn system_directory(is_64_bit: bool) -> PathBuf {
    let windows_directory =
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    Path::new(&windows_directory).join(if is_64_bit { "System32" } else { "SysWOW64" })
}

fn graphics_api(library: &str) -> Option<&'static str> {
    match library {
        "d3d12.dll" => Some("Direct3D 12"),
        "d3d11.dll" => Some("Direct3D 11"),
        "d3d10.dll" | "d3d10_1.dll" => Some("Direct3D 10"),
        "d3d9.dll" => Some("Direct3D 9"),
        "vulkan-1.dll" => Some("Vulkan"),
        "opengl32.dll" => Some("OpenGL"),
        _ => None,
    }
}

pub fn inspect_executable(executable: &Path) -> ExecutableReport {
    let size = fs::metadata(executable)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let mut report = ExecutableReport {
        size_mb: size / (1024 * 1024),
        ..Default::default()
    };
    if size == 0 || size > largest_inspected_executable {
        return report;
    }
    let Ok(bytes) = fs::read(executable) else {
        return report;
    };
    let Ok(image) = goblin::pe::PE::parse(&bytes) else {
        return report;
    };

    report.readable = true;
    report.architecture = match image.header.coff_header.machine {
        0x8664 => "x64",
        0x014C => "x86",
        0xAA64 => "ARM64",
        _ => "desconhecida",
    }
    .to_string();

    let search_directories = [
        executable
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default(),
        system_directory(image.is_64),
    ];
    for library in &image.libraries {
        let library = library.to_ascii_lowercase();
        if let Some(api) = graphics_api(&library) {
            report.graphics_apis.push(api.to_string());
        }
        let virtual_library = library.starts_with("api-ms-") || library.starts_with("ext-ms-");
        if !virtual_library
            && !search_directories
                .iter()
                .any(|directory| directory.join(&library).exists())
        {
            report.missing_libraries.push(library.clone());
        }
        report.libraries.push(library);
    }
    report.graphics_apis.dedup();
    report
}

fn legacy_directx_library(library: &str) -> bool {
    library.starts_with("d3dx9_")
        || library.starts_with("d3dx10_")
        || library.starts_with("d3dx11_")
        || library.starts_with("d3dcompiler_4")
        || library.starts_with("xinput1_")
        || library.starts_with("xaudio2_")
        || library.starts_with("x3daudio1_")
}

fn visual_runtime_library(library: &str) -> bool {
    library.starts_with("vcruntime140")
        || library.starts_with("msvcp140")
        || library.starts_with("concrt140")
        || library.starts_with("vcomp140")
}

fn visual_runtime_x86_installed() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x86")
        .and_then(|key| key.get_value::<u32, _>("Installed"))
        .unwrap_or(0)
        == 1
}

pub fn compatibility(
    entry: &GameEntry,
    report: &ExecutableReport,
    hardware: &HardwareProfile,
) -> Vec<Check> {
    let mut checks = Vec::new();
    let requirements = &entry.requirements;

    if !report.readable {
        checks.push(check(
            "warning",
            "Executável não analisado",
            "Não foi possível ler o cabeçalho do executável (arquivo protegido, empacotado ou muito grande). As verificações de DLL foram puladas.".to_string(),
        ));
    }
    if report.architecture == "ARM64" {
        checks.push(check(
            "error",
            "Executável ARM64",
            "Este executável foi compilado para ARM64 e não abre em processadores x64.".to_string(),
        ));
    }

    let Some(gpu) = &hardware.primary_gpu else {
        checks.push(check(
            "error",
            "Nenhuma GPU detectada",
            "O launcher não encontrou um adaptador Direct3D.".to_string(),
        ));
        return checks;
    };

    if report.graphics_apis.iter().any(|api| api == "Vulkan") {
        checks.push(check(
            if gpu.vulkan.is_some() {
                "ok"
            } else {
                "warning"
            },
            "Vulkan",
            gpu.vulkan
                .as_ref()
                .map(|v| format!("Versão {v} detectada para este adaptador."))
                .unwrap_or_else(|| "Não foi possível confirmar a API nesta GPU.".into()),
        ));
    }
    if report.graphics_apis.iter().any(|api| api == "Direct3D 12") {
        let level = if gpu.mesh_shaders { "ok" } else { "warning" };
        let detail = if !gpu.direct3d12 {
            format!("{} não confirmou D3D12 no nível 12_0.", gpu.name)
        } else if gpu.mesh_shaders {
            format!("{} oferece Direct3D 12 com mesh shaders.", gpu.name)
        } else {
            format!(
                "{} oferece Direct3D 12. Mesh shaders não confirmados.",
                gpu.name
            )
        };
        checks.push(check(level, "Direct3D 12", detail));
    }
    if !report.graphics_apis.is_empty()
        && !report.graphics_apis.iter().any(|api| api == "Direct3D 12")
    {
        checks.push(check(
            "info",
            "API gráfica",
            format!(
                "Referências encontradas: {}. Confirme o suporte no driver.",
                report.graphics_apis.join(", ")
            ),
        ));
    }

    let visual_runtime_needed = report
        .libraries
        .iter()
        .any(|library| visual_runtime_library(library));
    let is_64_bit = report.architecture != "x86";
    let visual_runtime_present = if is_64_bit {
        optimizer::visual_runtime_installed()
    } else {
        visual_runtime_x86_installed()
    };
    if visual_runtime_needed && !visual_runtime_present {
        checks.push(Check {
            level: "error",
            title: "Visual C++ 2015–2022 ausente".to_string(),
            detail: "O jogo importa MSVCP140/VCRUNTIME140 e o redistribuível não está instalado. Instale o pacote oficial da Microsoft.".to_string(),
            link: Some(if is_64_bit { "visual_runtime_x64" } else { "visual_runtime_x86" }),
        });
    }

    let missing_legacy: Vec<&String> = report
        .missing_libraries
        .iter()
        .filter(|library| legacy_directx_library(library))
        .collect();
    if !missing_legacy.is_empty() {
        checks.push(Check {
            level: "error",
            title: "DirectX legado ausente".to_string(),
            detail: format!(
                "Faltam {}. Instale o DirectX End-User Runtime da Microsoft.",
                missing_legacy
                    .iter()
                    .map(|library| library.as_str())
                    .collect::<Vec<&str>>()
                    .join(", ")
            ),
            link: Some("directx_runtime"),
        });
    }

    let missing_other: Vec<&String> = report
        .missing_libraries
        .iter()
        .filter(|library| {
            !legacy_directx_library(library)
                && !(visual_runtime_library(library) && !visual_runtime_present)
        })
        .collect();
    if !missing_other.is_empty() {
        checks.push(check(
            "warning",
            "DLLs não encontradas",
            format!(
                "Não achei {} na pasta do jogo nem no sistema. O jogo pode não abrir (erro 0xC0000135).",
                missing_other.iter().take(8).map(|library| library.as_str()).collect::<Vec<&str>>().join(", ")
            ),
        ));
    }

    if requirements.min_vram_gb > 0 {
        let available_gb = gpu.vram_mb as f64 / 1024.0;
        let enough = available_gb + 0.3 >= requirements.min_vram_gb as f64;
        checks.push(check(
            if enough { "ok" } else { "error" },
            "Memória de vídeo",
            format!(
                "Exigido: {} GB. Sua GPU: {:.1} GB.",
                requirements.min_vram_gb, available_gb
            ),
        ));
    }
    if requirements.min_ram_gb > 0 {
        let available_gb = hardware.memory.total_mb as f64 / 1024.0;
        let enough = available_gb + 0.7 >= requirements.min_ram_gb as f64;
        checks.push(check(
            if enough { "ok" } else { "error" },
            "Memória RAM",
            format!(
                "Exigido: {} GB. Instalado: {:.0} GB.",
                requirements.min_ram_gb, available_gb
            ),
        ));
    }
    if requirements.needs_ray_tracing {
        checks.push(check(
            if gpu.ray_tracing { "ok" } else { "error" },
            "Ray tracing por hardware",
            if gpu.ray_tracing {
                "Sua GPU oferece DXR.".to_string()
            } else {
                format!("{} não oferece DXR.", gpu.name)
            },
        ));
    }
    if requirements.needs_mesh_shaders {
        checks.push(check(
            if gpu.mesh_shaders { "ok" } else { "error" },
            "Mesh shaders",
            if gpu.mesh_shaders {
                "Sua GPU oferece mesh shaders.".to_string()
            } else {
                format!("{} não oferece mesh shaders.", gpu.name)
            },
        ));
    }
    if requirements.needs_avx2 {
        checks.push(check(
            if hardware.cpu.avx2 { "ok" } else { "error" },
            "AVX2",
            if hardware.cpu.avx2 {
                "Seu processador oferece AVX2.".to_string()
            } else {
                "Seu processador não oferece AVX2; o jogo fecha com 0xC000001D.".to_string()
            },
        ));
    }
    if gpu.integrated {
        checks.push(check(
            "warning",
            "Gráficos integrados",
            format!(
                "{} divide memória com o sistema; espere desempenho baixo em jogos pesados.",
                gpu.name
            ),
        ));
    }

    if !checks.iter().any(|item| item.level != "ok") && checks.is_empty() {
        checks.push(check(
            "ok",
            "Nenhum problema encontrado",
            "Nada no executável ou no hardware indica incompatibilidade.".to_string(),
        ));
    }
    checks
}

pub fn system_checks(
    hardware: &HardwareProfile,
    executables: &[PathBuf],
    free_space_mb: u64,
) -> Vec<Check> {
    let mut checks = Vec::new();

    if hardware.memory.total_mb > 0 && hardware.memory.available_mb * 10 < hardware.memory.total_mb
    {
        checks.push(check(
            "warning",
            "Pressão de memória",
            format!(
                "{} MB livres. Feche aplicativos ociosos antes de jogar.",
                hardware.memory.available_mb
            ),
        ));
    }
    if !optimizer::visual_runtime_installed() {
        checks.push(Check {
            level: "warning",
            title: "Visual C++ 2015–2022 x64 ausente".to_string(),
            detail: "A maioria dos jogos atuais depende dele (MSVCP140.dll / VCRUNTIME140.dll)."
                .to_string(),
            link: Some("visual_runtime_x64"),
        });
    }
    if hardware.memory.total_mb > 0 && hardware.memory.total_mb < 15_000 {
        checks.push(check(
            "warning",
            "Pouca memória RAM",
            format!(
                "{} GB instalados. Feche navegadores e apps pesados antes de jogar.",
                hardware.memory.total_mb / 1024
            ),
        ));
    }
    if hardware.memory.commit_limit_mb > 0
        && hardware.memory.commit_limit_mb < hardware.memory.total_mb + 4_000
        && hardware.memory.total_mb < 40_000
    {
        checks.push(check(
            "warning",
            "Arquivo de paginação pequeno",
            "Deixe o arquivo de paginação como \"Gerenciado pelo sistema\". Sem ele, jogos pesados fecham por falta de memória mesmo com RAM livre.".to_string(),
        ));
    }

    let context = optimizer::OptimizerContext {
        snapshot_path: PathBuf::new(),
        executables: executables.to_vec(),
        hardware: hardware.clone(),
    };
    if optimizer::gpu_preference_pending(&context) {
        checks.push(check(
            "warning",
            "Duas GPUs detectadas",
            "Aplique \"Forçar a GPU dedicada\" na aba Otimização para os jogos não abrirem na GPU integrada.".to_string(),
        ));
    }
    if hardware.system.on_battery {
        checks.push(check(
            "warning",
            "Notebook na bateria",
            "Conecte o carregador: na bateria a GPU dedicada trabalha limitada.".to_string(),
        ));
    }
    if !hardware.cpu.avx2 {
        checks.push(check(
            "warning",
            "Processador sem AVX2",
            "Vários jogos recentes exigem AVX2 e fecham com 0xC000001D sem ele.".to_string(),
        ));
    }
    if let Some(gpu) = &hardware.primary_gpu {
        if gpu.driver_version.is_empty() {
            checks.push(check(
                "warning",
                "Driver de vídeo não identificado",
                "Não foi possível ler a versão do driver. Reinstale o driver do fabricante."
                    .to_string(),
            ));
        }
    }
    for (image_name, label) in [
        ("RTSS.exe", "RivaTuner Statistics Server"),
        ("DS4Windows.exe", "DS4Windows"),
    ] {
        if is_process_running(image_name) {
            checks.push(check(
                "info",
                &format!("{label} em execução"),
                "Overlays e remapeadores injetam código no jogo; desative se houver travamento ou controle sem resposta.".to_string(),
            ));
        }
    }
    if free_space_mb > 0 && free_space_mb < 10_000 {
        checks.push(check(
            "warning",
            "Pouco espaço em disco",
            format!(
                "{} GB livres na unidade do sistema. Caches de shader e backups de save precisam de espaço.",
                free_space_mb / 1024
            ),
        ));
    }
    if checks.is_empty() {
        checks.push(check(
            "ok",
            "Sistema em ordem",
            "Nenhum problema encontrado na verificação geral.".to_string(),
        ));
    }
    checks
}

fn faulting_module(executable_name: &str, since_unix: u64) -> Option<String> {
    let script = format!(
        "$since = [DateTimeOffset]::FromUnixTimeSeconds({since_unix}).LocalDateTime; Get-WinEvent -FilterHashtable @{{LogName='Application'; ProviderName='Application Error'; Id=1000; StartTime=$since}} -MaxEvents 20 -ErrorAction SilentlyContinue | Where-Object {{ $_.Properties[0].Value -eq {} }} | Select-Object -First 1 | ForEach-Object {{ $_.Properties[3].Value }}",
        powershell_literal(executable_name)
    );
    let output = run_hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
    .ok()?;
    let module = output.stdout.lines().next()?.trim().to_string();
    (!module.is_empty() && module.len() < 128).then_some(module)
}

fn module_hint(module: &str, executable_name: &str) -> Option<String> {
    let module = module.to_ascii_lowercase();
    let hint = if module.starts_with("nv") {
        "A falha aconteceu dentro do driver NVIDIA. Atualize ou reinstale o driver."
    } else if module.starts_with("amd") || module.starts_with("ati") {
        "A falha aconteceu dentro do driver AMD. Atualize ou reinstale o driver."
    } else if module.starts_with("ig") && module.contains("64") {
        "A falha aconteceu dentro do driver Intel. Atualize o driver gráfico."
    } else if module.contains("overlay") || module.contains("hook") || module.starts_with("rtss") {
        "A falha aconteceu em um overlay injetado no jogo. Desative overlays (Discord, Steam, RivaTuner)."
    } else if module == executable_name.to_ascii_lowercase() {
        "A falha aconteceu no próprio executável do jogo. Verifique a integridade dos arquivos e as opções do perfil."
    } else {
        return None;
    };
    Some(hint.to_string())
}

pub fn forced_stop(code: i64) -> ExitDiagnosis {
    ExitDiagnosis {
        code,
        code_hex: format!("0x{:08X}", code as u32),
        crashed: false,
        title: "Encerrado pelo launcher".to_string(),
        detail: "Você forçou o encerramento do jogo.".to_string(),
        suggestions: Vec::new(),
        faulting_module: None,
        confidence: "alta",
    }
}

pub fn explain_exit(code: i64, executable: &Path, started_at: u64) -> ExitDiagnosis {
    let unsigned = code as u32;
    let (crashed, title, detail, suggestions): (bool, &str, &str, &[&str]) = match unsigned {
        0 => (
            false,
            "Jogo encerrado normalmente",
            "O processo terminou com código 0.",
            &[],
        ),
        0xC000013A | 0x4001_0004 => (
            false,
            "Fechado pelo usuário",
            "O processo foi encerrado pela janela ou pelo sistema.",
            &[],
        ),
        0xC000_0005 => (
            true,
            "Violação de acesso (0xC0000005)",
            "O jogo leu ou escreveu memória inválida.",
            &[
                "Atualize o driver de vídeo.",
                "Apague o cache de shaders do jogo, se houver.",
                "Desative overlays e mods.",
                "Verifique a integridade dos arquivos do jogo.",
            ],
        ),
        0xC000_0135 => (
            true,
            "DLL não encontrada (0xC0000135)",
            "O Windows não achou uma biblioteca exigida pelo jogo.",
            &[
                "Veja a análise de compatibilidade do jogo para a lista de DLLs faltando.",
                "Instale o Visual C++ 2015–2022 e o DirectX End-User Runtime.",
            ],
        ),
        0xC000_007B => (
            true,
            "Imagem inválida (0xC000007B)",
            "Uma DLL de 32 bits foi carregada num processo de 64 bits, ou o contrário.",
            &[
                "Reinstale os redistribuíveis Visual C++ x86 e x64.",
                "Remova DLLs copiadas manualmente para a pasta do jogo.",
            ],
        ),
        0xC000_001D => (
            true,
            "Instrução ilegal (0xC000001D)",
            "O executável usa instruções que o processador não oferece (normalmente AVX2).",
            &["Confira se o processador tem AVX2 na aba Início."],
        ),
        0xC000_0409 => (
            true,
            "Falha interna do jogo (0xC0000409)",
            "O jogo abortou por uma verificação interna (estouro de pilha ou abort).",
            &[
                "Atualize o driver de vídeo.",
                "Force a GPU dedicada no perfil.",
                "Reduza qualidade de texturas se a VRAM estiver no limite.",
            ],
        ),
        0xC000_0142 => (
            true,
            "Falha ao iniciar DLL (0xC0000142)",
            "Uma biblioteca falhou durante a inicialização.",
            &[
                "Reinicie o Windows.",
                "Desative antivírus de terceiros e overlays.",
            ],
        ),
        0xC000_0017 | 0xC000_012D => (
            true,
            "Memória insuficiente",
            "O Windows negou uma alocação de memória.",
            &[
                "Deixe o arquivo de paginação gerenciado pelo sistema.",
                "Feche outros programas.",
                "Reduza texturas e resolução.",
            ],
        ),
        0xC000_00FD => (
            true,
            "Estouro de pilha (0xC00000FD)",
            "O jogo esgotou a pilha de uma thread.",
            &[
                "Remova mods.",
                "Verifique a integridade dos arquivos do jogo.",
            ],
        ),
        0xE06D_7363 => (
            true,
            "Exceção C++ não tratada (0xE06D7363)",
            "O jogo lançou uma exceção que ninguém tratou.",
            &[
                "Veja o log do próprio jogo, se existir.",
                "Verifique a integridade dos arquivos do jogo.",
            ],
        ),
        0x887A_0005 | 0x887A_0006 | 0x887A_0007 | 0x887A_0020 => (
            true,
            "GPU removida ou travada (DXGI)",
            "O driver de vídeo reiniciou ou parou de responder durante o jogo.",
            &[
                "Atualize o driver de vídeo.",
                "Reduza texturas se a VRAM estiver no limite.",
                "Remova overclock e undervolt da GPU.",
                "Confira a temperatura da GPU.",
            ],
        ),
        0x8007_000E => (
            true,
            "Sem memória (E_OUTOFMEMORY)",
            "Faltou RAM ou VRAM.",
            &["Reduza texturas e resolução.", "Feche outros programas."],
        ),
        0x8000_0003 => (
            true,
            "Verificação interna do jogo (0x80000003)",
            "O jogo parou num ponto de verificação próprio. O endereço no relatório de falha da camada indica a causa.",
            &["Abra o Console: a análise compara o endereço com os casos documentados."],
        ),
        0xCFFF_FFFF => (
            true,
            "Encerrado por travamento (0xCFFFFFFF)",
            "O Windows fechou o processo depois que ele parou de responder.",
            &["Abra o Console para ver as últimas linhas antes do travamento."],
        ),
        1 => (
            true,
            "Encerrado com erro (código 1)",
            "O jogo terminou sozinho indicando erro genérico.",
            &[
                "Veja o log do próprio jogo, se existir.",
                "Confira os argumentos do perfil.",
            ],
        ),
        _ if unsigned >= 0xC000_0000 => (
            true,
            "Falha do processo",
            "O processo terminou com um código de erro do Windows.",
            &[
                "Atualize o driver de vídeo.",
                "Verifique a integridade dos arquivos do jogo.",
            ],
        ),
        _ => (
            false,
            "Encerrado com código diferente de zero",
            "Alguns jogos saem com código próprio mesmo sem erro.",
            &[],
        ),
    };

    let executable_name = executable
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let module = crashed
        .then(|| faulting_module(&executable_name, started_at))
        .flatten();
    let mut suggestions: Vec<String> = suggestions
        .iter()
        .map(|suggestion| suggestion.to_string())
        .collect();
    if let Some(hint) = module
        .as_deref()
        .and_then(|module| module_hint(module, &executable_name))
    {
        suggestions.insert(0, hint);
    }
    let runtime = runtime_hints(unsigned, &executable_name);
    let confidence = if !runtime.is_empty() {
        "alta"
    } else if title.starts_with("Falha do processo") || title.starts_with("Encerrado com código") {
        "baixa"
    } else {
        "média"
    };
    for (index, hint) in runtime.into_iter().enumerate() {
        suggestions.insert(index, hint.to_string());
    }

    ExitDiagnosis {
        code,
        code_hex: format!("0x{unsigned:08X}"),
        crashed: crashed || unsigned == 78,
        title: title.to_string(),
        detail: detail.to_string(),
        suggestions,
        faulting_module: module,
        confidence,
    }
}

/// Exit codes the compatibility runtimes document in their troubleshooting guides
/// (LarpCity docs/troubleshooting-and-crashes.md, VODKA and VODKA RDNA release notes).
pub fn runtime_hints(code: u32, executable_name: &str) -> Vec<&'static str> {
    let name = executable_name.to_ascii_lowercase();
    // Clancy: README "Troubleshooting" and docs/troubleshooting-and-crashes.md.
    if name == "clancy.exe" {
        return match code {
            0x887A_0005 => vec![
                "NVIDIA: na pasta do Clancy, clique com o botão direito em nvidia-shader-heap.cmd > Executar como administrador. Faça uma vez e repita depois de atualizar o driver.",
            ],
            0x8000_0003 => vec![
                "O relatório de falha do Clancy indica o endereço. Em +0x2279daa, deixe o orçamento de streaming automático e, em placas de 6 a 8 GB, use Series S e texturas um nível abaixo.",
            ],
            _ => Vec::new(),
        };
    }
    if !matches!(name.as_str(), "larp.exe" | "vodka.exe" | "minixs.exe") {
        return Vec::new();
    }
    match code {
        78 => vec![
            "O runtime recusou a GPU: faltam SV_Barycentrics, mesh shaders (SM 6.6) ou ray tracing DXR. Confira a compatibilidade em Builds e componentes.",
        ],
        0x887A_0005 => vec![
            "NVIDIA: aplique o heap de shaders com 'larp.exe nv-profile --mb 2048' (ou 1024 em placas de 8 a 10 GB) num PowerShell de administrador.",
            "Em placas de 8 GB use o perfil Series S e deixe o orçamento de streaming automático.",
        ],
        0xC000_0409 => vec![
            "Se o log citar 'WaterTarget: no host copy', o jogo abriu na GPU errada ou faltou VRAM: force a GPU dedicada e use Series S.",
        ],
        0x8000_0003 => vec![
            "Orçamento de streaming manual baixo demais pode encerrar o jogo: volte para automático no preset.",
        ],
        0x887A_0006 => vec![
            "VODKA RDNA: travamentos 0x887A0006 após 5 a 15 minutos foram corrigidos na 1.4.1-pre.1, segundo as notas do projeto.",
        ],
        0xC000_0005 => vec![
            "AMD RX 9000: se a falha estiver em amdxc64.dll durante a compilação de shaders, atualize o componente e limpe o cache.",
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_exit_codes() {
        let executable = Path::new("jogo.exe");
        assert!(!explain_exit(0, executable, 0).crashed);
        assert!(!explain_exit(0xC000013Au32 as i32 as i64, executable, 0).crashed);
        assert_eq!(
            explain_exit(-1073741515, executable, u64::MAX / 4).code_hex,
            "0xC0000135"
        );
    }

    #[test]
    fn inspects_own_executable() {
        let report = inspect_executable(&std::env::current_exe().unwrap());
        assert!(report.readable);
        assert_eq!(report.architecture, "x64");
        assert!(report
            .libraries
            .iter()
            .any(|library| library == "kernel32.dll"));
    }
}
