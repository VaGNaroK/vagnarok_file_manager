use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use directories::ProjectDirs;
use grammers_session::types::{
    ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState,
};
use grammers_session::{BoxFuture, Session, SessionData};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::error::TelegramError;
use crate::types::{TelegramCredentials, TelegramProxyConfig};

const ENVELOPE_MAGIC: &[u8; 4] = b"VTG1";
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;

/// Caminhos persistentes locais (multiplataforma Linux/Windows) do Vagnarok Telegram Drive.
#[derive(Debug, Clone)]
pub struct TelegramStoragePaths {
    pub root_dir: PathBuf,
    pub key_file: PathBuf,
    pub credentials_file: PathBuf,
    pub proxy_file: PathBuf,
    pub session_file: PathBuf,
    pub cache_db_file: PathBuf,
    pub preview_cache_dir: PathBuf,
}

impl TelegramStoragePaths {
    /// Resolve o diretório de dados persistente do SO (`~/.local/share/vagnarok-file-manager/telegram`
    /// no Linux — inclusive dentro de Flatpak com `--filesystem=host`, migrando sessões antigas do
    /// sandbox `~/.var/app/dev.vagnarok.FileManager/data/` para sobreviver a desinstalações e
    /// compartilhar login com `.deb` — e `%LOCALAPPDATA%\vagnarok\vagnarok-file-manager\data\telegram`
    /// no Windows).
    pub fn default_paths() -> Result<Self, TelegramError> {
        let proj =
            ProjectDirs::from("dev", "vagnarok", "vagnarok-file-manager").ok_or_else(|| {
                TelegramError::Io {
                    path: PathBuf::from("."),
                    message: "não foi possível resolver o diretório de dados do usuário".to_owned(),
                }
            })?;
        let xdg_root = proj.data_local_dir().join("telegram");

        #[cfg(target_os = "linux")]
        {
            if Path::new("/.flatpak-info").exists()
                && let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty())
            {
                let host_root = PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("vagnarok-file-manager")
                    .join("telegram");
                if host_root != xdg_root && fs::create_dir_all(&host_root).is_ok() {
                    migrate_legacy_telegram_dir_if_needed(&xdg_root, &host_root);
                    return Ok(Self::from_root(host_root));
                }
            }
        }

        Ok(Self::from_root(xdg_root))
    }

    /// Constrói caminhos sob um diretório específico (ideal para testes isolados).
    pub fn from_root(root_dir: PathBuf) -> Self {
        Self {
            key_file: root_dir.join(".device.key"),
            credentials_file: root_dir.join("credentials.enc"),
            proxy_file: root_dir.join("proxy.enc"),
            session_file: root_dir.join("session.enc"),
            cache_db_file: root_dir.join("telegram_cache.redb"),
            preview_cache_dir: root_dir.join("preview_cache"),
            root_dir,
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), TelegramError> {
        fs::create_dir_all(&self.root_dir).map_err(|e| TelegramError::Io {
            path: self.root_dir.clone(),
            message: e.to_string(),
        })?;
        restrict_dir_permissions(&self.root_dir);
        fs::create_dir_all(&self.preview_cache_dir).map_err(|e| TelegramError::Io {
            path: self.preview_cache_dir.clone(),
            message: e.to_string(),
        })?;
        Ok(())
    }

    /// Carrega ou cria a chave simétrica local de 32 bytes usada para cifrar sessão e credenciais.
    fn load_or_create_device_key(&self) -> Result<[u8; KEY_LEN], TelegramError> {
        self.ensure_dirs()?;
        if self.key_file.exists() {
            let bytes = fs::read(&self.key_file).map_err(|e| TelegramError::Io {
                path: self.key_file.clone(),
                message: e.to_string(),
            })?;
            if bytes.len() == KEY_LEN {
                let mut key = [0u8; KEY_LEN];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
        }
        let mut key = [0u8; KEY_LEN];
        rand::rng().fill_bytes(&mut key);
        write_atomic_restricted(&self.key_file, &key)?;
        Ok(key)
    }

    /// Persiste credenciais (`api_id` / `api_hash`) cifradas em disco.
    pub fn save_credentials(&self, creds: &TelegramCredentials) -> Result<(), TelegramError> {
        creds
            .validate()
            .map_err(TelegramError::InvalidCredentials)?;
        let json = serde_json::to_vec(creds)
            .map_err(|e| TelegramError::Crypto(format!("falha ao serializar credenciais: {e}")))?;
        let mut key = self.load_or_create_device_key()?;
        let encrypted = encrypt_blob(&key, &json);
        key.zeroize();
        let encrypted = encrypted?;
        write_atomic_restricted(&self.credentials_file, &encrypted)
    }

    /// Resolve credenciais efetivas na ordem:
    /// 1) Override salvo localmente pelo usuário (`credentials.enc`)
    /// 2) Variáveis de ambiente em runtime (`VAGNAROK_TELEGRAM_API_ID` / `VAGNAROK_TELEGRAM_API_HASH`)
    /// 3) Credenciais embutidas no build oficial (`option_env!`)
    pub fn resolve_credentials(&self) -> Result<Option<TelegramCredentials>, TelegramError> {
        if let Some(saved) = self.load_credentials()? {
            return Ok(Some(saved));
        }
        if let Some(env_creds) = load_env_or_build_credentials() {
            return Ok(Some(env_creds));
        }
        Ok(None)
    }

    /// Carrega credenciais cifradas do disco, se existirem.
    pub fn load_credentials(&self) -> Result<Option<TelegramCredentials>, TelegramError> {
        if !self.credentials_file.exists() {
            return Ok(None);
        }
        let blob = fs::read(&self.credentials_file).map_err(|e| TelegramError::Io {
            path: self.credentials_file.clone(),
            message: e.to_string(),
        })?;
        let mut key = self.load_or_create_device_key()?;
        let plain = decrypt_blob(&key, &blob);
        key.zeroize();
        let mut plain = plain?;
        let creds: TelegramCredentials = serde_json::from_slice(&plain)
            .map_err(|e| TelegramError::Crypto(format!("credenciais corrompidas: {e}")))?;
        plain.zeroize();
        Ok(Some(creds))
    }

    /// Remove credenciais e sessão salvas.
    pub fn clear_credentials(&self) -> Result<(), TelegramError> {
        remove_if_exists(&self.credentials_file)?;
        remove_if_exists(&self.session_file)?;
        Ok(())
    }

    /// Salva configuração opcional de proxy SOCKS5 cifrada em disco.
    pub fn save_proxy_config(&self, proxy: &TelegramProxyConfig) -> Result<(), TelegramError> {
        proxy
            .validate()
            .map_err(TelegramError::InvalidCredentials)?;
        let json = serde_json::to_vec(proxy)
            .map_err(|e| TelegramError::Crypto(format!("falha ao serializar proxy: {e}")))?;
        let mut key = self.load_or_create_device_key()?;
        let encrypted = encrypt_blob(&key, &json);
        key.zeroize();
        let encrypted = encrypted?;
        write_atomic_restricted(&self.proxy_file, &encrypted)
    }

    /// Carrega configuração de proxy SOCKS5 (padrão desativado se não existir).
    pub fn load_proxy_config(&self) -> Result<TelegramProxyConfig, TelegramError> {
        if !self.proxy_file.exists() {
            return Ok(TelegramProxyConfig::default());
        }
        let blob = fs::read(&self.proxy_file).map_err(|e| TelegramError::Io {
            path: self.proxy_file.clone(),
            message: e.to_string(),
        })?;
        let mut key = self.load_or_create_device_key()?;
        let plain = decrypt_blob(&key, &blob);
        key.zeroize();
        let Ok(mut plain) = plain else {
            return Ok(TelegramProxyConfig::default());
        };
        let cfg = serde_json::from_slice(&plain).unwrap_or_default();
        plain.zeroize();
        Ok(cfg)
    }

    /// Remove apenas a sessão MTProto (mantendo `api_id`/`api_hash`).
    pub fn clear_session(&self) -> Result<(), TelegramError> {
        remove_if_exists(&self.session_file)
    }
}

/// Lê credenciais padrão do aplicativo via variáveis de ambiente (runtime ou build-time),
/// com fallback temporário de desenvolvimento (base64 em memória) para testes imediatos de QR Code.
///
/// TODO(release): substituir o fallback de dev pelas credenciais oficiais do Vagnarok File Manager
/// (`VAGNAROK_TELEGRAM_API_ID` / `VAGNAROK_TELEGRAM_API_HASH`) antes da release pública.
pub fn load_env_or_build_credentials() -> Option<TelegramCredentials> {
    let runtime_id = std::env::var("VAGNAROK_TELEGRAM_API_ID").ok();
    let runtime_hash = std::env::var("VAGNAROK_TELEGRAM_API_HASH").ok();
    if let (Some(id_str), Some(hash)) = (runtime_id, runtime_hash)
        && let Ok(api_id) = id_str.trim().parse::<i32>()
    {
        let creds = TelegramCredentials {
            api_id,
            api_hash: hash.trim().to_owned(),
        };
        if creds.validate().is_ok() {
            return Some(creds);
        }
    }

    if let (Some(build_id), Some(build_hash)) = (
        option_env!("VAGNAROK_TELEGRAM_API_ID"),
        option_env!("VAGNAROK_TELEGRAM_API_HASH"),
    ) && let Ok(api_id) = build_id.trim().parse::<i32>()
    {
        let creds = TelegramCredentials {
            api_id,
            api_hash: build_hash.trim().to_owned(),
        };
        if creds.validate().is_ok() {
            return Some(creds);
        }
    }

    // Fallback temporário de desenvolvimento (TeleDrive GPLv3 dev credentials, decodificadas apenas em RAM).
    use base64::Engine as _;
    const DEV_ID_B64: &str = "MzAwNjEwNDU=";
    const DEV_HASH_B64: &str = "NDU3ZjE0YmQ0ZTc0ZWEyMzVhOWM3MjYyNzkyY2FiMTU=";
    let id_bytes = base64::engine::general_purpose::STANDARD
        .decode(DEV_ID_B64)
        .ok()?;
    let hash_bytes = base64::engine::general_purpose::STANDARD
        .decode(DEV_HASH_B64)
        .ok()?;
    let api_id = std::str::from_utf8(&id_bytes)
        .ok()?
        .trim()
        .parse::<i32>()
        .ok()?;
    let api_hash = String::from_utf8(hash_bytes).ok()?;
    let creds = TelegramCredentials { api_id, api_hash };
    creds.validate().ok()?;
    Some(creds)
}

/// Copia de forma não-destrutiva sessão, chave de dispositivo, credenciais, proxy e cache
/// de um diretório legado (ex.: sandbox Flatpak) para o diretório persistente no host,
/// somente quando o destino ainda não possui sessão ativa.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn migrate_legacy_telegram_dir_if_needed(legacy_root: &Path, target_root: &Path) {
    if legacy_root == target_root || !legacy_root.is_dir() {
        return;
    }
    let target_session = target_root.join("session.enc");
    let legacy_session = legacy_root.join("session.enc");
    if target_session.exists() || !legacy_session.exists() {
        return;
    }
    if fs::create_dir_all(target_root).is_err() {
        return;
    }
    restrict_dir_permissions(target_root);
    for file_name in [
        ".device.key",
        "credentials.enc",
        "proxy.enc",
        "session.enc",
        "telegram_cache.redb",
    ] {
        let src = legacy_root.join(file_name);
        let dst = target_root.join(file_name);
        if src.is_file()
            && !dst.exists()
            && let Ok(bytes) = fs::read(&src)
        {
            let _ = write_atomic_restricted(&dst, &bytes);
        }
    }
}

fn encrypt_blob(key: &[u8; KEY_LEN], plaintext: &[u8]) -> Result<Vec<u8>, TelegramError> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| TelegramError::Crypto(format!("falha ao cifrar dados locais: {e}")))?;
    let mut out = Vec::with_capacity(ENVELOPE_MAGIC.len() + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(ENVELOPE_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_blob(key: &[u8; KEY_LEN], blob: &[u8]) -> Result<Vec<u8>, TelegramError> {
    if blob.len() < ENVELOPE_MAGIC.len() + NONCE_LEN + 16 || &blob[..4] != ENVELOPE_MAGIC {
        return Err(TelegramError::Crypto(
            "formato de envelope cifrado inválido".to_owned(),
        ));
    }
    let nonce = XNonce::from_slice(&blob[4..4 + NONCE_LEN]);
    let ciphertext = &blob[4 + NONCE_LEN..];
    let cipher = XChaCha20Poly1305::new(key.into());
    cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| TelegramError::Crypto("falha ao autenticar/decifrar dados locais".to_owned()))
}

fn write_atomic_restricted(path: &Path, data: &[u8]) -> Result<(), TelegramError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| TelegramError::Io {
            path: parent.to_path_buf(),
            message: e.to_string(),
        })?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data).map_err(|e| TelegramError::Io {
        path: tmp.clone(),
        message: e.to_string(),
    })?;
    restrict_file_permissions(&tmp);

    // No Windows, `fs::rename` falha se o destino já existir; remove antes de mover.
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(path);
    }

    fs::rename(&tmp, path).map_err(|e| TelegramError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    restrict_file_permissions(path);
    Ok(())
}

fn remove_if_exists(path: &Path) -> Result<(), TelegramError> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| TelegramError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
    }
    Ok(())
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) {}

#[cfg(unix)]
fn restrict_dir_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_dir_permissions(_path: &Path) {}

/// Espelho serializável de `grammers_session::SessionData` em 100% Rust puro (zero SQLite/C).
#[derive(Serialize, Deserialize)]
struct PersistedSessionData {
    home_dc: i32,
    dc_options: Vec<DcOption>,
    peer_infos: Vec<PeerInfo>,
    updates_state: UpdatesState,
}

impl From<&SessionData> for PersistedSessionData {
    fn from(data: &SessionData) -> Self {
        Self {
            home_dc: data.home_dc,
            dc_options: data.dc_options.values().cloned().collect(),
            peer_infos: data.peer_infos.values().cloned().collect(),
            updates_state: data.updates_state.clone(),
        }
    }
}

impl From<PersistedSessionData> for SessionData {
    fn from(p: PersistedSessionData) -> Self {
        let mut defaults = SessionData {
            home_dc: p.home_dc,
            peer_infos: p
                .peer_infos
                .into_iter()
                .map(|peer| (peer.id(), peer))
                .collect::<HashMap<PeerId, PeerInfo>>(),
            updates_state: p.updates_state,
            ..SessionData::default()
        };
        for dc in p.dc_options {
            defaults.dc_options.insert(dc.id, dc);
        }
        defaults
    }
}

/// Erro interno da trait `grammers_session::Session`.
#[derive(Debug, thiserror::Error)]
pub enum EncryptedSessionError {
    #[error("lock da sessão corrompido")]
    Poisoned,
    #[error("{0}")]
    Storage(String),
}

/// Implementação 100% Rust puro da trait `grammers_session::Session`,
/// persistindo chaves de autorização e peers cifrados com `XChaCha20-Poly1305`.
pub struct EncryptedFileSession {
    paths: TelegramStoragePaths,
    data: Mutex<SessionData>,
}

impl EncryptedFileSession {
    /// Carrega a sessão cifrada existente ou inicializa uma nova vazia.
    pub fn load_or_create(paths: TelegramStoragePaths) -> Result<Self, TelegramError> {
        let session_data = if paths.session_file.exists() {
            let blob = fs::read(&paths.session_file).map_err(|e| TelegramError::Io {
                path: paths.session_file.clone(),
                message: e.to_string(),
            })?;
            let mut key = paths.load_or_create_device_key()?;
            let plain_res = decrypt_blob(&key, &blob);
            key.zeroize();
            match plain_res {
                Ok(mut plain) => {
                    let parsed = serde_json::from_slice::<PersistedSessionData>(&plain)
                        .map(SessionData::from)
                        .unwrap_or_default();
                    plain.zeroize();
                    parsed
                }
                Err(err) => {
                    tracing::warn!("sessão Telegram local corrompida, iniciando nova: {err}");
                    SessionData::default()
                }
            }
        } else {
            SessionData::default()
        };

        Ok(Self {
            paths,
            data: Mutex::new(session_data),
        })
    }

    /// Persiste o estado atual da sessão cifrado em disco (escrita atômica).
    pub fn persist(&self) -> Result<(), TelegramError> {
        let snapshot = {
            let guard = self
                .data
                .lock()
                .map_err(|_| TelegramError::Crypto("lock da sessão corrompido".to_owned()))?;
            PersistedSessionData::from(&*guard)
        };
        let mut json = serde_json::to_vec(&snapshot)
            .map_err(|e| TelegramError::Crypto(format!("falha ao serializar sessão: {e}")))?;
        let mut key = self.paths.load_or_create_device_key()?;
        let encrypted = encrypt_blob(&key, &json);
        key.zeroize();
        json.zeroize();
        let encrypted = encrypted?;
        write_atomic_restricted(&self.paths.session_file, &encrypted)
    }

    /// Zera a sessão em memória e remove o arquivo de sessão em disco.
    pub fn reset(&self) -> Result<(), TelegramError> {
        if let Ok(mut guard) = self.data.lock() {
            *guard = SessionData::default();
        }
        self.paths.clear_session()
    }
}

impl Session for EncryptedFileSession {
    type Error = EncryptedSessionError;

    fn home_dc_id(&self) -> Result<i32, Self::Error> {
        let guard = self
            .data
            .lock()
            .map_err(|_| EncryptedSessionError::Poisoned)?;
        Ok(guard.home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            {
                let mut guard = self
                    .data
                    .lock()
                    .map_err(|_| EncryptedSessionError::Poisoned)?;
                guard.home_dc = dc_id;
            }
            if let Err(err) = self.persist() {
                tracing::warn!("falha ao persistir home_dc_id da sessão Telegram: {err}");
            }
            Ok(())
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, Self::Error> {
        let guard = self
            .data
            .lock()
            .map_err(|_| EncryptedSessionError::Poisoned)?;
        Ok(guard.dc_options.get(&dc_id).cloned())
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), Self::Error>> {
        let dc_option = dc_option.clone();
        Box::pin(async move {
            let should_persist = {
                let mut guard = self
                    .data
                    .lock()
                    .map_err(|_| EncryptedSessionError::Poisoned)?;
                let changed = guard.dc_options.get(&dc_option.id) != Some(&dc_option);
                guard.dc_options.insert(dc_option.id, dc_option);
                changed
            };
            if should_persist && let Err(err) = self.persist() {
                tracing::warn!("falha ao persistir dc_option da sessão Telegram: {err}");
            }
            Ok(())
        })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, Self::Error>> {
        Box::pin(async move {
            let guard = self
                .data
                .lock()
                .map_err(|_| EncryptedSessionError::Poisoned)?;
            Ok(guard.peer_infos.get(&peer).cloned())
        })
    }

    fn cache_peer(&self, peer: PeerInfo) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            {
                let mut guard = self
                    .data
                    .lock()
                    .map_err(|_| EncryptedSessionError::Poisoned)?;
                guard
                    .peer_infos
                    .entry(peer.id())
                    .or_insert_with(|| peer.clone())
                    .extend_info(&peer);
            }
            let _ = self.persist();
            Ok(())
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, Self::Error>> {
        Box::pin(async move {
            let guard = self
                .data
                .lock()
                .map_err(|_| EncryptedSessionError::Poisoned)?;
            Ok(guard.updates_state.clone())
        })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            {
                let mut guard = self
                    .data
                    .lock()
                    .map_err(|_| EncryptedSessionError::Poisoned)?;
                match update {
                    UpdateState::All(updates_state) => {
                        guard.updates_state = updates_state;
                    }
                    UpdateState::Primary { pts, date, seq } => {
                        guard.updates_state.pts = pts;
                        guard.updates_state.date = date;
                        guard.updates_state.seq = seq;
                    }
                    UpdateState::Secondary { qts } => {
                        guard.updates_state.qts = qts;
                    }
                    UpdateState::Channel { id, pts } => {
                        guard.updates_state.channels.retain(|c| c.id != id);
                        guard.updates_state.channels.push(ChannelState { id, pts });
                    }
                }
            }
            let _ = self.persist();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encrypted_credentials_and_session() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = TelegramStoragePaths::from_root(dir.path().to_path_buf());

        let creds = TelegramCredentials {
            api_id: 123456,
            api_hash: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        paths.save_credentials(&creds).expect("save creds");

        // Garante que o arquivo em disco não contém o api_hash em texto puro.
        let raw = fs::read(&paths.credentials_file).expect("read raw");
        assert!(!String::from_utf8_lossy(&raw).contains("0123456789abcdef"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&paths.credentials_file)
                .expect("meta")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        let loaded = paths
            .load_credentials()
            .expect("load creds")
            .expect("present");
        assert_eq!(loaded, creds);

        let session = EncryptedFileSession::load_or_create(paths.clone()).expect("session");
        let rt = tokio::runtime::Runtime::new().expect("rt");
        rt.block_on(async {
            session.set_home_dc_id(4).await.expect("set dc");
        });
        session.persist().expect("persist");

        let reloaded = EncryptedFileSession::load_or_create(paths).expect("reloaded");
        assert_eq!(reloaded.home_dc_id().expect("home dc"), 4);
    }

    #[test]
    fn migrates_legacy_flatpak_session_into_persistent_host_dir_without_overwriting() {
        let legacy = tempfile::tempdir().expect("legacy");
        let target = tempfile::tempdir().expect("target");

        let legacy_paths = TelegramStoragePaths::from_root(legacy.path().to_path_buf());
        let creds = TelegramCredentials {
            api_id: 654321,
            api_hash: "fedcba9876543210fedcba9876543210".to_owned(),
        };
        legacy_paths.save_credentials(&creds).expect("save creds");
        let session = EncryptedFileSession::load_or_create(legacy_paths.clone()).expect("session");
        let rt = tokio::runtime::Runtime::new().expect("rt");
        rt.block_on(async {
            session.set_home_dc_id(2).await.expect("set dc");
        });
        session.persist().expect("persist");

        migrate_legacy_telegram_dir_if_needed(legacy.path(), target.path());

        let target_paths = TelegramStoragePaths::from_root(target.path().to_path_buf());
        assert_eq!(
            target_paths
                .load_credentials()
                .expect("load migrated creds"),
            Some(creds)
        );
        let migrated_session =
            EncryptedFileSession::load_or_create(target_paths).expect("migrated session");
        assert_eq!(migrated_session.home_dc_id().expect("dc"), 2);
    }
}
