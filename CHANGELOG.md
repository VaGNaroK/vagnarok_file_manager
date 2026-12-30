# Changelog — Vagnarok File Manager

Todas as mudanças notáveis do projeto **Vagnarok File Manager** (gerenciador de arquivos desktop nativo em Rust com `iced` 0.14 + `wgpu` para Linux e Windows) estão documentadas neste arquivo.

> **Nota sobre a linha do tempo**: o repositório Git (ramo `main`, tag `v0.1.0-alpha.1`, com `.gitignore` configurando exclusão de `/target/`) foi ativado e populado cronologicamente com commits por onda de desenvolvimento a partir dos marcos registrados do projeto, da árvore do workspace (`0.1.0-alpha.1`, Rust `edition = "2024"`, licença `GPL-3.0-or-later`) e das verificações executadas entre **2026-11-14** e **2026-11-16 (UTC)**.

---

## Resumo Cronológico dos Marcos

| Data (UTC) | Marco / Fase | Principais Entregas | Testes Workspace |
| :--- | :--- | :--- | :--- |
| 2026-11-14 | **Spec Kit & Arquitetura** | `ARCHITECTURE.md`, `AGENTS.md`, `specs/00`–`05` | — |
| 2026-11-14 | **Fase P0** | Workspace com 7 crates, `fm-theme`, fontes embutidas, shell 3 painéis | 6 passando |
| 2026-11-15 | **Fase P1** | `LocalFs`, volumes Linux/Windows, `rayon`, viewports virtualizados | 15 passando |
| 2026-11-15 | **Fase P2** | Watcher `notify`, busca `nucleo`, Git `gix`, MIME/SHA-256, thumbnails SIMD + QuickLook | 23 passando |
| 2026-11-15 | **Fase P3** | `CopyEngine`, lixeira `trash`, TOML config, favoritos, Miller Columns | 26 passando |
| 2026-11-15 | **Fase P4** | `rustix` `getdents64`/`ioctl_ficlone`, `FindFirstFileExW`, SVG `resvg`, `redb` thumbs, terminal | 29 passando |
| 2026-11-15 | **Fase P5** | `created_at` (`statx`), tema do SO, menu de contexto, ordenação por coluna, DnD | 31 passando |
| 2026-11-15 | **Fase P6** | `CopyFileExW`/`ShellExecuteExW`, `longPathAware`, Mica/Acrylic, `ArchiveVfs`, `redb` telemetria, CI | 34 passando |
| 2026-11-15 | **Polimento Técnico** | Grid agrupado/unificado, tamanho recursivo Hero Card, QuickLook `512 KB`, restaurar/esvaziar lixeira, benchmarks | 36 passando |
| 2026-11-15 | **Pós-Polimento UX & Multi-Janela** | Duplo clique, anti-flicker, navegação 2D, sanitização `\n`, janela flutuante de Propriedades em 5 abas | 41 passando |
| 2026-11-16 | **Git, UX Sidebar & Zoom Ctrl+Scroll** | Ativação do Git (`main` + `.gitignore`), menu de contexto em favoritos/barra lateral, Propriedades via `stat_entry` e zoom `Ctrl + Scroll` no Grid | 42 passando |
| 2026-11-16 | **Internacionalização Multi-Idiomas (Fluent)** | 6 locales `.ftl` (`pt-BR`, `en-US`, `es-ES`, `fr-FR`, `de-DE`, `it-IT`), detecção do SO (`sys-locale`), pluralização CLDR, `LocaleFormatSpec` e seletores multi-idioma | 44 passando |
| 2026-11-16 | **Alpha 1 (`v0.1.0-alpha.1`), Sobre & GPLv3** | Aba e menu **Sobre**, versão `0.1.0-alpha.1`, troca de licença para `GPL-3.0-or-later` (`LICENSE`) e tag `v0.1.0-alpha.1` | 44 passando |
| 2026-11-16 | **Alpha 2 (`v0.1.0-alpha.2`), Empacotamento & CI/CD** | Dropdown de idiomas, pipeline `.deb`/Flatpak/Inno Setup + ZIP portátil, `winresource`, correções de testes no Windows e `README.md` | 44 passando (Linux) |
| 2026-11-16 | **Alpha 3 (`v0.1.0-alpha.3`), Polimento Windows & Lixeira** | Lixeira virtual no Windows (`trash://`) com restauração, remoção do CMD em release, correção de controles duplicados e limpeza do mockup `code.html` | 45 unitários |
| 2026-11-16 | **Alpha 4 (`v0.1.0-alpha.4`), Paridade de Atalhos & Janela no Windows** | Zoom `Ctrl + Scroll` no Windows, rastreamento de modificadores via `KeyPressed`/`KeyReleased`, alternância ao vivo de decorações da janela e `rustfmt` | 45 unitários |
| 2026-11-16 | **Alpha 5 (`v0.1.0-alpha.5`), Barra Lateral Estilo Nemo, Discos & Propriedades** | Cards compactos no Grid, `Propriedades` no fundo do diretório (conteúdo + espaço livre), `PageUp`/`PageDown`, `Ctrl+Q`, tooltips localizados, barra lateral estilo Nemo redimensionável, montar/desmontar discos e `Abrir como root` no Linux | 51 unitários |
| 2026-11-17 | **Alpha 6 (`v0.1.0-alpha.6`), Seleção em Caixa, Alinhamento Grid, Correções Flatpak & Ícones do Sistema** | Seleção em caixa (marquee), alinhamento do Grid esquerda→direita por padrão + alternância, preservação de scroll no menu de contexto, filtro de bind-mounts no Flatpak, divisor/scrollbar da barra lateral e ícones híbridos do sistema hospedeiro | 58 unitários |
| 2026-11-19 | **Alpha 7 (`v0.1.0-alpha.7`), Abrir Com, Renomeação em Lote, 7z/RAR, Compactação Minimizável & Buscador de Duplicados MD5** | Recurso **Abrir com...** + persistência por tipo, modal de **Propriedades** arrastável/redimensionável com bloqueio de cliques ao fundo, **Renomeação em Lote** visual (EXIF/ID3/Regex/Desfazer), extração (`.zip`, `.tar`, `.tar.gz`, `.7z`, `.rar`), janela **Compactar como...** minimizável em segundo plano, **Buscador de Arquivos Duplicados (MD5 em 4 níveis)** virtualizado/minimizável, lixeira virtual unificada e permissão executável rápida | 103 unitários |
| 2026-11-20 | **Alpha 8 (`v0.1.0-alpha.8`), Montagem de ISO/IMG, Desfazer (`Ctrl+Z`), Atalhos (`Enviar para... ▸`), Seleção `Shift+Setas` & Polimento Flatpak** | Montagem nativa de `.iso`/`.img` abrindo em nova aba, ejeção segura e hotplug automático de mídias removíveis (Linux/Flatpak/Windows), pilha de **Desfazer (`Ctrl+Z`)** para Lixeira e renomeações, submenu cascata **Enviar para... ▸** (symlinks Linux / `.lnk` Windows), seleção contínua por teclado (`Shift+Setas` e `Shift+Home/End`), caixa de filtro customizado por extensão, menu de contexto inteligente sem barra de rolagem forçada e correções Flatpak/arquivos compactados | 116 unitários |
| 2026-11-20 | **Alpha 9 (`v0.1.0-alpha.9`), Extração com Senha (ZIP/7z/RAR), Propriedades Multi-Seleção, UX de Unidades & Contraste `AetherLight`** | Modal de senha e descriptografia 100% Rust para `.zip` (WinZip AES + ZipCrypto), `.7z` (AES-256) e `.rar` (RAR4/RAR5), soma recursiva de tamanho e itens em **Propriedades** com seleção múltipla, barra lateral de **Unidades** sem duplicação disco/partição com ordenação inteligente e tooltips de hardware, texto mais escuro (WCAG AA+) no tema `AetherLight`, remoção de Colunas Miller (mantendo Grade e Tabela) e reset de filtro de extensão com `Esc` | 125 unitários |
| 2026-11-20 | **Alpha 10 (`v0.1.0-alpha.10`), Dual-Pane Split View, Arquivos Recentes (`recent://`), Verificador de Atualizações Estáveis, Performance NVMe & UX Estilo Nemo** | Tela dividida (**Dual-Pane Split View** `F3`) com navegação independente e drag & drop interno, visão virtual de **Arquivos Recentes (`recent://`)** com controle em Preferências, **verificador de atualizações estáveis** via GitHub Releases, **otimização de cópia em NVMe** (buffers de 4 MiB, throttling de progresso a 30 Hz e suspensão de reloads do watcher), menu de contexto em caixas de texto, busca profunda BFS precisa e seleção/rótulos multi-linha estilo Nemo no Grid | 136 unitários |
| 2026-11-22 | **Alpha 11 (`v0.1.0-alpha.11`), Propriedades Flutuantes Simultâneas, Permissões Nativas Windows NTFS & Linux POSIX, Dual-Panel Simétrico & Processos Desacoplados** | **Janelas de Propriedades flutuantes não-bloqueantes** (múltiplas janelas simultâneas lado a lado com fundo interativo), **editor nativo de ACL NTFS (Win32)** no Windows e **editor POSIX modernizado** no Linux (proprietário/grupo, presets, octal ao vivo, bits especiais e aplicação recursiva), fechamento de **qualquer painel** no Dual-Pane com promoção do painel direito, arrastar/copiar itens de **dentro de arquivos compactados** para outro painel, troca de abas com scroll do mouse, aba única inicial na Home com última pasta visitada, desacoplamento de apps externos (`setsid` / Win32 process group) e correções de ícones do sistema e seleção em caixa (marquee) | 147 unitários |
| 2026-11-24 | **Pré-Alpha 12, Analisador de Espaço em Disco, AppImages/ELF, Emblema de Atalhos & Abrir Local do Destino** | **Analisador de Espaço em Disco** com botão contextual no topo, menu de contexto em pastas/discos/Acesso Rápido, progresso em tempo real e gráficos interativos (*Treemap*, barras, categorias, filtros e limpeza segura para Lixeira/permanente), execução direta de **`.AppImage` e binários ELF**, **emblema de seta** em symlinks/atalhos `.lnk` e ação **"Abrir local do destino"** no menu de contexto | 153 unitários |
| 2026-11-25 | **Pré-Alpha 12, Busca Avançada, "Pesquisar contendo...", Filtros Rápidos (`Ctrl+K`) & Command Palette (`Ctrl+Shift+P`)** | Motor de busca avançada sem indexação (`fm-index`) com **Regex**, filtros por **tamanho**, **data** e **tipo/MIME (magic bytes)**, campo dedicado **"Pesquisar contendo..."** com leitura em streaming, skip de binários, trechos por linha (`L<n>`), anel de progresso animado, atalho no menu de contexto de pastas, tokens instantâneos em memória no filtro rápido (`Ctrl+K`) e **Command Palette (`Ctrl+Shift+P`)** com busca fuzzy e navegação por teclado | 157 unitários |
| 2026-11-26 | **Alpha 12 (`v0.1.0-alpha.12`), Quick Jump (`Ctrl+P`), Busca Paralela Minimizável, Miniaturas & Ícones por Arquivo** | **Quick Jump (`Ctrl+P`)** em duas camadas (memória + BFS de diretórios), **botão Minimizar + pill no rodapé** e **scan paralelo com `rayon`** na busca de conteúdo, abertura do item selecionado com `Enter` no `Ctrl+K`, apps externos em primeiro plano no Linux, cache FIFO/LRU de miniaturas (`512` itens) em lotes contínuos e **ícones nativos por arquivo** (`.lnk`, `.exe`, `.ico`, `.url`, `.msi`, `.desktop`) | 162 unitários |
| 2026-11-29 | **Alpha 13 (`v0.1.0-alpha.13`), Cofres Criptografados, Notas & Tags, Ejeção Segura, Sessão Multi-Aba & `Ctrl+N`** | **Cofres Criptografados Integrados** (Argon2id + XChaCha20-Poly1305 em chunks de 64 KiB, sessão RAM zero-leakage, `Ctrl+Shift+L`, progresso em streaming, proteção contra exclusão, privacidade nas Propriedades e compatibilidade Flatpak/nativo), **Notas & Tags** híbridas (Sidecar `.ts/` + `redb` + filtros `tag:`/`nota:`), **sincronização de buffers e status de ejeção segura** (`syncfs`/`FlushFileBuffers`), **restauração de sessão multi-aba/Dual Pane**, auto-scroll no marquee, **atalho `Ctrl+N` para Novo Arquivo**, erros inline nos modais de criação/renomeação e ajuste da janela de Propriedades | 173 unitários |
| 2026-12-03 | **Alpha 14 (`v0.1.0-alpha.14`), Vagnarok Telegram Drive (`telegram://`), Volumes Divididos (`.001`), Wayland Nativo & Plano de Fundo** | **Vagnarok Telegram Drive (`telegram://`) 100% Rust puro** (`fm-telegram` via `grammers` 0.12 MTProto 2.0, login QR/Telefone+2FA, canal privado `Vagnarok Drive`, E2EE Zero-Knowledge `VGE1`, Backups automáticos com `notify` e retenção de 5 versões, deduplicação `SHA-256`, upload multi-segmento + downloader concorrente `3→1`, arquitetura anti-flood/anti-spam com cooldown persistido em `redb`, seleção múltipla marquee, ações em lote, Tabela de Detalhes sincronizada, menu de contexto nativo e reconciliação bidirecional), **compactação e extração com divisão em volumes (`.001`/`.002`)**, **"Definir como plano de fundo"** (Linux/Windows), **suporte nativo completo a Wayland + Xorg**, `Ctrl+L`/`Ctrl+A` na barra de endereço e exclusão explícita em cofres | 209 unitários |
| 2026-12-04 | **Beta 1 (`v0.2.0-beta.1`), `.tar.xz`/`.tar.bz2`/`.tar.zst` 100% Rust, Drag-Out de Compactados para Acesso Rápido, Auto-Sync Telegram Drive & Polimento de UI/Temas** | **Primeiro lançamento Beta**: suporte nativo **100% Rust puro** a `.tar.xz`/`.txz`, `.tar.bz2`/`.tbz2` e `.tar.zst`/`.tzst` (navegação virtual, extração, drag-out, volumes `.001` e compactação `.tar.xz`/`.tar.bz2`), **extração por Drag & Drop de compactados abertos para toda a Barra de Acesso Rápido e Dual-Pane**, **auto-sync** ao alternar abas do Telegram Drive + correção de `Abrir em nova aba` / `Esc` na busca / `Ctrl+K`, **rolagem horizontal com roda do mouse na barra de ações**, **padronização de cores de ícones/Analisador de Espaço ao tema**, **rolagem oculta nos menus de contexto** e blindagem CI/CD dos 7 arquivos versionados | 213 unitários |
| 2026-12-06 | **Beta 2 (`v0.2.0-beta.2`), QuickLook Nativo de PDF (100% Rust), Persistência de Canal & Sessão Telegram Drive** | **Pré-visualização nativa de PDF no QuickLook (`Space`) e Inspetor** (100% Rust puro via `hayro`, paginação, retorno automático ao topo ao trocar de página, zoom proporcional `50%`–`250%` com `Ctrl + Scroll` e arraste livre em 2D com mãozinha `Grab`/`Grabbing`, inclusive para PDFs dentro de compactados e cofres `.vault`), **reutilização garantida do canal `Vagnarok Drive` e sessão Flatpak persistida no host**, e especificação futura `specs/07-telegram-channel-inbox-import.md` | 219 unitários |
| 2026-12-25 | **Beta 3 (`v0.2.0-beta.3`), Personalização Aparência, Remodelagem da UI, Tema `SilverMist`, Detecção de Arquivos em Uso & Backup de Chave de Cofre** | **Nova aba Preferências → Aparência** (cartões de Tema + Estilo escuro Obsidian/Meia-Noite/OLED, 10 Cores de destaque WCAG AA, Matiz de fundo, Imagem de plano de fundo assíncrona no canvas com opacidade, Fonte, Escala vetorial `90%`–`130%`, Densidade da lista e Redefinir layout), **remodelagem da barra de navegação** + **popovers de Visualização e Ordenação** + **tema Cinza Claro (`SilverMist`)** + **Inspetor e menu de contexto redimensionáveis** + botão recolher Acesso Rápido, **detecção nativa 100% Rust de arquivos/pastas em uso** (Restart Manager no Windows / `/proc` no Linux), **backup e recuperação de chave `.vgnkey` / `VGNK-...` para cofres `.vault`**, preservação de scroll em reloads, correção de ícones nativos no 1º clique no Windows e autoria oficial `VaGNaroK` | 228 unitários |
| 2026-12-27 | **Beta 4 (`v0.2.0-beta.4`), QuickLook Completo (Áudio, Edição de Texto, Zoom/Mãozinha/Carrossel em Imagens), Editor Visual de Layout da GUI & CopyEngine Symlinks/NTFS** | **QuickLook evoluído**: **edição de arquivos de texto** com salvamento atômico (`Ctrl+S`), confirmação contra perda de alterações e bloqueio em cofres/compactados; **zoom (`50%`–`400%`) e mãozinha 2D** em imagens nítidas até `2048px`; **navegação em carrossel circular (`‹`/`›`)** entre imagens e textos; e **Mini Player de Áudio 100% Rust (`rodio` + `symphonia`)**; **Editor Visual de Layout da GUI** com arrastar-e-soltar ao vivo e confirmação transacional; **ícones até `260px` na Tabela de Detalhes**; **drag-and-drop sobre abas abertas** (`Mover` / `Ctrl+Copiar`); e correções de **symlinks/somente-leitura/NTFS/FUSE/exFAT** no `CopyEngine` | 239 unitários |
| 2026-12-27 | **Beta 5 (`v0.2.0-beta.5`), QuickLook Flutuante/Minimizável/Redimensionável + Player de Vídeo, Progresso de Exclusão ao Vivo & Auto-Scroll ao Copiar** | **Todas as janelas QuickLook flutuantes** (sem backdrop escuro), arrastáveis, redimensionáveis e minimizáveis (`─`) para pill interativa no rodapé (música/áudio continua tocando enquanto navega entre pastas e abas); **player de vídeo** integrado na mesma UI do player de áudio (`.mp4`/`.mkv`/`.webm`/`.mov`/`.avi` com áudio sincronizado, mudo `M` e fallback *Abrir externamente*); **banner + pill de progresso ao vivo** e motor iterativo cancelável para `Delete`, `Shift+Delete` e `Esvaziar Lixeira`; e **seleção + rolagem automática** até os arquivos copiados/movidos no destino (inclusive abas arrastadas no topo) | 247 unitários |
| 2026-12-30 | **Beta 6 (`v0.2.0-beta.6`), Aba Virtual Rede & P2P via QUIC (`p2p://`), Correção `.7z` Armazenar/Volumes & Seleção `Ctrl+Clique`** | **Nova aba virtual `Rede & P2P` (`p2p://`) 100% Rust via QUIC (`rust-libp2p` + `libp2p-quic`)** no padrão do Telegram Drive (`Rede Local` com descoberta automática `mDNS`, `Via Código` com `spake2` + QR Code + `DCUtR`/Relay v2, `Sessão Ativa` bidirecional e `Recentes`, com Drag & Drop, Dual-Pane `F3`, menu de contexto, pill no rodapé e binário opcional `fm-p2p-relay`); **correção da compactação `.7z` modo Armazenar + volumes `.7z.001`** (`BadTerminatedPackInfo` + upgrade `sevenz-rust2` `0.30.0`); **seleção múltipla `Ctrl+Clique` sem cópia acidental na mesma pasta**; e ícone nativo de unidades de rede no Windows | 255 unitários |

---

## [Não lançado]

---

## [0.2.0-beta.6] — 2026-12-30

### Adicionado
- **Aba Virtual `Rede & P2P` (`p2p://`) 100% Rust via QUIC (`rust-libp2p` + `libp2p-quic`) para compartilhamento LAN & Internet (Linux ↔ Windows)**:
  - **Novo crate puro Rust `fm-p2p`**: motor assíncrono `tokio` sob demanda usando `libp2p` 0.57 (`quic`, `mdns`, `identify`, `autonat`, `relay`, `dcutr`, `kad`, `rendezvous`, `ping`, `dns`) + `libp2p-stream` + `spake2` (autenticação PAKE Zero-Trust com invalidação imediata em tentativa inválida) + `blake3` (verificação streaming de integridade por arquivo) + gravação atômica `.part` + sanitização estrita contra *Path Traversal* e nomes reservados do Windows + compartilhamento permissivo `FILE_SHARE_*` no Windows. Inclui também o binário servidor opcional `fm-p2p-relay` (Rendezvous + Circuit Relay v2 sobre QUIC) para hospedagem própria em cenários de CGNAT estrito.
  - **Nova aba virtual integrada no estilo `Telegram Drive` (`p2p://lan`, `p2p://code`, `p2p://session`, `p2p://history`)**: novo item **`Rede & P2P`** na barra lateral em **Nuvem & Rede** (com contador de dispositivos LAN descobertos), suporte completo a **Tela Dividida (`F3`)**, arrastar-e-soltar arquivos/pastas direto para o ícone na barra lateral/aba/painel dividido, opção **`Enviar via Rede / P2P…`** no menu de contexto, QR Code vetorial, confirmação explícita no receptor antes de gravar qualquer byte, sessões **bidirecionais** contínuas, seleção + auto-scroll no destino ao concluir recebimento, pill de atividade em segundo plano no rodapé (`footer.rs`) ao trocar de aba e tradução completa nos 6 idiomas `.ftl`.

### Corrigido
- **Seleção múltipla com `Ctrl+Clique` sem cópia acidental na mesma pasta (`fm-app`)**:
  - **Causa raiz**: um micro-movimento do mouse (`>= 8px`) ao clicar rápido segurando `Ctrl` disparava `StartEntryDrag` já apontando para o próprio diretório aberto, e `resolve_internal_drop_destination` permitia `CopyMode::Copy` sobre o mesmo diretório pai, duplicando arquivos involuntariamente ao soltar o botão.
  - **Correção**: soltar arquivos na exata pasta onde todos já estão agora é sempre no-op (inclusive com `Ctrl` pressionado; duplicação no mesmo local segue disponível via `Ctrl+C` / `Ctrl+V`, enquanto `Ctrl+Arrastar` para subpasta, outra aba, barra lateral ou outro painel continua copiando normalmente), o limiar de início de arraste foi elevado para `18px` quando `Ctrl` está pressionado (`10px` no uso normal) e iniciar um arraste com `Ctrl` preserva a seleção múltipla existente.
- **Ícone nativo de unidades de rede no Windows (`fm-fs`)**: `DriveKind::Network` em `crates/fm-fs/src/icons/windows.rs` agora consulta `FOLDERID_NetworkFolder` via Shell32 em vez do fallback de `Home`.
- **Compactação `.7z` em modo Armazenar (`Store` / `COPY`) e volumes divididos (`.7z.001`) sem erro `BadTerminatedPackInfo`**:
  - **Causa raiz corrigida**: no `sevenz-rust2 0.20.2`, sempre que algum stream empacotado possuía `CRC32 == 0` (caso determinístico de qualquer arquivo de `0` bytes no modo `Armazenar`, e possível em arquivos não vazios com colisão de CRC32 igual a `0`), `PackInfo::write_to` omitia a escrita dos `u32` de CRC no cabeçalho `.7z`, corrompendo o bloco `PackInfo` e disparando `BadTerminatedPackInfo(...)` ao abrir o arquivo; além disso, `write_file_anti_items` invertia a flag de anti-item e fazia arquivos vazios (`0` bytes) serem ignorados na extração.
  - **Correção em `fm-fs` + upgrade do motor 7z**: atualizado `sevenz-rust2` de `0.20.2` para `0.30.0` (que corrige `PackInfo` com `Option<u32>` e a flag de anti-item) e ajustado `write_sevenz_archive` (`crates/fm-fs/src/archive_ops.rs`) para registrar arquivos de `0` bytes conforme a especificação 7z (`kEmptyStream` + `kEmptyFile`, sem stream empacotado desnecessário). Adicionado teste de regressão `sevenz_store_mode_with_empty_files_and_split_volumes_roundtrips` cobrindo arquivos vazios, payload não vazio com `CRC32 == 0` e divisão em volumes `.7z.001`.

---

## [0.2.0-beta.5] — 2026-12-27

### Adicionado
- **QuickLook flutuante (sem backdrop escuro), minimizável para o rodapé, redimensionável em todas as visualizações e reprodutor de vídeo**:
  - **Botão Minimizar (`─`) em todas as janelas QuickLook (Imagem, Texto, Áudio, Vídeo e PDF)**: envia a visualização para uma **pill interativa na barra inferior direita (`footer.rs`)** sem bloquear a tela, permitindo navegar entre pastas, trocar abas e gerenciar arquivos livremente enquanto a música/áudio continua tocando (com controles `⏮`, `▶/⏸`, `⏭`, cronômetro, `⤢ Restaurar` e `× Fechar` direto no rodapé) ou mantendo textos editados preservados em memória.
  - **Janelas QuickLook flutuantes, arrastáveis e redimensionáveis**: todas as visualizações agora abrem como janelas flutuantes não-bloqueantes (sem escurecer o fundo), arrastáveis pela barra de título e redimensionáveis pela alça no canto inferior direito (`QUICKLOOK_MIN_W`/`QUICKLOOK_MIN_H` com clamp automático à janela principal e adaptação responsiva em tempo real de imagens, textos, PDFs, áudios e vídeos).
  - **Suporte a Vídeo na mesma UI do Player de Áudio (`fm-preview::video`)**: reprodução de `.mp4`, `.mkv`, `.webm`, `.mov`, `.avi`, `.m4v`, `.wmv`, `.flv`, `.ogv` e `.ts` mantendo o binário 100% Rust puro na compilação (pipeline assíncrono opcional via `ffmpeg`/`ffprobe` do sistema + áudio sincronizado em `rodio` 0.21, controles `⏮`/`▶/⏸`/`⏭` dedicados à fila de vídeos da pasta, barra arrastável de seek, botão mudo `M`, pausa automática de quadros de vídeo ao minimizar mantendo o som ativo, e fallback limpo com botão **Abrir externamente** caso `ffmpeg` não esteja instalado); traduzido nos 6 idiomas `.ftl`.
- **Indicador visual de progresso para exclusões em andamento (`Delete`, `Shift+Delete` e `Esvaziar Lixeira`)**:
  - Novo motor iterativo pós-ordem em streaming (`fm-fs::delete_engine`) para exclusão permanente (`Shift+Delete`), movimentação para a Lixeira (`Delete`) e esvaziamento da Lixeira, emitindo contagem de itens removidos e item atual em tempo real (~30 Hz), sem seguir symlinks e com botão **Cancelar** seguro entre arquivos.
  - **Banner não-bloqueante no topo do canvas + pill compacta no rodapé** exibindo as fases *Verificando arquivos em uso*, *Excluindo permanentemente*, *Movendo para a Lixeira* e *Esvaziando Lixeira* com barra animada fluida, contador de itens e tempo decorrido (com debounce anti-flicker de `150 ms` para arquivos únicos instantâneos), pausa automática do watcher `notify` durante a remoção e bloqueio contra exclusões duplicadas concorrentes; traduzido nos 6 idiomas `.ftl`.

### Corrigido
- **Seleção e rolagem automática até o item copiado/movido ao concluir transferências (`fm-app`)**:
  - Ao finalizar qualquer cópia ou movimentação (`Ctrl+V`, arraste no Split View ou arraste sobre uma aba aberta no topo), o diretório de destino seleciona automaticamente os itens recém-copiados/movidos (inclusive quando houve auto-renomeação por conflito `nome (1).ext`) e rola a barra diretamente até eles — tanto no painel ativo/dividido quanto ao clicar em uma aba de fundo que recebeu o arraste.
- **Seleção em caixa (*marquee*), arraste de itens, zoom e troca de abas com QuickLook minimizado (`fm-app`)**:
  - Corrigidas as verificações no canvas (`wrap_marquee`, `wrap_draggable_entry`, `CtrlWheelZoom`) e atalhos (`Ctrl+Q`/`Esc`) para checar `is_quicklook_visible()` em vez de `quicklook_open`, além de preservar a sessão QuickLook minimizada ao alternar abas ou painéis no Split View.

---

## [0.2.0-beta.4] — 2026-12-27

### Adicionado
- **QuickLook aprimorado para Textos (edição com salvamento seguro) e Imagens (zoom, mãozinha 2D e navegação em carrossel `‹`/`›`)**:
  - **Edição de arquivos de texto no QuickLook (`Space`)**: ao abrir um arquivo de texto em pastas comuns e digitar/modificar qualquer conteúdo no editor, surge automaticamente a barra contextual com indicador **"Alterações não salvas"**, botão **Salvar (`Ctrl+S`)** e **Descartar**, usando gravação atômica assíncrona (`VfsProvider::write_bytes`, fora da thread de UI) com preservação de CRLF/quebra final e proteção contra perda de dados ao fechar ou trocar de arquivo; arquivos dentro de cofres `.vault`, compactados, truncados (`> 512 KB`), não UTF-8 ou somente leitura permanecem estritamente somente leitura com aviso explícito.
  - **Zoom e mãozinha 2D no QuickLook de Imagens**: decodificação assíncrona em alta nitidez (até `2048px`) com zoom proporcional (`50%`–`400%`) por botões `- / 100% / +`, `Ctrl + Scroll` e `Ctrl + + / - / 0`, além de arraste livre em 2D com cursor de mãozinha (`Grab`/`Grabbing`) reaproveitando o mesmo motor do leitor de PDF (`wrap_ctrl_wheel_zoom` + `wrap_drag_pan`) e exibição das dimensões originais da foto.
  - **Navegação contínua em carrossel (`‹` / `›`) sem sair do QuickLook**: botões Anterior/Próximo com contador (`n / total`) e wrap-around circular (da última volta para a primeira e vice-versa) tanto para **Imagens** (`←`/`→`, `PageUp`/`PageDown`, `Home`/`End`) quanto para **Arquivos de Texto** (`Alt+←`/`Alt+→`, `Ctrl+PageUp`/`Ctrl+PageDown` ou `←`/`→` com editor desfocado), mantendo a seleção da aba ativa sincronizada; traduzido nos 6 idiomas `.ftl`.
- **Pré-visualização de Áudio no QuickLook (`Space`) com Mini Player 100% Rust (`rodio` + `symphonia`)**:
  - Novo módulo `fm-preview::audio` com decodificação 100% Rust puro para **`.mp3`, `.ogg`/`.oga`, `.flac`, `.wav`, `.m4a` e `.aac`** rodando em thread dedicada (zero bloqueio da UI, compartilhamento permissivo no Windows e reprodução direta em RAM até `64 MiB` para áudios dentro de compactados abertos e cofres `.vault`).
  - Mini player compacto no QuickLook (`Space`) com **auto-play**, botões **Faixa anterior (`⏮`)**, **Play/Pause (`▶/⏸`, teclas `P`/`K`)** e **Próxima faixa (`⏭`)** navegando pelos áudios da pasta atual (com avanço automático ao fim da faixa), **barra de progresso arrastável (`slider`)** e contador **`MM:SS`**; apertar **`Space`** (ou `Esc`/`×`) novamente encerra imediatamente a reprodução e fecha o player.
  - Adicionados `libasound2-dev` no CI/CD Linux (`.github/workflows/ci.yml` e `release.yml`) e `--socket=pulseaudio` no manifesto Flatpak (`packaging/flatpak/dev.vagnarok.FileManager.yml`).
- **Editor Visual de Layout da GUI (`Editar layout`) com arrastar-e-soltar ao vivo e confirmação transacional**:
  - Novo ícone de edição de layout (`icon_sliders_horizontal`) na barra superior esquerda (logo após `← → ↻ [Painel Lateral]`) e botão **Editar layout** em **Preferências → Aparência → Layout**.
  - **Modo de edição transacional (`layout_edit_draft`)**: banner superior com **`Confirmar`**, **`Cancelar` (`Esc`)**, **`Restaurar padrão`** e alternadores rápidos para *Hero Card* e *Rodapé*, além da paleta **Itens disponíveis** (com espaçador flexível `FlexSpacer` e zona para ocultar itens).
  - **Arrastar e soltar blocos/ícones entre barras** (reordenar ou mover livremente entre a Barra Superior e a Barra de Ações do Canvas com linha azul indicadora de inserção e preview flutuante) e **reposicionamento de painéis estruturais** (**Acesso Rápido** Esquerda/Direita, **Inspetor** Esquerda/Direita com adaptação automática dos divisores de redimensionamento, **Barra de Abas** Topo/Abaixo da Navegação e **Barra de Ações** Topo/Rodapé/Oculta), persistido em `config.ui_layout` (`fm-core::layout::UiLayoutConfig`) e traduzido nos 6 idiomas `.ftl`.
- **Redimensionamento de ícones até `260px` na Tabela de Detalhes (`detail_icon_size`)**:
  - O slider **Tamanho dos ícones** no popover de Visualização (assim como `Ctrl + Scroll` e `Ctrl + +` / `-` / `0`) agora funciona também na visualização **Tabela de Detalhes**, permitindo ajustar o tamanho dos ícones e miniaturas de `16px` até `260px` com altura de linha virtualizada dinâmica (`ListDensity::effective_detail_row_height`), carregamento automático de miniaturas GPU e ícones de alta resolução (`Large64`), persistido em `config.detail_icon_size`.
- **Arrastar e soltar arquivos/pastas sobre abas abertas (`Mover` / `Ctrl + Copiar`)**:
  - Quando houver 2 ou mais abas abertas, é possível arrastar qualquer arquivo, pasta ou seleção múltipla diretamente sobre outra aba na barra superior com destaque visual da aba de destino: soltar **recorta/move** para o diretório da aba alvo, e segurar **`Ctrl`** durante o arraste **copia** para o destino (incluindo extração de compactados abertos e verificação de bloqueio de arquivos em uso).

### Corrigido
- **Falha de I/O ao copiar pastas aninhadas com links simbólicos e para unidades NTFS/FUSE/exFAT (`fm-fs::copy_engine` + `fm-fs::linux`)**:
  - Adicionado suporte completo a **symlinks** em `copy_tree` (preservando links para pastas, links para arquivos e links quebrados sem cair em `copy_single_file`, eliminando erros `EISDIR` e `ENOENT` em árvores de projetos/builds como Flutter e C++/thirdparty), com fallback seguro caso o sistema de arquivos de destino não permita criar symlinks e tratamento de symlinks ao importar para cofres `.vault`.
  - Corrigida detecção de conflitos em `resolve_target_path` usando `symlink_metadata` (sem seguir links quebrados), ignorados arquivos especiais (`FIFO`/sockets) para evitar travamentos, e habilitada sobrescrita segura de arquivos somente leitura (ex.: `.git/objects/*`).
  - Tornados `try_ficlone` e `try_copy_file_range_chunk` (`fm-fs::linux`) resilientes a errnos específicos de drivers NTFS (`ntfs3`/`ntfs-3g`), FUSE, exFAT e CIFS, caindo automaticamente para leitura/escrita em streaming em vez de abortar a cópia.

---

## [0.2.0-beta.3] — 2026-12-25

### Adicionado
- **Nova aba de personalização **Aparência** em Preferências (temas, cores de destaque, matiz, imagem de fundo, fonte, escala e densidade)**:
  - Nova aba dedicada **Aparência** em **Preferências** com contador e botão **`Redefinir esta página (N)`**, cartões mini-preview de **Tema** (*Claro*, *Cinza Claro*, *Escuro* e *Sistema*), seletor de **Estilo escuro** (*Obsidian*, *Meia-Noite* e *OLED*), **10 Cores de destaque** clicáveis com validação WCAG AA em `fm-theme::ThemePalette::resolve`, **Matiz do plano de fundo** (*Padrão*, *Neutro*, *Tinta do destaque*, *Contraste reforçado*) e seletor de **Ícones de arquivos**.
  - **Imagem de plano de fundo no canvas** carregada de forma 100% assíncrona via `fm-preview::generate_thumbnail` (sem bloquear a thread de UI, com compartilhamento permissivo no Windows) + slider de **Opacidade do véu** (`55%`–`96%`) e botão **Usar imagem selecionada**.
  - **Fonte** (*Inter*, *Sistema*, *JetBrains Mono* com prévia ao vivo), **Escala da interface** vetorial (`90%`–`130%` via `scale_factor` nativo do Iced 0.14), **Densidade da lista** (*Compacta*, *Padrão*, *Confortável* integrada à virtualização) e botão **Redefinir layout**, tudo persistido retrocompatível em `config.toml` e traduzido nos 6 idiomas `.ftl`.
- **Mini janela (popover) de Ordenação e restauração do botão de ícones do sistema na barra de ações**:
  - Substituídos os dois botões separados (`Ordenar: ...` e `↑/↓`) por um botão compacto (`↑↓ ↑/↓`) que abre o popover **Ordenar por** com alternador segmentado de direção (`↑` / `↓`) e grade em 2 colunas de critérios (**Nome**, **Modificado**, **Tipo**, **Tamanho**, **Criado em** e **Permissões** — novos `SortField::Created` e `SortField::Permissions` em `fm-core`), traduzido nos 6 idiomas `.ftl`.
  - Adicionada rolagem horizontal com a roda do mouse (`BreadcrumbScrolled`) na barra de caminho das pastas (`unified_breadcrumb`) para navegar caminhos longos em janelas menores.
  - Restaurado o botão rápido de alternar **ícones padrão do app / ícones nativos do sistema** (`icon_shapes`) diretamente na barra de ações.
- **Painel Inspetor redimensionável/responsivo e botão de recolher Acesso Rápido na barra superior**:
  - **Inspetor redimensionável com adaptação automática à janela**: adicionada alça vertical arrastável na borda esquerda do painel Inspetor (com destaque visual no hover, clique direito para restaurar a largura padrão e persistência em `config.inspector_width`), adaptação automática (`clamp_inspector_width`) quando a janela principal diminui de tamanho para nunca esmagar a área de arquivos, e ajuste de espaçamento interno + scrollbar fina de `6px` evitando que a barra de rolagem sobreponha os cards de metadados ou o rótulo *"Salvo"*.
  - **Botão de recolher/expandir barra lateral (`Acesso Rápido`) na barra superior**: adicionado o ícone de painel lateral (`icon_panel_left`) logo após `← → ↻` no topo esquerdo da barra de navegação (`Ctrl+B`), recolhendo a barra de Acesso Rápido para o modo compacto apenas com ícones.
- **Remodelagem da barra de navegação, mini janela (popover) de opções de visualização e novo tema Cinza Claro (`SilverMist`)**:
  - **Novo tema oficial `SilverMist` (Cinza Claro)** em `fm-theme` (contraste validado em WCAG AA+), alternável diretamente pelo botão de tema no cabeçalho (`Aether Light` → `Silver Mist` → `Obsidian Flow` → `Aether Light`) e também selecionável individualmente em **Preferências → Aparência**.
  - **Barra de navegação remodelada (`views/header.rs`)**: histórico (`← → ↻`) separado do botão subir (`↑`) + pílula expansiva de breadcrumb com pasta atual em negrito, clique na área vazia ou ícone lápis (`Ctrl+L`) para edição direta, controle segmentado `[Grade | Tabela | ⌄]` e botões compactos de `Dual-Pane (F3)` e `Inspetor (Alt+I)`.
  - **Mini janela (popover) de Opções de Visualização** com seletor visual **Layout** (`Grade` / `Detalhes`), **slider contínuo de tamanho dos ícones (`px`)** com estilos temáticos em `fm-theme` e **5 switches modernos (`toggler`)**: *Mostrar itens ocultos* (`Ctrl+H`), *Usar ícones do sistema*, *Agrupar pastas e arquivos*, *Centralizar itens na grade* e o novo toggle **Mostrar extensões de arquivos** (`config.show_file_extensions`), deixando a barra de ações do diretório limpa e enxuta.
- **Backup e importação da chave criptográfica de cofres `.vault` (`.vgnkey` + Código de Recuperação `VGNK-...`)**:
  - Novo codec Base32 sem ambiguidade + checksum CRC-16 (`fm-core::vault::{encode_recovery_code, decode_recovery_code, VaultKeyBackup}`) e operações em `fm-fs::vault`: exportação com reautenticação obrigatória pela senha atual, gravação atômica de `.vgnkey` (`0600` no Linux, bloqueando salvar dentro do próprio cofre) e recuperação validada por AEAD em `index.vgn` com reconstrução atômica de `vault.vgnmeta` (inclusive se o cabeçalho tiver sido perdido/corrompido após backup ou formatação do PC).
  - Acessível no menu de contexto de cofres `.vault` (*"Fazer backup da chave do cofre..."* e *"Recuperar acesso com chave de backup..."*), no banner do cofre desbloqueado (*"Backup da chave"*) e na tela de cofre bloqueado, com tradução nos 6 idiomas `.ftl`.
- **Detecção nativa de arquivos/pastas em uso por outros programas ou serviços (100% Rust)**:
  - Novo módulo `fm-core::locks` + `fm-fs::file_locks` com detecção 100% Rust nativa em segundo plano (`tokio::task::spawn_blocking` + `CancellationToken`, zero binários externos): **Microsoft Restart Manager (`rstrtmgr.dll`)** + probe rápido de compartilhamento no **Windows** e inspeção direta de `/proc/<pid>/fd`, `/proc/<pid>/cwd`, `/proc/<pid>/comm` e `cgroup` (classificando aplicativos vs. serviços `systemd`) no **Linux**.
  - Bloqueio preventivo estrito ao **Apagar (Lixeira e Exclusão Permanente)**, **Renomear (`F2`)** e **Mover (`Ctrl+X`/`Ctrl+V` ou arraste)** (com fallback automático em erros `ERROR_SHARING_VIOLATION` / `EBUSY`), exibindo o modal **`Arquivo ou pasta em uso`** com os itens bloqueados, os programas/serviços responsáveis (nome amigável, processo, PID e badge de tipo), botão **Tentar novamente** e **Ignorar bloqueados e continuar** em seleções múltiplas (traduzido nos 6 idiomas `.ftl`).

### Corrigido
- **Menu de contexto redimensionável com persistência e reticências (`…`) em linha única**:
  - Adicionada alça lateral arrastável (`6px`) no card do menu de contexto (`views/modals.rs` + `app.rs`, com cursor horizontal, destaque no hover e clique direito na borda para restaurar o padrão), persistindo a largura escolhida em `config.context_menu_width` (`185px`–`380px`, adaptado automaticamente à largura da janela).
  - Rótulos de itens agora se adaptam dinamicamente à largura do menu em linha única com reticências (`…`), evitando cortes secos ou menus excessivamente largos em ações longas de cofres `.vault` e extração.
- **Recorte/rolagem do breadcrumb e rolagem horizontal da barra de ações em janelas menores**:
  - Aplicado `.clip(true)` e rolagem horizontal na pílula de caminho (`unified_breadcrumb` em `views/header.rs`), impedindo que caminhos longos vazem por cima do botão **+ Novo** e mantendo o botão de edição (lápis) sempre visível à direita.
  - Calculado `max_width` responsivo para `toolbar_scroll` em `views/canvas.rs` com base na largura real da janela, barra lateral e Inspetor, restaurando o deslizamento horizontal dos botões de ação com a roda do mouse (`ActionToolbarScrolled`) quando a tela fica menor.
- **Ativação imediata dos ícones nativos do sistema no primeiro clique no Windows**:
  - Inicializado COM em modo STA (`CoInitializeEx(..., COINIT_APARTMENTTHREADED)` com guarda RAII `CoUninitialize`) e adicionada serialização leve (`SHELL_ICON_LOCK`) + retry a frio em `fm-fs::icons::windows` (`SHGetFileInfoW` / `SHGetKnownFolderIDList`), eliminando a falha silenciosa do primeiro lote que exigia clicar novamente no botão de ícones do sistema após instalar no Windows.
  - Reforçado `Message::ToggleSystemIcons` para limpar `in_flight_system_icons` e incrementar `system_icon_generation` ao ativar `IconThemeMode::HostSystem`.
- **Preservação da posição da barra de rolagem ao apagar, renomear, colar ou atualizar (`F5`)**:
  - `refresh_visible_panes`, `reload_matching_dir_tabs` e `Message::Refresh` agora usam recarga in-place (`prepare_tab_for_in_place_reload`) sem ativar `tab.is_loading`, evitando desmontar o viewport `scrollable` e saltar a rolagem de volta ao topo da pasta após apagar ou modificar arquivos.
- **Remoção das opções de compactação dentro de cofres criptografados (`.vault`)**:
  - Removidas as ações de compactação (`Adicionar ao arquivo (.7z)` e `Compactar como...`) e extração do menu de contexto dentro de cofres `.vault` desbloqueados (bem como desabilitado o comando na Command Palette e bloqueado em `collect_writable_selection`), evitando o travamento em `0%` ao tentar compactar arquivos virtuais de cofre.

### Alterado
- **Identidade oficial do desenvolvedor (`VaGNaroK`) e contato (`indialuz42@gmail.com`) na UI, pacotes e Spec Kit**:
  - Substituído o placeholder `"em desenvolvimento"` por **`VaGNaroK`** e adicionada a linha **Contato (`indialuz42@gmail.com`)** na aba **Preferências → Sobre** (nos 6 idiomas `.ftl` e no texto copiado por *"Copiar informações"*), além da detecção automática do **Estágio** (`Alpha` / `Beta` / `Estável`) a partir de `CARGO_PKG_VERSION`.
  - Atualizados os metadados oficiais de autoria, publisher e contato em `Cargo.toml`, `crates/fm-app/Cargo.toml`, `crates/fm-app/build.rs` (Win32 `CompanyName`/`LegalCopyright`), `packaging/linux/dev.vagnarok.FileManager.metainfo.xml` (`<developer>` e `<url type="contact">`), `packaging/windows/vagnarok.iss` (`AppPublisher`/`AppContact`), `README.md`, `ARCHITECTURE.md`, `AGENTS.md` e Spec Kit (`specs/00-spec-index.md`, `specs/04-ui-components-and-views.md` e `specs/05-tech-stack-prototype.md`).

---

## [0.2.0-beta.2] — 2026-12-06

### Adicionado
- **Pré-visualização nativa de PDF no QuickLook (`Space`) e no Inspetor lateral (100% Rust puro)**:
  - Novo módulo `fm-preview::pdf` baseado na crate 100% Rust puro `hayro` (`#![forbid(unsafe_code)]`, zero C/C++), renderizando páginas de documentos `.pdf` (locais, dentro de arquivos compactados ou em cofres `.vault` desbloqueados) fora da thread de UI com cancelamento (`CancellationToken`), limite seguro de `64 MiB`, compartilhamento permissivo no Windows e isolamento de falhas (`catch_unwind`).
  - Modal QuickLook adaptativo com navegação por páginas (`◀ Página X / Y ▶`, `←`/`→`, `PageUp`/`PageDown`, `Home`/`End`) com retorno automático da rolagem ao topo do texto ao mudar de página, controle de zoom proporcional (`50%`–`250%`, botões, `Ctrl++`/`-`/`0` e **`Ctrl + Scroll`** do mouse sem rolar acidentalmente), rolagem vertical/horizontal e arraste livre em 2D com cursor de mãozinha (`Grab`/`Grabbing`) para puxar a página ampliada em qualquer direção, botão *"Abrir no app padrão"*, avisos limpos para PDFs com senha/corrompidos e tradução nos 6 idiomas (MSRV do workspace atualizado para `1.92`).

### Corrigido
- **Reutilização garantida do mesmo canal `Vagnarok Drive` e persistência de sessão entre reinstalações/atualizações**:
  - Reescrita a descoberta de canal em `fm-telegram::channel` (`discover_or_create_drive_channel`) com paginação completa de todos os diálogos ativos (`folder 0`) e arquivados (`folder 1`) — superando o limite anterior de 100 diálogos —, reutilização rápida do canal salvo em cache `redb`, guarda contra criação de canal duplicado em caso de falha de rede/`FLOOD_WAIT` e ranqueamento determinístico (`select_best_drive_channel`) que sempre escolhe o canal `Vagnarok Drive` que já possui arquivos/maior revisão (e, em empate, o canal original mais antigo), resgatando automaticamente canais antigos mesmo quando já houver canais vazios duplicados na conta.
  - Unificado o armazenamento local da sessão cifrada no Linux Flatpak para `$HOME/.local/share/vagnarok-file-manager/telegram` (compartilhado com `.deb` e preservado mesmo ao remover e reinstalar o Flatpak), com migração automática e não-destrutiva a partir do sandbox legado `~/.var/app/dev.vagnarok.FileManager/data/`.

### Alterado
- **Especificação futura (`specs/07-telegram-channel-inbox-import.md`)**:
  - Documentado no Spec Kit (indexado em `specs/00-spec-index.md` e `AGENTS.md`) o design para futura importação incremental de arquivos enviados ou encaminhados diretamente pelo app oficial do Telegram (celular/web) no canal `Vagnarok Drive`, incluindo proteção contra indexação de chunks/segmentos técnicos, compatibilidade com E2EE (`enc: None`), sanitização de nomes e controle anti-flood.

---

## [0.2.0-beta.1] — 2026-12-04

### Adicionado
- **Rolagem horizontal com scroll do mouse na barra de ações do diretório**:
  - A barra de ações superior (`+ Novo`, `Analisar espaço`, operações, zoom, ordenação, filtros, ícones do sistema, Terminal, Favoritos e Inspetor) agora usa um `scrollable` horizontal compacto que permite percorrer todos os ícones rodando a roda do mouse (para baixo/cima), touchpad horizontal ou arrastando a barra discreta em monitores com resoluções menores ou escala DPI elevada (Windows e Linux), mantendo o alinhamento à direita em telas largas.
- **Suporte nativo 100% Rust a `.tar.xz` (`.txz`), `.tar.bz2` (`.tbz2`/`.tbz`) e `.tar.zst` (`.tzst`/`.tar.zstd`)**:
  - Abertura com duplo clique (`ArchiveVfs`), navegação de subpastas, pré-visualização, extração completa/seletiva (incluindo *drag-out* para Acesso Rápido e Dual-Pane) e volumes divididos `.001` para `.tar.xz`/`.txz` (`lzma-rust2`, suporte multi-stream), `.tar.bz2`/`.tbz2`/`.tbz` (`bzip2` via `libbz2-rs-sys` puro Rust, suporte multi-stream) e `.tar.zst`/`.tzst`/`.tar.zstd` (`ruzstd` com leitor multi-frame e frames ignoráveis), além de upgrade do decodificador `.tar.gz` para `MultiGzDecoder`.
  - Novos formatos **`.tar.xz`** e **`.tar.bz2`** na janela **Compactar como...** com níveis de compressão, limite seguro de dicionário LZMA2 (`32 MiB`), suporte a divisão em volumes `.001`, traduções nos 6 idiomas e reconhecimento das novas extensões nos ícones, busca (`fm-index`) e Analisador de Disco.
- **Extração por Drag & Drop de arquivos compactados abertos para a Barra de Acesso Rápido e Dual-Pane**:
  - Ao abrir um arquivo compactado (`.zip`, `.7z`, `.rar`, `.tar`, `.tar.gz`, `.tar.xz`, `.tar.bz2`, `.tar.zst`, inclusive volumes `.001` e arquivos com senha) com duplo clique, agora é possível arrastar arquivos ou pastas selecionadas diretamente para qualquer destino da barra lateral (**Área de Trabalho**, **Documentos**, **Downloads**, **Músicas**, **Imagens**, **Vídeos**, **Público**, **Modelos**, **Pasta Pessoal**, subpastas expandidas da Home, **Favoritos** e **Unidades montadas**) além do painel oposto no **Dual-Pane (`F3`)**.
  - Destaque visual de drop target nos botões da barra lateral (expandida ou recolhida), pill flutuante localizado **`Extrair: <item> → <destino>`** (traduzido nos 6 idiomas) e bloqueio contra navegação acidental ao soltar o mouse para manter o usuário dentro do compactado aberto (o mesmo suporte de drop na barra lateral também beneficia arquivos locais comuns).
- **Sincronização automática ao alternar abas do Vagnarok Telegram Drive**:
  - Clicar nas seções laterais (`Meu Drive`, `Recentes`, `Com estrela`, `Arquivados`, `Lixeira` e `Backups`) agora dispara automaticamente uma atualização + reconciliação remota em segundo plano (`refresh_and_reconcile_catalog`) com debounce anti-flood de `5s`, respeitando transferências/backups ativos e cooldown do canal, mantendo o botão manual de atualizar (`↻`) no canto superior direito para forçar sincronização imediata a qualquer momento.

### Corrigido
- **Padronização de cores do Analisador de Espaço em Disco ao tema do aplicativo**:
  - Substituído o destaque laranja (`status_warning`) pelos tokens primários do tema (`accent_primary`, `accent_surface` e `accent_border`) na janela de scan (ícone circular, subtítulo *"Analisando"* e barra de progresso), no cabeçalho da tela de resultados, na pill minimizada do rodapé e no botão contextual *"Analisar espaço"* da barra de ações.
- **Cores uniformes de ícones e rolagem limpa (sem barra visível) nos menus de contexto**:
  - Padronizados todos os ícones de ações normais nos menus de contexto (arquivos, pastas, barra lateral, unidades, fundo, submenu *Enviar para...*, Telegram Drive e campos de texto) para seguirem uniformemente o token temático `palette.text_secondary` (mantendo `palette.status_error` apenas nas ações destrutivas com texto vermelho).
  - Recalibrada a altura estimada e o limite vertical útil abaixo da origem do clique (`max_card_h`), envolvendo sempre o conteúdo do menu em um `scrollable` vertical com `Scrollbar::hidden()` para que, em janelas ou resoluções menores, o menu nunca corte itens fora da tela e possa ser rolado suavemente com a roda do mouse/touchpad sem exibir barra de rolagem visual.
- **Atalho `Esc` e botão limpar na busca do Vagnarok Telegram Drive**:
  - Pressionar `Esc` dentro do Telegram Drive (Linux e Windows) agora limpa o campo de busca (`search_query`), zera o scroll e restaura as miniaturas visíveis — além de fechar diálogos inline, histórico de versões e menus suspensos abertos —, com botão `×` inline para limpar a busca e suporte ao atalho `Ctrl+K` para focar o campo de pesquisa do Drive.
- **Telegram Drive preso em "Carregando diretório..." ao abrir em nova aba**:
  - Corrigido o fluxo de `OpenInNewTab` (`open_tabs_at`), troca de abas (`TabSelect`), abertura de Dual-Pane (`F3`) e atualização (`F5`) para caminhos virtuais `telegram://`: agora disparam `activate_telegram_tab` (`TelegramDriveMsg::EnsureBootstrapped` / `RefreshCatalog`) em vez de consultar o `LocalFs`, definindo também o título correto da aba (`Telegram Drive`) desde a criação.

### Alterado
- **Blindagem completa de versionamento (Specs + `cut-release.sh` + CI/CD `preflight`)**:
  - Unificada a matriz canônica dos **7 arquivos versionados** em `specs/00-spec-index.md`, `specs/05-tech-stack-prototype.md` e `AGENTS.md` (`Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `README.md`, 1ª tag `<release>` no topo de `packaging/linux/dev.vagnarok.FileManager.metainfo.xml`, fallbacks `AppVersion`/`NumericVersion` em `packaging/windows/vagnarok.iss` e `assemblyIdentity version` em `crates/fm-app/vagnarok.manifest`).
  - Endurecido o job `preflight` em `.github/workflows/release.yml` para bloquear o CI/CD caso qualquer um dos 7 arquivos divirja da tag de release, e atualizado `scripts/cut-release.sh` para validar `README.md` + topo XML do `metainfo.xml` e sincronizar automaticamente `vagnarok.iss` e `vagnarok.manifest`.
- **Especificação futura (`specs/06-vault-permanent-decrypt.md`)**:
  - Documentado o roadmap e as 5 salvaguardas obrigatórias de segurança para a futura funcionalidade **"Descriptografar cofre para pasta comum"** em cofres locais `.vault`, indexada em `specs/00-spec-index.md` e `AGENTS.md`.

---

## [0.1.0-alpha.14] — 2026-12-03

### Adicionado
- **Opção "Definir como plano de fundo" no menu de contexto de imagens (Linux e Windows)**:
  - Novo módulo `fm-fs::wallpaper` (100% Rust nativo, sem dependências externas novas) suportando imagens `.png`, `.jpg`, `.jpeg`, `.bmp` e `.webp` no **Windows** (via Win32 `SystemParametersInfoW` + conversão automática de `.webp` para PNG local) e no **Linux** (GNOME claro/escuro via `gsettings`, KDE Plasma 5/6 Wayland/X11 via `plasma-apply-wallpaperimage`/`qdbus`, Cinnamon, MATE, XFCE, LXQt/LXDE, `swww`/`feh`/`nitrogen` e XDG Desktop Portal em Flatpak).
  - Exibida no menu de contexto apenas para seleção única de imagem fora de cofres criptografados, Lixeira e arquivos compactados, com execução assíncrona fora da thread de UI e tradução completa nos 6 idiomas.
- **Compactação e extração com divisão em volumes (`.001`, `.002`, ...) em `Compactar como...`**:
  - Novo seletor **Dividir em volumes** na janela **Compactar como...** com presets rápidos (`Não dividir`, `100 MB`, `700 MB (CD)`, `1,5 GB`, `1,9 GB (Telegram)`, `4 GB (FAT32)`) e opção **Personalizado...** com suporte a decimais (`,` ou `.`) em `MB` ou `GB` (mínimo `1 MB`), com pré-visualização imediata dos nomes de saída e internacionalização completa nos 6 idiomas.
  - Novo escritor streaming `SplitVolumeWriter` (`Write + Seek`) em 100% Rust puro (`fm-fs`) que grava diretamente nos volumes sequenciais `.7z.001`, `.zip.001`, `.tar.001` e `.tar.gz.001` sem criar cópia temporária duplicada em disco (mantendo arquivo único sem `.001` quando todo o pacote couber em 1 parte e removendo todos os temporários em caso de cancelamento).
  - Novo leitor transparente `SplitVolumeReader` (`Read + Seek`) integrado à navegação virtual, pré-visualização QuickLook e extração (`Extrair aqui`, `Extrair para subpasta` e extração seletiva), detectando automaticamente volumes `.001`/`.002`+ e reconstruindo o fluxo completo mantendo apenas 1 descritor de arquivo aberto por vez (compatível com `7-Zip`, Linux e `FILE_SHARE_*` no Windows).
- **Vagnarok Telegram Drive (`telegram://`, Fase 1 — 100% Rust puro para Linux e Windows)**:
  - Nova crate isolada `fm-telegram` usando MTProto 2.0 nativo (`grammers-client`/`mtsender`/`session` 0.12 com `default-features = false` em `grammers-session` — zero `libsql`/SQLite/C/OpenSSL/WebView), compilando de forma limpa em Linux (`gnu` + Flatpak offline) e Windows (`msvc` + `x86_64-pc-windows-gnu`).
  - **Autenticação direta no estilo TeleDrive (QR Code / Telefone + 2FA)**: card unificado com alternador segmentado `Telefone | Código QR`, **Login Rápido com QR**, botão **Entrar com o aplicativo Telegram** (`tg://login?token=...`), **Copiar link de login** e suporte a credenciais padrão do app via `VAGNAROK_TELEGRAM_API_ID` / `VAGNAROK_TELEGRAM_API_HASH` (build-time, runtime ou override local cifrado em `XChaCha20-Poly1305` com `0600` no Linux e `%LOCALAPPDATA%` no Windows).
  - **Canal privado exclusivo `Vagnarok Drive` e catálogo v1**: descoberta automática (ativos + arquivados) ou criação do canal privado `Vagnarok Drive`, catálogo comprimido `vagnarok_drive_v1 gz:` com chunking *append-stable* e IDs delta base36, e cache persistente em `redb` para hidratação rápida e miniaturas.
  - **Aba dedicada `telegram://` integrada à sidebar e ao Split View (`F3`)**: layout estilo Drive (adaptado aos temas **Aether Light** e **Obsidian Flow Dark**) com botão **`+ Novo`**, seções **Meu Drive**, **Recentes**, **Com estrela**, **Arquivados**, **Lixeira** e **Backups** (Fase 3), medidor de armazenamento, busca, chips de filtro (tipo, data e tamanho), ordenação, grade de cards com miniaturas/modo lista, drag-and-drop de arquivos para upload, abertura via cache temporário, abertura com `FILE_SHARE_*` no Windows, escrita `.part` atômica em downloads e i18n completo nos 6 idiomas.
  - **Fase 2 — Performance, Escala & Integração Split View**:
    - **Downloader concorrente em pipeline (até 3 workers `upload.GetFile`)** em ordem estrita de offset com **step-down adaptativo (`3 → 1`)** em `FLOOD_WAIT`, roteamento automático de DC (`FILE_MIGRATE_X`), renovação automática de `FILE_REFERENCE_EXPIRED` e escrita em lotes de 2 MiB.
    - **Upload multi-segmento automático** (>1,9 GiB free / >3,8 GiB Telegram Premium com detecção de conta Premium) com **checkpoints resumíveis em `redb`** por segmento concluído e reconstrução transparente no download.
    - **Deduplicação `SHA-256` em streaming** com clonagem direta de mensagens no canal `Vagnarok Drive` (0 bytes reenviados).
    - **Progresso ao vivo na UI** (barra GPU com `%`, `MB/s`, `Parte X/Y` e contador `FLOOD_WAIT`), **sync remoto read-only a cada 30s** (checagem leve por revisão do manifesto), **Proxy SOCKS5 opcional em Rust puro** (`grammers-client/proxy`), suporte a **`Ctrl+V` para enviar arquivos copiados** para o Telegram Drive e **download direto para o painel local oposto no Split View (`F3`)**.
  - **Reconciliação bidirecional no botão Atualizar (`↻`)**: ao atualizar o Vagnarok Telegram Drive, o serviço valida os `message_id` do catálogo contra o canal `Vagnarok Drive` em lotes de até 100 IDs por RPC (`channels.getMessages`), removendo automaticamente do manifesto quaisquer arquivos apagados manualmente no app oficial do Telegram (com proteção contra falhas transitórias de rede).
  - **Arquitetura anti-flood / anti-spam para envios em massa e backups (`fm-telegram`)**:
    - Uploader controlado por bloco (`SaveFilePart` sequencial `concorrência = 1` para arquivos `<= 10 MiB`; `SaveBigFilePart` com concorrência `2 → 1` em `FLOOD_WAIT` para `> 10 MiB`), com retry individual por parte respeitando `FLOOD_WAIT`/`FLOOD_PREMIUM_WAIT`/`SLOWMODE_WAIT` até `300s` + jitter aleatório (`0..=250 ms`), reutilização do handle `Uploaded` em retries de `send_message` (sem reenviar os bytes do arquivo) e proteção anti-flood também no envio da miniatura.
    - Respiro em lotes no estilo TeleDrive (**3 arquivos → pausa de 2s**, elevando para **4,5s** durante 2 min após qualquer `FLOOD_WAIT`, com espaçamento suave de `350 ms` intra-lote + jitter), aplicado tanto em **Backups** quanto em filas multi-arquivo (Drag & Drop / `Ctrl+V`).
    - Portão duplo para checkpoints intermediários do manifesto (`>= 20 arquivos` **E** `>= 30s` decorridos sem cooldown ativo), pausa de **`1,1s` + jitter** entre múltiplos chunks em `save_remote_catalog`, limpeza de versões antigas podadas adiada para um lote único ao final do backup e **cooldown persistido por canal em `redb`** (`channel_flood_cooldowns`) respeitado por uploads, flush de catálogo e polling automático de 30s (que agora também pausa durante backups ativos).
  - **Seleção múltipla (clique + arraste marquee), ações em lote e menu de contexto nativo no Telegram Drive**:
    - Seleção em caixa (clicar e arrastar em área vazia da Grade ou Lista com destaque visual e badge de seleção), `Ctrl+Clique`, `Shift+Clique` em intervalo, `Ctrl+A`, duplo clique para abrir pastas/arquivos e barra contextual de ações em lote (`N selecionados` + `Copiar`, `Recortar`, `Colar / Mover aqui`, `Baixar`, `Arquivar`, `Lixeira`, `Restaurar`, `Excluir permanentemente`) posicionada no rodapé do painel para manter o estado e a geometria do marquee estáveis durante todo o arraste; visualização **Tabela de Detalhes** sincronizada com o alternador principal do cabeçalho (`Grade` / `Tabela de Detalhes`) e com cabeçalho de colunas dedicado.
    - Menu de contexto nativo com botão direito em itens (únicos ou multi-selecionados) e no fundo do Telegram Drive (`Abrir`, `Baixar`, `Copiar`, `Recortar`, `Colar / Mover aqui`, `Renomear`, `Favoritar / Remover estrela`, `Arquivar / Desarquivar`, `Versões anteriores`, `Mover para a Lixeira`, `Restaurar`, `Excluir permanentemente`, `Nova pasta`, `Enviar arquivo...`, `Selecionar tudo`, `Atualizar`) + atalhos de teclado `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+A`, `F2`, `Delete`, `Shift+Delete` e `Esc`.
    - Operações em lote no backend (`move_entries_to_folder`, `copy_entries_to_folder` com clonagem 0-bytes no canal, `move_to_trash_many`, `restore_from_trash_many`, `delete_permanently_many`, `set_starred_many`, `set_archived_many`) gravando o manifesto remoto em **1 única** edição para evitar `FLOOD_WAIT`.
  - **Fase 3 — Criptografia Zero-Knowledge (E2EE) & Backups Automáticos**:
    - **Criptografia cliente `VGE1` (`Argon2id` + `XChaCha20-Poly1305`)** em frames AEAD de `512 KiB` com *range seeking* por bloco, canary autenticado salvo no manifesto do canal, chave mantida exclusivamente em RAM (zerada com `zeroize` ao bloquear/sair), botão de status E2EE na barra superior, painel inline de ativação/desbloqueio/bloqueio e badge de cadeado nos cards de arquivos criptografados (omitindo vazamento de miniaturas em texto claro).
    - **Aba `Backups` totalmente funcional**: gerenciamento de pastas locais (seletor nativo Linux/Windows + entrada manual), monitoramento em tempo real via **`notify`** (`inotify` / `ReadDirectoryChangesW`), backup incremental com **manifesto journaled em `redb`** (pula arquivos inalterados por `size+mtime` ou `SHA-256`), **retenção das últimas 5 versões** por arquivo com limpeza automática no canal e painel inline de **Histórico de Versões** para baixar versões anteriores.
- **Suporte nativo completo a Wayland mantendo compatibilidade integral com Xorg (X11)**:
  - Definido `platform_specific.application_id = "dev.vagnarok.FileManager"` na janela Linux (alinhado ao `StartupWMClass=dev.vagnarok.FileManager` do `.desktop`) e incorporado o ícone PNG `vagnarok-128.png` em `window::Settings.icon`, garantindo ícone e agrupamento corretos no dock tanto no Wayland (`app_id`) quanto no Xorg (`WM_CLASS`) e Windows.
  - Modo **CSD Integrado** agora suporta arraste nativo da janela pela barra superior (`window::drag`), duplo clique para maximizar, menu nativo do sistema via clique direito (`window::show_system_menu`) e alças perimetrais invisíveis de redimensionamento nas 4 bordas e 4 cantos (`window::drag_resize`) em Wayland, Xorg e Windows.
  - Adicionada detecção de sessão gráfica em runtime (`fm_fs::DisplayServerKind`: Wayland / X11 / Windows) registrada no log de inicialização, evitando `window::move_to` redundante sob Wayland (preservando centralização no Xorg/Windows) e atualizando `open_as_root` (`pkexec`) para encaminhar `WAYLAND_DISPLAY` + `XDG_RUNTIME_DIR` junto ao fallback `DISPLAY` + `XAUTHORITY` em sessões Wayland híbridas ou Xorg.

### Corrigido
- **Split View, Drag & Drop e resistência a `FLOOD_WAIT` em backups no Vagnarok Telegram Drive**:
  - Corrigido o foco de painel no **Split View (`F3`)** ao clicar em qualquer área ou controle interno do painel do Telegram Drive (sem precisar clicar na barra superior), e alinhado o download no Split View para mirar sempre o painel local oposto.
  - Corrigido o **Drag & Drop** (tanto arrastar arquivos entre painéis no Split View quanto soltar arquivos externos sobre o painel do Telegram Drive) para rotear destinos `telegram://` diretamente para o upload em nuvem (inclusive com E2EE ativa), eliminando o erro *"caminho não encontrado"* do `CopyEngine` local.
  - Eliminado o travamento por `FLOOD_WAIT` em backups e em filas de upload múltiplo (Drag & Drop / `Ctrl+V` com 50–100+ arquivos): o manifesto remoto fixado agora é sincronizado em lotes (a cada 20 arquivos enviados e ao final/cancelamento) em vez de editar a mensagem a cada arquivo, com pacing suave (`400 ms`) entre envios consecutivos e espera cancelável com contagem regressiva e retentativa automática caso o Telegram solicite `FLOOD_WAIT`.
- **Seleção completa do caminho com `Ctrl+L` e `Ctrl+A` na barra de endereço**:
  - Ao acionar `Ctrl+L` (ou o botão de edição de caminho), a barra de endereço agora foca e seleciona todo o caminho automaticamente (`operation::focus` + `operation::select_all`), permitindo apagar ou substituir o diretório de uma só vez.
  - Habilitado `Ctrl+A` (e re-seleção com `Ctrl+L`) diretamente enquanto a barra de endereço está em edição, funcionando de forma consistente no Linux (Wayland/X11) e Windows mesmo logo após montar o campo de texto ou com Caps Lock ativo.
- **Exclusão explícita e permanente dentro de cofres criptografados (zero vazamento na Lixeira do sistema)**:
  - Corrigida a interface dentro de cofres desbloqueados (menu de contexto, barra de ferramentas, tecla `Delete` e Command Palette) para exibir e confirmar explicitamente **"Excluir permanentemente"** com aviso dedicado explicando que itens do cofre não passam pela Lixeira do sistema operacional (Linux/Windows) para evitar vazamento em texto claro.
  - Removido o falso aviso *"Movido para a Lixeira (Ctrl+Z para desfazer)"* e impedida a inserção de ações de desfazer inválidas para arquivos removidos de cofres.
- **Inicialização do canal `Vagnarok Drive` recém-criado (`MESSAGE_IDS_EMPTY`)**:
  - Tratado o retorno RPC `400 MESSAGE_IDS_EMPTY` / `MSG_ID_INVALID` de `channels.getMessages(InputMessage::Pinned)` como ausência de mensagem fixada (`Ok(None)`), permitindo enviar e fixar o manifesto inicial v1 automaticamente na primeira abertura após o login.
- **Login por QR Code com 2FA (`SESSION_PASSWORD_NEEDED`) e estabilidade do token QR no Vagnarok Telegram Drive**:
  - Corrigida a precedência no mapeamento de erros RPC em `fm-telegram` para tratar `SESSION_PASSWORD_NEEDED` (código HTTP/RPC `401`) como `PasswordRequired` antes do fallback de sessão não autorizada (`NotAuthorized`), evitando o falso erro *"sessão não autorizada — faça login novamente"* ao escanear o QR Code em contas com verificação em duas etapas (2FA).
  - Adicionado consumidor dedicado de `pool.updates` para detectar `Update::LoginToken` instantaneamente, mantendo o QR Code estável até a confirmação ou expiração (~27s), desconectando o DC antigo na migração (`LoginToken::MigrateTo`), unificando o 2FA via `Client::check_password` e salvando o peer próprio/estado de updates na sessão cifrada.
- **Versão exibida no Flatpak / Warehouse (AppStream Metainfo) e fallback Inno Setup**:
  - Atualizado `packaging/linux/dev.vagnarok.FileManager.metainfo.xml` com os marcos `0.1.0-alpha.10` a `0.1.0-alpha.13` no topo de `<releases>` (corrigindo o exibidor de versão em gerenciadores Flatpak como Warehouse, GNOME Software e Discover, que ainda exibiam `0.1.0-alpha.9`).
  - Atualizado o fallback `AppVersion` em `packaging/windows/vagnarok.iss` para `0.1.0-alpha.13` e adicionada checagem automática de `metainfo.xml` em `scripts/cut-release.sh` e no checklist de release do `AGENTS.md`.

---

## [0.1.0-alpha.13] — 2026-11-29

### Adicionado
- **Atalho `Ctrl+N` para criar Novo Arquivo**:
  - Mapeado o atalho global `Ctrl+N` (junto ao `Ctrl+Shift+N` para Nova Pasta) para abrir diretamente o modal de criação de arquivo permitindo informar o nome e a extensão desejada, com exibição do atalho também na Command Palette (`Ctrl+Shift+P`) e no `README.md`.
- **Sincronização de dispositivo e status de ejeção segura no rodapé**:
  - `CopyEngine` passou a emitir o estado `JobState::Syncing` e descarregar explicitamente os buffers pendentes do sistema operacional para o hardware de destino ao concluir transferências (`rustix::fs::syncfs` no sistema de arquivos de destino no Linux; `sync_all` / `FlushFileBuffers` nos arquivos gravados no Windows).
  - A barra de informações inferior (rodapé) passa a exibir um aviso âmbar **`Sincronizando dispositivo... Não remova ainda`** durante o *flush* e, ao terminar (em transferências ou operações de arquivo compactado), exibe um badge verde esmeralda **`<Dispositivo> • Dispositivo sincronizado (seguro para ejetar)`** com dispensa automática após 15s (ou manual via `×`), traduzido nos 6 idiomas.
- **Cofres Criptografados Integrados (100% Rust, Linux e Windows)**:
  - Pastas protegidas por senha com derivação **Argon2id**, cifra autenticada **XChaCha20-Poly1305** em chunks de 64 KiB, blobs ofuscados (`blobs/<id>.vgn`), índice cifrado (`index.vgn`) e limpeza de chaves em RAM com `Zeroizing`.
  - Tela de autenticação integrada diretamente no canvas ao abrir um cofre bloqueado, banner superior com contador de auto-bloqueio (`5 min`, `15 min`, `Ao fechar`) e botão **`Bloquear agora`**, atalho global **`Ctrl+Shift+L`**, criação de novos cofres, conversão de pastas existentes (**Criptografar em Cofre...**) e troca de senha.
  - **Proteção anti-vazamento**: quando bloqueado, oculta contagem de subitens, datas, permissões, MIME, hash e miniaturas; quando desbloqueado, mantém miniaturas e previews exclusivamente em RAM (sem gravar em `thumbs.redb`, `telemetry_v1.redb`, `notes_v1.redb`, `recent://` ou `session_tabs`) e expurga temporários e caches ao bloquear.
- **Notas e Tags anexadas a arquivos e pastas (estilo TagSpaces)**:
  - Seção **Notas & Tags** no Inspector lateral com editor de texto (`text_editor`), salvamento automático com debounce e indicador de status (`Salvando...` / `Salvo`), tags coloridas removíveis, seletor de cores (`Blue`, `Green`, `Amber`, `Red`, `Purple`) e atalho **"Adicionar / Editar nota..."** no menu de contexto.
  - Persistência híbrida em background (`fm-telemetry::NotesStore`): modo portátil **Sidecar (`.ts/<nome>.json`)** (oculto automaticamente via `FILE_ATTRIBUTE_HIDDEN` no Windows e leitura compartilhada segura) com fallback/alternância para **Local DB (`redb`)**, além de realocação automática ao renomear arquivos/pastas.
  - Exibição de pílulas de tags nos cards do Grid com quebra automática em múltiplas linhas e filtro instantâneo no `Ctrl+K` (`tag:<nome>`, `nota:<texto>` / `note:<texto>`, `has:nota` / `has:note`), traduzido nos 6 idiomas suportados.
- **Restauração de sessão multi-aba e Dual Pane (`RestoreSession`)**:
  - Nova opção **"Restaurar abas da sessão"** em **Preferências → Geral → Pasta inicial** (`StartupLocation::RestoreSession`), restaurando ao abrir todas as abas válidas, a aba ativa e o painel direito do Dual Pane da sessão anterior.
- **Auto-scroll na seleção por caixa (marquee)**:
  - Rolagem automática próxima às bordas superior e inferior durante seleção por arraste, tanto em janela única quanto em Dual Pane.
- **Barra de navegação e breadcrumbs mais confortáveis**:
  - Aumento da altura da barra (`NAVBAR_HEIGHT`) e da área clicável dos botões de navegação, Home, segmentos do caminho, setas de submenu (`>`) e `Ctrl+L`.

### Corrigido
- **Dimensão padrão e ajuste de conteúdo na janela de Propriedades**:
  - Aumentado o tamanho padrão da janela flutuante de Propriedades para `640 × 600` (e `620 × 430` para seleção múltipla), exibindo toda a aba **Geral** — incluindo datas e a barra de **Propriedades rápidas / Configurações avançadas** — já na abertura sem precisar redimensionar manualmente.
  - Adicionado espaçamento direito interno no `scrollable` (com barra de rolagem fina de `6px`), recorte limpo (`clip`) nas colunas de metadados e quebra de linha responsiva no aviso de cofre bloqueado, evitando que valores como `(0 bytes)` ou botões fiquem sobrepostos ou cortados pela barra lateral.
- **Privacidade de metadados na janela de Propriedades de cofres bloqueados**:
  - Ao abrir **Propriedades** em uma pasta `.vault` bloqueada, a janela não executa mais varredura de tamanho, leitura de `extra_info`, telemetria ou ACL NTFS e oculta completamente **Tamanho**, **Conteúdo**, **MIME**, datas (**Criado**, **Modificado**, **Acessado**), permissões (`drwxr-xr-x`, dono/grupo, ACL NTFS) e edição de atributos nas abas **Geral**, **Segurança**, **Histórico**, **Metadados** e **Permissões**, exibindo o aviso de cofre bloqueado com ação direta para **Desbloquear Cofre**.
  - Em cofres **desbloqueados**, a aba **Geral** passa a calcular tamanho lógico e contagem real de itens a partir do índice descriptografado em RAM (`VaultSessionManager::logical_recursive_size`) sem gravar no cache `redb`, e `compute_paths_size_cached` passou a ignorar subpastas `.vault` aninhadas ao calcular pastas pai.
  - Sincronização em tempo real do ciclo de vida: desbloquear um cofre atualiza automaticamente janelas de Propriedades abertas para aquela raiz, enquanto bloquear (manualmente ou por auto-lock) fecha janelas de itens internos e purga da RAM todos os metadados da raiz `.vault`.
- **Progresso em tempo real e proteção contra exclusão acidental de cofres `.vault`**:
  - Transferências envolvendo cofres (Host ↔ Cofre e Cofre ↔ Cofre) agora medem o total de bytes antecipadamente e emitem progresso em *streaming* a cada chunk de `64 KiB` criptografado/descriptografado, animando a barra de progresso no topo e a contagem crescente de megabytes antes do estado `Syncing`.
  - Cofres `.vault` **bloqueados** ou que contenham **arquivos criptografados** não podem mais ser excluídos nem enviados para a Lixeira diretamente pelo gerenciador (incluindo tentativas de excluir uma pasta pai que contenha um cofre protegido), retornando `FsError::VaultProtected` com aviso explícito no rodapé.
- **Feedback visual e tratamento de colisões de nome ao criar ou renomear itens (incluindo cofres)**:
  - Adicionado o erro estruturado `FsError::AlreadyExists` em `fm-core`/`fm-fs`, diferenciando corretamente no cofre e no sistema comum se o conflito é com uma pasta ou um arquivo com o mesmo nome exato (e impedindo sobrescrita silenciosa ao renomear arquivo no POSIX).
  - Os modais de **Nova Pasta / Novo Arquivo** e **Renomear** agora permanecem abertos em caso de nome inválido ou colisão, exibindo um banner de erro embutido e mantendo o foco no campo de texto.
  - Avisos/erros de status no rodapé (`status_notice`) passaram a ser exibidos em pílula compacta de linha única com truncamento seguro e botão de fechar (`×`), evitando corte em barras estreitas.
- **Colisões de cópia, bloqueio ao mover e sincronização em cofres criptografados**:
  - Cópia de arquivos na mesma pasta dentro de um cofre (`Ctrl+C` → `Ctrl+V`) ou colisões com política `RenameAuto` passam a gerar sufixos incrementais (`arquivo (1).ext`) em vez de sobrescrever o item ou falhar em nomes já usados por pastas.
  - Mover uma pasta `.vault` desbloqueada bloqueia automaticamente sua sessão na origem para evitar sessões órfãs após a movimentação.
  - Transferências destinadas a subpastas virtuais dentro de cofres em unidades externas (ex.: pendrive) passaram a sincronizar a raiz real do cofre no sistema de arquivos antes de sinalizar conclusão (`syncfs`), garantindo descarga segura de buffers.
  - Adicionados testes unitários automatizados em `fm-fs` cobrindo cópia no mesmo diretório, transferência cruzada Host ↔ Cofre, bloqueio ao mover, criptografia de pasta com remoção da origem, limpeza do diretório temporário de abertura externa e detecção de adulteração AEAD (`Poly1305`).
- **Abertura externa de arquivos de cofres no Flatpak**:
  - No sandbox Flatpak (`FLATPAK_ID`), o *staging* controlado de arquivos de cofres para aplicativos externos passou a usar `$XDG_CACHE_HOME/vault-stage` (com permissão `0700`) em vez de `/tmp` privado do container, garantindo acesso pelo aplicativo do host e remoção segura ao bloquear o cofre ou encerrar o app.
- **Contagem de itens das pastas (`DIR` vs contagem real)**:
  - Contagem de subdiretórios (`child_dirs`) passou a priorizar `visible_entries` (com limite ampliado para `256`) em vez de `raw_entries`, evitando que pastas ocultas ocupassem o limite e deixassem pastas visíveis exibindo `"DIR"`.
- **Escala da aba Permissões na janela de Propriedades**:
  - Listas de usuários/grupos e permissões NTFS passam a escalar proporcionalmente ao aumentar a altura da janela de Propriedades (inclusive em tela cheia).

---

## [0.1.0-alpha.12] — 2026-11-26

### Adicionado
- **Quick Jump (`Ctrl+P`)**:
  - Navegação instantânea para qualquer pasta pelo atalho `Ctrl+P` (ou pela Command Palette), combinando candidatos em memória (subpastas da aba atual, favoritos, locais do sistema, unidades, histórico e saltos recentes) com busca BFS assíncrona de diretórios no `fm-index`.
  - Ranking fuzzy com prioridade por correspondência exata/prefixo e origem, suporte a `↑`/`↓`, `Enter` (aba atual) e `Ctrl+Enter` / botão **Nova aba**.
- **Minimização da Busca Profunda / `"Pesquisar contendo..."` & Otimização Paralela**:
  - Botão **Minimizar** no cabeçalho do modal de Busca Avançada com pill interativa no rodapé (`deep_search_minimized_pill`), permitindo navegar livremente pelo app enquanto a varredura continua em segundo plano.
  - Varredura de conteúdo paralelizada com `rayon`, abertura única por arquivo, descarte antecipado de extensões binárias conhecidas e scan ASCII sem alocação por linha.
- **Command Palette (`Ctrl+Shift+P`)**:
  - Paleta de comandos global acessível de qualquer tela pelo atalho `Ctrl+Shift+P` (ou fechável com `Esc` / `Ctrl+Shift+P`) para acionar ações de **Navegação**, **Busca**, **Arquivos**, **Visualização** e **Ferramentas** sem usar menus.
  - Busca fuzzy instantânea via `nucleo-matcher` sobre título, categoria, palavras-chave e atalhos, com priorização de ações recentes, habilitação contextual por estado (seleção, clipboard, desfazer, abas), badges de atalho (`kbd`) e navegação por teclado (`↑`/`↓` e `Enter`).
- **Busca Avançada, `"Pesquisar contendo..."` & Filtros Rápidos (`Ctrl+K`)**:
  - **Busca no conteúdo dos arquivos (`"Pesquisar contendo..."`)**: campo dedicado no modal `Ctrl+Shift+F` (e atalho direto no menu de contexto de pastas/Acesso Rápido) com leitura assíncrona em streaming sem indexação prévia, detecção automática de binários (byte `NUL`), toggles de **Diferenciar maiúsculas (`Aa`)** e **Regex (`.*`)**, abertura compartilhada segura no Windows (`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`), exibição dos trechos encontrados (`L<n>`) e **anel de progresso animado** abaixo do texto de carregamento.
  - **Busca por Regex, Metadados, Tamanho e Data**: filtragem em cascata no `fm-index` (nome/regex → extensão → tamanho e data → categoria/MIME por extensão + *magic bytes* → conteúdo) e suporte à sintaxe inline (`contendo:"..."`, `ext:rs`, `>5MB`, `7d`, `type:image`, `regex:...`), com traduções nos 6 idiomas suportados.
  - **Filtros rápidos em memória (`Ctrl+K`)**: `apply_tab_filter` agora interpreta tokens instantâneos na aba ativa (`ext:rs`, `>5KB`, `hoje`, `7d`, `30d`, `type:image`, `regex:...`) combinados com ranking fuzzy sem tocar no disco.
- **Analisador de Espaço em Disco & Arquivos Grandes**:
  - Botão contextual **`Analisar espaço`** na barra superior do canvas ao selecionar uma ou mais pastas, além de acesso pelo menu de contexto de pastas, fundo do diretório, discos/unidades e Acesso Rápido/Favoritos da barra lateral.
  - **Janela de varredura em tempo real**: anel animado, card *Item atual*, barra de progresso, métricas (*Arquivos verificados*, *Dados verificados*, *Tempo decorrido*), minimização para pill no rodapé e cancelamento imediato.
  - **Visão pós-varredura com gráficos e limpeza**: mapa proporcional (*Treemap*) clicável, gráfico de barras horizontais com *drill-down* e breadcrumbs, distribuição por tipo de arquivo, lista virtualizada com checkboxes, filtros por tamanho (`Todos`, `>100MB`, `>1GB`, `>5GB`) e busca, totalizador ao vivo de espaço a liberar e exclusão via **Mover para Lixeira** (com `Ctrl+Z`) ou **Excluir permanentemente**.
- **Emblema de seta em links simbólicos e atalhos (`.lnk`)**:
  - Ícones de pastas, arquivos e miniaturas que são symlinks ou atalhos `.lnk` agora exibem o emblema circular com seta no canto inferior direito (nos modos de ícones padrão e do sistema).
- **Ação `"Abrir local do destino"` no menu de contexto**:
  - Para symlinks e atalhos `.lnk` (inclusive na Área de Trabalho), navega diretamente para a pasta onde o destino real está armazenado e já o deixa selecionado (com resolução via `IShellLinkW` no Windows e `canonicalize` no Linux).

### Melhorado e Corrigido
- **Miniaturas de imagens em pastas médias e grandes**:
  - Substituída a limpeza total do cache de miniaturas (`gpu_thumbnails.clear()`) por remoção incremental FIFO/LRU com limite ampliado para `512` entradas, e encadeamento automático de novos lotes ao concluir `in_flight_thumbs`, evitando miniaturas faltando ao abrir pastas com dezenas de fotos.
- **Ícones reais por arquivo para atalhos e executáveis (Windows & Linux)**:
  - `SystemIconKey::FilePath` passa a consultar o caminho real de `.lnk`, `.exe`, `.ico`, `.url`, `.msi` (via `SHGetFileInfoW` no Windows) e `.desktop` (via `Icon=` no Linux) em vez de usar um ícone genérico da extensão.
- **Navegação `Ctrl+K` → `↓` → `Enter` e foco de aplicativos externos**:
  - Pressionar `Enter` na barra de filtro rápido (`Ctrl+K`) após selecionar um item com `↓` agora abre a pasta/arquivo selecionado em vez de abrir a Busca Profunda.
  - `spawn_detached` no Linux remove `DESKTOP_STARTUP_ID` e `XDG_ACTIVATION_TOKEN` herdados para que terminais e visualizadores externos abram em primeiro plano.
- **Breadcrumbs de navegação maiores no Analisador de Espaço em Disco**:
  - Aumentado o tamanho da fonte (`13px`), espaçamento e área de clique dos breadcrumbs de *drill-down* em chips com quebra automática de linha para facilitar a navegação entre níveis.
- **Execução direta de `.AppImage` e binários ELF no Linux**:
  - `open_default` agora executa diretamente arquivos `.AppImage` e binários ELF marcados com permissão de execução (`+x`) em processo desacoplado, exibindo feedback claro se faltar permissão de execução e mantendo documentos comuns (inclusive em montagens FAT32/NTFS) abrindo via aplicativo padrão.

---

## [0.1.0-alpha.11] — 2026-11-22

### Adicionado
- **Janelas de Propriedades flutuantes, não-bloqueantes e simultâneas**:
  - Remoção do fundo opaco/escurecido em Propriedades: o gerenciador de arquivos atrás permanece 100% visível e clicável enquanto Propriedades está aberto.
  - Suporte a **múltiplas janelas de Propriedades abertas ao mesmo tempo** com z-order independente (clicar traz para o topo), posicionamento automático lado a lado quando há espaço (ou cascata suave em telas menores), arraste/redimensionamento individual e deduplicação por caminho.
- **Editor nativo de permissões NTFS (ACL) no Windows (`Win32`)**:
  - Interface de permissões no padrão Windows na aba **Propriedades → Permissões** com lista de usuários/grupos (SIDs reais), permissões independentes de *Permitir*/*Negar* (*Controle total*, *Modificar*, *Ler & executar*, *Leitura*, *Gravar*), indicador de herança e fluxo unificado **Confirmar / Cancelar (reverte alterações) / Aplicar**.
- **Editor de permissões POSIX modernizado no Linux**:
  - Nova aba **Propriedades → Permissões** no Linux com proprietário e grupo, presets rápidos, cálculo octal e simbólico ao vivo, bits especiais (`setuid`, `setgid`, `sticky`) e opção de aplicação recursiva em pastas.
- **Fechar qualquer painel no modo dividido (`Dual-Pane Split View`)**:
  - Botão sutil `×` adicionado também no cabeçalho do painel esquerdo; ao fechar o painel esquerdo, o painel direito é promovido para o painel principal preservando abas abertas, histórico, seleção e posição de rolagem.
- **Arrastar e copiar itens de dentro de arquivos compactados para outro painel**:
  - Permite arrastar ou copiar entradas específicas de dentro de `.zip`, `.tar.*`, `.7z` e `.rar` abertos diretamente para o outro painel no modo dividido ou para outra pasta, extraindo apenas os itens selecionados.
- **Troca de abas com a roda do mouse**:
  - Rolar o scroll sobre a barra de abas alterna entre as abas abertas.
- **Inicialização em aba única na Home, última pasta visitada e Preferências rolável**:
  - Inicia por padrão com uma única aba na pasta Home, com opção nas Preferências para reabrir a última pasta visitada (persistida ao fechar) e rolagem vertical na janela de Preferências.

### Melhorado e Corrigido
- **Desacoplamento de aplicativos externos abertos pelo gerenciador**:
  - Aplicativos externos (VLC, editores, terminais, `Abrir como root`) agora são iniciados em sessões/grupos de processos independentes (`setsid()` via `rustix` no Linux e `CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB` no Windows), permanecendo abertos quando o Vagnarok File Manager é fechado.
- **Correção na alternância de ícones do sistema no painel principal**:
  - Desacoplada a resolução global de ícones do sistema do token de cancelamento de navegação entre abas (impedindo envenenamento permanente de `system_icon_misses`), com limpeza de misses ao ativar ícones do sistema e suporte também no cabeçalho de Propriedades.
- **Seleção em caixa (marquee) precisa após mudança de altura do conteúdo**:
  - Restringido `scroll_y` ao limite físico do conteúdo no viewport (`clamp_scroll_y`), corrigindo deslocamentos no hit-test após fechar o modo dividido, redimensionar a janela, alterar zoom ou filtrar.
- **Menu de contexto de arquivos compactados**:
  - Truncamento da sugestão de subpasta longa e clip nos rótulos do menu de contexto.

---

## [0.1.0-alpha.10] — 2026-11-20

### Adicionado
- **Modo de Tela Dividida (`Dual-Pane Split View`, atalho `F3`)**:
  - Botão de divisão na barra superior (`F3`) que divide o canvas em dois painéis independentes (esquerdo e direito), cada um com cabeçalho próprio, histórico (`Voltar`, `Avançar`, `Subir`), scroll virtualizado independente e divisor central redimensionável (com clique direito para resetar em `50% / 50%`).
  - **Drag & Drop interno entre painéis e subpastas**: arrastar itens selecionados entre o painel esquerdo e o direito (ou sobre subpastas) move por padrão ou copia ao segurar `Ctrl`, com pill visual flutuante indicando a operação e o destino.
- **Arquivos Recentes (`recent://`) e opção de privacidade em Preferências**:
  - Novo atalho **"Recentes"** no Acesso Rápido da barra lateral (abaixo de *Início*), listando até 100 arquivos abertos recentemente em ordem MRU com caminhos reais em disco (suportando miniaturas, QuickLook `Espaço`, Inspector `Alt+I`, Abrir Com e Propriedades).
  - Ações contextuais dedicadas em `recent://`: **"Abrir local do arquivo"** (navega até a pasta pai e seleciona o item), **"Remover dos recentes"** e botão **"Limpar recentes"** na barra de ações e nos menus de contexto.
  - Opção **"Mostrar arquivos recentes"** (`ON` / `OFF`) e botão **"Limpar recentes"** em **Preferências → Geral**: ao desativar (`OFF`), oculta o item da barra lateral, limpa o histórico, interrompe o registro e redireciona abas abertas em `recent://` para `Início`.
- **Verificador de Atualizações Estáveis (GitHub Releases)**:
  - Verificação assíncrona em background (2,5 s após iniciar, com intervalo de 24 h) e botão manual **"Verificar atualizações"** em **Preferências → Sobre**, comparando SemVer estrito e **ignorando pré-lançamentos (`alpha`/`beta`/`rc`) e drafts**.
  - Banner discreto no topo do canvas quando uma nova versão estável está disponível, com botão **"Baixar atualização"** (abrindo a página oficial da release no navegador), opção de ignorar a versão e chave `ON`/`OFF` em **Preferências → Geral**.
  - Hardening de upgrade nos instaladores Windows (`Inno Setup` com `CloseApplications=yes`, `UsePreviousAppDir=yes` e `VersionInfoVersion`) e Linux (`.deb`, Flatpak e AppImage).
- **Menu de contexto em todas as caixas de texto (`Recortar`, `Copiar`, `Colar`, `Selecionar tudo`)**:
  - Clique com o botão direito em qualquer `text_input` do aplicativo (Busca rápida, Busca profunda, Barra de endereço `Ctrl+L`, Renomear, Nova pasta/arquivo e Propriedades) abre menu contextual nativo preservando a seleção UTF-8 e o cursor.
- **Abertura de múltiplas pastas selecionadas em novas abas**:
  - Ao selecionar várias pastas e clicar em **"Abrir em nova aba (N)"** no menu de contexto, todas as pastas selecionadas são abertas em abas separadas de uma só vez.
- **Botão `Colar` sempre acessível na barra de ações com fallback da área de transferência do SO**:
  - Permite colar arquivos copiados tanto internamente quanto de gerenciadores externos do sistema (`x-special/gnome-copied-files`, `text/uri-list` e caminhos absolutos), limpando o badge numérico imediatamente após colar ou ao pressionar `Esc`.

### Melhorado e Corrigido
- **Performance de cópia/movimentação em SSDs NVMe (`CopyEngine` + UI + Watcher)**:
  - Coalescência e throttling de eventos `JobProgress` no worker (~30 Hz), eliminando o gargalo de milhares de redesenhos por segundo na thread de UI do Iced.
  - Buffer de streaming ampliado de `256 KiB` para `4 MiB` no fallback de cópia e remoção de `stat` duplo por arquivo.
  - Suspensão de recarregamentos repetidos do watcher de diretório e de varreduras recursivas de tamanho (`compute_folder_size_cached`) enquanto uma transferência está ativa.
- **Busca Profunda (`Ctrl+K`) com travessia BFS e filtro inteligente**:
  - Substituída a travessia em profundidade (DFS) por **busca em largura (BFS)** priorizando pastas mais rasas antes de subárvores profundas.
  - Ignora caches ocultos pesados (`.cache`, `.local`, `.cargo`, `.rustup`, `node_modules`, `target`) quando `show_hidden` está desativado e pontua exclusivamente pelo nome do arquivo/pasta (evitando falsos positivos pelo caminho do diretório pai).
- **Visual e seleção do Grid no estilo Nemo + contraste de seleção de texto**:
  - Rótulos de arquivos e pastas no modo Grade quebram em até 2 linhas com hitbox restrita ao ícone e ao texto (sem card ou caixa de hover ao redor), facilitando a seleção em caixa (marquee) entre itens.
  - Aumentado o contraste do destaque de texto selecionado (`selection_bg`) em `text_input` nos temas escuro (`ObsidianFlow`) e claro (`AetherLight`).

---

## [0.1.0-alpha.9] — 2026-11-20

### Adicionado
- **Extração de arquivos protegidos por senha (`.zip`, `.7z`, `.rar`) com modal dedicada**:
  - Habilitada feature `aes-crypto` em `zip` (suporte completo a **WinZip AES-128/192/256** e **ZipCrypto** tradicional), além de passagem de senha e tratamento completo em **7-Zip (`sevenz-rust2` AES-256)** e **RAR (`unrar-rs` RAR4/RAR5, volume único e multi-volume)**.
  - Nova janela modal centralizada **"Arquivo protegido por senha"** com campo mascarado, botão para mostrar/ocultar senha, submissão por `Enter`, cancelamento por `Esc`, feedback imediato de senha incorreta e limpeza de subpasta vazia recém-criada em caso de cancelamento ou erro de senha.
  - Listagem virtual de `.zip` protegidos por senha agora usa `by_index_data` para exibir os nomes internos sem ocultar o conteúdo.
- **Propriedades agregadas para seleção múltipla**:
  - Ao selecionar 2 ou mais pastas/arquivos e abrir **Propriedades**, o modal exibe o resumo da seleção (`X pastas, Y arquivos`), o diretório pai comum e calcula recursivamente em background (`compute_paths_size_cached`, cancelável e com cache `redb`) o **tamanho total somado**, a barra de proporção no volume e a contagem total de itens.
- **Melhorias na seção Unidades da barra lateral**:
  - Deduplicação de disco-pai quando há partições filhas no `lsblk` (eliminando entradas duplicadas como `sdc` + `sdc1`), herdando o modelo físico do disco (`MODEL`).
  - Ordenação inteligente (`Root (/)` / `C:` primeiro → mídias removíveis/ISOs montadas → partições montadas → desmontadas), layout limpo em 2 linhas com desambiguação seletiva do dispositivo em nomes parecidos (`JOGOS`/`Jogos`, `Download`/`Downloads`) e tooltip rico com modelo do disco, dispositivo, sistema de arquivos e espaço.

### Melhorado e Corrigido
- **Contraste de texto no tema claro (`AetherLight`)**: escurecidos `text_secondary` (`#64748B` → `#334155`) e `text_muted` (`#94A3B8` → `#475569`) em `fm-theme`, garantindo leitura nítida e conformidade WCAG AA+ em toda a interface e modais (validado por teste unitário de contraste).
- **Reset de filtro por extensão com `Esc`**: pressionar `Esc` no canvas agora limpa tanto a busca quanto o filtro de extensão ativo e zera a caixa **Filtrar**, retornando à visualização completa de diretórios e arquivos.
- **Modos de visualização simplificados**: removida a visualização **Colunas (Miller)**, mantendo **Grade** e **Tabela de Detalhes**, com migração automática (`#[serde(alias = "Columns")]`) para configurações antigas salvas em `config.toml`.

---

## [0.1.0-alpha.8] — 2026-11-20

### Adicionado
- **Montagem de imagens de disco (`.iso` e `.img`) e melhorias em Mídias Removíveis (Linux, Flatpak e Windows)**:
  - Nova opção **Montar imagem de disco** no menu de contexto de arquivos `.iso` e `.img`: monta em modo somente leitura (`udisksctl loop-setup` no Linux/Flatpak sem root; Win32 nativo `OpenVirtualDisk` + `AttachVirtualDisk` no Windows) e **abre automaticamente em uma nova aba**.
  - Desmontagem limpa de imagens (com `udisksctl loop-delete` no Linux) e ação **Remover com segurança** (`udisksctl power-off` no Linux; `DeviceIoControl` nativo sem PowerShell no Windows) com ícone dedicado `OpticalOrIso` na barra lateral.
  - **Detecção automática de hotplug** em background (`watch_drives_stream`) atualizando a barra lateral ao conectar/remover pendrives ou montar ISOs, e liberação automática de todas as abas/watchers dentro do volume antes de desmontar.
- **Desfazer (`Ctrl+Z`) para Lixeira e Renomeações**:
  - Pilha de desfazer LIFO (`Ctrl+Z` e opção no menu de contexto do fundo do diretório) para restaurar imediatamente pastas e arquivos enviados para a Lixeira (inclusive a partir do Buscador de Duplicados) e desfazer renomeações simples ou em lote.
  - Seleção determinística da entrada mais recente (`time_deleted`) em `trash_bin` evitando colisões quando itens de mesmo nome já foram apagados anteriormente.
- **Submenu em cascata `Enviar para... ▸` para Atalhos / Links Simbólicos**:
  - Abertura ao passar o mouse (com inversão automática perto das bordas da janela) oferecendo **Criar atalho na Área de Trabalho** e **Criar link simbólico aqui** (Linux) / **Criar atalho aqui** (Windows).
  - Links simbólicos POSIX nativos no Linux/Flatpak (com fallback de `XDG_DESKTOP_DIR`) e atalhos `.lnk` nativos via Win32 COM (`IShellLinkW` + `IPersistFile`) no Windows, sem exigir privilégios de administrador e com proteção contra sobrescrita.
- **Seleção contínua por teclado (`Shift + Setas` e `Shift + Home/End`)**:
  - Estende, contrai e inverte seleções respeitando a ordem visual das bandas no modo Grade (além de Lista e Colunas), com suporte a `Ctrl+Shift+Setas` aditivo e auto-scroll.
- **Filtro customizado por extensão no menu Filtrar**:
  - Substituída a lista estática de extensões por uma caixa de texto com foco automático e exemplo (`ex: .exe, .zip...`), suportando uma ou múltiplas extensões em tempo real.

### Melhorado e Corrigido
- **Menu de contexto mais limpo e posicionamento inteligente**:
  - Exibe apenas **Renomear** quando 1 item está selecionado e apenas **Renomear em lote** quando 2+ itens estão selecionados.
  - Inverte automaticamente o menu para cima/esquerda próximo às bordas da janela e remove o limite artificial de `460px`, evitando barras de rolagem desnecessárias.
- **Exclusão e edição de arquivos compactados reais**: corrigido guarda `is_inside_archive_path` para permitir enviar para a Lixeira, excluir, renomear e abrir propriedades de arquivos `.zip`/`.7z`/`.rar` reais em disco, mantendo entradas internas virtuais somente leitura.
- **Correções no Flatpak**: roteamento de Lixeira (`gio trash`) e abertura padrão (`gio open` / `xdg-open` no host), limpeza de `[Removed Associations]` em `mimeapps.list` e confirmação de exclusão pela tecla `Enter`.

## [0.1.0-alpha.7] — 2026-11-19

### Adicionado
- **Abrir com... (`Open With`) e associação por tipo de arquivo**:
  - Descoberta nativa de aplicativos no Linux (`.desktop` / `mimeapps.list`) e Windows, execução personalizada com seletor de executável integrado, definição de aplicativo padrão por MIME/extensão e restauração para os padrões do sistema na aba **Abrir com** de Propriedades e no menu de contexto.
- **Renomeação em Lote (`Bulk Rename`) nativa e amigável**:
  - Acionada via `F2` / toolbar (`sel_count > 1`) ou menu de contexto (**Renomear em Lote...**), com cartões visuais marcáveis (**Procurar e Substituir** com escopo por início/fim de nome ou palavra, **Remover**, **Inserir**, **Maiúsculas/Minúsculas**, **Numeração Sequencial**, **Mudar Extensão** e **Regex opcional** recolhido em opções avançadas).
  - Preview em tempo real **virtualizado**, leitura assíncrona *lazy* de metadados **EXIF** e **ID3**, detecção de colisões (inclusive case-insensitive), planejador topológico em 2 fases para ciclos de troca e ação **Desfazer última renomeação**.
- **Extração de arquivos (`.zip`, `.tar`, `.tar.gz`/`.tgz`, `.7z`, `.rar`) e Compactação ("Compactar como...")**:
  - Opções no menu de contexto para **Extrair aqui**, **Extrair em subpasta (`<nome>/`)** — incluindo descompactação de `.rar` (RAR4/RAR5 e volumes `.partN.rar`) em 100% Rust puro com proteção anti-*Zip-Slip* — e atalho **Adicionar ao arquivo `.7z`**.
  - Janela flutuante **Compactar como...** com dropdown de formato (`.7z`, `.zip`, `.tar`, `.tar.gz`) e dropdown de nível de compressão (`Armazenar`, `Mínimo`, `Normal`, `Máximo`), **botão Minimizar** para liberar toda a janela principal e continuar navegando ou abrindo novas abas enquanto o trabalho executa em segundo plano, com pílula persistente de progresso no rodapé (`Restaurar` / `Cancelar`) e atualização automática das abas afetadas.
- **Permissão rápida de execução (POSIX)**:
  - Opção **Autorizar execução como programa** diretamente no menu de contexto e na aba Permissões de Propriedades.
- **Buscador de Arquivos Duplicados (MD5 com 4 níveis de confirmação)**:
  - Acionado pelo menu de contexto de pastas e do fundo do diretório (**Buscar arquivos duplicados...**), com funil progressivo 100% em Rust puro (Tamanho + Hardlinks → MD5 Parcial com curto-circuito `<= 32 KiB` → MD5 Completo em cache `redb` em lote → confirmação zero-colisão opcional por **SHA-256** ou **Comparação Byte a Byte 2-a-2**).
  - Janela flutuante arrastável, redimensionável e **minimizável** com pílula persistente no rodapé, lista **100% virtualizada**, seleção rápida (*Manter mais antigo*, *Manter mais recente*, *Caminho mais curto*), alerta anti-apagar-todas-as-cópias e revalidação assíncrona (`symlink_metadata`) antes de enviar para a Lixeira ou excluir permanentemente.

### Melhorado e Corrigido
- **Modais de Propriedades / Renomeação / Compactação**: overlays com `opaque(...)` bloqueando cliques na janela principal atrás, barra de título arrastável dentro da viewport, redimensionamento pelo canto em Propriedades e Renomeação em Lote, e otimização de consumo de memória com cache unificado de ícones em lote.
- **Lixeira virtual unificada e Recycle Bin (Windows)**: unificado comportamento da `trash://` no Linux/Flatpak e corrigidas ações de restauração e exclusão na Lixeira do Windows.

## [0.1.0-alpha.6] — 2026-11-17

### Adicionado
- **Seleção em caixa (*marquee / rubber-band*) no canvas**:
  - Clicar em área vazia e arrastar nos modos **Grade**, **Lista** e **Colunas** seleciona todos os itens interceptados pelo retângulo translúcido, com suporte a seleção aditiva (`Ctrl`/`Shift`) e limpeza ao clicar em espaço vazio.
- **Alinhamento do Grid (Esquerda → Direita ou Centralizado)**:
  - Pastas e arquivos na visualização em Grade agora iniciam por padrão da esquerda para direita (`grid_center_items = false`), com botão rápido na barra do canvas e seletor em **Preferências → Geral** para alternar com o modo centralizado.
- **Ícones híbridos do sistema hospedeiro (Linux / Flatpak / Windows)**:
  - Suporte opcional e 100% em Rust nativo para exibir ícones do tema do sistema (Linux GTK/KDE/Cinnamon via `index.theme`, `globs2`, `gsettings` e `/run/host/share/icons` no Flatpak; Windows via `SHGetFileInfoW` com `SHGFI_USEFILEATTRIBUTES` e `GetDIBits` sem travar arquivos), mantendo botões da UI em `lucide-icons`.
  - Inicia por padrão com os **Ícones padrão do aplicativo** (`IconThemeMode::Bundled`) e traz botão rápido na barra de ferramentas do canvas para alternar em tempo real.

### Corrigido
- **Scroll resetado ao abrir menu de contexto**: mantida a raiz `Stack` estável em `App::view` para que abrir/fechar menus de contexto e modais não descarte o estado de rolagem no modo Lista, Grade, Colunas ou Barra Lateral.
- **Listagem de sistema em Unidades no Flatpak**: filtrados bind-mounts internos do `bubblewrap` (`/usr`, `/app`, extensões GL/codecs, `/etc/*`, `/run/host/*`, `*.usr-is-merged`) e montagens de arquivo único do `/proc/mounts`, além de medir o espaço livre real de `Root (/)` no host via `/run/host/*` dentro do Flatpak.
- **Divisor e scrollbar da barra lateral**: reservado espaçamento dedicado para a scrollbar vertical da sidebar (sem cobrir botões de montar/desmontar), aplicado `.clip(true)`, ampliada a área de captura do divisor (`10px`) com destaque no hover/arraste e elevado o limite máximo para `560px`.

## [0.1.0-alpha.5] — 2026-11-16

### Adicionado
- **Grid compacto e Propriedades do diretório**:
  - Cards do Grid compactados para deixar espaço livre clicável atrás dos itens em pastas cheias.
  - Opção **Propriedades** no menu de contexto do plano de fundo do diretório, além de exibição de **Conteúdo** (contagem recursiva e cache `redb`) e **Espaço livre** do volume.
- **Atalhos e CLI**:
  - `PageUp` / `PageDown` para rolagem rápida (85% da altura visível) no canvas.
  - `Ctrl+Q` para fechar janelas modais (como Propriedades) ou encerrar o aplicativo.
  - Suporte a caminho inicial ou URI `file://` passado por linha de comando ao abrir o aplicativo.
- **Tooltips estilizados e localizados**:
  - Tooltips integrados ao tema (`ObsidianFlow` / `AetherLight`) em botões de cabeçalho, barra de ferramentas do canvas e barra lateral nas 6 traduções (`pt-BR`, `en-US`, `es-ES`, `fr-FR`, `de-DE`, `it-IT`).
- **Barra lateral estilo Nemo e gerenciamento de unidades**:
  - Seção de Acesso Rápido com subpastas expansíveis de `Início` e pastas `Música`, `Vídeos`, `Público` e `Modelos`.
  - Divisor vertical arrastável entre a barra lateral e o conteúdo, com persistência da largura customizada em `AppConfig` (`sidebar_width`), ajuste automático mínimo ao nome dos discos e recorte de texto (`.clip(true)`) sem sobreposição.
  - Descoberta de partições/unidades (`lsblk` + `/proc/mounts` no Linux) e ações de montar/desmontar discos (`udisksctl`/`gio` no Linux e ejeção de mídia removível no Windows).
- **Abrir como root (Linux)**:
  - Opção **Abrir como root** no menu de contexto de diretórios via `pkexec` (restrita exclusivamente ao Linux via `fm_fs::supports_open_as_root()`) e selo visual quando rodando em sessão elevada.

## [0.1.0-alpha.4] — 2026-11-16

### Correções no Windows & Paridade com Linux

* **Zoom `Ctrl + Scroll` no Grid e rastreamento de modificadores** (`crates/fm-app/src/app.rs`, `crates/fm-app/src/views/canvas.rs`):
  * Atualização de `current_modifiers` também em `KeyPressed` e `KeyReleased` (além de `ModifiersChanged`), e limpeza de modificadores em `WindowUnfocused` restrita à janela principal (`main_window_id`).
  * Adicionado estado interno `CtrlWheelState` no widget `CtrlWheelZoom` para capturar `Ctrl + WheelScrolled` diretamente no Windows, garantindo funcionamento tanto do zoom no Grid quanto da seleção múltipla (`Ctrl+Click` / `Shift+Click`).
* **Alternância ao vivo das decorações da janela** (`crates/fm-app/src/app.rs`):
  * `Message::ToggleWindowDecorations` agora executa `window::toggle_decorations(self.main_window_id)` também no Windows, aplicando a troca entre barra nativa e CSD integrado sem reiniciar o aplicativo.
* **Janela de Propriedades no Windows sem distorção de swapchain** (`crates/fm-app/src/{app.rs,views/modals.rs}`):
  * No Windows, **Propriedades** agora abre como modal centralizado sobre a janela principal (`properties_modal_overlay`), evitando o bug multi-janela do `iced`/`wgpu` DX12 que esticava o viewport principal para `720×520` após abrir/fechar a janela flutuante.
* **Formatação** (`crates/fm-app/src/views/header.rs`, `crates/fm-fs/src/lib.rs`):
  * Ajustada formatação conforme `cargo fmt --all -- --check`.

---

## [0.1.0-alpha.3] — 2026-11-16

### Windows UX & Lixeira (Recycle Bin)

* **Lixeira virtual no Windows** (`crates/fm-core/src/{domain,lib}.rs`, `crates/fm-fs/src/lib.rs`, `crates/fm-app/src/{app,views/header}.rs`):
  * Adicionados `VIRTUAL_TRASH_PATH` (`"trash://"`) e `is_virtual_trash_path` em `fm-core`.
  * `resolve_trash_dir` agora expõe `trash://` no Windows, exibindo o ícone **Lixeira** na barra lateral esquerda.
  * `LocalFs::list_dir` lista os itens da Lixeira do Windows via `trash::os_limited::list()`, `restore_trash_items` restaura por `item.id` exato e `delete_permanent` purga itens da Lixeira via `trash::os_limited::purge_all`.
  * Breadcrumb, título da aba e botão **Subir** adaptados para a raiz virtual `trash://`.
* **Sem janela de console em `release` no Windows** (`crates/fm-app/src/main.rs`):
  * Adicionado `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` e ajustado o filtro padrão do `tracing_subscriber` para reduzir ruído de `wgpu`/`naga`.
* **Controles de janela sem duplicação** (`crates/fm-app/src/views/header.rs`):
  * Removido `cfg!(target_os = "windows") ||` de `show_csd` para que os botões integrados sejam exibidos apenas quando `WindowDecorationsMode::IntegratedCsd` estiver ativo.

### Manutenção

* **Limpeza de mockup inicial** (`code.html`, `ARCHITECTURE.md`, `specs/00-spec-index.md`, `specs/01-mockup-reconciliation.md`):
  * Removido o arquivo `code.html` e convertidas suas referências em markdown para texto formatado.

---

## [0.1.0-alpha.2] — 2026-11-16

### Empacotamento, Distribuição Multiplataforma & CI/CD

* **Identidade, ícones e recursos nativos** (`assets/icons/*`, `crates/fm-app/{Cargo.toml,build.rs,vagnarok.rc}`, `Cargo.toml`):
  * Definido o binário instalado como `vagnarok-file-manager` (`[[bin]]` em `crates/fm-app/Cargo.toml`) e o App ID reverso `dev.vagnarok.FileManager`.
  * Gerado ícone vetorial [`dev.vagnarok.FileManager.svg`](assets/icons/dev.vagnarok.FileManager.svg) seguindo a paleta `ObsidianFlow`/`AetherLight`, além de PNGs (`128`/`256`/`512`) e [`vagnarok.ico`](assets/icons/vagnarok.ico) multi-resolução.
  * Integrado `winresource` em `build.rs` para embutir ícone, manifesto `longPathAware` / `PerMonitorV2` e metadados do executável no Windows (MSVC e MinGW).
* **Pacotes Linux (`.deb` e Flatpak)** (`crates/fm-app/Cargo.toml`, `packaging/linux/*`, `packaging/flatpak/*`, `crates/fm-fs/src/linux.rs`):
  * Configurado `[package.metadata.deb]` para geração de `.deb` via `cargo-deb`.
  * Adicionados [`dev.vagnarok.FileManager.desktop`](packaging/linux/dev.vagnarok.FileManager.desktop) e [`dev.vagnarok.FileManager.metainfo.xml`](packaging/linux/dev.vagnarok.FileManager.metainfo.xml) validados com `desktop-file-validate` e `appstreamcli validate --no-net`.
  * Criado manifesto Flatpak [`dev.vagnarok.FileManager.yml`](packaging/flatpak/dev.vagnarok.FileManager.yml) (`org.freedesktop.Platform//24.08`, build offline vendored) e suporte a `flatpak-spawn --host` em `open_terminal_at` quando `FLATPAK_ID` estiver ativo.
* **Instalador Windows & Release automatizada** (`packaging/windows/vagnarok.iss`, `.github/workflows/release.yml`, `scripts/cut-release.sh`, `.gitignore`):
  * Criado script Inno Setup [`vagnarok.iss`](packaging/windows/vagnarok.iss) com 6 idiomas, licença GPLv3, ícone e integrações opcionais.
  * Criado workflow [`release.yml`](.github/workflows/release.yml) disparado por tags `v*.*.*` ou `workflow_dispatch`, validando `Cargo.toml` vs. tag, rodando testes, gerando `.deb` (`ubuntu-22.04`), `.flatpak` (`ubuntu-24.04`), setup `.exe` + ZIP portátil (`windows-latest`), `SHA256SUMS.txt` e publicando GitHub Release.
  * Adicionado helper local executável [`scripts/cut-release.sh`](scripts/cut-release.sh) para bump SemVer, checagem, commit e criação de tag anotada.

### Interface & UX

* **Dropdown (`pick_list`) de idiomas em Preferências** (`crates/fm-app/src/views/modals.rs`, `crates/fm-core/{src/i18n.rs,locales/*.ftl}`):
  * Substituída a grade de botões de idiomas na aba **Geral** por um dropdown compacto com suporte à opção **Sistema (Auto)** e escalável para novos idiomas.

### Correções no Windows & Documentação

* **Compatibilidade e testes em `fm-fs` no Windows** (`crates/fm-fs/src/{windows.rs,lib.rs}`, `Cargo.toml`, `crates/*/Cargo.toml`):
  * Adicionado `win_err_to_io` para converter códigos Win32 encapsulados em `HRESULT` (`0x8007xxxx`) preservando `ErrorKind::NotFound` / `PermissionDenied`, além do ajuste do teste de item oculto com `FILE_ATTRIBUTE_HIDDEN` no Windows.
  * Eliminados avisos de manifesto Cargo (`rust-version.workspace = true` nos 7 crates e limpeza de dependências não usadas por alvo).
* **Documentação & Captura principal** (`README.md`, `assets/screenshots/screenhome.png`, `AGENTS.md`, `specs/00-spec-index.md`):
  * Criado `README.md` completo com captura real [screenhome.png](assets/screenshots/screenhome.png) em `assets/screenshots/` e adicionada política obrigatória de commit/aviso no Spec Kit.

---

## [0.1.0-alpha.1] — 2026-11-16

### Aba "Sobre", Versionamento `v0.1.0-alpha.1` & Licença GPLv3

* **Aba e atalho contextual "Sobre"** (`crates/fm-app/src/{app.rs,views/sidebar.rs,views/modals.rs}`, `crates/fm-core/{src/i18n.rs,locales/*.ftl}`):
  * Refatorado o modal de **Preferências** com duas abas (`modal_tab_button` compartilhado com Propriedades): **Geral** (`prefs-tab-general`) e **Sobre** (`about-tab`, `about_tab_view`).
  * Adicionado clique direito no botão **Preferências** da barra lateral (`ContextMenuKind::PreferencesMenu` via `Message::OpenPreferencesContextMenu` e `Message::OpenAbout`), permitindo abrir diretamente **Preferências** ou **Sobre**.
  * Aba **Sobre** exibe versão dinâmica (`concat!("v", env!("CARGO_PKG_VERSION"))` → `v0.1.0-alpha.1`), estágio *Alpha — Prévia de Desenvolvimento*, desenvolvedor (`em desenvolvimento` traduzido nos 6 idiomas), licença `GNU GPL v3.0 (GPL-3.0-or-later)`, motor `Rust · Iced 0.14 + wgpu` e botão para copiar resumo do ambiente (`about-copy-info`).
* **Versionamento & migração para GNU GPL v3.0** (`Cargo.toml`, `Cargo.lock`, `LICENSE`, `specs/05-tech-stack-prototype.md`):
  * `[workspace.package]` atualizado para `version = "0.1.0-alpha.1"` e `license = "GPL-3.0-or-later"`.
  * Adicionado o texto oficial integral da **GNU General Public License v3.0** em [LICENSE](LICENSE) na raiz do projeto e atualizada a referência em `specs/05-tech-stack-prototype.md`.

### Internacionalização Multi-Idiomas (`Project Fluent`)

* **Motor Fluent & 6 locales embutidos** (`Cargo.toml`, `crates/fm-core/locales/*.ftl`, `crates/fm-core/src/i18n.rs`):
  * Integrados `fluent-bundle`, `unic-langid`, `sys-locale` e `fluent-syntax` (dev) sem I/O em runtime (`include_str!`) e com cache estático `OnceLock` em `Strings` (`Copy + Send + Sync`, `set_use_isolating(false)` e fallback automático para `en-US`).
  * Adicionados catálogos completos para **Português (BR)**, **English (US)**, **Español**, **Français**, **Deutsch** e **Italiano**, com regras plurais CLDR (`format_items_count`, `format_folders_count`, `format_files_count`, `format_selected_multi`), formatação de bytes exatos e descrição de tipos (`describe_entry_kind`).
  * Testes automatizados em `fm-core` (`all_locales_match_canonical_keys_and_variables` e `resolves_locale_tags_and_plural_forms`) validando paridade de 100% das chaves e variáveis entre todos os `.ftl`.
* **Modelo de idioma, detecção do SO & formatação regional** (`crates/fm-core/src/{state,domain,lib}.rs`, `crates/fm-fs/src/config.rs`):
  * Expandido `Language` (`ALL`, `bcp47()`, `short_code()`, `native_name()`, `from_locale_tag()`, `detect_system()`) e adicionado `language_customized: bool` em `AppConfig`.
  * Removido o acoplamento `pt_br: bool` em favor de `LocaleFormatSpec`, `format_grouped_u64(value, thousands_sep)` e `local_timestamp_kind()`.
* **Seletores de idioma & limpeza de literais na UI** (`crates/fm-app/src/app.rs`, `views/{header,modals,canvas,inspector,footer}.rs`):
  * Clique no indicador de idioma no topo (`PT`/`EN`/`ES`/`FR`/`DE`/`IT`) abre `ContextMenuKind::LanguageMenu` com opção **Sistema (Auto)** (`Message::UseSystemLanguage`) e seleção direta (`Message::SetLanguage`); **Preferências** exibe pílulas para todos os idiomas e modo automático, propagando imediatamente inclusive para janelas flutuantes de Propriedades.
  * Removidos `strings.close == "Fechar"` e textos hardcoded restantes em ações, diálogos, Inspetor, rodapé e canvas.

### Repositório Git, UX da Barra Lateral & Zoom `Ctrl + Scroll`

* **Ativação e mapeamento histórico do Git** (`.gitignore`, ramo `main`):
  * Inicializado o repositório Git em `main` com [.gitignore](.gitignore) ignorando `/target/` e temporários, mapeando cronologicamente todas as ondas de desenvolvimento do baseline inicial (`9cedaef`) até o estado atual.
* **Menu de contexto nos favoritos e barra lateral** (`crates/fm-app/src/views/sidebar.rs`, `modals.rs`, `app.rs`, `crates/fm-core/src/i18n.rs`):
  * Adicionado clique direito em pastas favoritadas (e nos atalhos de *Acesso Rápido*, *Unidades* e *Lixeira*) via `Message::OpenSidebarContextMenu` → `ContextMenuKind::SidebarPlace`.
  * Opções contextuais: **Abrir**, **Abrir em nova aba**, **Copiar caminho**, **Propriedades** e **Remover dos favoritos** (`Message::RemoveFavorite`, chave i18n `remove_favorite`, persistido em `config.toml`), além de sanitização `sanitize_single_line` nos rótulos de favoritos.
  * **Corrigido** (`crates/fm-app/src/app.rs`): `Message::OpenProperties` agora consulta `fm_fs::stat_entry` (`Message::PropertiesEntryStatLoaded` + helper `open_properties_window`) quando o caminho não está listado na aba ativa, garantindo abertura da janela flutuante centralizada **Informações** também pela barra lateral, e `PropertiesApplied` sincroniza `config.favorites` caso uma pasta favoritada seja renomeada.
* **Zoom no modo Grade com `Ctrl + Scroll`** (`crates/fm-app/src/views/canvas.rs`, `app.rs`):
  * Adicionado wrapper `CtrlWheelZoom` sobre o painel central que intercepta `mouse::Event::WheelScrolled` quando `Ctrl` está pressionado em `ViewMode::Grid` (sem menus/modais abertos), evitando rolagem simultânea da grade.
  * `Message::CtrlWheelZoom` converte deltas de mouse (`Lines`) e trackpad (`Pixels`) via `wheel_zoom_delta` (com teste unitário `wheel_zoom_delta_maps_lines_and_pixels`), atualiza miniaturas visíveis (também em `StepGridCardWidth`/`ResetGridCardWidth`) e persiste a largura em `config.toml` após `350 ms` de pausa (`Message::FlushZoomConfig`) ou ao soltar `Ctrl` (`ModifiersChanged` / `window::Event::Unfocused`).

---

## [0.1.0-dev] — 2026-11-15

### Pós-Polimento: UX de Navegação, Sanitização de Texto & Janela Flutuante de Propriedades

#### Centralização da Janela Flutuante de Propriedades
* **Alterado** (`crates/fm-app/src/app.rs`): janelas flutuantes de **Propriedades** abertas pelo menu de contexto agora iniciam centralizadas na tela via `window::Position::Centered` (tamanho `720x520`), em vez de coordenadas em cascata no canto superior esquerdo.

#### Janelas Multi-Janela Flutuantes e Arrastáveis de Propriedades
* **Alterado** (`crates/fm-app/src/main.rs`, `crates/fm-app/src/app.rs`, `crates/fm-app/src/views/modals.rs`):
  * Migrado o loop principal de `iced::application` para `iced::daemon`, permitindo gerenciar a janela principal (`main_window_id`) e múltiplas janelas independentes de propriedades (`properties_windows: HashMap<window::Id, PropertiesWindowState>`).
  * Adicionada `properties_window_view` conectada ao `window::Id` correspondente, com arraste tanto pela barra nativa do sistema quanto pelo cabeçalho interno (`mouse_area` + `Message::DragPropertiesWindow` -> `window::drag`).
  * Permitida comparação lado a lado com múltiplas janelas abertas simultaneamente, cancelamento independente de telemetria por janela e foco automático (`window::gain_focus`) ao reabrir um item já aberto.

#### Redesign da Janela de Propriedades (`Informações`)
* **Adicionado / Alterado**:
  * **Interface com 5 abas** (`crates/fm-app/src/views/modals.rs`): **`Geral`**, **`Segurança`**, **`Histórico`**, **`Metadados`** e **`Permissões`**, mantendo integralmente a paleta `ThemePalette` (`ObsidianFlow` Dark e `AetherLight` Light) sem copiar cores do mockup de referência.
  * **Aba `Geral`**: hero card com ícone (`52x52`) e renomeação direta do item (bloqueada dentro de arquivos compactados), grade em 2 colunas (`Tipo`, `Sistema / MIME` com abertura no app padrão, `Localização` com cópia rápida e `Tamanho` com bytes agrupados e barra proporcional), linha do tempo (`Criado`, `Modificado`, `Último acesso`), switches de `Propriedades Rápidas` (`Somente leitura`, `Oculto`) e botão `Configurações Avançadas` apontando para `Permissões`.
  * **Abas secundárias**: `Segurança` (SHA-256 completo + cópia, atributos e alvo de symlink), `Histórico` (datas + status Git), `Metadados` (nome, caminho, extensão, MIME, tamanho, `EntryId`), e `Permissões` (matriz interativa POSIX R/W/X em Unix e toggles de atributos + flags hex no Windows).
  * **Domínio & Formatação** (`Cargo.toml`, `crates/fm-core/src/domain.rs`, `crates/fm-core/src/i18n.rs`): adicionada dependência `chrono`, `EntryExtraInfo`, `format_grouped_u64`, `format_timestamp_short` (`Hoje, HH:MM` / `Ontem, HH:MM` / `DD Mmm YYYY, HH:MM` no fuso local) e chaves i18n em PT-BR e EN-US.
  * **Backend de Propriedades** (`crates/fm-fs/src/lib.rs`, `linux.rs`, `windows.rs`, `fallback.rs`): implementados `read_entry_extra_info`, `apply_entry_properties` (`PropertyPatch`) e `stat_entry` assíncronos, com `PropertiesTab` e controle `is_dirty` em `crates/fm-app/src/app.rs`.

#### Correção de Quebra de Linha em Nomes com Caracteres de Controle (`\n`)
* **Corrigido** (`crates/fm-app/src/views/mod.rs`, `header.rs`, `canvas.rs`, `footer.rs`, `inspector.rs`, `modals.rs`, `app.rs`):
  * Adicionado `sanitize_single_line(&str)` (com teste unitário `sanitizes_embedded_newlines_into_single_spaces`) exclusivamente na camada de exibição para converter `\n`, `\r`, `\t` e demais caracteres de controle em espaço simples, preservando `PathBuf` / `OsString` reais no disco.
  * Aplicado `text::Wrapping::None` e `.width(Length::Fill)` nos containers de linha (`sticky_header` e `row_content` da `detail_table_view`, `hero_card`, `unified_breadcrumb`, abas e `columns_view`), ajustando a largura do campo de busca no topo de `360px` para `310px`.

#### Navegação 2D por Setas, Overflow em Linha Única e Grade Responsiva
* **Adicionado / Corrigido**:
  * **Navegação 2D e auto-scroll** (`crates/fm-app/src/views/virtualized.rs`, `crates/fm-app/src/app.rs`): adicionados `step_grid_selection`, `grid_band_y_span`, `navigate_selection_arrow(dx, dy)` e `scroll_entry_into_view` para movimentação vertical/horizontal correta em **Grade**, **Lista** e **Colunas** (`→` entra na pasta, `←` sobe nível).
  * **Recorte em linha única e ajuste de colunas** (`crates/fm-app/src/views/canvas.rs`): criado `single_line_label`, ampliado peso da coluna `Nome` em `table_col_weights` (`[48.0, 11.0, 9.0, 17.0, 15.0]`) e adicionado divisor arrastável na vista **Colunas** (`StartColumnsPanelResize` / `columns_panel_width` entre `200px` e `480px`).
  * **Grade responsiva e redimensionável** (`crates/fm-core/src/state.rs`, `virtualized.rs`, `canvas.rs`): `AppConfig::grid_card_width` (padrão `140.0`, faixa `104px`–`260px` com `clamp_grid_card_width`, `grid_card_height`, `grid_columns_for_width`), centralização simétrica dos blocos da grade, alça `StartGridResize` no canto inferior direito dos cards, controles `-` / `140px` / `+` + toggle de agrupamento na barra da aba e atalhos `Ctrl++`, `Ctrl+-`, `Ctrl+0`.

#### Correções de Duplo Clique, Flickering e Propriedades In-App
* **Corrigido**:
  * **Duplo clique** (`crates/fm-app/src/views/canvas.rs`, `app.rs`): removido `.on_double_click(...)` capturado pelo `button` interno; `Message::SelectEntry` detecta dois cliques consecutivos no mesmo item dentro de `450 ms` (sem `Ctrl`/`Shift`) e aciona `Message::ActivateEntry`.
  * **Propriedades in-app** (`crates/fm-app/src/app.rs`, `modals.rs`, `fm-core/src/i18n.rs`): desacoplado do D-Bus (`ShowItemProperties`, que abria o Nemo no Linux), passando a exibir diálogo interno com cálculo ao vivo e cancelável.
  * **Anti-flicker em diretórios ativos** (`crates/fm-index/src/watcher.rs`, `app.rs`, `canvas.rs`): debounce do watcher elevado para `250 ms` com `WatchEvent::has_visible_change` ignorando arquivos ocultos `.` quando `show_hidden` está desativado, throttle mínimo de `600 ms` em `DirectoryChangedOnDisk`, preservação de `child_count` conhecido entre reloads em `DirectoryLoaded`, e altura padronizada (`height(22)`) no rótulo do card da grade.

---

### Polimento Técnico — Grid, Tamanho Recursivo, QuickLook `512 KB` e Lixeira Completa (2026-11-15)

* **Grid agrupado vs. unificado e `dirs_first` configurável** (`crates/fm-core/src/state.rs`, `views/virtualized.rs`, `views/canvas.rs`, `views/modals.rs`, `app.rs`):
  * Adicionados `grid_group_folders` e `dirs_first` (padrão `true`) em `AppConfig`, `build_unified_grid_bands`, toggles em Preferências e unificação de busca + filtro de pastas via `DIR_FILTER_SENTINEL`.
* **Tamanho recursivo assíncrono com cache `redb` no Hero Card** (`crates/fm-core/src/domain.rs`, `crates/fm-telemetry/src/meta_cache.rs`, `stats.rs`, `canvas.rs`, `app.rs`):
  * Adicionados `RecursiveSize` em `DirectoryTelemetry`, tabela `dir_size_v1` no `DiskMetadataCache` e worker cancelável `compute_folder_size_cached` (limite de `25.000` entradas, profundidade `32`, timeout `1,5 s`, sem seguir symlinks ou pseudo-filesystems).
* **QuickLook de código ampliado** (`crates/fm-app/src/app.rs`): limite de leitura textual estendido de `64 * 1024` para `512 * 1024` bytes em arquivos locais e dentro de compactados.
* **Ações nativas de Lixeira** (`crates/fm-core/src/vfs.rs`, `crates/fm-fs/src/lib.rs`, `canvas.rs`, `modals.rs`):
  * Implementados `VfsProvider::restore_from_trash` e `VfsProvider::empty_trash` via `trash::os_limited` (Linux e Windows), botões **Restaurar** e **Esvaziar lixeira**, ação contextual **Restaurar** e diálogo `ActiveDialog::ConfirmEmptyTrash`.
* **Benchmarks aferidos** (`cargo bench -p fm-fs --bench vfs_bench -- --sample-size 10 --measurement-time 1`):
  * `localfs_list_dir_2000_entries`: `4.3052 ms` (`[4.2230 ms, 4.3916 ms]`, dentro da meta `< 5 ms`);
  * `tab_recompute_sort_10000_rayon`: `4.7902 ms`;
  * `nucleo_fuzzy_rank_10000`: `1.9078 ms`.

---

### Fase P6 — Paridade Windows Nativa, `ArchiveVfs`, Cache `redb` & CI (2026-11-15)

* **Paridade nativa Windows & propriedades de sistema** (`crates/fm-fs/src/windows.rs`, `linux.rs`, `copy_engine.rs`, `crates/fm-core/src/vfs.rs`, `crates/fm-app/build.rs`, `vagnarok.manifest`, `vagnarok.rc`, `app.rs`):
  * Cópia nativa com progresso e cancelamento via `CopyFileExW` e suporte a caminhos longos `\\?\` (`to_long_wide`).
  * Abertura e propriedades nativas com `ShellExecuteExW` no Windows e `org.freedesktop.FileManager1.ShowItemProperties` no Linux (`VfsProvider::open_properties`).
  * Manifesto `longPathAware` compilado via `build.rs` (compatível com MSVC e `x86_64-w64-mingw32-windres`).
  * Efeito Mica/Acrylic no Windows via `apply_window_vibrancy` (`window-vibrancy`).
* **Navegação em arquivos compactados (`ArchiveVfs`)** (`crates/fm-fs/src/archive.rs`, `lib.rs`, `crates/fm-preview/src/thumbs.rs`, `app.rs`):
  * Navegação read-only em `.zip`, `.tar`, `.tar.gz` e `.tgz`, extração sob demanda (`VfsProvider::read_bytes`), geração de miniaturas em memória (`decode_thumbnail_from_bytes`) e QuickLook para itens internos.
* **Cache persistente de telemetria em `redb`** (`crates/fm-telemetry/src/meta_cache.rs`, `stats.rs`, `app.rs`):
  * `DiskMetadataCache` (`telemetry_v1.redb`) persistindo MIME, SHA-256 (prefixo e completo) e contagem rasa de pastas (`count_direct_children_cached`).
* **Refinamentos de viewport** (`crates/fm-app/src/views/canvas.rs`, `modals.rs`, `app.rs`):
  * Colunas redimensionáveis na tabela (`table_col_weights`, `StartColumnResize` / `EndColumnResize`);
  * Miller Columns multinível com rolagem horizontal e carregamento de ancestrais (`maybe_load_column_ancestors`);
  * Filtro por tipo/extensão (`TabState.extension_filter` e `ContextMenuKind::FilterMenu`).
* **CI, Tracing & Benchmarks** (`.github/workflows/ci.yml`, `crates/fm-fs/benches/vfs_bench.rs`):
  * Pipeline GitHub Actions em `ubuntu-latest` e `windows-latest` (`fmt`, `clippy -- -D warnings`, `test --workspace`, `bench --no-run`), benchmark Criterion e spans `tracing::debug!` em `LocalFs::list_dir`.

---

### Fase P5 — Menu de Contexto, Ordenação por Coluna, Tema do SO, Atalhos & Drag & Drop (2026-11-15)

* **Data de criação nativa (`created_at`)** (`crates/fm-core/src/domain.rs`, `crates/fm-fs/src/linux.rs`, `windows.rs`, `lib.rs`, `inspector.rs`):
  * Captura nativa de `created_at` via `statx` (`BTIME`, com fallback para `statat`) no Linux e `ftCreationTime` no Windows, exibida no Inspetor.
* **Tema do sistema e barra de janela dinâmica** (`crates/fm-core/src/state.rs`, `crates/fm-app/src/app.rs`):
  * Adicionado `AppConfig::theme_customized`; sincronização com `system::theme()` e `system::theme_changes()` quando não customizado, e alternância dinâmica de decorações com `window::toggle_decorations` fora do Windows.
* **Menu de contexto, `+ Novo` e ordenação na tabela** (`crates/fm-app/src/views/modals.rs`, `canvas.rs`):
  * Popover `context_menu_overlay` com ações para itens e área vazia (incluindo cópia de caminho via `iced::clipboard::write`), dropdown no botão `+ Novo` e cabeçalhos clicáveis na `DetailTable` (`Message::SortByField`).
* **Atalhos, navegação rápida e Drag & Drop externo** (`crates/fm-core/src/state.rs`, `crates/fm-app/src/views/header.rs`, `app.rs`):
  * `Ctrl+A` (`SelectionState::select_all`), `Ctrl+Tab` / `Ctrl+Shift+Tab`, clique do meio para fechar abas, `Alt+Left` / `Alt+Right` / `Alt+Up` / `Backspace`, navegação `↑`/`↓` com QuickLook aberto, autocompletar `Tab` em `Ctrl+L`, e recepção em lote de `window::Event::FileDropped` (`FlushDroppedFiles`) via `CopyEngine`.

---

### Fase P4 — Hot Paths Nativos, SVG, Cache em Disco & Polimento de UX (2026-11-15)

* **Hot paths nativos & terminal** (`crates/fm-fs/src/linux.rs`, `windows.rs`, `copy_engine.rs`, `lib.rs`, `crates/fm-core/src/vfs.rs`):
  * Linux (`rustix`): `scan_directory_native` (`open(O_DIRECTORY)` + `RawDir`/`getdents64` + `statat`), clone COW `try_ficlone` (`ioctl_ficlone`) no `CopyEngine` e `open_terminal_at`.
  * Windows (`windows` crate): `scan_directory_native` em lote (`FindFirstFileExW` com `FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`, `FindNextFileW` e RAII `FindClose`) e `open_terminal_at` (`wt.exe` / `cmd.exe`), validado com cross-check `x86_64-pc-windows-gnu`.
* **SVG & Cache persistente de miniaturas** (`crates/fm-preview/src/thumbs.rs`, `disk_cache.rs`):
  * Rasterização SVG via `resvg` + `usvg` + `tiny-skia` e cache persistente `DiskThumbnailCache` em `redb` (`generate_or_load_thumbnail`).
* **Status Git por arquivo** (`crates/fm-telemetry/src/git.rs`, `inspector.rs`): `detect_file_git_status` via `gix` exibido no Inspetor.
* **UX** (`header.rs`, `modals.rs`, `canvas.rs`, `sidebar.rs`, `app.rs`): popover de subpastas nos chevrons `>` do breadcrumb (`breadcrumb_menu_overlay`), resolução interativa de conflitos (`ActiveDialog::Conflict`), botão/atalho de Terminal (`Ctrl+Shift+T`) e barra de uso de disco nas unidades da barra lateral.

---

### Fase P3 — Operações de Arquivo (`CopyEngine`), Lixeira, Favoritos & Miller Columns (2026-11-15)

* **Contratos de transferência & configuração** (`crates/fm-core/src/domain.rs`, `state.rs`, `i18n.rs`):
  * Adicionados `CopyMode`, `ConflictPolicy`, `JobState`, `JobProgress`, `ClipboardTransfer`, além de `default_view_mode` e `favorites` em `AppConfig`.
* **Motor de cópia, lixeira & config TOML** (`crates/fm-fs/src/copy_engine.rs`, `config.rs`, `lib.rs`, `linux.rs`):
  * `run_transfer_job` assíncrono e cancelável com pré-medição, move rápido via `rename` (com fallback cross-device), `copy_file_range` no Linux e `share_mode(0x7)` no Windows.
  * `LocalFs::move_to_trash` (`trash`), `LocalFs::delete_permanent` e persistência atômica TOML (`load_config` / `save_config` via `ProjectDirs`).
* **UI operacional & 3ª coluna** (`crates/fm-app/src/views/modals.rs`, `canvas.rs`, `sidebar.rs`, `footer.rs`, `app.rs`):
  * Modais de Nova Pasta / Novo Arquivo (`Ctrl+Shift+N`), Renomear (`F2`), Confirmação de Lixeira (`Delete`) / Exclusão Permanente (`Shift+Delete`) e Preferências;
  * Barra contextual (`Ctrl+C`/`Ctrl+X`/`Ctrl+V`), banner de progresso com cancelamento, favoritos na Sidebar (`★`) e modo **Miller Columns** (`ViewMode::Columns`) com prévia assíncrona na 3ª coluna (`column_preview`).

---

### Fase P2 — Watcher em Tempo Real, Telemetria, Busca Fuzzy/Profunda & Miniaturas SIMD (2026-11-15)

* **Watcher com debounce** (`crates/fm-index/src/watcher.rs`, `app.rs`): `start_directory_watcher` (`notify` + `notify-debouncer-mini`) integrado via `Subscription::run_with` para refresh silencioso.
* **Workers de telemetria canceláveis** (`crates/fm-telemetry/src/{git,stats,mime,hash,open_shared}.rs`):
  * `detect_git_branch` (`gix`), `count_direct_children` (contagem rasa até `10_000` entradas), `detect_mime_type` (`infer`), `compute_sha256` (`sha2` streaming 64 KB) e abertura compartilhada `share_mode(0x7)` no Windows.
* **Busca fuzzy e profunda** (`crates/fm-index/src/search.rs`, `header.rs`, `inspector.rs`):
  * `fuzzy_rank_entries` (`nucleo-matcher`) no filtro `Ctrl+K` e `deep_search` (`ignore::WalkBuilder` respeitando `.gitignore`) via botão Subpastas / `Ctrl+Shift+F` e modal `deep_search_modal`.
* **Miniaturas SIMD & QuickLook** (`crates/fm-preview/src/thumbs.rs`, `lib.rs`, `canvas.rs`, `inspector.rs`):
  * `ThumbnailCache` (`LruCache`) + `generate_thumbnail` (`image` + `fast_image_resize`), carregamento sob demanda para o viewport visível e QuickLook (`Space`) com preview de imagem e realce de sintaxe (`iced::widget::text_editor` + `iced::highlighter`).

---

### Fase P1 — Navegação Real (`LocalFs`), Unidades Nativas & Virtualização (2026-11-15)

* **Driver real de disco** (`crates/fm-fs/src/{lib,linux,windows}.rs`):
  * `LocalFs` implementando `VfsProvider` em `tokio::task::spawn_blocking` com `CancellationToken`, detecção de symlinks (incluindo links quebrados) e `open::that_detached`.
  * Linux: descoberta de volumes em `/proc/mounts` (decodificando escapes octais como `\040`) + `rustix::fs::statvfs`.
  * Windows: descoberta isolada via `GetLogicalDriveStringsW`, `GetDriveTypeW`, `GetVolumeInformationW`, `GetDiskFreeSpaceExW` e `FILE_ATTRIBUTE_HIDDEN`.
  * `user_places()` via `directories` (`Home`, `Desktop`, `Documents`, `Downloads`, `Pictures` e Lixeira XDG no Linux).
* **Domínio & ordenação paralela** (`crates/fm-core/src/{domain,state,i18n}.rs`): `UserPlaces`, `compute_entry_id` (FNV-1a 64-bit), `format_age` e ordenação paralela com `rayon::par_sort_by` para diretórios com `>= 2.000` itens.
* **Prévia textual & virtualização estrita** (`crates/fm-preview/src/lib.rs`, `crates/fm-app/src/views/virtualized.rs`, `canvas.rs`, `app.rs`):
  * `read_text_preview` (`64 KB`, pulando arquivos binários com byte NUL, `share_mode(0x7)` no Windows);
  * Remoção dos dados mockados (`sample.rs`), navegação real com descarte de respostas obsoletas por `request_id` e renderização estrita apenas dos itens visíveis (+ overscan) com `partition_point` O(log N) no Grid e Tabela.

---

### Fase P0 — Bootstrap do Workspace & Shell Visual Base (2026-11-14)

* **Workspace Cargo** (`Cargo.toml`): estrutura modular com 7 crates (`fm-core`, `fm-fs`, `fm-index`, `fm-telemetry`, `fm-preview`, `fm-theme`, `fm-app`), `edition = "2024"`, `[profile.dev.package."*"] opt-level = 2` e perfil release (`lto = "thin"`, `codegen-units = 1`, `panic = "abort"`).
* **Domínio puro** (`crates/fm-core/src/{domain,state,vfs,i18n}.rs`): `FileEntry` (`CompactString`), `PermissionsMeta`, `DirectorySnapshot`, `SortSpec`, `ViewMode`, `format_bytes`, `TabState`, `SelectionState`, `AppConfig`, `ThemePreset`, `Language`, `VfsProvider`, `FsError` e catálogo `Strings` (`PtBr` / `EnUs`).
* **Design System & fontes** (`crates/fm-theme/src/{fonts,palette,styles}.rs`, `assets/fonts/`): fontes `Inter` e `JetBrains Mono` embutidas via `include_bytes!`, presets `ThemePalette::aether_light()` e `ThemePalette::obsidian_flow()` e builders Iced.
* **Shell GUI P0** (`crates/fm-app/src/{main,sample}.rs`, `crates/fm-app/src/views/{mod,header,sidebar,canvas,inspector,footer}.rs`): alocador `MiMalloc`, ícones `lucide-icons`, layout de 3 painéis com abas, sidebar colapsável (`Ctrl+B`), breadcrumb (`Ctrl+L`), Inspetor (`Alt+I`), QuickLook (`Space`) e rodapé único sobre dados mockados iniciais.

---

### Spec Kit & Fundação Arquitetural (2026-11-14)

* **Documentação de engenharia** (`ARCHITECTURE.md`, `AGENTS.md`): definição da arquitetura 100% Rust nativa (`iced` + `wgpu`), grafo rígido de crates, regras invioláveis (thread de UI sem I/O bloqueante, isolamento `#[cfg(target_os)]` em `fm-fs`, `PathBuf`/`OsString` preservados, Windows `FILE_SHARE_*` e virtualização obrigatória).
* **Spec Kit** (`specs/00-spec-index.md` – `specs/05-tech-stack-prototype.md`):
  * Reconciliação oficial de inconsistências entre `DESIGN.md`, `code.html` e `screen.png`;
  * Tokens semânticos unificados de cores, tipografia e espaçamentos;
  * Contratos assíncronos de domínio, mensagens e cancelamento;
  * Especificação dos componentes/atalhos e roadmap incremental (`P0`–`P3`).

---

## Estado de Verificação Atual

Última bateria executada sobre o workspace atual (sem alterações posteriores):
* `cargo fmt --all -- --check`: aprovado (`exit 0`).
* `cargo clippy --workspace --all-targets -- -D warnings`: aprovado (`0` avisos).
* `cargo test --workspace`: **44 testes aprovados, 0 falhas** (`fm-app`: 7, `fm-core`: 9, `fm-fs`: 12, `fm-index`: 2, `fm-preview`: 7, `fm-telemetry`: 6, `fm-theme`: 1).
* `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings`: aprovado (`0` avisos).
* `cargo build -p fm-app`: compilado com sucesso (`target/debug/fm-app`).

## Itens Previstos para Próximas Versões

* **`SftpVfs`**: provedor remoto SSH/SFTP implementando `VfsProvider` (`crates/fm-core/src/vfs.rs`) sem alterações estruturais na UI.
* **Polimentos adicionais**: blur opcional em compositores Linux (KDE/Wayland), drag-and-drop interno entre abas/pastas e validação interativa direta em ambiente Windows 11 nativo.
