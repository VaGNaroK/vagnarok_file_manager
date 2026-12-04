# Spec 06 — Descriptografia Permanente de Cofre Local (`.vault` → Pasta Comum)

> **Status:** Planejado (Backlog futuro)
> **Escopo:** `fm-fs` (`vault`), `fm-core` (`i18n`), `fm-app` (`vault_modal`, `modals`, `app`)
> **Plataformas:** Linux (nativo e Flatpak) e Windows (100% Rust nativo)

---

## 1. Objetivo

Permitir que o proprietário autenticado de um **Cofre Criptografado Local** (`.vault`) reverta a criptografia de forma segura, convertendo o cofre de volta em uma pasta comum no sistema de arquivos — operação inversa de **"Criptografar em Cofre..."** (`VaultModalKind::EncryptFolder`).

---

## 2. Modelo de Ameaças e 5 Salvaguardas Obrigatórias

Esta operação é aceitável do ponto de vista de segurança (equivalente ao *Permanently Decrypt* do VeraCrypt / *Turn off BitLocker*) **somente** se todas as 5 salvaguardas abaixo forem cumpridas sem exceção:

1. **Reautenticação obrigatória com a senha atual**:
   * Mesmo que o cofre já esteja desbloqueado na sessão atual em RAM, o modal **deve exigir a digitação da senha atual** e validá-la via derivação **Argon2id** + verificação do cabeçalho/índice autenticado antes de iniciar qualquer leitura de blobs.
   * Impede que terceiros com acesso físico momentâneo a uma máquina desbloqueada removam a criptografia silenciosamente.
2. **Aviso explícito de exposição em texto claro**:
   * O modal deve exibir um banner de alerta (`status_warning`) deixando claro que:
     * todos os arquivos passarão a ficar **em texto claro no disco**, acessíveis ao SO, backups e indexadores;
     * em SSDs com *wear-leveling*, a remoção do `.vault` não equivale a apagamento forense de blocos antigos.
3. **Descriptografia atômica, autenticada e não-destrutiva (zero perda de dados)**:
   * **Checagem prévia de espaço livre**: antes de começar, somar o tamanho em claro de todas as entradas do índice do cofre e verificar o espaço disponível no filesystem de destino (`statvfs` no Linux / `GetDiskFreeSpaceExW` no Windows), abortando com erro claro se não houver margem segura.
   * **Diretório temporário no mesmo filesystem**: descriptografar para um diretório temporário irmão (ex.: `.<nome>.vagnarok-decrypting.<rand>`) validando a tag AEAD **XChaCha20-Poly1305** de 100% dos chunks de 64 KiB de todos os arquivos.
   * **Flush explícito de buffers**: executar `sync_all()` nos arquivos gravados (e `syncfs` no Linux / `FlushFileBuffers` no Windows) antes de promover a pasta temporária para o nome final (`<nome>` sem `.vault`, tratando colisões de nome).
   * **Rollback automático**: se ocorrer falha de I/O, erro de autenticação AEAD (blob corrompido) ou **cancelamento pelo usuário (`CancellationToken`)**, o diretório temporário parcial deve ser completamente removido e o `.vault` original permanece **100% intacto**.
4. **Controle explícito sobre o `.vault` original (sem Lixeira do SO)**:
   * Exibir checkbox explícito no modal: **"Remover o cofre `.vault` original após descriptografar com sucesso"** (padrão recomendado: **desmarcado**, mantendo o `.vault` como backup até o usuário conferir a pasta descriptografada).
   * Caso o usuário marque a remoção, a exclusão do `.vault` só pode ocorrer **após** o rename atômico e o flush bem-sucedidos da pasta final, usando remoção permanente direta (`remove_dir_all`) — **nunca** enviando blobs/metadados do cofre para a Lixeira do SO.
5. **Encerramento de sessão e limpeza de chaves em RAM**:
   * Ao concluir (com sucesso ou erro), zerar a chave derivada com `Zeroizing` e, caso o `.vault` original tenha sido removido, bloquear/remover a sessão ativa do `VaultManager` e redirecionar quaisquer abas abertas dentro do `.vault` para o diretório pai ou para a nova pasta descriptografada.

---

## 3. Contratos de Arquitetura Propostos

### 3.1 `fm-fs` (`crates/fm-fs/src/vault.rs`)

```rust
pub struct VaultDecryptOptions {
    pub vault_root: PathBuf,
    pub password: Zeroizing<String>,
    pub dest_dir: PathBuf,
    pub remove_source_vault: bool,
}

pub struct VaultDecryptSummary {
    pub dest_dir: PathBuf,
    pub files_decrypted: usize,
    pub dirs_created: usize,
    pub bytes_written: u64,
    pub source_vault_removed: bool,
}
```

* Assinatura em worker bloqueante/assíncrono (fora da thread de UI):
  * `pub fn decrypt_vault_to_folder(opts: VaultDecryptOptions, cancel: &CancellationToken, on_progress: impl Fn(VaultTransferProgress)) -> FmResult<VaultDecryptSummary>`
* Regras obrigatórias de implementação:
  * Respeitar `AGENTS.md` #5 no Windows (`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` ao ler blobs).
  * Rejeitar qualquer caminho relativo malicioso (`..`, absoluto ou separadores inválidos) ao reconstruir a hierarquia do índice cifrado (proteção equivalente a *Zip-Slip*).
  * Preservar permissões básicas / timestamps (`mtime`) quando disponíveis no índice.
  * Tratar erro de colisão se `dest_dir` já existir (falhar antes de iniciar ou sugerir nome alternativo no modal).

### 3.2 `fm-app` (`vault_modal.rs`, `modals.rs`, `app.rs`)

* **Menu de contexto de pasta `.vault`** (`crates/fm-app/src/views/modals.rs`):
  * Adicionar ação **"Descriptografar cofre para pasta comum..."** (`Message::OpenDecryptVaultModal(path)`), disponível tanto para cofres bloqueados quanto desbloqueados.
* **Modal dedicado** (`crates/fm-app/src/views/vault_modal.rs`):
  * Novo variante `VaultModalKind::DecryptToFolder { vault_root: PathBuf }`.
  * Campos:
    * Nome da pasta de destino (pré-preenchido com o nome do cofre sem sufixo `.vault`, validando colisão inline).
    * Campo de senha atual (obrigatório, mascarado).
    * Checkbox *"Remover o cofre `.vault` original após descriptografar com sucesso"* (desmarcado por padrão).
    * Aviso de segurança (`status_warning`) sobre exposição em texto claro.
    * Barra de progresso em streaming (`arquivo X/Y`, bytes, `%`) + botão **Cancelar**.
* **Sincronização de UI pós-conclusão**:
  * Recarregar painéis visíveis (incluindo Split View) e atualizar a barra de rodapé com o status de dispositivo sincronizado quando aplicável.

### 3.3 `fm-core` (`i18n`)

* Adicionar chaves Fluent nos **6 idiomas** (`pt-BR`, `en-US`, `es-ES`, `fr-FR`, `de-DE`, `it-IT`):
  * `vault-decrypt-folder-action` (*"Descriptografar cofre para pasta comum..."*)
  * `vault-decrypt-modal-title`
  * `vault-decrypt-warning`
  * `vault-decrypt-dest-label`
  * `vault-decrypt-remove-source`
  * `vault-decrypt-confirm-btn`
  * `vault-decrypt-success-notice`

---

## 4. Critérios de Aceitação & Testes Obrigatórios

1. **Senha incorreta** rejeita imediatamente sem criar pasta temporária nem alterar o `.vault`.
2. **Roundtrip completo** (`encrypt_folder` → `decrypt_vault_to_folder`) preserva 100% da árvore de subpastas, nomes UTF-8 e conteúdo binário (validado por SHA-256) em Linux e Windows.
3. **Integridade AEAD**: alterar 1 byte de qualquer blob no `.vault` faz a operação abortar com erro criptográfico, limpa o temporário parcial e mantém o `.vault` original intacto.
4. **Cancelamento via `CancellationToken`**: interrompe em streaming, remove a pasta temporária parcial e preserva integralmente o `.vault` original.
5. **Modo manter vs. remover `.vault`**:
   * `remove_source_vault = false`: pasta comum criada e `.vault` preservado.
   * `remove_source_vault = true`: `.vault` removido diretamente (sem Lixeira) somente após sucesso completo; sessão do cofre encerrada.
6. **Colisão de destino / espaço insuficiente**: retorna erro limpo sem sobrescrever pasta existente nem deixar lixo temporário.
