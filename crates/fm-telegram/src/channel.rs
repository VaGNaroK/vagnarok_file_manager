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
use crate::types::CloudCatalog;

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

/// Localiza o canal privado `Vagnarok Drive` em diálogos ativos (`folder: 0`) e arquivados (`folder: 1`),
/// ou cria um novo canal privado exclusivo se ainda não existir.
pub async fn discover_or_create_drive_channel(
    client: &Client,
) -> Result<DriveChannelRef, TelegramError> {
    let mut candidates: Vec<DriveChannelRef> = Vec::new();

    for folder_id in [0, 1] {
        let req = tl::functions::messages::GetDialogs {
            exclude_pinned: false,
            folder_id: Some(folder_id),
            offset_date: 0,
            offset_id: 0,
            offset_peer: tl::enums::InputPeer::Empty,
            limit: 100,
            hash: 0,
        };
        let resp = match client.invoke(&req).await {
            Ok(r) => r,
            Err(err) => {
                tracing::debug!("falha ao listar diálogos da pasta {folder_id}: {err}");
                continue;
            }
        };
        let chats = match resp {
            tl::enums::messages::Dialogs::Dialogs(d) => d.chats,
            tl::enums::messages::Dialogs::Slice(d) => d.chats,
            tl::enums::messages::Dialogs::NotModified(_) => Vec::new(),
        };
        for chat in chats {
            if let tl::enums::Chat::Channel(ch) = chat
                && ch.broadcast
                && ch.creator
                && ch.title.eq_ignore_ascii_case(VAGNAROK_DRIVE_CHANNEL_TITLE)
                && let Some(access_hash) = ch.access_hash
            {
                let cref = DriveChannelRef {
                    channel_id: ch.id,
                    access_hash,
                };
                if !candidates.contains(&cref) {
                    candidates.push(cref);
                }
            }
        }
    }

    // Prefere o canal que já possui mensagem fixada do catálogo `vagnarok_drive_v1`.
    for &cref in &candidates {
        if let Ok(Some(pinned)) = get_pinned_message_optional(client, cref.peer_ref()).await
            && is_vagnarok_catalog_message(pinned.text())
        {
            return Ok(cref);
        }
    }
    if let Some(&first) = candidates.first() {
        return Ok(first);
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

    // Cria mensagens extras de continuação se o catálogo cresceu.
    while state.continuation_msg_ids.len() < needed_continuations {
        let placeholder = format!(
            "vagnarok_drive_v1:reservado:{}",
            state.continuation_msg_ids.len() + 1
        );
        let sent = client
            .send_message(peer, InputMessage::new().text(placeholder))
            .await
            .map_err(TelegramError::from_invocation)?;
        state.continuation_msg_ids.push(sent.id());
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
        let msg_id = state.continuation_msg_ids[idx - 1];
        edit_message_text_ignoring_not_modified(client, peer, msg_id, &encoded_chunks[idx]).await?;
    }

    edit_message_text_ignoring_not_modified(
        client,
        peer,
        state.manifest_msg_id,
        &encoded_chunks[0],
    )
    .await?;

    if !obsolete_ids.is_empty() {
        let _ = client.delete_messages(peer, &obsolete_ids).await;
    }

    state.layout = buckets
        .iter()
        .map(|b| b.iter().map(|e| e.id.clone()).collect())
        .collect();
    state.last_encoded_chunks = encoded_chunks;
    Ok(())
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
}
