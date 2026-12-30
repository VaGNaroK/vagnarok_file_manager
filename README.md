<div align="center">
  <img src="assets/icons/dev.vagnarok.FileManager.svg" alt="Vagnarok File Manager" width="96" height="96" />

  <h1>Vagnarok File Manager</h1>

  <p>
    <strong>Gerenciador de arquivos desktop nativo de alta performance para Linux e Windows</strong><br />
    Escrito 100% em Rust com <code>iced</code> 0.14 + <code>wgpu</code> — sem WebView, Electron, Tauri ou bindings C/C++.
  </p>

  <p>
    <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/versão-v0.2.0--beta.6-blue?style=flat-square" alt="Versão v0.2.0-beta.6" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/licença-GPL--3.0--or--later-green?style=flat-square" alt="Licença GPL-3.0-or-later" /></a>
    <img src="https://img.shields.io/badge/rust-1.92%2B%20(edition%202024)-orange?style=flat-square" alt="Rust 1.92+" />
    <img src="https://img.shields.io/badge/plataformas-Linux%20%7C%20Windows-lightgrey?style=flat-square" alt="Linux e Windows" />
  </p>

  <p>
    <img src="assets/screenshots/screenhome.png" alt="Vagnarok File Manager — Tela Principal (Aether Light)" width="880" />
  </p>
</div>

---

## Visão Geral

O **Vagnarok File Manager** (`dev.vagnarok.FileManager`) combina interface reativa acelerada por GPU (`wgpu` via Vulkan/DirectX 12) e drivers nativos de sistema de arquivos para manter a thread de UI sempre livre, mesmo em diretórios com dezenas de milhares de itens.

* **Estágio atual**: `v0.2.0-beta.6` (**Beta** — feature-complete com suporte nativo a Linux Wayland/X11 e Windows, nova aba virtual **Rede & P2P (`p2p://`) via QUIC (`rust-libp2p` + `mDNS` + `SPAKE2`)** para compartilhamento direto LAN e Internet com sessões bidirecionais, QuickLook flutuante/redimensionável/minimizável para o rodapé com edição de textos, zoom + mãozinha 2D + carrossel em imagens, Mini Player de áudio e vídeo sincronizado e leitor de PDF, banner/pill de progresso ao vivo para exclusões (`Delete`/`Shift+Delete`), auto-seleção e scroll até itens copiados/movidos, **Editor Visual de Layout da GUI**, ícones até `260px` na Tabela de Detalhes, aba **Aparência**, detecção nativa de arquivos em uso, cofres `.vault` com backup `.vgnkey` e Telegram Drive).
* **Requisitos de GPU**: exige placa gráfica com suporte a **Vulkan** (Linux/Windows) ou **DirectX 12** (Windows). **Hardware legado sem suporte a Vulkan/DX12** (ex.: Intel HD Graphics 2000/3000 e GPUs equivalentes da geração D3D10/OpenGL 3.x) **não é suportado no momento**, pois drivers legados e o modo de software (`tiny-skia`) apresentam artefatos visuais em sombras, transparências e overlays.
* **Temas e Personalização**: **Aether Light** (Claro), **Silver Mist** (Cinza Claro) e **Obsidian Flow** (Escuro — com estilos *Obsidian*, *Meia-Noite* e *OLED*), **10 cores de destaque** WCAG AA, matiz de fundo, imagem de plano de fundo no canvas, fonte, escala vetorial (`90%`–`130%`) e densidade da lista, além de sincronização automática com o tema do sistema operacional.
* **Arquitetura estrita**: toda leitura de disco, geração de miniaturas, cálculo de hash, busca profunda e telemetria Git roda em workers assíncronos canceláveis (`tokio` + `rayon`).

---

## Principais Funcionalidades

### Navegação, Visualizações, Cofres Criptografados e Arquivos Compactados
* **Múltiplas abas, Restauração de Sessão e Modo Dividido (`Dual-Pane Split View`, `F3`)**: troca de abas com a roda do mouse, inicialização configurável (Home, última pasta visitada ou **restauração completa de todas as abas e Dual Pane da sessão anterior**), histórico voltar/avançar, breadcrumbs confortáveis, edição direta de caminho (`Ctrl+L`), dois painéis independentes com fechamento de qualquer painel e drag & drop interno entre painéis.
* **Cofres Criptografados Integrados (100% Rust)**: pastas `.vault` protegidas por senha (**Argon2id** + **XChaCha20-Poly1305** em chunks de 64 KiB com blobs ofuscados e limpeza de chaves em RAM), autenticação direto no canvas, auto-bloqueio (`5 min`, `15 min`, `Ao fechar`), atalho global **`Ctrl+Shift+L`**, conversão de pastas existentes (**Criptografar em Cofre...**), progresso em streaming, exclusão explícita permanente sem vazamento para a Lixeira do SO, ocultação total de metadados nas Propriedades e no Inspetor quando bloqueado, zero vazamento em caches `redb`/histórico e compatibilidade com sandbox Flatpak e `.deb`/Windows.
* **Vagnarok Rede & P2P (`p2p://`, 100% Rust via QUIC / `rust-libp2p`)**: aba virtual dedicada na seção **Nuvem & Rede** (ao lado do Telegram Drive) para compartilhamento direto **Linux ↔ Windows** tanto na **rede local (LAN)** — com descoberta automática `mDNS` e envio em 1 clique — quanto pela **Internet** via **código curto + QR Code** com autenticação **PAKE (`spake2`) sobre QUIC TLS 1.3**, `AutoNAT`, `DCUtR` Hole Punching, fallback `Circuit Relay v2` E2EE, integridade `BLAKE3`, gravação atômica `.part`, **sessões bidirecionais contínuas**, Drag & Drop direto na barra lateral/aba/Dual-Pane (`F3`), pill de status no rodapé e binário opcional `fm-p2p-relay` para hospedagem própria.
* **Vagnarok Telegram Drive (`telegram://`, 100% Rust puro)**: armazenamento em nuvem ilimitado direto no canal privado `Vagnarok Drive` via MTProto 2.0 nativo (`grammers` 0.12), com login por **QR Code** ou **Telefone + 2FA**, **criptografia cliente Zero-Knowledge E2EE (`VGE1`: Argon2id + XChaCha20-Poly1305)**, **Backups automáticos de pastas locais** com watcher `notify` e retenção de 5 versões, deduplicação `SHA-256` (0 bytes reenviados), upload multi-segmento (>1,9 GiB / >3,8 GiB Premium) com checkpoints resumíveis, downloader em pipeline (`3 → 1`), **arquitetura anti-flood/anti-spam** (respiro em lotes, retry por bloco e cooldown persistido em `redb`), **seleção múltipla por arraste (marquee)**, ações em lote (`Copiar`, `Recortar`, `Colar`, `Lixeira`), **Grade e Tabela de Detalhes**, **menu de contexto nativo**, **sincronização automática ao alternar abas** (com debounce anti-flood + botão manual `↻`), busca com `Ctrl+K` / `Esc` / limpar e integração completa com **Split View (`F3`)**, **Abrir em nova aba** e **Drag & Drop**.
* **2 modos de visualização virtualizados** (renderizam apenas a janela visível do scroll):
  * **Grid** (alinhado da esquerda para direita ou centralizado, agrupado por pastas/arquivos ou unificado, com zoom por `Ctrl + Scroll` ou `Ctrl + +` / `-` / `0`, pílulas de tags coloridas e auto-scroll na seleção por caixa).
  * **Tabela de Detalhes** (ordenação por coluna) com seleção em caixa (*marquee*) com auto-scroll próximo às bordas.
* **Ícones híbridos opcionais & Plano de Fundo**: alternância rápida na barra do canvas entre os ícones vetoriais padrão (`lucide-icons`) e os ícones instalados no sistema hospedeiro (tema Freedesktop + `.desktop` no Linux/Flatpak ou Shell nativo por arquivo `.lnk`/`.exe`/`.ico`/`.url` no Windows), emblema de seta em symlinks/atalhos, **"Abrir local do destino"** e **"Definir como plano de fundo"** no menu de contexto de imagens (Linux Wayland/X11/Flatpak e Windows Win32).
* **Arquivos compactados, volumes divididos (`.001`/`.002`) e imagens de disco**: navegação transparente 100% Rust em `.zip`/`.tar`/`.tar.gz`/`.tar.xz`/`.tar.bz2`/`.tar.zst`/`.7z`/`.rar` (inclusive `.txz`, `.tbz2`, `.tzst` e volumes divididos `.001`, `.002`, ...), **extração por arraste (*drag-out*) de itens/pastas de dentro de compactados abertos para qualquer destino da Barra de Acesso Rápido, Favoritos, Unidades ou painel oposto no Dual-Pane (`F3`)**, extração com suporte nativo a senha (`.zip` AES/ZipCrypto, `.7z` AES-256 e `.rar`), compactação em segundo plano (`.7z`, `.zip`, `.tar`, `.tar.gz`, `.tar.xz`, `.tar.bz2`) com **divisão em volumes** (`100 MB`, `700 MB`, `1,5 GB`, `1,9 GB`, `4 GB` ou tamanho personalizado) e montagem de `.iso`/`.img` em nova aba.
* **Arquivos Recentes (`recent://`), Lixeira e Favoritos**: acesso rápido com opção de privacidade em Preferências, drag-and-drop, restauração/esvaziamento de lixeira e gerenciamento persistente de favoritos em TOML.
* **Processos externos desacoplados**: aplicativos abertos pelo gerenciador (players, editores, terminais) rodam em sessões/grupos independentes (`setsid` no Linux e `CREATE_NEW_PROCESS_GROUP` no Windows) e permanecem abertos ao encerrar o app.

### Performance Nativa (Linux & Windows)
* **Linux (`rustix`)**: listagem direta via `getdents64`, metadados estendidos (`statx`), espaço em disco (`statvfs`), montagem via `/proc/mounts`, cópia rápida com `copy_file_range` / `FICLONE` (reflinks em Btrfs/XFS) e abertura de terminal integrada (inclusive com `flatpak-spawn --host` dentro de Flatpak).
* **Windows (`windows` crate)**: enumeração com `FindFirstFileExW`, cópia com progresso via `CopyFileExW`, shell integration com `ShellExecuteExW`, manifesto `longPathAware` + DPI `PerMonitorV2`, efeitos Mica/Acrylic (`window-vibrancy`) e abertura de arquivos com compartilhamento permissivo (`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`).
* **`CopyEngine` assíncrono com ejeção segura**: copiar, mover, excluir e enviar para lixeira (`trash`) com progresso em bytes em tempo real (incluindo transferências envolvendo cofres), auto-renomeação em conflitos, cancelamento seguro, descarga explícita de buffers (`syncfs` no Linux / `FlushFileBuffers` no Windows) e indicador **`Dispositivo sincronizado (seguro para ejetar)`** no rodapé.
* **Alocador `mimalloc`** configurado como alocador global.

### Busca, Telemetria, Previews e Propriedades
* **Monitoramento em tempo real** com `notify` + `notify-debouncer-mini`.
* **Busca instantânea, avançada e `"Pesquisar contendo..."`**:
  * **Filtro rápido na aba (`Ctrl+K`)** com tokens instantâneos em memória (`ext:rs`, `>5KB`, `hoje`, `7d`, `type:image`, `tag:<nome>`, `nota:<texto>`, `has:nota`, `regex:...`) e abertura direta do item selecionado com `↓` + `Enter`.
  * **Notas & Tags anexadas (estilo TagSpaces)**: editor de anotações e tags coloridas diretamente no Inspetor lateral e no menu de contexto, com persistência híbrida portátil (**Sidecar `.ts/<nome>.json`**) ou **Local DB (`redb`)** e realocação automática ao renomear.
  * **Busca Avançada & `"Pesquisar contendo..."` (`Ctrl+Shift+F`)**: busca paralela com `rayon` sem indexação prévia, suporte a Regex, filtros por tamanho/data/tipo (magic bytes), trechos por linha (`L<n>`), anel de progresso animado e botão **Minimizar** com pill no rodapé.
* **Command Palette (`Ctrl+Shift+P`) & Quick Jump (`Ctrl+P`)**: acione qualquer ação do app pelo teclado sem menus (`Ctrl+Shift+P`) ou salte instantaneamente para qualquer pasta (`Ctrl+P`).
* **Analisador de Espaço em Disco & Buscador de Duplicados**: mapa proporcional (*Treemap*) clicável, gráficos de barras com *drill-down*, filtros por tamanho e limpeza segura (Lixeira com `Ctrl+Z` ou permanente), além de detector de duplicados MD5 em 4 níveis.
* **Telemetria em background (`fm-telemetry`)**: branch e status Git com `gix` (*gitoxide*), tipo real via *magic bytes* (`infer`), tamanho recursivo de pastas, cache persistente em `redb` e cálculo `SHA-256` sob demanda.
* **QuickLook (`Space`) e Thumbnails (`fm-preview`)**:
  * **Textos editáveis**: syntax highlighting (`syntect`), edição direta em pastas comuns com salvamento atômico (`Ctrl+S`), confirmação contra perda de alterações e carrossel circular (`‹`/`›`) entre arquivos de texto da pasta (estritamente somente leitura dentro de cofres `.vault` e compactados).
  * **Imagens interativas**: decodificação nítida até `2048px`, zoom proporcional (`50%`–`400%` via botões, `Ctrl++`/`-`/`0` e `Ctrl + Scroll`), mãozinha 2D (`Grab`/`Grabbing`) e carrossel circular (`‹`/`›`, `←`/`→`) entre fotos da pasta.
  * **Janelas flutuantes, redimensionáveis e minimizáveis**: todas as visualizações QuickLook abrem sem backdrop escuro bloqueador, podem ser arrastadas/redimensionadas livremente e minimizadas (`─`) para uma pill interativa no rodapé (permitindo ouvir música/áudio e navegar entre pastas e abas normalmente).
  * **Mini Player de Áudio e Vídeo (`rodio` + `symphonia` + vídeo sob demanda)**: reprodução imediata de `.mp3`, `.ogg`, `.flac`, `.wav`, `.m4a`, `.aac` e vídeos `.mp4`, `.mkv`, `.webm`, `.mov`, `.avi` com Play/Pause (`P`/`K`), mudo (`M`), barra arrastável, faixa/vídeo anterior/próximo em filas separadas e controles inline no rodapé quando minimizado.
  * **Visualizador nativo de PDF 100% Rust (`hayro`)**: paginação, retorno automático ao topo da página, zoom proporcional (`50%`–`250%`), arraste 2D com mãozinha e suporte a PDFs dentro de compactados e cofres `.vault`.
  * **Thumbnails SIMD**: SVG (`resvg`), redimensionamento SIMD (`fast_image_resize`), escala até `260px` também na Tabela de Detalhes e cache LRU + disco (`redb`).
* **Editor Visual de Layout da GUI**: modo transacional acessível pela barra superior ou em **Preferências → Aparência → Layout**, permitindo arrastar ícones/blocos entre barras e reposicionar Acesso Rápido, Inspetor, Barra de Abas e Barra de Ações com confirmação ao vivo.
* **Inspetor lateral e janelas flutuantes de Propriedades (não-bloqueantes e simultâneas)**: múltiplas janelas de Propriedades podem ser abertas lado a lado com fundo interativo, incluindo **editor nativo de permissões NTFS (ACL Win32)** no Windows e **editor POSIX modernizado** no Linux (proprietário/grupo, presets, octal ao vivo, bits especiais e aplicação recursiva), além do verificador de atualizações estáveis e menu **Sobre**.

### Internacionalização (`Project Fluent`)
* Catálogos embutidos no binário (zero I/O em runtime) para **6 idiomas**, com pluralização CLDR e seleção via dropdown em **Preferências** (ou indicador rápido no topo):
  * `pt-BR` — Português (BR)
  * `en-US` — English (US)
  * `es-ES` — Español
  * `fr-FR` — Français
  * `de-DE` — Deutsch
  * `it-IT` — Italiano
* Detecção automática do idioma do sistema operacional via `sys-locale` com opção **Sistema (Auto)**.

---

## Atalhos de Teclado

| Atalho | Ação |
| :--- | :--- |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab` | Nova aba / Fechar aba / Alternar aba (`+Shift` volta) |
| `Ctrl+Shift+T` | Abrir terminal no diretório atual |
| `Ctrl+L` / `Ctrl+Shift+L` | Editar caminho na barra de endereço / Bloquear todos os cofres criptografados |
| `Ctrl+P` / `Ctrl+Shift+P` | Quick Jump (ir para pasta) / Command Palette (qualquer ação) |
| `Ctrl+K` / `Ctrl+Shift+F` | Focar busca rápida / Abrir busca avançada e `"Pesquisar contendo..."` |
| `Space` | Abrir ou fechar QuickLook (Imagens/PDF: `←`/`→` navegam, `Ctrl+Scroll` dá zoom e arraste 2D com mãozinha; Textos: `Ctrl+S` salva, `Alt+←`/`Alt+→` trocam arquivo; Áudio: `P`/`K` pausam, `←`/`→` avançam ±5s) |
| `Alt+←` / `Alt+→` / `Alt+↑` / `Backspace` | Voltar / Avançar / Diretório pai |
| `Setas` / `Enter` | Navegar na grade ou lista / Abrir item focado |
| `Ctrl+A` / `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Selecionar tudo / Copiar / Recortar / Colar |
| `Ctrl+Shift+N` / `Ctrl+N` / `F2` / `Delete` | Nova pasta / Novo arquivo / Renomear / Lixeira (`Shift+Delete` exclui permanente) |
| `Ctrl+B` / `Alt+I` / `Ctrl+H` | Alternar barra lateral / Inspetor / Arquivos ocultos |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Scroll` | Aumentar / Diminuir / Resetar zoom do Grid |
| `PageUp` / `PageDown` | Rolagem rápida da lista ou grade |
| `F3` | Alternar modo de tela dividida (*Dual-Pane Split View*) |
| `F5` ou `Ctrl+R` / `Esc` | Atualizar aba / Fechar menu, Propriedades no topo, QuickLook ou limpar filtro |
| `Ctrl+Q` | Fechar janela de propriedades/modal ou encerrar o aplicativo |

---

## Arquitetura do Workspace

O repositório é organizado em 8 crates com fronteiras rígidas de dependência (detalhes em [ARCHITECTURE.md](ARCHITECTURE.md)):

```text
vagnarok_file_manager/
├── assets/
│   ├── fonts/               # Inter e JetBrains Mono embutidas
│   ├── icons/               # Ícone vetorial SVG, PNGs (128/256/512) e .ico
│   └── screenshots/         # Capturas de tela para documentação (screenhome.png)
├── crates/
│   ├── fm-core/             # Domínio puro, traits VfsProvider, estado, eventos e i18n (.ftl)
│   ├── fm-fs/               # LocalFs (Linux rustix / Windows Win32), ArchiveVfs, volumes .001, CopyEngine, wallpaper, config TOML
│   ├── fm-index/            # Watchers notify e busca fuzzy/profunda (nucleo-matcher + ignore)
│   ├── fm-telemetry/        # Workers canceláveis: Git (gix), SHA-256, MIME (infer), cache redb
│   ├── fm-preview/          # Thumbnails SIMD, SVG (resvg), PDF 100% Rust (hayro), cache redb e QuickLook (syntect)
│   ├── fm-telegram/         # Vagnarok Telegram Drive 100% Rust (MTProto 2.0 grammers, E2EE VGE1, Backups, anti-flood)
│   ├── fm-theme/            # Paletas ObsidianFlow / AetherLight e estilos Iced
│   └── fm-app/              # Binário vagnarok-file-manager: shell Iced, viewports e janelas
├── packaging/
│   ├── flatpak/             # Manifesto Flatpak (dev.vagnarok.FileManager.yml)
│   ├── linux/               # Arquivo .desktop e metainfo AppStream
│   └── windows/             # Script do instalador Inno Setup 6 (vagnarok.iss)
├── scripts/
│   └── cut-release.sh       # Helper para bump SemVer, checagem, commit e tag anotada
└── specs/                   # Spec Kit de engenharia (00 a 07)
```

---

## Como Compilar e Executar

### Pré-requisitos
* **Rust**: `1.92+` (edition `2024`).
* **Linux (Debian/Ubuntu)** — cabeçalhos de GUI/Vulkan/Wayland/X11:

```bash
sudo apt-get update && sudo apt-get install -y \
  pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libvulkan-dev libgl1-mesa-dev libfontconfig1-dev libfreetype6-dev libdbus-1-dev
```

* **Windows**: Rust toolchain MSVC (`x86_64-pc-windows-msvc`).

### Comandos principais

```bash
# Executar em modo desenvolvimento
cargo run -p fm-app

# Compilar binário otimizado de release (gera target/release/vagnarok-file-manager)
cargo build --release --locked -p fm-app

# Executar checagens e suíte de testes do workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## Empacotamento e Releases CI/CD

O projeto possui workflows em [`.github/workflows/ci.yml`](.github/workflows/ci.yml) e [`.github/workflows/release.yml`](.github/workflows/release.yml) para distribuição multiplataforma:

* **Linux `.deb`** (`ubuntu-22.04` com `cargo-deb` a partir de `[package.metadata.deb]` em [crates/fm-app/Cargo.toml](crates/fm-app/Cargo.toml)).
* **Linux Flatpak** (`ubuntu-24.04`, runtime `org.freedesktop.Platform//25.08`, build offline vendored com [dev.vagnarok.FileManager.yml](packaging/flatpak/dev.vagnarok.FileManager.yml)).
* **Windows Installer & Portable** (`windows-latest`, instalador via **Inno Setup 6** em [vagnarok.iss](packaging/windows/vagnarok.iss) + arquivo `.zip` portátil).
* **GitHub Releases**: disparado em tags `v*.*.*` (ou via `workflow_dispatch`), publicando todos os pacotes acompanhados de `SHA256SUMS.txt`.

Para preparar uma nova tag localmente após atualizar o [CHANGELOG.md](CHANGELOG.md) e o [README.md](README.md):

```bash
./scripts/cut-release.sh 0.2.0-beta.2
git push origin main v0.2.0-beta.2
```

---

## Documentação e Especificação

* [ARCHITECTURE.md](ARCHITECTURE.md) — Visão geral, grafo de crates e decisões técnicas Linux/Windows.
* [AGENTS.md](AGENTS.md) — Regras invioláveis de engenharia e fluxo Git obrigatório.
* [specs/00-spec-index.md](specs/00-spec-index.md) — Índice completo do Spec Kit (`00` a `05`).
* [CHANGELOG.md](CHANGELOG.md) — Histórico cronológico de marcos e mudanças.

---

## Autor, Contato e Licença

* **Desenvolvedor**: **VaGNaroK**
* **Contato**: `indialuz42@gmail.com`
* **Repositório**: https://github.com/VaGNaroK/vagnarok_file_manager
* **Licença**: distribuído sob a licença **GNU General Public License v3.0 ou posterior (`GPL-3.0-or-later`)**. Consulte o arquivo [LICENSE](LICENSE) para o texto integral.
