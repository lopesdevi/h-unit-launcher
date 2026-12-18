<div align="center">

<img src="docs/assets/github.webp" width="100%" alt="H-Unit Launcher: Windows desktop launcher for D3D12 Xbox Series compatibility layers" />

# H-Unit Launcher

### Windows desktop launcher and runtime manager for Xbox Series / GDK D3D12 compatibility layers

Install, verify, configure and switch **VODKA, VODKA RDNA, Victory Bogdy, LarpCity, Clancy, Sixmoon and OldWolf** from one place.<br />
Measured GPU compatibility · signed catalog · per-game graphics presets · DLSS / FSR / XeSS · low VRAM profiles · save backups.

[![Latest release](https://img.shields.io/github/v/release/lopesdevi/h-unit-launcher?include_prereleases&label=release&color=7b6cf6)](https://github.com/lopesdevi/h-unit-launcher/releases)
[![Downloads](https://img.shields.io/github/downloads/lopesdevi/h-unit-launcher/total?label=downloads&color=7b6cf6)](https://github.com/lopesdevi/h-unit-launcher/releases)
[![CI](https://github.com/lopesdevi/h-unit-launcher/actions/workflows/ci.yml/badge.svg)](https://github.com/lopesdevi/h-unit-launcher/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-7b6cf6)](LICENSE)
[![Platform: Windows 10/11 x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-2b3038)](#requirements)
[![Discord](https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/MdR9PNvuzJ)

**English** · [Português](#português)

</div>

> [!IMPORTANT]
> **No game files. No component code.** H-Unit Launcher contains no game files, game code, game assets, saves or proprietary SDK binaries, and it does not bundle the compatibility layers it manages. Each layer is downloaded from its listed upstream release and checked against the signed catalog's SHA-256 before anything is extracted. Vendor runtimes (Agility SDK, FidelityFX, DLSS, XeSS, SDL3) come from their official sources, with their license files. **You supply your own copy of the game.** This project is not affiliated with or endorsed by the game's developer or publisher, or by Microsoft, NVIDIA, AMD or Intel.

---

## Contents

- [What it does](#what-it-does)
- [Quick start](#quick-start)
- [Requirements](#requirements)
- [Supported compatibility layers](#supported-compatibility-layers)
- [Memory profiles: Series S vs Series X](#memory-profiles-series-s-vs-series-x)
- [Troubleshooting: exit codes](#troubleshooting-exit-codes)
- [AI analysis and privacy](#ai-analysis-and-privacy)
- [Security model](#security-model)
- [Build from source](#build-from-source)
- [Roadmap](#roadmap)
- [Credits and upstream attribution](#credits-and-upstream-attribution)
- [Português](#português)

## What it does

| | |
|---|---|
| **First steps** | Three steps for players with no experience: the layer recommended for the measured hardware, the game build folder (the executable is found through `MicrosoftGame.config`) and **Apply and play**, which binds the layer and applies the recommended configuration. |
| **Console** | Everything a layer prints while the game runs, live, filtered by errors and warnings and searchable, one log file per session. When the game closes, the layer's `crashes.log` and its output are matched against the cases the projects document: what happened, the cause and how to fix it, with the log lines behind it. **Copy report** leaves the Windows user name out. |
| **Automatic updates** | The launcher installs its new signed version on start. Every active layer checks the newest stable release on start and every 6 hours (using a prerelease only when no stable release is listed), verifies SHA-256 and keeps the previous version for rollback. Both can be turned off. |
| **Runtime manager** | One-click install of Xbox Series to Windows D3D12 compatibility layers from their listed upstream releases. Versions sit side by side, with activate, rollback, per-file SHA-256 integrity checks, local file import and a change history. |
| **Measured compatibility** | Reads Direct3D 12 feature level, Shader Model, Resource Binding Tier, enhanced barriers, wave32 lanes, mesh shaders, DXR tier and x86-64-v3 / AVX2 from the D3D12 runtime, never from the GPU's marketing name. Detects virtual machines, cloud instances and hybrid laptops. |
| **Graphics presets** | Ultra Performance, Performance, Balanced, Quality, Ultra Quality, Low VRAM, Low RAM, Low Latency and Cloud Gaming, plus memory profiles for **4 GB to 64 GB of VRAM**. |
| **Every setting, per game** | Series S or Series X, streaming budget, resolution, window mode, HDR, upscaler, mode and sharpening, frame rate, frame generation up to 6x, Reflex and AMD Anti-Lag, texture and quality settings, ray-traced shadows, BVH and Ray Reconstruction, motion blur and depth of field. Only the `settings.ini` keys each project documents are written, with exact per-layer values; **Game default** hands a setting back to the game's menu. Backup first, read-back check after, one-click restore. |
| **Upscaling and frame generation** | DLSS on GeForce RTX, FSR and XeSS where supported; DLSS Frame Generation and FSR Frame Generation only where the layer and the GPU allow it. |
| **Isolated data** | Each layer gets its own `LARP_DATA_DIR` and `LARP_CACHE_DIR`, so runtimes never overwrite each other's saves, settings or shader caches. |
| **Save library** | Progress categories, backup before every restore, import of saves found in known runtime folders (`saves` and `storage` together), ZIP export with path-traversal protection. |
| **Mods** | Browse eight PortWatch project references, search by name or author, and save up to 50 GitHub project links locally. H-Unit does not download or inject third-party code. |
| **Windows optimization** | Power plan, Game Mode, background recording, dedicated GPU and hardware-accelerated GPU scheduling. Each tweak shows current state, change, benefit and side effects, and can be reverted. |
| **Performance and diagnostics** | CPU, GPU, RAM, VRAM and effective CPU clock. NVIDIA sensors through `nvidia-smi`. FPS, frametime and 1% low through Intel PresentMon. Runtime exit codes explained with a confidence level, and a technical report without personal data. |

## Quick start

1. **Download** `H-Unit.Launcher_x.y.z_x64-setup.exe` (installer) or `H-Unit.Launcher.exe` (portable) from [Releases](https://github.com/lopesdevi/h-unit-launcher/releases) and compare its hash with `SHA256SUMS.txt`.
2. **First steps** opens on the first start: install the layer recommended for your PC (required runtimes such as the Agility SDK come with it), point to your own copy's build folder and press **Apply and play**.
3. **Adjust anything** later in **Graphics settings**. Updates of the launcher and of the layers arrive on their own.

## Requirements

- Windows 10 or 11, 64-bit, with Microsoft Edge WebView2 (preinstalled on Windows 11; the installer adds it on Windows 10).
- A Direct3D 12 GPU that meets the chosen layer's requirements. The launcher checks them for you. Most layers need Shader Model 6.6, mesh shaders and DXR; VODKA also needs enhanced barriers, Resource Binding Tier 3, 32-lane waves and an x86-64-v3 CPU.
- Your own copy of the game.

## Supported compatibility layers

| Layer | Upstream | NVIDIA | AMD | Intel Arc | Package | Notes |
|---|---|---|---|---|---|---|
| **VODKA** | [skuza-oss/vodka](https://github.com/skuza-oss/vodka) | Tested | Experimental (RDNA 2+) | Unverified | ZIP + Agility SDK | DLSS, FSR, XeSS; frame generation up to 4x |
| **VODKA RDNA** | [VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna) | — | Experimental (tested on RX 7900 XTX) | — | ZIP + Agility SDK + replacement shaders | Radeon-focused VODKA fork; H-Unit verifies and repairs the official shader pack; use FSR |
| **Victory Bogdy AMD** | [victory-bogdy/victory-bogdy](https://git.victorybogdy.com/victory-bogdy/victory-bogdy) | Unsupported | Experimental | Unsupported | Verified split ZIP + PowerShell 7 | Downloads a verified portable PowerShell copy if missing; no system install or admin rights. Requires AVX2/BMI2/FMA. No FPS gain is claimed; external BCPack tables are not included |
| **LarpCity (NVIDIA)** | [larpcity/larp](https://git.larpcity.xyz/larpcity/larp) | Tested | Unsupported | Unsupported | FULL ZIP | Agility SDK, DLSS and FSR included; frame generation up to 6x |
| **LarpCity (AMD)** | [larpcity/larp](https://git.larpcity.xyz/larpcity/larp) | Unsupported | Experimental | Unsupported | FULL ZIP | Separate AMD channel |
| **LarpCity (Intel Arc)** | [larpcity/larp](https://git.larpcity.xyz/larpcity/larp) | Unsupported | Unsupported | Experimental (B-series) | FULL ZIP | Separate Intel Arc channel |
| **Clancy** | [ka1qux/clancy-larp](https://github.com/ka1qux/clancy-larp) | Supported (run `nvidia-shader-heap.cmd` once as administrator) | Tested (RX 7800 XT) | Supported (Arc) | ZIP + Agility SDK | Based on the `larp-amd` codebase; picture at the screen size, FSR 3.1/4, DLSS, MVFG frame generation up to 6x; DirectX 12 Ultimate and 8 GB VRAM or more |
| **Sixmoon 5** | [SrMoon/sixmoon](https://git.sixmoon.org/SrMoon/sixmoon) | Experimental | Experimental | Unverified | Portable ZIP | Prepares pipelines before launch |
| **Sixmoon Classic** | [srmooon/sixmoon](https://github.com/srmooon/sixmoon) | Experimental | Experimental | Unverified | ZIP | Legacy 1.x channel |
| **OldWolf RX 580** | [bymsec/victory-rx580](https://github.com/bymsec/victory-rx580) | Unverified | Tested (RX 580 8 GB) | Unverified | ZIP | Launcher selects only `simo/victory.exe` from the archive |

Support levels repeat each project's own documentation. The launcher's compatibility check combines them with what your GPU reports.

## Memory profiles: Series S vs Series X

| VRAM | Console profile | Stream budget | Source |
|---|---|---|---|
| 4 GB | Series S, textures 2 levels down | automatic | Below every documented minimum; may not start |
| 6 GB | Series S, textures 2 levels down | automatic (LarpCity floor: 2400 MB) | LarpCity, VODKA |
| 8 GB | Series S | automatic (≈2400–2730 MB) | LarpCity, VODKA |
| 10 GB | Series S | 2500 MB (marked unverified upstream) | LarpCity |
| 12 GB | Series S, or Series X with a 3000 MB budget | automatic / 3000 MB | LarpCity |
| 16–32 GB | Series X | default | LarpCity |
| 48–64 GB+ | Series X | default | Above the upstream tables; same values as 32 GB |

## Troubleshooting: exit codes

| Exit code | Hex | What it means | What to do |
|---|---|---|---|
| `78` | `0x0000004E` | The runtime rejected the GPU: no `SV_Barycentrics`, mesh shaders (SM 6.6) or DXR | Check **Builds and components → Compatibility**; RX 5000, Vega and GTX 10 are unsupported |
| `-2005270523` | `0x887A0005` | GPU device removed right after the loading screen (NVIDIA) | From an administrator PowerShell, run `larp.exe nv-profile --mb 2048` (`--mb 1024` on 8–10 GB cards); use Series S and an automatic stream budget on 8 GB |
| `-1073740791` | `0xC0000409` | `WaterTarget: no host copy` in the log: wrong GPU or out of VRAM | Force the dedicated GPU (profile → GPU) and use Series S |
| `-1073741819` | `0xC0000005` | AMD RX 9000: fault in `amdxc64.dll` while compiling shaders | Update the runtime and clear its cache |
| `-2147483645` | `0x80000003` | Manual stream budget set too low | Set the stream budget back to automatic |
| `-2005270522` | `0x887A0006` | VODKA RDNA hang after 5–15 minutes | Fixed in VODKA RDNA 1.4.1-pre.1, according to its release notes |

**Console** shows the same explanations after a crash, with the matching lines of the log and of the layer's `crashes.log`. For `0x80000003`, the crash address is compared with the addresses LarpCity's and Clancy's troubleshooting guides document (missing `ttdb_graphics.ttpf`, unmounted `.rpf` packages, streaming deadlock at `+0x2279daa` and others); for the missing-file cases the game folder is checked on the spot. **Diagnostics** keeps the exit code explanation, with the faulting module when Windows recorded it.

## AI analysis and privacy

An optional analysis with **Claude Haiku 5.5** picks a runtime, a preset and settings, but only from identifiers the launcher sends. The answer is validated by the proxy and again by the launcher, then clamped to the measured hardware. The request contains only GPU vendor, family and measured capabilities, VRAM, driver, CPU cores and AVX2, RAM, display and machine type. The proxy replaces device names with fixed codes before the model sees them. User names, paths, game names and files are never sent. The Anthropic API key lives only in the Cloudflare Worker. Each installation gets its own token after a proof-of-work challenge, with per-token, per-IP and global daily limits. Without the proxy, deterministic local rules give the recommendation.

## Security model

- **Signed catalog** (Ed25519) lists every authorized source, release, SHA-256, size, file count and unpacked size. It is checked against the GitHub API and the real ZIP central directory in CI.
- **Downloads** go only to allow-listed GitHub/Gitea release hosts, nuget.org and commit-pinned GitHub raw files. Size is exact and SHA-256 is checked while streaming; a mismatch deletes the file.
- **Extraction** rejects links, `..`, reserved Windows names and alternate data streams, enforces limits, and stages into a temporary folder before an atomic rename.
- **Nothing downloaded runs at install time.** The runtime's executable hash is checked again before every launch.
- **Release pipeline** signs with Authenticode inside the Tauri bundler, then signs the updater package over the final installer and creates a draft for human review.
- **AI analysis runs once per PC**: the proxy keeps the first answer for a hardware-bound device ID and returns it again instead of calling the model, even after a reinstall.

## Build from source

Requirements: [Rust](https://rustup.rs) stable, [Node.js](https://nodejs.org) LTS, and [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the C++ workload and Windows SDK.

```powershell
git clone https://github.com/lopesdevi/h-unit-launcher.git
cd h-unit-launcher
npm ci
npm run dev                                                 # development window
npm run build -- --config src-tauri/tauri.local.conf.json   # installer without updater signing
```

Tests:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
node --test scripts/ui.test.mjs proxy/test.mjs
node scripts/catalog.mjs --check-downloads
node scripts/proxy-contract.mjs
```

Refresh the runtime catalog from upstream releases with `node scripts/catalog-sync.mjs --write`. The `Catalog` workflow does the same every 6 hours and publishes the signed result.

| Path | Contents |
|---|---|
| `src/` | Interface (HTML, CSS, JavaScript; no build step) |
| `src-tauri/` | Rust backend: hardware probe, components, adapters, presets, saves, monitor |
| `catalog/` | Signed runtime catalog and sync sources |
| `proxy/` | Cloudflare Worker for the AI analysis |
| `scripts/` | Catalog, signing, packaging and test tools |
| `docs/` | Images used by this README |

## Roadmap

- Save import inside First steps.
- Keyed locale files (pt-BR, en, es) with automatic system-language detection.

## Credits and upstream attribution

H-Unit Launcher only manages these projects; every credit belongs to their authors.

- **VODKA** by skuza: [skuza-oss/vodka](https://github.com/skuza-oss/vodka), GPL-3.0-or-later
- **VODKA RDNA** by VGLALALA: [VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna), GPL-3.0-or-later
- **Victory Bogdy** by Victory Bogdy: [victory-bogdy/victory-bogdy](https://git.victorybogdy.com/victory-bogdy/victory-bogdy), GPL-3.0-or-later. The launcher checks the upstream engine catalog, verifies every split part and the assembled ZIP, then starts the official `PLAY_AMD.ps1`. If PowerShell 7 is missing, H-Unit downloads its verified portable ZIP into the port folder; this needs no administrator rights and does not modify the Windows installation. The package does not include game files or external BCPack tables; configure an existing table with `VICTORY_BCPACK_TABLES` in the profile environment if needed.
- **LarpCity**: [larpcity/larp](https://git.larpcity.xyz/larpcity/larp), GPL-3.0-or-later; based on VIctory and CNF's original `larp`
- **Sixmoon 5** by SrMoon: [SrMoon/sixmoon](https://git.sixmoon.org/SrMoon/sixmoon), GPL-3.0-or-later
- **Sixmoon Classic** by srmooon: [srmooon/sixmoon](https://github.com/srmooon/sixmoon), GPL-3.0-or-later
- **VIctory RX 580 · OldWolf** by bymsec: [bymsec/victory-rx580](https://github.com/bymsec/victory-rx580), GPL-3.0-or-later
- **Clancy** by ka1qux: [ka1qux/clancy-larp](https://github.com/ka1qux/clancy-larp), GPL-3.0-or-later; origins in its NOTICE
- **Vendor runtimes**, downloaded from official sources with their licenses: Microsoft Direct3D 12 Agility SDK, AMD FidelityFX SDK, NVIDIA DLSS, Intel XeSS, SDL3
- **Tools**: [Intel PresentMon](https://github.com/GameTechDev/PresentMon) (MIT), [Tauri](https://tauri.app), [Anthropic Claude](https://www.anthropic.com)

The launcher itself is released under the [MIT License](LICENSE). It does not include code from the projects above.

---

## Português

O catálogo v13 acompanha releases públicos do GitHub, dos forges do LarpCity e do Sixmoon 5 e o catálogo de engines do Victory Bogdy. A aba **Mods** reúne projetos comunitários do PortWatch e permite guardar referências GitHub; instalações continuam manuais. O VIctory-Turing usa um executável local compilado pelo usuário. A [validação 0.6.4](docs/VALIDACAO-0.6.4.md) lista as fontes e limites.

**Launcher para Windows que instala, verifica e configura camadas de compatibilidade D3D12 de títulos Xbox Series / GDK:** VODKA, VODKA RDNA, Victory Bogdy AMD, LarpCity NVIDIA/AMD/Arc, Clancy, Sixmoon 5, Sixmoon Classic e OldWolf RX 580.

> **Sem arquivos do jogo e sem código dos componentes.** Cada camada é baixada da página de release do próprio autor e conferida por SHA-256 antes de extrair. Você fornece a sua própria cópia do jogo.

**Início rápido**

1. Baixe o instalador ou o portátil em [Releases](https://github.com/lopesdevi/h-unit-launcher/releases) e confira o hash em `SHA256SUMS.txt`.
2. Na primeira abertura, **Primeiros passos** mostra a camada recomendada para o seu PC: instale, aponte a pasta da build da sua cópia e clique em **Aplicar e jogar**.
3. Depois, ajuste tudo em **Configurações gráficas**: Series S ou X, orçamento de streaming, HDR, upscaling, Frame Generation, texturas, sombras com ray tracing e mais. O launcher e as camadas se atualizam sozinhos.

As tabelas de [camadas suportadas](#supported-compatibility-layers), [perfis de memória](#memory-profiles-series-s-vs-series-x) e [códigos de saída](#troubleshooting-exit-codes) acima valem para as duas línguas. A interface do launcher está disponível em português do Brasil e em inglês.
