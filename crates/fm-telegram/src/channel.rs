use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use grammers_client::Client;
use grammers_client::message::InputMessage;
use grammers_session::types::{PeerAuth, PeerId, PeerRef};
use grammers_tl_types as tl;

use crate::catalog::{
    CATALOG_VERSION, CatalogChunkPayload, VAGNAROK_DRIVE_CHANNEL_ABOUT,
    VAGNAROK_DRIVE_CHANNEL_TITLE, encode_all_chunks, encode_chunk_message,
    is_vagnarok_catalog_message, parse_chunk_message, partition_entries_append_stable,
    reassemble_catalog,
};
use crate::error::TelegramError;
use crate::transfer::flood_jitter_ms;
use crate::types::{CloudCatalog, CloudEntryKind};

/// Intervalo mínimo entre envios/edições estruturais de múltiplos chunks do catálogo
/// (inspirado no `CHUNK_SEND_DELAY_MS = 1100` do TeleDrive para evitar rajada em canais).
pub const CHUNK_SEND_DELAY_MS: u64 = 1_100;

/// Referência resolvida para o canal privado exclusivo `Vagnarok Drive`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveChannelRef {
    pub channel_id: i64,
    pub access_hash: i64,
}

impl DriveChannelRef {
    pub fn peer_ref(self) -> PeerRef {
        PeerRef {
            id: PeerId::channel(self.channel_id).unwrap_or_else(PeerId::self_user),
            auth: PeerAuth::from_hash(self.access_hash),
        }
    }
}

/// Estado remoto carregado do canal privado `Vagnarok Drive`.
#[derive(Debug, Clone)]
pub struct RemoteCatalogState {
    pub channel: DriveChannelRef,
    pub manifest_msg_id: i32,
    pub continuation_msg_ids: Vec<i32>,
    pub layout: Vec<Vec<String>>,
    pub last_encoded_chunks: Vec<String>,
    pub catalog: CloudCatalog,
}

/// Pontuação usada para escolher deterministicamente o canal canônico `Vagnarok Drive`
/// quando existem múltiplos candidatos na conta (ex.: após reinstalação ou duplicação antiga).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelCandidateScore {
    pub channel: DriveChannelRef,
    pub has_catalog: bool,
    pub total_chunks: usize,
    pub manifest_entries: usize,
    pub revision: u64,
    pub updated_at: i64,
}

/// Seleciona deterministicamente o melhor canal `Vagnarok Drive` dentre os candidatos:
/// 1) Canal que possui manifesto `vagnarok_drive_v1` válido;
/// 2) Canal que já contém arquivos/chunks salvos (nunca prefere um canal vazio sobre um populado);
/// 3) Maior quantidade de chunks / entradas no manifesto;
/// 4) Maior `revision` e `updated_at`;
/// 5) Em empate absoluto, menor `channel_id` (canal original mais antigo).
pub(crate) fn select_best_drive_channel(
    candidates: &[ChannelCandidateScore],
) -> Option<DriveChannelRef> {
    candidates
        .iter()
        .max_by_key(|c| {
            let has_data = c.manifest_entries > 0 || c.total_chunks > 1;
            (
                c.has_catalog,
                has_data,
                c.total_chunks,
                c.manifest_entries,
                c.revision,
                c.updated_at,
                Reverse(c.channel.channel_id),
            )
        })
        .map(|c| c.channel)
}

async fn inspect_candidate_score(
    client: &Client,
    channel: DriveChannelRef,
) -> Result<ChannelCandidateScore, TelegramError> {
    let mut score = ChannelCandidateScore {
        channel,
        has_catalog: false,
        total_chunks: 0,
        manifest_entries: 0,
        revision: 0,
        updated_at: 0,
    };
    if let Some(pinned) = get_pinned_message_optional(client, channel.peer_ref()).await?
        && is_vagnarok_catalog_message(pinned.text())
        && let Ok(parsed) = parse_chunk_message(pinned.id(), pinned.text())
    {
        score.has_catalog = true;
        score.total_chunks = parsed.payload.total_chunks.max(1);
        score.manifest_entries = parsed.payload.entries.len();
        score.revision = parsed.payload.revision;
        score.updated_at = parsed.payload.updated_at;
    }
    Ok(score)
}

fn input_peer_from_page(
    peer: &tl::enums::Peer,
    users: &HashMap<i64, i64>,
    channels: &HashMap<i64, i64>,
) -> tl::enums::InputPeer {
    match peer {
        tl::enums::Peer::User(u) => tl::enums::InputPeer::User(tl::types::InputPeerUser {
            user_id: u.user_id,
            access_hash: users.get(&u.user_id).copied().unwrap_or(0),
        }),
        tl::enums::Peer::Chat(c) => {
            tl::enums::InputPeer::Chat(tl::types::InputPeerChat { chat_id: c.chat_id })
        }
        tl::enums::Peer::Channel(c) => tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
            channel_id: c.channel_id,
            access_hash: channels.get(&c.channel_id).copied().unwrap_or(0),
        }),
    }
}

fn message_id_and_date(msg: &tl::enums::Message) -> Option<(i32, i32)> {
    match msg {
        tl::enums::Message::Message(m) => Some((m.id, m.date)),
        tl::enums::Message::Service(m) => Some((m.id, m.date)),
        tl::enums::Message::Empty(_) => None,
    }
}

async fn collect_drive_channels_in_folder(
    client: &Client,
    folder_id: i32,
    candidates: &mut Vec<DriveChannelRef>,
) -> Result<(), TelegramError> {
    const PAGE_LIMIT: i32 = 100;
    const MAX_PAGES: usize = 50;

    let mut exclude_pinned = false;
    let mut offset_date: i32 = 0;
    let mut offset_id: i32 = 0;
    let mut offset_peer = tl::enums::InputPeer::Empty;

    for _page in 0..MAX_PAGES {
        let req = tl::functions::messages::GetDialogs {
            exclude_pinned,
            folder_id: Some(folder_id),
            offset_date,
            offset_id,
            offset_peer: offset_peer.clone(),
            limit: PAGE_LIMIT,
            hash: 0,
        };
        let resp = client
            .invoke(&req)
            .await
            .map_err(TelegramError::from_invocation)?;

        let (dialogs, messages, users, chats, is_last) = match resp {
            tl::enums::messages::Dialogs::Dialogs(d) => {
                (d.dialogs, d.messages, d.users, d.chats, true)
            }
            tl::enums::messages::Dialogs::Slice(d) => {
                let done = (d.dialogs.len() as i32) < PAGE_LIMIT;
                (d.dialogs, d.messages, d.users, d.chats, done)
            }
            tl::enums::messages::Dialogs::NotModified(_) => break,
        };

        let mut user_hashes: HashMap<i64, i64> = HashMap::with_capacity(users.len());
        for user in &users {
            if let tl::enums::User::User(u) = user
                && let Some(hash) = u.access_hash
            {
                user_hashes.insert(u.id, hash);
            }
        }

        let mut channel_hashes: HashMap<i64, i64> = HashMap::with_capacity(chats.len());
        for chat in &chats {
            if let tl::enums::Chat::Channel(ch) = chat
                && let Some(access_hash) = ch.access_hash
            {
                channel_hashes.insert(ch.id, access_hash);
                if ch.broadcast
                    && ch.creator
                    && !ch.left
                    && ch.title.eq_ignore_ascii_case(VAGNAROK_DRIVE_CHANNEL_TITLE)
                {
                    let cref = DriveChannelRef {
                        channel_id: ch.id,
                        access_hash,
                    };
                    if !candidates.iter().any(|c| c.channel_id == cref.channel_id) {
                        candidates.push(cref);
                    }
                }
            }
        }

        if is_last || dialogs.is_empty() {
            break;
        }

        let mut msg_dates: HashMap<i32, i32> = HashMap::with_capacity(messages.len());
        for m in &messages {
            if let Some((id, date)) = message_id_and_date(m) {
                msg_dates.insert(id, date);
            }
        }

        let Some(last_dialog) = dialogs.last() else {
            break;
        };
        let (last_peer, top_msg_id) = match last_dialog {
            tl::enums::Dialog::Dialog(d) => (&d.peer, d.top_message),
            tl::enums::Dialog::Folder(d) => (&d.peer, d.top_message),
            tl::enums::Dialog::Community(_) => break,
        };
        let next_peer = input_peer_from_page(last_peer, &user_hashes, &channel_hashes);
        let (next_id, next_date) = if let Some(&date) = msg_dates.get(&top_msg_id) {
            (top_msg_id, date)
        } else if let Some((id, date)) = messages.iter().rev().find_map(message_id_and_date) {
            (id, date)
        } else {
            break;
        };

        if next_date == offset_date && next_id == offset_id {
            break;
        }
        exclude_pinned = true;
        offset_date = next_date;
        offset_id = next_id;
        offset_peer = next_peer;
    }

    Ok(())
}

/// Localiza o canal privado `Vagnarok Drive` em todos os diálogos ativos (`folder: 0`) e arquivados (`folder: 1`)
/// com paginação completa, priorizando o canal que já possui arquivos/catálogo salvo.
/// Só cria um novo canal privado exclusivo se a varredura concluir sem erro e nenhum canal existir.
pub async fn discover_or_create_drive_channel(
    client: &Client,
    cached_channel: Option<DriveChannelRef>,
) -> Result<DriveChannelRef, TelegramError> {
    let mut scored: Vec<ChannelCandidateScore> = Vec::new();

    // Caminho rápido: se já temos um canal salvo em cache com arquivos/revisão remota,
    // reutiliza imediatamente em 1 RPC sem precisar paginar todos os diálogos.
    if let Some(cached) = cached_channel.filter(|c| c.channel_id != 0)
        && let Ok(score) = inspect_candidate_score(client, cached).await
    {
        if score.has_catalog
            && (score.manifest_entries > 0 || score.total_chunks > 1 || score.revision > 0)
        {
            return Ok(cached);
        }
        scored.push(score);
    }

    let mut candidates: Vec<DriveChannelRef> = Vec::new();
    // Pasta 0 (diálogos ativos) é obrigatória: se falhar por rede/FLOOD_WAIT,
    // NUNCA cria um canal duplicado por engano.
    collect_drive_channels_in_folder(client, 0, &mut candidates).await?;

    // Pasta 1 (arquivados): se falhar e ainda não encontramos nenhum canal ativo,
    // também propaga o erro para impedir criação acidental de duplicata.
    if let Err(err) = collect_drive_channels_in_folder(client, 1, &mut candidates).await {
        if candidates.is_empty() && scored.is_empty() {
            return Err(err);
        }
        tracing::debug!("falha ao listar diálogos arquivados (folder 1): {err}");
    }

    for cref in candidates {
        if scored
            .iter()
            .any(|s| s.channel.channel_id == cref.channel_id)
        {
            continue;
        }
        match inspect_candidate_score(client, cref).await {
            Ok(score) => scored.push(score),
            Err(err) => {
                tracing::debug!(
                    "falha ao inspecionar candidato Vagnarok Drive {}: {err}",
                    cref.channel_id
                );
                scored.push(ChannelCandidateScore {
                    channel: cref,
                    has_catalog: false,
                    total_chunks: 0,
                    manifest_entries: 0,
                    revision: 0,
                    updated_at: 0,
                });
            }
        }
    }

    if let Some(best) = select_best_drive_channel(&scored) {
        return Ok(best);
    }

    create_drive_channel(client).await
}

async fn create_drive_channel(client: &Client) -> Result<DriveChannelRef, TelegramError> {
    let req = tl::functions::channels::CreateChannel {
        broadcast: true,
        megagroup: false,
        for_import: false,
        forum: false,
        title: VAGNAROK_DRIVE_CHANNEL_TITLE.to_owned(),
        about: VAGNAROK_DRIVE_CHANNEL_ABOUT.to_owned(),
        geo_point: None,
        address: None,
        ttl_period: None,
    };
    let updates = client
        .invoke(&req)
        .await
        .map_err(TelegramError::from_invocation)?;

    let chats = match updates {
        tl::enums::Updates::Updates(u) => u.chats,
        tl::enums::Updates::Combined(u) => u.chats,
        _ => Vec::new(),
    };
    for chat in chats {
        if let tl::enums::Chat::Channel(ch) = chat
            && let Some(access_hash) = ch.access_hash
        {
            return Ok(DriveChannelRef {
                channel_id: ch.id,
                access_hash,
            });
        }
    }
    Err(TelegramError::Channel(
        "Telegram não retornou o canal recém-criado".to_owned(),
    ))
}

/// Carrega o catálogo remoto a partir da mensagem fixada (manifesto + continuações).
/// Se o canal ainda estiver vazio, inicializa o manifesto v1 e fixa no canal.
pub async fn load_or_init_remote_catalog(
    client: &Client,
    channel: DriveChannelRef,
) -> Result<RemoteCatalogState, TelegramError> {
    let peer = channel.peer_ref();

    if let Some(pinned) = get_pinned_message_optional(client, peer).await?
        && is_vagnarok_catalog_message(pinned.text())
    {
        let manifest_text = pinned.text().to_owned();
        let manifest = parse_chunk_message(pinned.id(), &manifest_text)?;
        let continuation_ids = manifest.continuation_msg_ids.clone();
        let mut parsed_chunks = vec![manifest];
        let mut encoded_chunks = vec![manifest_text];

        if !continuation_ids.is_empty() {
            let fetched = client
                .get_messages_by_id(peer, &continuation_ids)
                .await
                .map_err(TelegramError::from_invocation)?;
            for (expected_id, opt_msg) in continuation_ids.iter().zip(fetched) {
                if let Some(msg) = opt_msg
                    && is_vagnarok_catalog_message(msg.text())
                {
                    let txt = msg.text().to_owned();
                    let parsed = parse_chunk_message(*expected_id, &txt)?;
                    parsed_chunks.push(parsed);
                    encoded_chunks.push(txt);
                }
            }
        }

        let layout: Vec<Vec<String>> = parsed_chunks
            .iter()
            .map(|c| c.payload.entries.iter().map(|e| e.id.clone()).collect())
            .collect();
        let catalog = reassemble_catalog(parsed_chunks)?;
        return Ok(RemoteCatalogState {
            channel,
            manifest_msg_id: pinned.id(),
            continuation_msg_ids: continuation_ids,
            layout,
            last_encoded_chunks: encoded_chunks,
            catalog,
        });
    }

    // Canal novo ou sem catálogo fixado: envia e fixa o manifesto inicial vazio.
    let catalog = CloudCatalog::default();
    let payload = CatalogChunkPayload {
        vagnarok_drive: true,
        version: CATALOG_VERSION,
        revision: catalog.revision,
        updated_at: catalog.updated_at,
        chunk_index: 0,
        total_chunks: 1,
        chunk_ids_b36: None,
        e2ee: None,
        entries: Vec::new(),
    };
    let text = encode_chunk_message(&payload)?;
    let sent = client
        .send_message(peer, InputMessage::new().text(text.clone()))
        .await
        .map_err(TelegramError::from_invocation)?;
    let _ = client.pin_message(peer, sent.id()).await;

    Ok(RemoteCatalogState {
        channel,
        manifest_msg_id: sent.id(),
        continuation_msg_ids: Vec::new(),
        layout: vec![Vec::new()],
        last_encoded_chunks: vec![text],
        catalog,
    })
}

/// Checagem leve somente leitura (1 RPC) que lê apenas o número de revisão do manifesto fixado.
/// Usada pelo polling em segundo plano (30s) para evitar baixar o catálogo inteiro sem necessidade.
pub async fn fetch_remote_manifest_revision(
    client: &Client,
    channel: DriveChannelRef,
) -> Result<Option<u64>, TelegramError> {
    let Some(pinned) = get_pinned_message_optional(client, channel.peer_ref()).await? else {
        return Ok(None);
    };
    if !is_vagnarok_catalog_message(pinned.text()) {
        return Ok(None);
    }
    let parsed = parse_chunk_message(pinned.id(), pinned.text())?;
    Ok(Some(parsed.payload.revision))
}

/// Salva o catálogo atualizado no canal usando edição in-place apenas nos chunks alterados
/// (append-stable para minimizar RPCs e evitar `FLOOD_WAIT`).
pub async fn save_remote_catalog(
    client: &Client,
    state: &mut RemoteCatalogState,
) -> Result<(), TelegramError> {
    let peer = state.channel.peer_ref();
    state.catalog.revision = state.catalog.revision.saturating_add(1);
    state.catalog.updated_at = chrono::Utc::now().timestamp();

    let buckets = partition_entries_append_stable(&state.catalog, &state.layout)?;
    let needed_continuations = buckets.len().saturating_sub(1);
    let mut structural_writes = 0usize;

    // Cria mensagens extras de continuação se o catálogo cresceu, com respiro entre chunks.
    while state.continuation_msg_ids.len() < needed_continuations {
        if structural_writes > 0 {
            tokio::time::sleep(Duration::from_millis(
                CHUNK_SEND_DELAY_MS + flood_jitter_ms(),
            ))
            .await;
        }
        let placeholder = format!(
            "vagnarok_drive_v1:reservado:{}",
            state.continuation_msg_ids.len() + 1
        );
        let sent = client
            .send_message(peer, InputMessage::new().text(placeholder))
            .await
            .map_err(TelegramError::from_invocation)?;
        state.continuation_msg_ids.push(sent.id());
        structural_writes += 1;
    }

    // Se o catálogo encolheu, remove excedentes após atualizar o manifesto.
    let obsolete_ids: Vec<i32> = if state.continuation_msg_ids.len() > needed_continuations {
        state.continuation_msg_ids.split_off(needed_continuations)
    } else {
        Vec::new()
    };

    let encoded_chunks = encode_all_chunks(&state.catalog, &buckets, &state.continuation_msg_ids)?;

    // Edita primeiro chunks de continuação (1..N) alterados, depois o manifesto (chunk 0) por último.
    for idx in (1..encoded_chunks.len()).rev() {
        let unchanged = state
            .last_encoded_chunks
            .get(idx)
            .is_some_and(|prev| prev == &encoded_chunks[idx]);
        if unchanged {
            continue;
        }
        if structural_writes > 0 {
            tokio::time::sleep(Duration::from_millis(
                CHUNK_SEND_DELAY_MS + flood_jitter_ms(),
            ))
            .await;
        }
        let msg_id = state.continuation_msg_ids[idx - 1];
        edit_message_text_ignoring_not_modified(client, peer, msg_id, &encoded_chunks[idx]).await?;
        structural_writes += 1;
    }

    if structural_writes > 0 {
        tokio::time::sleep(Duration::from_millis(
            CHUNK_SEND_DELAY_MS + flood_jitter_ms(),
        ))
        .await;
    }
    edit_message_text_ignoring_not_modified(
        client,
        peer,
        state.manifest_msg_id,
        &encoded_chunks[0],
    )
    .await?;

    if !obsolete_ids.is_empty() {
        tokio::time::sleep(Duration::from_millis(
            CHUNK_SEND_DELAY_MS + flood_jitter_ms(),
        ))
        .await;
        let _ = client.delete_messages(peer, &obsolete_ids).await;
    }

    state.layout = buckets
        .iter()
        .map(|b| b.iter().map(|e| e.id.clone()).collect())
        .collect();
    state.last_encoded_chunks = encoded_chunks;
    Ok(())
}

/// Reconcilia o catálogo contra o canal `Vagnarok Drive` em lotes de 100 IDs (`channels.getMessages`),
/// removendo do manifesto entradas cujas mensagens foram apagadas manualmente no app oficial do Telegram.
///
/// Se ocorrer erro de rede ou `FLOOD_WAIT` durante a checagem, aborta sem mutar o catálogo
/// para nunca remover arquivos válidos por falha transitória.
pub async fn reconcile_deleted_channel_entries(
    client: &Client,
    state: &mut RemoteCatalogState,
) -> Result<usize, TelegramError> {
    let mut all_ids: Vec<i32> = Vec::new();
    let mut seen: HashSet<i32> = HashSet::new();
    for entry in &state.catalog.entries {
        if entry.kind != CloudEntryKind::File {
            continue;
        }
        if !entry.segments.is_empty() {
            for seg in &entry.segments {
                if seg.message_id > 0 && seen.insert(seg.message_id) {
                    all_ids.push(seg.message_id);
                }
            }
        } else if entry.message_id > 0 && seen.insert(entry.message_id) {
            all_ids.push(entry.message_id);
        }
    }
    if all_ids.is_empty() {
        return Ok(0);
    }

    let peer = state.channel.peer_ref();
    let mut existing_ids: HashSet<i32> = HashSet::new();
    for chunk in all_ids.chunks(100) {
        let req = tl::functions::channels::GetMessages {
            channel: peer.into(),
            id: chunk
                .iter()
                .map(|&id| tl::enums::InputMessage::Id(tl::types::InputMessageId { id }))
                .collect(),
        };
        let resp = match client.invoke(&req).await {
            Ok(r) => r,
            Err(err) if is_no_pinned_message_error(&err) => continue,
            Err(err) => return Err(TelegramError::from_invocation(err)),
        };
        let messages = match resp {
            tl::enums::messages::Messages::Messages(m) => m.messages,
            tl::enums::messages::Messages::Slice(m) => m.messages,
            tl::enums::messages::Messages::ChannelMessages(m) => m.messages,
            tl::enums::messages::Messages::NotModified(_) => Vec::new(),
        };
        for msg in messages {
            if let tl::enums::Message::Message(m) = msg {
                existing_ids.insert(m.id);
            }
        }
    }

    let pruned = prune_missing_entries_from_catalog(&mut state.catalog, &existing_ids);
    if pruned > 0 {
        save_remote_catalog(client, state).await?;
    }
    Ok(pruned)
}

fn prune_missing_entries_from_catalog(
    catalog: &mut CloudCatalog,
    existing_ids: &HashSet<i32>,
) -> usize {
    let before = catalog.entries.len();
    catalog.entries.retain(|entry| {
        if entry.kind != CloudEntryKind::File {
            return true;
        }
        if !entry.segments.is_empty() {
            entry
                .segments
                .iter()
                .all(|seg| seg.message_id > 0 && existing_ids.contains(&seg.message_id))
        } else {
            entry.message_id > 0 && existing_ids.contains(&entry.message_id)
        }
    });
    before.saturating_sub(catalog.entries.len())
}

async fn get_pinned_message_optional(
    client: &Client,
    peer: PeerRef,
) -> Result<Option<grammers_client::message::Message>, TelegramError> {
    match client.get_pinned_message(peer).await {
        Ok(msg) => Ok(msg),
        Err(err) if is_no_pinned_message_error(&err) => Ok(None),
        Err(err) => Err(TelegramError::from_invocation(err)),
    }
}

fn is_no_pinned_message_error(err: &grammers_mtsender::InvocationError) -> bool {
    matches!(
        err,
        grammers_mtsender::InvocationError::Rpc(rpc)
            if rpc.name == "MESSAGE_IDS_EMPTY" || rpc.name == "MSG_ID_INVALID"
    )
}

async fn edit_message_text_ignoring_not_modified(
    client: &Client,
    peer: PeerRef,
    msg_id: i32,
    text: &str,
) -> Result<(), TelegramError> {
    match client
        .edit_message(peer, msg_id, InputMessage::new().text(text))
        .await
    {
        Ok(()) => Ok(()),
        Err(grammers_mtsender::InvocationError::Rpc(rpc)) if rpc.name == "MESSAGE_NOT_MODIFIED" => {
            Ok(())
        }
        Err(err) => Err(TelegramError::from_invocation(err)),
    }
}

#[cfg(test)]
mod tests {
    use grammers_mtsender::{InvocationError, RpcError};

    use super::*;

    #[test]
    fn treats_message_ids_empty_as_missing_pinned_message() {
        let empty = InvocationError::Rpc(RpcError {
            code: 400,
            name: "MESSAGE_IDS_EMPTY".to_owned(),
            value: None,
            caused_by: None,
        });
        assert!(is_no_pinned_message_error(&empty));

        let invalid = InvocationError::Rpc(RpcError {
            code: 400,
            name: "MSG_ID_INVALID".to_owned(),
            value: None,
            caused_by: None,
        });
        assert!(is_no_pinned_message_error(&invalid));

        let other = InvocationError::Rpc(RpcError {
            code: 400,
            name: "CHANNEL_PRIVATE".to_owned(),
            value: None,
            caused_by: None,
        });
        assert!(!is_no_pinned_message_error(&other));
    }

    #[test]
    fn prunes_only_entries_missing_from_channel_while_keeping_folders_and_valid_files() {
        use crate::types::{CloudEntry, CloudSegment};

        let make_entry = |id: &str, kind: CloudEntryKind, msg_id: i32, segs: Vec<i32>| CloudEntry {
            id: id.to_owned(),
            name: format!("{id}.bin"),
            folder_path: "/".to_owned(),
            kind,
            size_bytes: 100,
            mime: "application/octet-stream".to_owned(),
            message_id: msg_id,
            segments: segs
                .into_iter()
                .map(|m| CloudSegment {
                    message_id: m,
                    size_bytes: 50,
                })
                .collect(),
            sha256: None,
            enc: None,
            uploaded_at: 0,
            last_opened_at: None,
            starred: false,
            archived: false,
            trashed: false,
            trashed_at: None,
        };

        let mut catalog = CloudCatalog {
            revision: 1,
            entries: vec![
                make_entry("pasta", CloudEntryKind::Folder, 0, vec![]),
                make_entry("vivo", CloudEntryKind::File, 10, vec![]),
                make_entry("apagado", CloudEntryKind::File, 11, vec![]),
                make_entry("multi_ok", CloudEntryKind::File, 20, vec![20, 21]),
                make_entry("multi_quebrado", CloudEntryKind::File, 30, vec![30, 31]),
            ],
            ..CloudCatalog::default()
        };

        let existing: HashSet<i32> = [10, 20, 21, 30].into_iter().collect();
        let removed = prune_missing_entries_from_catalog(&mut catalog, &existing);
        assert_eq!(removed, 2);

        let kept: Vec<&str> = catalog.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(kept, vec!["pasta", "vivo", "multi_ok"]);
    }

    #[test]
    fn select_best_drive_channel_prefers_populated_older_channel_over_newer_empty_duplicate() {
        let old_populated = ChannelCandidateScore {
            channel: DriveChannelRef {
                channel_id: 1001,
                access_hash: 11,
            },
            has_catalog: true,
            total_chunks: 1,
            manifest_entries: 18,
            revision: 9,
            updated_at: 1_700_000_000,
        };
        let new_empty = ChannelCandidateScore {
            channel: DriveChannelRef {
                channel_id: 2002,
                access_hash: 22,
            },
            has_catalog: true,
            total_chunks: 1,
            manifest_entries: 0,
            revision: 0,
            updated_at: 1_800_000_000,
        };
        // Mesmo com o canal novo e vazio aparecendo primeiro na lista de diálogos recentes,
        // o algoritmo DEVE resgatar o canal antigo com os arquivos salvos.
        assert_eq!(
            select_best_drive_channel(&[new_empty, old_populated]),
            Some(old_populated.channel)
        );

        // Em empate absoluto entre dois canais vazios, prefere sempre o canal original (menor channel_id).
        let old_empty = ChannelCandidateScore {
            channel: DriveChannelRef {
                channel_id: 1001,
                access_hash: 11,
            },
            has_catalog: true,
            total_chunks: 1,
            manifest_entries: 0,
            revision: 0,
            updated_at: 1_700_000_000,
        };
        let newer_empty_same_ts = ChannelCandidateScore {
            channel: DriveChannelRef {
                channel_id: 2002,
                access_hash: 22,
            },
            has_catalog: true,
            total_chunks: 1,
            manifest_entries: 0,
            revision: 0,
            updated_at: 1_700_000_000,
        };
        assert_eq!(
            select_best_drive_channel(&[newer_empty_same_ts, old_empty]),
            Some(old_empty.channel)
        );
    }
}
