# Spec 07 — Importação de Arquivos Enviados/Encaminhados Diretamente no Canal `Vagnarok Drive`

> **Status:** Planejado (Backlog futuro — pós-estabilização do Beta)
> **Escopo:** `fm-telegram` (`channel`, `service`, `types`), `fm-core` (`i18n`), `fm-app` (`telegram_drive`, `views/telegram_drive`)
> **Plataformas:** Linux (nativo e Flatpak) e Windows (100% Rust nativo)

---

## 1. Objetivo

Permitir que arquivos, fotos, vídeos, áudios e documentos **enviados ou encaminhados manualmente pelo próprio usuário** diretamente no canal privado `Vagnarok Drive` (por exemplo, pelo app oficial do Telegram no celular ou navegador) sejam **descobertos e indexados no catálogo `vagnarok_drive_v1`**, aparecendo normalmente no **Vagnarok Telegram Drive** com suporte a visualização, download, renomeação, movimentação e exclusão.

Hoje, o catálogo é mantido estritamente pelo manifesto fixado (`vagnarok_drive_v1`), e a reconciliação (`reconcile_deleted_channel_entries`) apenas remove itens cujas mensagens foram apagadas no canal — ignorando novas mensagens avulsas postadas fora do Vagnarok File Manager.

---

## 2. Regras de Segurança, Integridade e Anti-Flood (Obrigatórias)

1. **Nunca indexar mensagens técnicas do próprio Vagnarok Drive**:
   * Ignorar a mensagem fixada do manifesto (`manifest_msg_id`), todas as continuações (`continuation_msg_ids`) e qualquer mensagem que satisfaça `is_vagnarok_catalog_message(text)`.
   * Ignorar mensagens que já pertençam a alguma entrada do catálogo — tanto `entry.message_id` quanto **todos** os `seg.message_id` de arquivos multi-segmento (`entry.segments`) e versões em `/Backups`.
   * Ignorar mensagens puramente de texto ou de serviço (`Message::Service`, eventos de pin/título) sem mídia/documento anexado.
2. **Isolamento seguro com E2EE (`VGE1`)**:
   * Arquivos enviados pelo app oficial do Telegram **não** estão cifrados no formato `VGE1`.
   * Todo item importado externamente deve ser indexado com `enc: None` (mesmo quando a nuvem tiver E2EE habilitado para uploads futuros pelo desktop), permitindo download direto sem erro de descriptografia e exibindo claramente que não é um item E2EE.
   * **Opcional futuro**: ação *"Criptografar item importado"* para reenviar sob `VGE1` e apagar a mensagem original em claro.
3. **Sem poluir a raiz involuntariamente (destino previsível + sanitização)**:
   * Destino padrão configurável: pasta virtual dedicada **`/Importados`** (ou raiz `/`, com preferência por `/Importados` criada automaticamente caso não exista) para manter a organização do usuário intacta.
   * Sanitização obrigatória de nomes via `sanitize_download_filename` (rejeitando `..`, barras, bytes NUL e caracteres inválidos no Windows).
   * Para mídias sem `DocumentAttributeFilename` (ex.: fotos enviadas comprimidas pelo celular, notas de voz ou vídeos rápidos): gerar nome determinístico e amigável a partir do tipo + data + `msg_id` (ex.: `foto_2026-12-04_msg1042.jpg`, `video_2026-12-04_msg1043.mp4`, `audio_2026-12-04_msg1044.ogg`).
   * Resolver colisões de nome na pasta de destino usando `resolve_unique_cloud_name` (mesma lógica de uploads comuns).
4. **Arquitetura Anti-Flood e Varredura Incremental (Cursor)**:
   * Persistir no cache local (`redb`, por `channel_id`) ou em metadado do catálogo o **`last_scanned_msg_id: i32`** já inspecionado.
   * Na sincronização incremental, usar `messages.getHistory` limitado apenas às mensagens com `id > last_scanned_msg_id` (em lotes de no máximo `100` mensagens, respeitando `channel_flood_until_ms` e o mesmo pacing anti-flood do `fm-telegram`).
   * Gravar o manifesto atualizado no canal **1 única vez** ao final do lote importado (nunca 1 `edit_message` por arquivo!).
   * Se ocorrer erro de rede ou `FLOOD_WAIT`, abortar sem avançar `last_scanned_msg_id` e sem corromper o catálogo.
5. **Aviso sobre privacidade de canal compartilhado**:
   * O canal `Vagnarok Drive` continua projetado como canal privado **individual** da conta do usuário; a UI não deve incentivar adicionar terceiros ao canal, pois outros participantes teriam acesso aos arquivos sem E2EE e administradores poderiam alterar o manifesto fixado.

---

## 3. Contratos de Arquitetura Propostos

### 3.1 `fm-telegram` (`crates/fm-telegram/src/channel.rs` e `service.rs`)

```rust
pub struct ChannelImportSummary {
    pub imported_count: usize,
    pub scanned_messages: usize,
    pub highest_msg_id: i32,
    pub destination_folder: String,
}

pub struct ChannelImportOptions {
    /// Pasta virtual de destino (padrão: "/Importados" ou "/").
    pub destination_folder: String,
    /// Limite máximo de mensagens inspecionadas por ciclo (proteção anti-flood).
    pub max_messages_per_run: usize,
    /// Cursor incremental: só analisa mensagens com `id > min_msg_id` (0 = varredura completa inicial).
    pub min_msg_id: i32,
}
```

* Função principal em `channel.rs`:
  * `pub async fn scan_and_import_external_channel_media(client: &Client, state: &mut RemoteCatalogState, opts: &ChannelImportOptions) -> Result<ChannelImportSummary, TelegramError>`
* Extração de metadados por tipo de mídia MTProto:
  * `MessageMedia::Document` → nome via `DocumentAttribute::Filename` (ou fallback por `mime_type`), `size_bytes = doc.size`, `mime = doc.mime_type`.
  * `MessageMedia::Photo` → maior `PhotoSize` disponível para estimativa de tamanho, `mime = "image/jpeg"`, nome `foto_<YYYY-MM-DD>_msg<id>.jpg`.
  * Demais mídias sem payload baixável (enquetes, contatos, localização, previews de link) → ignoradas.
* Integração em `service.rs`:
  * Método explícito `import_external_channel_files(&self) -> Result<(CloudCatalog, ChannelImportSummary), TelegramError>`.
  * Opcionalmente acionável também durante `refresh_and_reconcile_catalog` quando o usuário habilitar a preferência *"Importar automaticamente arquivos enviados pelo Telegram"*.

### 3.2 `fm-app` (`telegram_drive.rs` e `views/telegram_drive.rs`)

* **Modo seguro inicial (sob demanda)**:
  * Botão ou item no menu **`+ Novo`** / menu da conta: **"Importar arquivos enviados no Telegram"** (`TelegramDriveMsg::ImportExternalChannelFiles`).
  * Exibe banner informativo discreto ao concluir: *"Importados N arquivos enviados diretamente no canal para /Importados"*.
* **Opção futura de automação**:
  * Toggle nas configurações do Telegram Drive: *"Importar automaticamente arquivos enviados pelo celular no canal"* (desligado ou com debounce seguro ≥ `30s` e respeito total a `FLOOD_WAIT`).

### 3.3 `fm-core` (`i18n`)

* Adicionar chaves Fluent nos **6 idiomas** (`pt-BR`, `en-US`, `es-ES`, `fr-FR`, `de-DE`, `it-IT`):
  * `tg-import-channel-action` (*"Importar arquivos enviados no canal"*)
  * `tg-import-channel-folder` (*"Importados"*)
  * `tg-import-channel-done` (*"Importados { $count } arquivo(s) enviados diretamente no Telegram."*)
  * `tg-import-channel-none` (*"Nenhum arquivo novo enviado fora do aplicativo."*)

---

## 4. Critérios de Aceitação (Quando Implementado)

1. Enviar uma foto e um PDF pelo app oficial do Telegram (celular) para o canal `Vagnarok Drive` e acionar a importação/atualização no desktop → ambos aparecem listados, baixáveis e com miniatura funcionando.
2. Encaminhar um arquivo de outro grupo/canal do Telegram para `Vagnarok Drive` → aparece importado com nome sanitizado e sem duplicar caso a importação seja rodada novamente (idempotência por `message_id`).
3. Mensagens técnicas (`vagnarok_drive_v1`, chunks de continuação) e segmentos `.part` de uploads multi-segmento **nunca** são importados como arquivos soltos.
4. Arquivos enviados pelo celular em uma conta com E2EE ativo são importados com `enc: None` e baixam normalmente sem falhar a verificação AEAD.
5. Testes unitários em `fm-telegram` cobrindo: filtro de IDs conhecidos (incluindo segmentos), extração de nome/MIME de `Document` e `Photo`, idempotência de cursor (`last_scanned_msg_id`) e resolução de colisão de nomes.
