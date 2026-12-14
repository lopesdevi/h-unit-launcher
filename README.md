<div align="center">

<img src="docs/assets/github.webp" width="100%" alt="H-Unit Launcher" />

# H-Unit Launcher

**Launcher, gerenciador de camadas de compatibilidade e otimizador para Windows.**<br />
**Launcher, compatibility-layer manager and optimizer for Windows.**

[![Release](https://img.shields.io/github/v/release/lopesdevi/h-unit-launcher?label=release&color=7c6cff)](https://github.com/lopesdevi/h-unit-launcher/releases/latest)
[![CI](https://github.com/lopesdevi/h-unit-launcher/actions/workflows/ci.yml/badge.svg)](https://github.com/lopesdevi/h-unit-launcher/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-7c6cff)](LICENSE)
[![Discord](https://img.shields.io/badge/Discord-entrar-5865F2?logo=discord&logoColor=white)](https://discord.gg/MdR9PNvuzJ)

[Português](#português) | [English](#english)

[Validação 0.4.0](docs/VALIDACAO.md) · [Segurança](docs/SEGURANCA.md) · [Assinatura digital](docs/ASSINATURA.md) · [Publicação](docs/PUBLICACAO.md) · [Pesquisa das camadas](docs/research/compat-layers.md)

</div>

---

## Português

**0.4.0 • validação local, Windows x64**

O H-Unit Launcher organiza os jogos que você já tem e instala camadas de compatibilidade autorizadas direto das páginas de release dos autores. Ele detecta o que a sua GPU realmente suporta, recomenda componente e preset e aplica só as configurações que cada projeto documenta. Também guarda os seus saves e mostra o que o PC está fazendo durante o jogo.

Ele **não baixa nem distribui jogos**, não contorna proteções e não envia seus arquivos para lugar nenhum. Você fornece a sua própria cópia do jogo.

### Recursos

| | |
|---|---|
| **Builds e componentes** | VODKA, VODKA RDNA, LarpCity (NVIDIA, AMD e Arc), Larp AMD e MiniXS, todos GPL-3.0-or-later e baixados do GitHub Releases dos autores. Antes de extrair, o SHA-256 é conferido com o catálogo. Instala versões lado a lado, com ativação, rollback, verificação de integridade, importação de arquivo local e histórico. |
| **Dependências** | Agility SDK 1.620.2, FSR 2.4.0, DLSS 310.9.16, XeSS 3.0.2 e SDL3, das mesmas origens e hashes fixados pelo VODKA. |
| **Compatibilidade** | Mede no runtime D3D12 o nível de recursos, Shader Model, binding tier, enhanced barriers, waves de 32, mesh shaders, DXR e x86-64-v3. Também identifica máquina virtual e nuvem. A decisão não usa o nome comercial da GPU. |
| **Configurações gráficas** | Grava só as chaves documentadas de cada camada no `settings.ini`. Antes guarda cópia do arquivo, depois confere o que foi gravado, e permite restaurar. Os perfis são por jogo, e dados e cache ficam isolados por componente. |
| **Presets** | Ultra Performance a Cloud Gaming, mais perfis de memória de 4 a 64 GB baseados nas tabelas dos próprios projetos. |
| **Análise por IA** | Claude Haiku 5.5 escolhe só entre os identificadores que o launcher envia. A resposta é validada duas vezes. Sem a IA, valem as regras locais determinísticas. |
| **Saves** | Categorias de progresso, backup antes de restaurar, importação de saves existentes, exportação, checksum, compatibilidade por versão e proteção contra caminhos inseguros em ZIP. |
| **Otimização** | Plano de energia, Modo de Jogo, gravação em segundo plano, GPU dedicada e HAGS. Cada ajuste mostra estado atual, alteração, benefício e efeitos colaterais, e é reversível. |
| **Desempenho e diagnóstico** | CPU, GPU, RAM, VRAM, clock efetivo da CPU e sensores NVIDIA. FPS e 1% low vêm do PresentMon. O diagnóstico interpreta códigos de saída documentados pelas camadas e exporta um relatório sem dados pessoais. |

### Instalação

Depois da publicação oficial:

1. Abra a página de [versões](https://github.com/lopesdevi/h-unit-launcher/releases/latest).
2. Baixe `H-Unit.Launcher_x.y.z_x64-setup.exe` (instalador) ou `H-Unit.Launcher.exe` (portátil).
3. Compare o SHA-256 com `SHA256SUMS.txt` e execute. O instalador é por usuário e não pede administrador.

Requisitos: Windows 10 ou 11 de 64 bits e WebView2 (já incluso no Windows 11; o instalador baixa no Windows 10).

> A versão 0.4.0 local não tem Authenticode. Veja [Assinatura digital](docs/ASSINATURA.md).

### Fluxo de uso

1. Em **Biblioteca**, adicione o executável do jogo que você já tem (por exemplo `game_scarlett_master.exe`).
2. Em **Builds e componentes**, veja a compatibilidade medida e instale o componente recomendado.
3. Em **Configurações gráficas**, escolha o componente do jogo e aplique a recomendação ou um preset.
4. Opcional: rode a **Análise por IA**, importe saves existentes e aplique ajustes em **Otimização**.
5. Clique em **Jogar**. O monitor registra a sessão, e o **Diagnóstico** explica um eventual fechamento.

### Privacidade da IA

A análise roda só com o seu consentimento. A mensagem enviada tem fabricante, família e capacidades medidas da GPU, além de VRAM, driver, núcleos e AVX2 da CPU, RAM, tela, tipo de máquina e a lista de componentes e presets permitidos. O proxy troca os nomes de GPU e CPU por códigos fixos antes da consulta ao modelo. Nomes de usuário, caminhos, jogos e arquivos nunca são enviados. A chave da Anthropic fica só no proxy.

### Compilar

Requisitos: [Rust](https://rustup.rs), [Node.js](https://nodejs.org) LTS e [Build Tools do Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) com C++.

```bash
npm ci
npm run dev
```

Instalador local sem assinatura do atualizador:

```bash
npm run build -- --config src-tauri/tauri.local.conf.json
```

Testes: `cargo test --manifest-path src-tauri/Cargo.toml`, `node --test scripts/ui.test.mjs proxy/test.mjs`, `node scripts/catalog.mjs` e `node scripts/proxy-contract.mjs`. Veja a lista completa em [Validação](docs/VALIDACAO.md).

### Estrutura

```
src/            interface (HTML, CSS e JavaScript, sem etapa de build)
src-tauri/      backend em Rust: hardware, componentes, adaptadores, presets, saves, monitor
catalog/        catálogo assinado (componentes, dependências, presets) e fontes de sincronização
proxy/          Cloudflare Worker que conversa com a API da Anthropic
scripts/        catálogo, assinatura, empacotamento e testes
.github/        CI, release, deploy do proxy e publicação do catálogo
```

### Licença

[MIT](LICENSE). Os componentes gerenciados mantêm as próprias licenças (GPL-3.0-or-later). As dependências de fornecedores (Microsoft, AMD, NVIDIA, Intel e SDL) são baixadas das origens oficiais com os arquivos de licença junto.

---

## English

**0.4.0 • local validation build, Windows x64**

H-Unit Launcher keeps the games you already own in one place and installs authorized compatibility layers straight from their authors' release pages. It measures what your GPU really supports, recommends a component and preset, and applies only the settings each project documents. It also backs up your saves and shows what your PC is doing while you play.

It **does not download or distribute games**, does not bypass protections and does not upload your files. You supply your own copy of the game.

### Features

- **Builds and components:** VODKA, VODKA RDNA, LarpCity (NVIDIA, AMD and Arc), Larp AMD and MiniXS, all GPL-3.0-or-later, fetched from the authors' GitHub Releases with SHA-256 checks. Versions sit side by side with rollback, integrity checks, local import and history.
- **Dependencies:** Agility SDK, FSR, DLSS, XeSS and SDL3, pinned to the same sources and hashes VODKA uses.
- **Compatibility:** Direct3D 12 feature level, Shader Model, binding tier, enhanced barriers, wave32, mesh shaders, DXR and x86-64-v3, all measured by the D3D12 runtime instead of guessed from the GPU name.
- **Graphics settings:** only documented `settings.ini` keys are written, with a backup, read-back verification and restore. Profiles are per game, and data and cache are isolated per component.
- **Presets:** Ultra Performance to Cloud Gaming, plus memory profiles from 4 to 64 GB based on the projects' own tables.
- **AI analysis:** Claude Haiku 5.5 picks only from identifiers the launcher sends, and the answer is validated twice. Deterministic local rules apply when the AI is unavailable.
- **Saves, optimization, performance and diagnostics:** all reversible or read-only, with explanations.

Build with `npm ci` and `npm run build -- --config src-tauri/tauri.local.conf.json`. The interface ships in Brazilian Portuguese and English; set the language under **Configurações → Idioma**. The English translation covers navigation and the main screens. See [Validation](docs/VALIDACAO.md), [Security](docs/SEGURANCA.md) and [Code signing](docs/ASSINATURA.md).

License: [MIT](LICENSE). Managed components keep their own licenses.
