<div align="center">

<img src="docs/assets/github.webp" width="100%" alt="H-Unit Launcher" />

# H-Unit Launcher

**Launcher e otimizador de jogos para Windows.**<br />
**Game launcher and optimizer for Windows.**

[![Release](https://img.shields.io/github/v/release/lopesdevi/h-unit-launcher?label=release&color=7c6cff)](https://github.com/lopesdevi/h-unit-launcher/releases/latest)
[![CI](https://github.com/lopesdevi/h-unit-launcher/actions/workflows/ci.yml/badge.svg)](https://github.com/lopesdevi/h-unit-launcher/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-7c6cff)](LICENSE)
[![Discord](https://img.shields.io/badge/Discord-entrar-5865F2?logo=discord&logoColor=white)](https://discord.gg/MdR9PNvuzJ)

[Português](#português) | [English](#english)

[Relatório e limites da versão 0.3.0](docs/VALIDACAO.md) · [Release guide](docs/PUBLICACAO.md)

</div>

---

![Apresentação do H-Unit Launcher](docs/assets/apresentacao.webp)

## Português

**0.3.0 • Validação local para Windows x64**

- Em **Configurações**, escolha a tela inicial ou reduza as animações. Em **Saves**, selecione um jogo para gerenciar os arquivos de progresso.
- **PresentMon** é opcional. Escolha uma das duas versões verificadas em **Componentes**, baixe e ative para medir FPS, tempo entre apresentações e 1% low nos próximos jogos. Se a coleta falhar, o restante do monitor continua disponível.
- O catálogo embarcado inclui presets e ferramentas. Ainda não há saves públicos verificados. A atualização remota depende de uma publicação assinada.
- Em **Componentes**, importe executáveis locais confiáveis e confira o SHA-256 antes de alternar versões.
- Em **Presets gráficos**, selecione jogo e perfil. O adaptador DXVK usa limites de FPS, VSync e fila para D3D10/11. Requer DXVK já instalado. Use **Reverter** para retornar à configuração anterior.
- Na biblioteca, abra **Saves** para classificar e importar cópias de progresso. O launcher guarda uma cópia de segurança antes de restaurar.
- Para gerar o instalador local sem assinatura use `npm run build -- --config src-tauri/tauri.local.conf.json`.

As capturas anteriores documentam a versão 0.1.0. Consulte o [relatório](docs/VALIDACAO.md) para ver o que foi testado.

O H-Unit Launcher organiza os jogos que você já tem instalados, prepara o Windows para jogar e mostra o que está acontecendo com o seu PC enquanto o jogo roda. Você adiciona o executável, o launcher cuida do resto.

Ele **não baixa nem distribui jogos**, não contorna proteções e não envia seus arquivos para lugar nenhum.

### Recursos

| | |
|---|---|
| **Biblioteca** | Adicione qualquer `.exe`, escolha uma capa e inicie com um clique. |
| **Perfis de inicialização** | Argumentos, variáveis de ambiente, prioridade do processo, GPU usada, otimizações de tela cheia e DPI, por jogo. |
| **Detecção de hardware** | Placa de vídeo, VRAM, processador, RAM e tela, com consulta direta ao Direct3D 12 para mesh shaders e ray tracing. |
| **Compatibilidade** | Lê as bibliotecas que o executável importa, aponta DLLs e runtimes faltando e compara os requisitos do jogo com o seu PC. |
| **Otimização do Windows** | Plano de energia, Modo de Jogo, gravação em segundo plano, GPU dedicada e agendamento de GPU. Cada ajuste é aplicado só quando você pede e pode ser revertido. |
| **Backup de saves** | Backup manual ou automático ao fechar o jogo, restauração com cópia de segurança, exportação e importação em `.zip`. |
| **Monitor de desempenho** | CPU, GPU, RAM e VRAM ao vivo, com médias e picos de cada sessão. |
| **Diagnóstico** | Explica por que o jogo fechou e mostra o módulo onde a falha aconteceu. |
| **Assistente de IA** | Sugere uma configuração de partida a partir da ficha do seu hardware. Opcional. |
| **Atualização automática** | O cliente verifica a assinatura e a versão do pacote. O canal público ainda precisa de validação. |

<div align="center">
<img src="docs/screenshots/jogo.png" width="410" alt="Página do jogo" />
<img src="docs/screenshots/otimizacao.png" width="410" alt="Otimização do Windows" />
<img src="docs/screenshots/desempenho.png" width="410" alt="Monitor de desempenho" />
</div>

### Instalação

Após a publicação oficial, siga estas etapas.

1. Abra a página de [versões](https://github.com/lopesdevi/h-unit-launcher/releases/latest).
2. Baixe `H-Unit.Launcher_x.y.z_x64-setup.exe`.
3. Execute o instalador. Ele instala só para o seu usuário e não pede administrador.

Requisitos: Windows 10 ou 11 de 64 bits. O WebView2 já vem no Windows 11 e é instalado automaticamente no Windows 10.

> Este pacote local não tem assinatura Authenticode. Verifique a origem e compare os hashes antes de abrir qualquer arquivo.

### Como usar

1. Em **Biblioteca**, clique em **Adicionar jogo** e escolha o executável.
2. Na página do jogo, ajuste o perfil e aponte a pasta de saves em **Saves**.
3. Clique em **Jogar**. A barra inferior mostra o uso do sistema e do jogo.

Em **Otimização** você vê o que o launcher recomenda para o seu PC e aplica o que quiser. **Reverter tudo** devolve o Windows ao estado anterior.

### Assistente de IA e privacidade

O assistente é opcional e funciona sem internet usando regras locais. Quando o proxy está configurado, o launcher envia apenas:

- versão do esquema, presets, componentes e parâmetros aceitos pelo launcher,
- modelo, fabricante, família, memória, driver e recursos gráficos, incluindo virtualização e GPU híbrida,
- modelo, núcleos e suporte a AVX2 do processador,
- quantidade de RAM;
- resolução e taxa de atualização da tela;
- se o PC é notebook.

Nada de nome de usuário, arquivos, jogos ou texto digitado. A IA não conversa: ela recebe essa ficha em formato fixo e só pode responder com valores de uma lista fechada, que o launcher valida de novo antes de mostrar. A chave da API fica no servidor do proxy e nunca entra no executável.

Biblioteca, perfis, capas, backups e o registro dos ajustes ficam em `%LOCALAPPDATA%\gg.hunit.launcher`, no seu PC.

### Compilar a partir do código

Você precisa de [Rust](https://rustup.rs), [Node.js](https://nodejs.org) LTS e das [Build Tools do Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) com a carga de C++.

```bash
git clone https://github.com/lopesdevi/h-unit-launcher.git
cd h-unit-launcher
npm ci
npm run dev
```

Para gerar só o executável, sem instalador nem assinatura:

```bash
npx tauri build --no-bundle
```

Os testes do backend rodam com `cargo test` dentro de `src-tauri`.

### Publicar uma versão

O GitHub Actions prepara um rascunho para revisão. Consulte [Publicação](docs/PUBLICACAO.md) antes de enviar uma tag. Exemplo para 1.2.3

1. Sincronize a versão `1.2.3` nos manifestos e arquivos de lock do Cargo e do npm na raiz e faça o commit.
2. Crie e envie a tag:

```bash
git tag v1.2.3
git push origin v1.2.3
```

O workflow `Release` gera o instalador, a assinatura e o `latest.json` que alimenta a atualização automática.

Segredos e variáveis do repositório:

| Nome | Tipo | Para quê |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | segredo | Chave privada que assina as atualizações. Obrigatório. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | segredo | Senha da chave, se houver. |
| `HUNIT_PROXY_URL` | variável | Endereço do proxy da IA. Sem ela o assistente usa só as regras locais. |
| `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `ANTHROPIC_API_KEY` | segredos | Usados pelo workflow `Deploy AI proxy`. |

### Estrutura

```
src/          interface (HTML, CSS e JavaScript, sem etapa de build)
src-tauri/    backend em Rust (hardware, biblioteca, saves, monitor, diagnóstico)
proxy/        Cloudflare Worker que conversa com a API da Anthropic
.github/      workflows de CI, release e deploy do proxy
```

### Comunidade

Dúvidas, ideias e ajuda no [Discord](https://discord.gg/MdR9PNvuzJ). Problemas e sugestões também podem ir para as [issues](https://github.com/lopesdevi/h-unit-launcher/issues).

### Licença

[MIT](LICENSE).

---

## English

**0.3.0 • Local Windows x64 validation build**

Choose the startup page and reduce motion in **Configurações**. Open **Saves** to manage progress by game.

Optional frame tracking uses Intel PresentMon. Download and activate a verified version under **Componentes** before starting your next game. The bundled catalog includes tools and presets. No public save files are bundled. Hosting, Windows signing and live updates are pending.

Register trusted local executables in **Componentes**, verify hashes and switch versions. Use **Presets gráficos** for per-profile DXVK frame limits, sync and queue settings. This requires a working DXVK installation for D3D10/11. Open **Saves** to import local ZIP files or restore progress. The desktop interface is currently in Brazilian Portuguese.

Build the unsigned installer with `npm run build -- --config src-tauri/tauri.local.conf.json`. Earlier screenshots show version 0.1.0.

H-Unit Launcher keeps the games you already have installed in one place, gets Windows ready to play and shows what your PC is doing while the game runs. You add the executable; the launcher handles the rest.

It **does not download or distribute games**, does not bypass protections and does not send your files anywhere.

### Features

| | |
|---|---|
| **Library** | Add any `.exe`, pick a cover and start it with one click. |
| **Launch profiles** | Arguments, environment variables, process priority, GPU selection, fullscreen optimizations and DPI, per game. |
| **Hardware detection** | Graphics card, VRAM, processor, RAM and display, querying Direct3D 12 directly for mesh shaders and ray tracing. |
| **Compatibility** | Reads the libraries the executable imports, flags missing DLLs and runtimes, and compares the game's requirements with your PC. |
| **Windows optimization** | Power plan, Game Mode, background recording, dedicated GPU and GPU scheduling. Each tweak is applied only when you ask and can be reverted. |
| **Save backups** | Manual or automatic backup when the game closes, restore with a safety copy, `.zip` export and import. |
| **Performance monitor** | Live CPU, GPU, RAM and VRAM, with averages and peaks for every session. |
| **Diagnostics** | Explains why the game closed and shows the module where the fault happened. |
| **AI assistant** | Suggests a starting configuration from your hardware sheet. Optional. |
| **Automatic updates** | The client checks the package signature and version. The public channel still needs validation. |

> The interface is currently in Brazilian Portuguese.

### Install

Once an official release is available, follow these steps.

1. Open the [releases](https://github.com/lopesdevi/h-unit-launcher/releases/latest) page.
2. Download `H-Unit.Launcher_x.y.z_x64-setup.exe`.
3. Run the installer. It installs for your user only and does not ask for administrator rights.

Requirements: 64-bit Windows 10 or 11. WebView2 ships with Windows 11 and is installed automatically on Windows 10.

> Local builds are unsigned. Check provenance and hashes before opening files.

### Usage

1. In **Biblioteca** (Library), click **Adicionar jogo** and choose the executable.
2. On the game page, adjust the profile and point to the save folder under **Saves**.
3. Click **Jogar** (Play). The bottom bar shows system and game usage.

**Otimização** lists what the launcher recommends for your PC; apply what you want. **Reverter tudo** puts Windows back the way it was.

### AI assistant and privacy

The assistant is optional and works offline with local rules. When the proxy is configured, the launcher sends only:

- schema version, supported presets, components and parameters,
- graphics model, vendor, family, memory, driver and capabilities, including virtualization and hybrid graphics,
- processor model, core count and AVX2 support,
- amount of RAM;
- display resolution and refresh rate;
- whether the PC is a laptop.

No user name, files, games or typed text. The AI does not chat: it receives that sheet in a fixed format and can only answer with values from a closed list, which the launcher validates again before showing. The API key lives on the proxy server and never ships in the executable.

Library, profiles, covers, backups and the tweak log are stored in `%LOCALAPPDATA%\gg.hunit.launcher` on your PC.

### Build from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) LTS and the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the C++ workload.

```bash
git clone https://github.com/lopesdevi/h-unit-launcher.git
cd h-unit-launcher
npm ci
npm run dev
```

To produce just the executable, with no installer or signature:

```bash
npx tauri build --no-bundle
```

Backend tests run with `cargo test` inside `src-tauri`.

### Releasing

GitHub Actions prepares a draft release for review. See the [release guide](docs/PUBLICACAO.md) before pushing a tag. Example for 1.2.3

1. Set `1.2.3` in the Cargo and root npm manifests and lockfiles, then commit.
2. Create and push the tag:

```bash
git tag v1.2.3
git push origin v1.2.3
```

The `Release` workflow produces the installer, its signature and the `latest.json` that feeds the automatic updater.

Repository secrets and variables:

| Name | Kind | Purpose |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | secret | Private key that signs updates. Required. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | secret | Key password, if any. |
| `HUNIT_PROXY_URL` | variable | AI proxy address. Without it the assistant uses local rules only. |
| `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `ANTHROPIC_API_KEY` | secrets | Used by the `Deploy AI proxy` workflow. |

### Layout

```
src/          interface (HTML, CSS and JavaScript, no build step)
src-tauri/    Rust backend (hardware, library, saves, monitor, diagnostics)
proxy/        Cloudflare Worker that talks to the Anthropic API
.github/      CI, release and proxy deployment workflows
```

### Community

Questions, ideas and help on [Discord](https://discord.gg/MdR9PNvuzJ). Bugs and suggestions are also welcome in the [issues](https://github.com/lopesdevi/h-unit-launcher/issues).

### License

[MIT](LICENSE).
