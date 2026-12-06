# Spec 00 — Índice do Spec Kit & Critérios Globais

Este diretório contém a especificação executável do **Vagnarok File Manager** para uso por engenheiros e agentes de código.

## Metadados Oficiais do Projeto
| Campo | Valor Canônico |
| :--- | :--- |
| **Aplicativo** | Vagnarok File Manager (`dev.vagnarok.FileManager`) |
| **Desenvolvedor** | `VaGNaroK` |
| **E-mail de Contato** | `indialuz42@gmail.com` |
| **Repositório** | https://github.com/VaGNaroK/vagnarok_file_manager |
| **Licença** | `GPL-3.0-or-later` (GNU GPL v3.0) |

## Arquivos da Especificação
1. [01-mockup-reconciliation.md](01-mockup-reconciliation.md) — Decisões oficiais que resolvem divergências entre [DESIGN.md](../DESIGN.md), `code.html` e o mockup inicial `screen.png`.
2. [02-design-system-tokens.md](02-design-system-tokens.md) — Paletas (`ObsidianFlow` Dark e `AetherLight` Light), tipografia (`Inter`, `JetBrains Mono`), espaçamento, raios e elevação para o crate `fm-theme`.
3. [03-architecture-contracts.md](03-architecture-contracts.md) — Contratos Rust de domínio (`fm-core`), trait `VfsProvider`, estado de abas/seleção, eventos assíncronos e cancelamento.
4. [04-ui-components-and-views.md](04-ui-components-and-views.md) — Comportamento e layout de cada região da interface (Header, Sidebar, Canvas virtualizado, Inspector, QuickLook e Status Bar).
5. [05-tech-stack-prototype.md](05-tech-stack-prototype.md) — Stack tecnológica definitiva (Iced + wgpu + Rust nativo), estrutura inicial de `Cargo.toml`, política de versionamento e roadmap do protótipo (`P0` a `P3`).
6. [06-vault-permanent-decrypt.md](06-vault-permanent-decrypt.md) — Especificação futura (backlog): descriptografia permanente segura de cofres locais (`.vault` → pasta comum) com reautenticação, verificação AEAD atômica e rollback.
7. [07-telegram-channel-inbox-import.md](07-telegram-channel-inbox-import.md) — Especificação futura (backlog): importação segura e incremental de arquivos enviados/encaminhados diretamente no canal `Vagnarok Drive` pelo app oficial do Telegram (celular/web).

## Critérios Globais de Aceitação (Definition of Done)
* **Zero WebView / Zero C++ pesado**: Toda interface em `iced` (`wgpu` + fallback `tiny-skia`) e todo processamento de sistema em Rust nativo.
* **Responsividade**: A thread de UI permanece livre durante varredura de diretórios, geração de thumbnails, cálculo de SHA-256 e leitura Git.
* **Paridade Linux + Windows**: Qualquer funcionalidade entregue no protótipo deve compilar e respeitar semântica de caminhos em ambos os sistemas.
* **Fidelidade Visual ao Mockup Reconciliado**: Suporte imediato à alternância entre *Aether Light* (visual de `screen.png`) e *Obsidian Flow* (especificação de `DESIGN.md`).
* **Commit e Notificação Obrigatórios**: Toda entrega com mudanças no repositório deve ser finalizada após as verificações com `git commit` imediato (seguindo Conventional Commits, sem incluir artefatos temporários ou builds) e o usuário deve ser expressamente avisado na resposta sobre o hash, a mensagem e os arquivos do(s) commit(s) realizado(s).

## Fluxo Git e Releases Obrigatórios
1. Em toda nova funcionalidade, correção ou ajuste relevante no projeto, atualize a seção `## [Não lançado]` do `CHANGELOG.md` antes de commitar (salvo se o usuário pedir explicitamente o contrário).
2. Após concluir e validar qualquer alteração (código, documentação, specs, assets ou CI/CD), faça o `git commit` antes de encerrar a tarefa — salvo quando o usuário pedir explicitamente para não commitar.
3. Revise `git status` para não versionar arquivos temporários ou diretórios ignorados e utilize mensagens no padrão Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, etc.).
4. Sempre informe ao usuário na resposta final os commits criados (hash curto, mensagem e resumo do escopo).
5. **Checklist de Release (7 arquivos sincronizados)**: Todo bump de versão ou lançamento (alpha/beta/rc/estável) deve atualizar obrigatoriamente e em conjunto:
   * `Cargo.toml` (`[workspace.package].version` — fonte única dos 8 crates e `CARGO_PKG_VERSION`)
   * `Cargo.lock` (sincronizado e válido sob `--locked`)
   * `CHANGELOG.md` (seção `## [<versão>] — YYYY-MM-DD` + linha no resumo cronológico)
   * `README.md` (badge de versão, estágio atual, novas funcionalidades e atalhos)
   * `packaging/linux/dev.vagnarok.FileManager.metainfo.xml` (primeira tag `<release version="<versão>" date="YYYY-MM-DD">` no topo de `<releases>`)
   * `packaging/windows/vagnarok.iss` (fallbacks `#define AppVersion` e `#define NumericVersion`)
   * `crates/fm-app/vagnarok.manifest` (`assemblyIdentity version="<major>.<minor>.<patch>.<rev>"`)
   * A sincronia completa desses 7 arquivos é exigida pelo `scripts/cut-release.sh` e bloqueada automaticamente pelo job `preflight` em `.github/workflows/release.yml` (detalhes em [05-tech-stack-prototype.md](05-tech-stack-prototype.md)).
