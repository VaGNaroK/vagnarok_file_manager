# Roteiro YouTube — Vagnarok File Manager: As 20 Melhores Funcionalidades

> **Versão de referência:** `v0.1.0-alpha.13+` (Rust nativo com `iced` 0.14 + `wgpu` • Linux Wayland/Xorg, Flatpak, `.deb` e Windows)  
> **Duração estimada:** 14 a 18 minutos  
> **Tom sugerido:** Direto ao ponto, técnico na medida certa, com demonstrações ao vivo na tela (estilo review/showcase de software open-source).

---

## Sugestões de Título e Thumbnail

- **Título 1:** *Criei um Gerenciador de Arquivos 100% em Rust (Com Cofre Criptografado, Busca Paralela e Treemap!)*
- **Título 2:** *Vagnarok File Manager: 20 Recursos Insanos de um Gerenciador de Arquivos 100% Rust para Linux e Windows*
- **Título 3:** *O Gerenciador de Arquivos Open-Source em Rust que Substitui 5 Ferramentas (Linux + Windows)*
- **Ideia de Thumbnail:** Tela dividida (Dual Pane) no tema **Obsidian Flow** ou **Aether Light**, destacando um **Cofre Criptografado**, o gráfico **Treemap** de espaço em disco e o selo **"100% RUST • LINUX & WINDOWS"**.

---

## Abertura / Gancho (0:00 – 0:45)

- **Visual na tela:** Corte rápido (1–2s cada) mostrando:
  1. Scroll ultra fluido numa pasta com milhares de arquivos;
  2. Desbloqueando um **Cofre Criptografado** direto na tela;
  3. Abrindo o **Analisador de Espaço (Treemap)**;
  4. Copiando para um pendrive e aparecendo o selo verde **"Dispositivo sincronizado (seguro para ejetar)"**.
- **Narração:**
  > "Por que gerenciadores de arquivos modernos ficam pesados, travam em pastas grandes e ainda obrigam você a instalar 4 ou 5 programas extras para criptografar pastas, achar duplicados, renomear em lote ou ver o que está lotando seu SSD?  
  > Hoje eu vou te apresentar as **20 melhores funcionalidades do Vagnarok File Manager** — um gerenciador de arquivos open-source, **100% escrito em Rust nativo**, acelerado por GPU, feito para **Linux (Wayland e Xorg) e Windows**, sem Electron e sem WebView. Bora ver tudo na prática!"

---

## As 20 Melhores Funcionalidades

### 1. Arquitetura 100% Rust Nativo + GPU (`wgpu`) e Virtualização Extrema
- **O que mostrar na tela:** Abrir uma pasta pesada (milhares de itens), rolar rapidamente na Grade e na Tabela de Detalhes, alternar entre os temas **Obsidian Flow (Dark)** e **Aether Light (Light)** pelo botão do topo.
- **Narração:**
  > "Em primeiro lugar, a base do projeto: o Vagnarok é **100% Rust nativo** com **Iced 0.14 + wgpu** (Vulkan no Linux e DirectX 12 no Windows) e alocador **mimalloc**. Toda leitura de disco, hash, miniatura e busca roda em segundo plano — a thread da interface nunca trava. E as listas e grades são totalmente **virtualizadas**, renderizando apenas os itens visíveis na tela."
- **Destaque na tela:** `Zero Electron / Zero WebView • Vulkan & DX12 • Obsidian Flow & Aether Light`

---

### 2. Cofres Criptografados Integrados (`.vault`) — Segurança Real Sem Programas Extras
- **O que mostrar na tela:** Clicar com botão direito → **Novo Cofre Criptografado...** (ou **Criptografar em Cofre...** em uma pasta real), entrar no cofre bloqueado, mostrar que **Propriedades** oculta tamanho/conteúdo/datas/permissões enquanto bloqueado, digitar a senha, abrir uma imagem no QuickLook, copiar um arquivo para dentro vendo o progresso em tempo real e bloquear tudo com `Ctrl+Shift+L`. Mostrar também a tentativa bloqueada de excluir uma pasta `.vault` protegida.
- **Narração:**
  > "Esse é um dos recursos mais fortes do app: **Cofres Criptografados Integrados**. Você cria uma pasta `.vault` ou converte uma pasta existente com derivação de chave **Argon2id** e criptografia autenticada **XChaCha20-Poly1305** em chunks de 64 KB, com nomes e arquivos ofuscados em disco.  
  > Quando bloqueado, ele oculta tamanho, contagem de itens, datas e permissões — inclusive na janela de Propriedades — e impede que outra pessoa apague o cofre por acidente. Quando desbloqueado, tudo fica isolado em RAM sem vazar miniaturas ou histórico para o cache em disco, com auto-bloqueio configurável e atalho de pânico **`Ctrl+Shift+L`**."
- **Destaque na tela:** `Argon2id + XChaCha20-Poly1305 • Zero-Leakage em RAM • Ctrl+Shift+L`

---

### 3. Tela Dividida Simétrica (`Dual-Pane Split View`)
- **O que mostrar na tela:** Pressionar **`F3`**, navegar para pastas diferentes nos dois painéis, alternar o foco com **`Tab`**, arrastar um arquivo da esquerda para a direita e fechar o painel esquerdo mostrando que o direito assume o lugar suavemente.
- **Narração:**
  > "Com um toque no **`F3`**, o Vagnarok ativa o **Modo de Tela Dividida**. Cada painel tem navegação independente, você alterna entre eles com `Tab`, arrasta arquivos direto de um lado para o outro — inclusive entre o PC, um pendrive e um cofre criptografado — e pode fechar qualquer um dos dois painéis sem perder o trabalho do outro."
- **Destaque na tela:** `F3 (Dividir) • Tab (Trocar painel) • Drag & Drop interno`

---

### 4. Notas e Tags Coloridas em Qualquer Arquivo ou Pasta (Estilo TagSpaces)
- **O que mostrar na tela:** Selecionar um arquivo/pasta, abrir o Inspetor lateral (`Alt+I`), escrever uma anotação na seção **Notas & Tags**, adicionar tags coloridas (`Azul`, `Verde`, `Âmbar`, `Vermelho`, `Roxo`), mostrar as pílulas de tags aparecendo direto nos cards do Grid e filtrar instantaneamente com `Ctrl+K` digitando `tag:` e `nota:`.
- **Narração:**
  > "Sabe quando você queria deixar uma anotação num contrato, num vídeo ou numa pasta de projeto **sem alterar o arquivo original**? O Vagnarok traz **Notas & Tags** integradas no Inspetor lateral. Você escolhe entre salvar no modo portátil **Sidecar (`.ts/`)** — que acompanha seus arquivos se você copiar para outro PC — ou no banco local `redb`, e as tags aparecem nos cards do Grid com busca instantânea."
- **Destaque na tela:** `Alt+I (Inspetor) • Sidecar (.ts/) ou redb • Filtros tag: / nota: / has:nota`

---

### 5. Ejeção Segura Real: Sincronização de Buffers no Rodapé
- **O que mostrar na tela:** Copiar um arquivo de ~180 MB para um pendrive, mostrar a barra de progresso animada no topo, o aviso âmbar **"Sincronizando dispositivo... Não remova ainda"** no rodapé e, ao finalizar, o badge verde esmeralda **"Dispositivo sincronizado (seguro para ejetar)"**.
- **Narração:**
  > "Quem usa pendrive no Linux ou Windows sabe o perigo: a barra de cópia chega em 100%, mas o sistema ainda está gravando dados em cache. Aqui o motor de cópia força a descarga real dos buffers do sistema operacional (`syncfs` no Linux e `FlushFileBuffers` no Windows) e te avisa no rodapé com um selo verde quando o dispositivo está **realmente sincronizado e seguro para ejetar**."
- **Destaque na tela:** `syncfs (Linux) / FlushFileBuffers (Windows) • Aviso visual de ejeção segura`

---

### 6. Quick Jump (`Ctrl+P`) & Command Palette (`Ctrl+Shift+P`)
- **O que mostrar na tela:** Pressionar **`Ctrl+P`**, digitar poucas letras de uma subpasta e saltar instantaneamente (ou abrir em nova aba com `Ctrl+Enter`). Depois pressionar **`Ctrl+Shift+P`** e acionar comandos (como mudar tema, dividir tela ou abrir terminal) apenas pelo teclado.
- **Narração:**
  > "Inspirado em editores como o VS Code, o Vagnarok tem **`Ctrl+P` (Quick Jump)** para saltar instantaneamente para qualquer pasta — combinando favoritos, histórico e busca rápida de subpastas — e **`Ctrl+Shift+P` (Command Palette)** para executar praticamente qualquer ação do aplicativo sem tirar as mãos do teclado."
- **Destaque na tela:** `Ctrl+P (Quick Jump) • Ctrl+Shift+P (Command Palette)`

---

### 7. Filtro Rápido Instantâneo (`Ctrl+K`) com Tokens em Memória
- **O que mostrar na tela:** Em uma pasta cheia de arquivos variados, apertar **`Ctrl+K`** e testar filtros ao vivo: `ext:png`, `>1MB`, `hoje`, `type:video`, `tag:importante` e pressionar `↓` + `Enter` para abrir o item filtrado.
- **Narração:**
  > "Precisa achar algo na pasta atual sem esperar indexação? Aperte **`Ctrl+K`** e use tokens inteligentes direto em memória: filtre por extensão (`ext:pdf`), tamanho (`>5MB`), data (`hoje`, `7d`), categoria (`type:image`), tags (`tag:`) ou até `regex:`. Achou? Seta para baixo e `Enter` já abre o arquivo."
- **Destaque na tela:** `Ctrl+K • ext: / >5MB / 7d / type: / tag: / regex:`

---

### 8. Busca Avançada & `"Pesquisar contendo..."` (`Ctrl+Shift+F`) com `rayon` Minimizável
- **O que mostrar na tela:** Pressionar **`Ctrl+Shift+F`**, digitar um termo em **"Pesquisar contendo..."**, mostrar o progresso paralelo e os trechos encontrados com número de linha (`L<n>`), clicar em **Minimizar** mostrando a pílula ativa no rodapé enquanto continua navegando.
- **Narração:**
  > "E para buscar dentro de centenas de arquivos de código ou texto sem precisar de indexador pesado rodando o dia todo, o **`Ctrl+Shift+F`** faz busca avançada em paralelo com **`rayon`**, ignora arquivos binários automaticamente, mostra a linha exata onde o texto aparece e pode ser **minimizado no rodapé** para você continuar usando o app."
- **Destaque na tela:** `Ctrl+Shift+F • Paralelo com rayon • Trechos L<n> • Minimizável`

---

### 9. Analisador de Espaço em Disco Integrado (Treemap Interativo)
- **O que mostrar na tela:** Clicar com botão direito em uma pasta ou disco → **Analisar espaço em disco**, mostrar o gráfico **Treemap** colorido proporcional ao tamanho, clicar em um bloco para dar *drill-down*, filtrar por categoria (ISOs, Vídeos, Builds, Compactados) e mostrar a limpeza segura.
- **Narração:**
  > "Disco cheio? Você não precisa instalar Baobab, WinDirStat ou WizTree. O Vagnarok tem um **Analisador de Espaço em Disco nativo** com **Treemap interativo**, gráfico por categorias, *drill-down* clicável e seleção direta para enviar arquivos gigantes para a Lixeira com segurança."
- **Destaque na tela:** `Treemap Interativo • Drill-Down • Limpeza Segura`

---

### 10. Buscador de Arquivos Duplicados em 4 Níveis
- **O que mostrar na tela:** Abrir **Buscar arquivos duplicados...**, mostrar os 4 níveis de confirmação (Rápido → Padrão MD5 → Seguro SHA-256 → Máximo Byte-a-Byte), exibir grupos encontrados e a proteção que impede apagar a última cópia restante.
- **Narração:**
  > "Também embutido está o **Buscador de Arquivos Duplicados** em 4 níveis de rigor — do triagem rápida por tamanho + MD5 parcial até confirmação por **SHA-256** e comparação **byte a byte**. Ele protege automaticamente a última cópia de cada grupo contra exclusão acidental e também pode rodar minimizado no rodapé."
- **Destaque na tela:** `4 Níveis (MD5 / SHA-256 / Byte-a-Byte) • Proteção da última cópia`

---

### 11. Renomeação em Lote Visual (com EXIF, ID3, Regex e Desfazer)
- **O que mostrar na tela:** Selecionar vários arquivos (ex.: fotos ou músicas), apertar **`F2`**, mostrar a janela de **Renomeação em Lote** abrindo automaticamente com preview antes/depois em tempo real, adicionar numeração ou tag EXIF/ID3, aplicar e demonstrar o **`Ctrl+Z`** desfazendo o lote inteiro.
- **Narração:**
  > "Selecionou um arquivo e apertou `F2`? Renomeação normal. Selecionou **vários arquivos** e apertou `F2`? Ele abre automaticamente a **Renomeação em Lote** com prévia ao vivo, suporte a substituição, maiúsculas/minúsculas, numeração sequencial, metadados **EXIF de fotos**, **ID3 de músicas**, **Regex** e **Desfazer completo com `Ctrl+Z`**."
- **Destaque na tela:** `F2 (Multi-seleção) • EXIF / ID3 / Regex • Ctrl+Z atômico`

---

### 12. Navegação Transparente em Compactados (`ArchiveVfs`), Extração com Senha e Compactação em Segundo Plano
- **O que mostrar na tela:** Dar duplo clique em um `.zip` ou `.7z` abrindo como se fosse uma pasta comum, arrastar um arquivo de dentro do `.zip` para o outro painel no Dual Pane, extrair um arquivo protegido por senha e compactar uma pasta minimizando o progresso no rodapé.
- **Narração:**
  > "Com o **ArchiveVfs**, você entra em arquivos `.zip`, `.7z`, `.rar`, `.tar` e `.tar.gz` como se fossem pastas comuns — podendo até arrastar arquivos de dentro deles direto para outro painel. Ele também extrai arquivos **protegidos por senha** (`.zip` AES/ZipCrypto, `.7z` AES-256 e `.rar`) e compacta em segundo plano sem travar sua janela."
- **Destaque na tela:** `.zip / .7z / .rar / .tar / .tar.gz • Senha 100% Rust • Background`

---

### 13. Montagem Nativa de Imagens `.iso` / `.img` e Barra de Unidades Inteligente
- **O que mostrar na tela:** Clicar com botão direito em uma `.iso` → **Montar imagem**, mostrando abrir automaticamente em uma nova aba. Mostrar na barra lateral as unidades com barra de espaço livre, tooltip de hardware e botões de montar/desmontar/ejetar.
- **Narração:**
  > "Baixou uma ISO de sistema operacional ou backup `.img`? Clique com o botão direito e monte direto — o Vagnarok já abre a imagem montada em uma nova aba. Na barra lateral, suas unidades e pendrives aparecem sem duplicação de disco/partição, com detecção automática (*hotplug*) e ejeção em um clique."
- **Destaque na tela:** `Montar .iso/.img • Hotplug automático • Ejeção rápida`

---

### 14. QuickLook Instantâneo (`Space`) e Miniaturas SIMD + SVG
- **O que mostrar na tela:** Selecionar um código `.rs` ou `.json` e apertar **`Space`** (mostrando *syntax highlighting*), depois uma foto em alta resolução e um arquivo `.svg` vetorial, exibindo a velocidade das miniaturas na Grade.
- **Narração:**
  > "Com a barra de espaço (**`Space`**), o **QuickLook** abre uma prévia instantânea de código com *syntax highlighting*, textos e imagens sem precisar abrir outro programa. As miniaturas usam redimensionamento **SIMD** (`fast_image_resize`), renderização vetorial de **SVG** (`resvg`) e cache persistente ultrarrápido em `redb`."
- **Destaque na tela:** `Space (QuickLook) • Syntax Highlighting • Thumbnails SIMD + SVG`

---

### 15. Janelas Flutuantes de Propriedades Simultâneas + Editor Nativo de Permissões (Linux POSIX & Windows NTFS)
- **O que mostrar na tela:** Abrir **Propriedades** de duas pastas ao mesmo tempo (mostrando elas posicionadas lado a lado com o fundo ainda interativo!), navegar pela aba **Permissões** exibindo presets, modo octal ao vivo (`0755`), proprietário/grupo e aplicação recursiva (mencionar o editor nativo de ACL NTFS Win32 no Windows).
- **Narração:**
  > "As janelas de **Propriedades** são flutuantes, arrastáveis, redimensionáveis e **não bloqueiam o fundo** — você pode abrir duas lado a lado para comparar pastas. Na aba **Permissões**, ele traz um editor moderno **POSIX no Linux** (com presets, octal ao vivo, bits especiais e aplicação recursiva) e um **editor nativo de ACL NTFS (Win32) no Windows**."
- **Destaque na tela:** `Múltiplas Propriedades lado a lado • Editor POSIX & NTFS nativo`

---

### 16. Seleção em Caixa (*Marquee*) com Auto-Scroll, Zoom no Grid e Atalhos Produtivos (`Ctrl+N` / `Ctrl+Shift+N`)
- **O que mostrar na tela:** Arrastar o mouse no espaço vazio selecionando vários cards enquanto a página rola automaticamente ao chegar perto da borda; dar zoom com `Ctrl + Scroll`; pressionar **`Ctrl+Shift+N`** (Nova Pasta) e **`Ctrl+N`** (Novo Arquivo com extensão, ex.: `teste.md`), mostrando inclusive o aviso inline elegante se digitar um nome duplicado.
- **Narração:**
  > "Os detalhes do dia a dia fazem toda a diferença: seleção em caixa estilo desktop com **auto-scroll** nas bordas, zoom fluido no Grid com **`Ctrl + Scroll`**, seleção por teclado com **`Shift + Setas`**, **`Ctrl+Shift+N`** para Nova Pasta e **`Ctrl+N`** para criar um **Novo Arquivo** já escolhendo a extensão — com validação imediata de nomes duplicados direto no modal."
- **Destaque na tela:** `Marquee + Auto-Scroll • Ctrl+Scroll (Zoom) • Ctrl+N / Ctrl+Shift+N`

---

### 17. Pilha de Desfazer (`Ctrl+Z`), Lixeira Virtual Unificada e Arquivos Recentes (`recent://`)
- **O que mostrar na tela:** Enviar um arquivo para a Lixeira com `Delete`, apertar **`Ctrl+Z`** vendo ele voltar imediatamente ao lugar original; abrir a **Lixeira** (`trash://`) e **Arquivos Recentes** (`recent://`) na barra lateral.
- **Narração:**
  > "Apagou ou renomeou sem querer? O Vagnarok mantém uma pilha de **Desfazer (`Ctrl+Z`)** que restaura arquivos da Lixeira e desfaz renomeações instantaneamente. Além disso, conta com **Lixeira virtual unificada** (inclusive no Windows e Flatpak) e visão de **Arquivos Recentes (`recent://`)** que pode ser desativada em Preferências se você preferir mais privacidade."
- **Destaque na tela:** `Ctrl+Z (Desfazer Lixeira & Renomeação) • trash:// & recent://`

---

### 18. Restauração Completa de Sessão Multi-Aba & Dual Pane + Scroll nas Abas
- **O que mostrar na tela:** Abrir 3 ou 4 abas + Dual Pane, usar a roda do mouse sobre a barra de abas para alternar rapidamente, mostrar a opção **"Restaurar abas da sessão"** em **Preferências → Geral**, fechar o app e reabrir vendo todas as abas e painéis voltarem exatamente onde estavam.
- **Narração:**
  > "Se você trabalha sempre nos mesmos projetos, basta ativar **Restaurar abas da sessão** em Preferências: ao reabrir o Vagnarok, todas as suas abas, a aba ativa e até o painel direito do Dual Pane voltam exatamente como você deixou — sempre respeitando a segurança de nunca reabrir cofres criptografados sem senha."
- **Destaque na tela:** `Restauração de Sessão (Abas + Dual Pane) • Scroll na barra de abas`

---

### 19. Ícones Híbridos do Sistema, `Abrir com...`, Atalhos (`Enviar para...`) e Processos Desacoplados
- **O que mostrar na tela:** Alternar o botão de ícones vetoriais (Lucide) ↔ **ícones nativos do sistema** (mostrando ícones reais de apps, `.AppImage`, `.exe`, `.lnk` com emblema de seta); abrir o menu **Enviar para... ▸** (criar atalho) e **Abrir com...**; abrir um vídeo/editor e fechar o Vagnarok mostrando que o app aberto continua rodando.
- **Narração:**
  > "Você escolhe o visual: ícones vetoriais minimalistas ou os **ícones reais do seu sistema** (inclusive por arquivo `.exe`, `.lnk`, `.desktop` e execução direta de **`.AppImage`/ELF**). Tem menu **Abrir com...** com app padrão por extensão, criação de atalhos via **Enviar para...**, e todo programa externo abre em processo **desacoplado** — se você fechar o gerenciador de arquivos, seu player ou editor continua aberto normalmente."
- **Destaque na tela:** `Ícones Híbridos • Abrir com... • AppImage/ELF • Processos Desacoplados`

---

### 20. Multiplataforma Real (Wayland, Xorg, Windows, Flatpak, `.deb`), 6 Idiomas e Open-Source (GPLv3)
- **O que mostrar na tela:** Alternar rapidamente o idioma no botão do topo (`PT` → `EN` → `ES` → `FR` → `DE` → `IT`), alternar a **Barra de Janela** (Nativa ↔ CSD Integrado arrastável e redimensionável pelas bordas), mostrar a página de Releases no GitHub com `.deb`, **Flatpak**, instalador **Windows Inno Setup** e `.zip` portátil + `SHA256SUMS.txt`.
- **Narração:**
  > "E para fechar: o Vagnarok File Manager é **100% open-source (GPLv3)**, já traduzido nativamente em **6 idiomas** com *Project Fluent*, tem **suporte nativo a Wayland e Xorg** no Linux (incluindo barra CSD arrastável e redimensionável), suporte completo a **Windows** com efeitos Mica/Acrylic, verificador embutido de novas versões estáveis e pacotes prontos para **`.deb`, Flatpak, instalador Windows e versão portátil**."
- **Destaque na tela:** `Wayland + Xorg + Windows • .deb / Flatpak / EXE / ZIP • 6 Idiomas • GPLv3`

---

## Encerramento & Call-to-Action (Final — ~45s)

- **Visual na tela:** Tela principal do Vagnarok File Manager + QR Code ou link do GitHub na tela.
- **Narração:**
  > "Essas foram as 20 melhores funcionalidades do **Vagnarok File Manager** — tudo em um único binário nativo em Rust, rápido e sem depender de dezenas de ferramentas separadas.  
  > O link do repositório no GitHub com os downloads para Linux (`.deb` e Flatpak) e Windows (instalador e portátil) está aqui na descrição. Se você curtiu o projeto, deixa o like, se inscreve no canal, dá uma estrela lá no GitHub e comenta qual dessas funcionalidades você mais gostou — ou o que você gostaria de ver nas próximas versões. Valeu e até o próximo vídeo!"

---

## Capítulos Prontos para a Descrição do YouTube (ajustar minutos na edição)

```text
00:00 Introdução — Por que um gerenciador 100% Rust?
00:45 01. Performance Nativa em Rust + GPU (wgpu) e Virtualização
01:30 02. Cofres Criptografados Integrados (.vault — Argon2id + XChaCha20)
02:45 03. Tela Dividida Simétrica (Dual-Pane Split View — F3)
03:30 04. Notas e Tags Coloridas em Arquivos e Pastas (Sidecar / redb)
04:20 05. Ejeção Segura Real com Sincronização de Buffers
05:05 06. Quick Jump (Ctrl+P) e Command Palette (Ctrl+Shift+P)
05:50 07. Filtro Rápido Instantâneo com Tokens (Ctrl+K)
06:35 08. Busca Avançada e "Pesquisar contendo..." (Ctrl+Shift+F)
07:20 09. Analisador de Espaço em Disco com Treemap Interativo
08:05 10. Buscador de Arquivos Duplicados em 4 Níveis
08:50 11. Renomeação em Lote Visual (EXIF, ID3, Regex e Ctrl+Z)
09:40 12. Arquivos Compactados Transparentes + Senha + Background
10:25 13. Montagem de ISO/IMG e Unidades Hotplug
11:05 14. QuickLook Instantâneo (Space) e Miniaturas SIMD + SVG
11:50 15. Propriedades Flutuantes Simultâneas + Permissões POSIX e NTFS
12:40 16. Marquee Auto-Scroll, Zoom no Grid e Atalhos (Ctrl+N / Ctrl+Shift+N)
13:25 17. Desfazer (Ctrl+Z), Lixeira Unificada e Arquivos Recentes
14:05 18. Restauração Completa de Sessão (Abas + Dual Pane)
14:45 19. Ícones Híbridos, Abrir Com..., AppImage e Processos Desacoplados
15:30 20. Wayland, Xorg, Windows, Flatpak, .deb e 6 Idiomas (GPLv3)
16:15 Conclusão e Download no GitHub
```
