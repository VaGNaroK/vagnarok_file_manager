//! Motor criptográfico nativo (100% Rust) e gerenciador de sessão em RAM para Cofres Criptografados Integrados.
//!
//! Usa **Argon2id** para derivação de chave (KEK) e **XChaCha20-Poly1305** autenticado em chunks de 64 KiB
//! para os blobs e índice hierárquico, sem depender de drivers externos (FUSE/WinFsp).

use std::collections::{BTreeMap, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use compact_str::CompactString;
use fm_core::{
    DirectorySnapshot, EntryKind, FileEntry, FsError, PermissionsMeta, VAULT_BLOBS_DIRNAME,
    VAULT_CHUNK_SIZE, VAULT_INDEX_FILENAME, VAULT_KEY_BACKUP_FORMAT, VAULT_META_FILENAME,
    VaultAutoLock, VaultId, VaultKeyBackup, VaultPublicHeader, compute_entry_id,
    decode_recovery_code, encode_recovery_code, hex_decode, hex_encode,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

const BLOB_MAGIC: &[u8; 8] = b"VGNVLT01";
const AAD_WRAP_KEY: &[u8] = b"vagnarok-vault-v1-key";
const AAD_INDEX: &[u8] = b"vagnarok-vault-v1-index";
const HEADER_VERSION: u32 = 1;
const PROD_KDF_MEM_KIB: u32 = 65_536;
const PROD_KDF_ITERS: u32 = 3;
const PROD_KDF_PARALLELISM: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultNode {
    is_dir: bool,
    #[serde(default)]
    blob_id: Option<String>,
    size_bytes: u64,
    modified_unix: u64,
    created_unix: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct VaultIndex {
    version: u32,
    entries: BTreeMap<String, VaultNode>,
}

/// Resumo público de sessão para exibição de banner e auto-bloqueio na UI.
#[derive(Debug, Clone)]
pub struct UnlockedVaultSummary {
    pub root: PathBuf,
    pub auto_lock: VaultAutoLock,
    pub remaining_secs: Option<u64>,
}

#[derive(Debug)]
struct UnlockedVaultSession {
    master_key: Zeroizing<[u8; 32]>,
    index: VaultIndex,
    auto_lock: VaultAutoLock,
    last_activity_unix: u64,
}

/// Gerenciador thread-safe das sessões de cofres desbloqueados em RAM.
#[derive(Debug, Default)]
pub struct VaultSessionManager {
    sessions: RwLock<HashMap<PathBuf, UnlockedVaultSession>>,
    staged_files: Mutex<HashMap<PathBuf, Vec<PathBuf>>>,
}

impl Drop for VaultSessionManager {
    fn drop(&mut self) {
        self.lock_all_vaults();
    }
}

impl VaultSessionManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Indica se o cofre em `vault_root` está desbloqueado na sessão atual.
    #[must_use]
    pub fn is_unlocked(&self, vault_root: &Path) -> bool {
        self.sessions
            .read()
            .ok()
            .is_some_and(|guard| guard.contains_key(vault_root))
    }

    /// Lista os cofres desbloqueados e o tempo restante até auto-bloqueio.
    #[must_use]
    pub fn unlocked_summaries(&self) -> Vec<UnlockedVaultSummary> {
        let now = now_unix_secs();
        let Ok(guard) = self.sessions.read() else {
            return Vec::new();
        };
        guard
            .iter()
            .map(|(root, sess)| {
                let remaining_secs = sess.auto_lock.duration_secs().map(|limit| {
                    let elapsed = now.saturating_sub(sess.last_activity_unix);
                    limit.saturating_sub(elapsed)
                });
                UnlockedVaultSummary {
                    root: root.clone(),
                    auto_lock: sess.auto_lock,
                    remaining_secs,
                }
            })
            .collect()
    }

    /// Atualiza o relógio de atividade do cofre quando o usuário interage dentro dele.
    pub fn touch(&self, vault_root: &Path) {
        if let Ok(mut guard) = self.sessions.write()
            && let Some(sess) = guard.get_mut(vault_root)
        {
            sess.last_activity_unix = now_unix_secs();
        }
    }

    /// Expira cofres ociosos conforme sua política de auto-bloqueio e retorna os cofres travados.
    pub fn expire_idle_vaults(&self) -> Vec<PathBuf> {
        let now = now_unix_secs();
        let expired: Vec<PathBuf> = {
            let Ok(guard) = self.sessions.read() else {
                return Vec::new();
            };
            guard
                .iter()
                .filter_map(|(root, sess)| {
                    sess.auto_lock.duration_secs().and_then(|limit| {
                        (now.saturating_sub(sess.last_activity_unix) >= limit).then(|| root.clone())
                    })
                })
                .collect()
        };
        for root in &expired {
            self.lock_vault(root);
        }
        expired
    }

    /// Bloqueia um cofre específico, zerando a chave em memória e apagando temporários rastreados.
    pub fn lock_vault(&self, vault_root: &Path) {
        if let Ok(mut guard) = self.sessions.write() {
            guard.remove(vault_root);
        }
        if let Ok(mut staged) = self.staged_files.lock()
            && let Some(files) = staged.remove(vault_root)
        {
            for path in files {
                wipe_and_remove_file(&path);
            }
        }
    }

    /// Bloqueia todos os cofres abertos (chamado em `Ctrl+Shift+L` e ao encerrar o app).
    pub fn lock_all_vaults(&self) {
        let roots: Vec<PathBuf> = self
            .sessions
            .read()
            .map(|g| g.keys().cloned().collect())
            .unwrap_or_default();
        for root in roots {
            self.lock_vault(&root);
        }
    }

    /// Cria um novo cofre vazio protegido por Argon2id + XChaCha20-Poly1305.
    pub fn create_vault(
        &self,
        vault_root: &Path,
        passphrase: &str,
        auto_lock: VaultAutoLock,
    ) -> Result<(), FsError> {
        self.create_vault_with_kdf(
            vault_root,
            passphrase,
            auto_lock,
            PROD_KDF_MEM_KIB,
            PROD_KDF_ITERS,
            PROD_KDF_PARALLELISM,
        )
    }

    fn create_vault_with_kdf(
        &self,
        vault_root: &Path,
        passphrase: &str,
        auto_lock: VaultAutoLock,
        mem_kib: u32,
        iters: u32,
        parallelism: u32,
    ) -> Result<(), FsError> {
        if passphrase.is_empty() {
            return Err(FsError::InvalidPassword(vault_root.to_path_buf()));
        }
        if vault_root.exists() {
            return Err(FsError::Io {
                path: vault_root.to_path_buf(),
                message: "já existe um item com este nome".to_owned(),
            });
        }
        std::fs::create_dir_all(vault_root.join(VAULT_BLOBS_DIRNAME))
            .map_err(|e| map_io(vault_root, e))?;

        let mut master_key = Zeroizing::new([0u8; 32]);
        rand::rng().fill_bytes(&mut *master_key);

        let mut salt = [0u8; 16];
        rand::rng().fill_bytes(&mut salt);

        let header = build_public_header(
            passphrase,
            &master_key,
            &salt,
            auto_lock,
            mem_kib,
            iters,
            parallelism,
            vault_root,
        )?;
        write_header_atomic(vault_root, &header)?;

        let empty_index = VaultIndex {
            version: HEADER_VERSION,
            entries: BTreeMap::new(),
        };
        write_encrypted_index(vault_root, &master_key, &empty_index)?;

        if let Ok(mut guard) = self.sessions.write() {
            guard.insert(
                vault_root.to_path_buf(),
                UnlockedVaultSession {
                    master_key,
                    index: empty_index,
                    auto_lock,
                    last_activity_unix: now_unix_secs(),
                },
            );
        }
        Ok(())
    }

    /// Cria um cofre a partir de uma pasta existente, criptografando todo o conteúdo.
    #[allow(clippy::too_many_arguments)]
    pub fn encrypt_folder_into_vault(
        &self,
        src_dir: &Path,
        vault_root: &Path,
        passphrase: &str,
        auto_lock: VaultAutoLock,
        remove_source: bool,
        cancel: &CancellationToken,
    ) -> Result<(), FsError> {
        if !src_dir.is_dir() {
            return Err(FsError::NotFound(src_dir.to_path_buf()));
        }
        self.create_vault(vault_root, passphrase, auto_lock)?;

        let res = self.import_host_dir_recursive(src_dir, vault_root, "", cancel);
        if let Err(err) = res {
            self.lock_vault(vault_root);
            let _ = std::fs::remove_dir_all(vault_root);
            return Err(err);
        }
        if remove_source {
            std::fs::remove_dir_all(src_dir).map_err(|e| map_io(src_dir, e))?;
        }
        Ok(())
    }

    fn import_host_dir_recursive(
        &self,
        host_dir: &Path,
        vault_root: &Path,
        rel_prefix: &str,
        cancel: &CancellationToken,
    ) -> Result<(), FsError> {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let rd = std::fs::read_dir(host_dir).map_err(|e| map_io(host_dir, e))?;
        for entry_res in rd {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let entry = entry_res.map_err(|e| map_io(host_dir, e))?;
            let path = entry.path();
            let ft = entry.file_type().map_err(|e| map_io(&path, e))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = join_rel(rel_prefix, &name);
            if ft.is_dir() {
                self.create_rel_dir(vault_root, &rel)?;
                self.import_host_dir_recursive(&path, vault_root, &rel, cancel)?;
            } else if ft.is_file() {
                self.import_host_file(vault_root, &rel, &path, cancel)?;
            }
        }
        Ok(())
    }

    /// Autentica o usuário via Argon2id e carrega a chave mestra e o índice em memória.
    pub fn unlock_vault(
        &self,
        vault_root: &Path,
        passphrase: &str,
        auto_lock_override: Option<VaultAutoLock>,
    ) -> Result<(), FsError> {
        if passphrase.is_empty() {
            return Err(FsError::InvalidPassword(vault_root.to_path_buf()));
        }
        let header = read_header(vault_root)?;
        let salt = hex_decode(&header.salt_hex).map_err(|message| FsError::VaultCorrupted {
            path: vault_root.to_path_buf(),
            message,
        })?;
        let nonce_bytes = hex_decode(&header.wrapped_key_nonce_hex).map_err(|message| {
            FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message,
            }
        })?;
        let ct =
            hex_decode(&header.wrapped_key_ct_hex).map_err(|message| FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message,
            })?;
        if nonce_bytes.len() != 24 {
            return Err(FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message: "nonce inválido no cabeçalho do cofre".to_owned(),
            });
        }

        let kek = derive_kek(
            passphrase,
            &salt,
            header.kdf_mem_kib,
            header.kdf_iters,
            header.kdf_parallelism,
            vault_root,
        )?;
        let cipher = XChaCha20Poly1305::new((&*kek).into());
        let unwrapped = cipher
            .decrypt(
                XNonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &ct,
                    aad: AAD_WRAP_KEY,
                },
            )
            .map_err(|_| FsError::InvalidPassword(vault_root.to_path_buf()))?;
        if unwrapped.len() != 32 {
            return Err(FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message: "tamanho inválido da chave mestra".to_owned(),
            });
        }
        let mut master_key = Zeroizing::new([0u8; 32]);
        master_key.copy_from_slice(&unwrapped);

        let index = read_encrypted_index(vault_root, &master_key)?;
        let effective_auto_lock = auto_lock_override.unwrap_or(header.auto_lock);

        if let Ok(mut guard) = self.sessions.write() {
            guard.insert(
                vault_root.to_path_buf(),
                UnlockedVaultSession {
                    master_key,
                    index,
                    auto_lock: effective_auto_lock,
                    last_activity_unix: now_unix_secs(),
                },
            );
        }
        Ok(())
    }

    /// Atualiza a senha mestra do cofre re-embrulhando a chave mestra (sem re-criptografar blobs).
    pub fn change_vault_password(
        &self,
        vault_root: &Path,
        current_pw: &str,
        new_pw: &str,
    ) -> Result<(), FsError> {
        if new_pw.is_empty() {
            return Err(FsError::InvalidPassword(vault_root.to_path_buf()));
        }
        let header = read_header(vault_root)?;
        self.unlock_vault(vault_root, current_pw, Some(header.auto_lock))?;
        let master_key = {
            let guard = self.sessions.read().map_err(|_| FsError::Io {
                path: vault_root.to_path_buf(),
                message: "lock de sessão indisponível".to_owned(),
            })?;
            guard
                .get(vault_root)
                .map(|s| s.master_key.clone())
                .ok_or_else(|| FsError::VaultLocked(vault_root.to_path_buf()))?
        };
        let mut salt = [0u8; 16];
        rand::rng().fill_bytes(&mut salt);
        let next_header = build_public_header(
            new_pw,
            &master_key,
            &salt,
            header.auto_lock,
            header.kdf_mem_kib,
            header.kdf_iters,
            header.kdf_parallelism,
            vault_root,
        )?;
        write_header_atomic(vault_root, &next_header)
    }

    /// Reautentica com a senha atual e exporta o backup portátil da chave mestra do cofre.
    pub fn export_vault_key_backup(
        &self,
        vault_root: &Path,
        current_pw: &str,
    ) -> Result<VaultKeyBackup, FsError> {
        if current_pw.is_empty() {
            return Err(FsError::InvalidPassword(vault_root.to_path_buf()));
        }
        let header = read_header(vault_root)?;
        let salt = hex_decode(&header.salt_hex).map_err(|message| FsError::VaultCorrupted {
            path: vault_root.to_path_buf(),
            message,
        })?;
        let nonce_bytes = hex_decode(&header.wrapped_key_nonce_hex).map_err(|message| {
            FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message,
            }
        })?;
        let ct =
            hex_decode(&header.wrapped_key_ct_hex).map_err(|message| FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message,
            })?;
        if nonce_bytes.len() != 24 {
            return Err(FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message: "nonce inválido no cabeçalho do cofre".to_owned(),
            });
        }
        let kek = derive_kek(
            current_pw,
            &salt,
            header.kdf_mem_kib,
            header.kdf_iters,
            header.kdf_parallelism,
            vault_root,
        )?;
        let cipher = XChaCha20Poly1305::new((&*kek).into());
        let unwrapped = cipher
            .decrypt(
                XNonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &ct,
                    aad: AAD_WRAP_KEY,
                },
            )
            .map_err(|_| FsError::InvalidPassword(vault_root.to_path_buf()))?;
        if unwrapped.len() != 32 {
            return Err(FsError::VaultCorrupted {
                path: vault_root.to_path_buf(),
                message: "tamanho inválido da chave mestra".to_owned(),
            });
        }
        let mut master_key = Zeroizing::new([0u8; 32]);
        master_key.copy_from_slice(&unwrapped);

        // Valida que a chave mestra decifra o índice autenticado do cofre.
        let _ = read_encrypted_index(vault_root, &master_key)?;

        let vault_name_hint = vault_root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "vault".to_owned());

        Ok(VaultKeyBackup {
            format: VAULT_KEY_BACKUP_FORMAT.to_owned(),
            version: 1,
            vault_name_hint,
            key_fingerprint: compute_key_fingerprint(&master_key),
            created_unix: now_unix_secs(),
            recovery_code: encode_recovery_code(&master_key),
        })
    }

    /// Recupera o acesso a um cofre usando o código de recuperação (ou arquivo `.vgnkey`),
    /// valida a chave matematicamente via AEAD em `index.vgn`, reconstrói `vault.vgnmeta`
    /// atomicamente com a nova senha (mesmo se `vault.vgnmeta` tiver sido perdido/corrompido)
    /// e desbloqueia o cofre imediatamente na sessão atual.
    pub fn recover_vault_with_recovery_code(
        &self,
        vault_root: &Path,
        raw_code: &str,
        new_pw: &str,
        auto_lock: VaultAutoLock,
    ) -> Result<(), FsError> {
        if new_pw.is_empty() {
            return Err(FsError::InvalidPassword(vault_root.to_path_buf()));
        }
        let decoded = decode_recovery_code(raw_code).map_err(|message| FsError::Io {
            path: vault_root.to_path_buf(),
            message,
        })?;
        let master_key = Zeroizing::new(decoded);

        // Prova criptográfica AEAD de que esta chave pertence exatamente a este cofre.
        let index = read_encrypted_index(vault_root, &master_key)
            .map_err(|_| FsError::InvalidPassword(vault_root.to_path_buf()))?;

        let mut salt = [0u8; 16];
        rand::rng().fill_bytes(&mut salt);
        let next_header = build_public_header(
            new_pw,
            &master_key,
            &salt,
            auto_lock,
            PROD_KDF_MEM_KIB,
            PROD_KDF_ITERS,
            PROD_KDF_PARALLELISM,
            vault_root,
        )?;
        write_header_atomic(vault_root, &next_header)?;

        if let Ok(mut guard) = self.sessions.write() {
            guard.insert(
                vault_root.to_path_buf(),
                UnlockedVaultSession {
                    master_key,
                    index,
                    auto_lock,
                    last_activity_unix: now_unix_secs(),
                },
            );
        }
        Ok(())
    }

    /// Lista entradas decifradas para o diretório relativo `rel_dir` dentro de um cofre aberto.
    pub fn list_rel_dir(
        &self,
        vault_root: &Path,
        rel_dir: &Path,
        request_id: u64,
    ) -> Result<DirectorySnapshot, FsError> {
        self.touch(vault_root);
        let rel_norm = normalize_rel(rel_dir);
        let guard = self.sessions.read().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };

        if !rel_norm.is_empty() {
            match sess.index.entries.get(&rel_norm) {
                Some(n) if n.is_dir => {}
                _ => return Err(FsError::NotFound(vault_root.join(rel_dir))),
            }
        }

        let mut entries = Vec::new();
        for (key, node) in &sess.index.entries {
            let Some((parent, name)) = split_parent_name(key) else {
                continue;
            };
            if parent != rel_norm {
                continue;
            }
            let entry_path = if rel_norm.is_empty() {
                vault_root.join(name)
            } else {
                vault_root.join(rel_dir).join(name)
            };
            let kind = if node.is_dir {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            let extension = if node.is_dir {
                None
            } else {
                Path::new(name)
                    .extension()
                    .map(|ext| CompactString::from(ext.to_string_lossy().as_ref()))
                    .filter(|s| !s.is_empty())
            };
            let mime_badge = extension.as_ref().map(|e| e.to_ascii_uppercase());
            entries.push(FileEntry {
                id: compute_entry_id(&entry_path),
                name: CompactString::from(name),
                path: entry_path,
                extension,
                kind,
                size_bytes: if node.is_dir { 0 } else { node.size_bytes },
                created_at: (node.created_unix > 0)
                    .then(|| UNIX_EPOCH + std::time::Duration::from_secs(node.created_unix)),
                modified_at: (node.modified_unix > 0)
                    .then(|| UNIX_EPOCH + std::time::Duration::from_secs(node.modified_unix)),
                is_hidden: name.starts_with('.'),
                is_vault: false,
                permissions: PermissionsMeta::PosixMode(if node.is_dir { 0o700 } else { 0o600 }),
                child_count: node.is_dir.then(|| {
                    let prefix = format!("{key}/");
                    sess.index
                        .entries
                        .keys()
                        .filter(|k| {
                            k.strip_prefix(&prefix)
                                .is_some_and(|rest| !rest.contains('/'))
                        })
                        .count() as u32
                }),
                mime_badge,
            });
        }

        Ok(DirectorySnapshot {
            request_id,
            path: if rel_norm.is_empty() {
                vault_root.to_path_buf()
            } else {
                vault_root.join(rel_dir)
            },
            entries,
            fs_type: Some(CompactString::new("VagnarokVault")),
        })
    }

    pub fn create_rel_dir(&self, vault_root: &Path, rel_path: &str) -> Result<(), FsError> {
        self.touch(vault_root);
        let rel = normalize_rel_str(rel_path);
        if rel.is_empty() {
            return Err(FsError::PermissionDenied(vault_root.to_path_buf()));
        }
        let mut guard = self.sessions.write().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get_mut(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        if let Some(existing) = sess.index.entries.get(&rel) {
            return Err(FsError::AlreadyExists {
                path: vault_root.join(&rel),
                existing_is_dir: Some(existing.is_dir),
            });
        }
        let now = now_unix_secs();
        sess.index.entries.insert(
            rel,
            VaultNode {
                is_dir: true,
                blob_id: None,
                size_bytes: 0,
                modified_unix: now,
                created_unix: now,
            },
        );
        write_encrypted_index(vault_root, &sess.master_key, &sess.index)
    }

    pub fn create_rel_file(&self, vault_root: &Path, rel_path: &str) -> Result<(), FsError> {
        self.touch(vault_root);
        let rel = normalize_rel_str(rel_path);
        if rel.is_empty() {
            return Err(FsError::PermissionDenied(vault_root.to_path_buf()));
        }
        let mut guard = self.sessions.write().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get_mut(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        if let Some(existing) = sess.index.entries.get(&rel) {
            return Err(FsError::AlreadyExists {
                path: vault_root.join(&rel),
                existing_is_dir: Some(existing.is_dir),
            });
        }
        let blob_id = random_hex_id();
        let blob_path = vault_root
            .join(VAULT_BLOBS_DIRNAME)
            .join(format!("{blob_id}.vgn"));
        encrypt_reader_to_blob(
            &mut std::io::empty(),
            &blob_path,
            &sess.master_key,
            &CancellationToken::new(),
        )?;
        let now = now_unix_secs();
        sess.index.entries.insert(
            rel,
            VaultNode {
                is_dir: false,
                blob_id: Some(blob_id),
                size_bytes: 0,
                modified_unix: now,
                created_unix: now,
            },
        );
        write_encrypted_index(vault_root, &sess.master_key, &sess.index)
    }

    pub fn rename_rel(
        &self,
        vault_root: &Path,
        old_rel: &Path,
        new_rel: &Path,
    ) -> Result<(), FsError> {
        self.touch(vault_root);
        let old_key = normalize_rel(old_rel);
        let new_key = normalize_rel(new_rel);
        if old_key.is_empty() || new_key.is_empty() {
            return Err(FsError::PermissionDenied(vault_root.to_path_buf()));
        }
        let mut guard = self.sessions.write().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get_mut(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        let Some(existing) = sess.index.entries.get(&old_key).cloned() else {
            return Err(FsError::NotFound(vault_root.join(old_rel)));
        };
        if let Some(conflict) = sess.index.entries.get(&new_key) {
            return Err(FsError::AlreadyExists {
                path: vault_root.join(new_rel),
                existing_is_dir: Some(conflict.is_dir),
            });
        }

        sess.index.entries.remove(&old_key);
        sess.index.entries.insert(new_key.clone(), existing.clone());

        if existing.is_dir {
            let old_prefix = format!("{old_key}/");
            let moved_children: Vec<(String, VaultNode)> = sess
                .index
                .entries
                .iter()
                .filter_map(|(k, v)| {
                    k.strip_prefix(&old_prefix)
                        .map(|suffix| (format!("{new_key}/{suffix}"), v.clone()))
                })
                .collect();
            sess.index
                .entries
                .retain(|k, _| !k.starts_with(&old_prefix));
            for (k, v) in moved_children {
                sess.index.entries.insert(k, v);
            }
        }

        write_encrypted_index(vault_root, &sess.master_key, &sess.index)
    }

    pub fn delete_rel(&self, vault_root: &Path, rel_paths: &[PathBuf]) -> Result<(), FsError> {
        self.touch(vault_root);
        let mut guard = self.sessions.write().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get_mut(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        let mut blobs_to_remove = Vec::new();
        for rel in rel_paths {
            let key = normalize_rel(rel);
            if key.is_empty() {
                continue;
            }
            if let Some(node) = sess.index.entries.remove(&key) {
                if let Some(blob) = node.blob_id {
                    blobs_to_remove.push(blob);
                }
                if node.is_dir {
                    let prefix = format!("{key}/");
                    let child_keys: Vec<String> = sess
                        .index
                        .entries
                        .keys()
                        .filter(|k| k.starts_with(&prefix))
                        .cloned()
                        .collect();
                    for ck in child_keys {
                        if let Some(cn) = sess.index.entries.remove(&ck)
                            && let Some(blob) = cn.blob_id
                        {
                            blobs_to_remove.push(blob);
                        }
                    }
                }
            }
        }
        write_encrypted_index(vault_root, &sess.master_key, &sess.index)?;
        for blob in blobs_to_remove {
            let _ = std::fs::remove_file(
                vault_root
                    .join(VAULT_BLOBS_DIRNAME)
                    .join(format!("{blob}.vgn")),
            );
        }
        Ok(())
    }

    /// Lê até `max_bytes` decifrados do blob correspondente (streaming para QuickLook / thumbnails RAM).
    pub fn read_rel_bytes(
        &self,
        vault_root: &Path,
        rel_path: &Path,
        max_bytes: usize,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FsError> {
        self.touch(vault_root);
        let key = normalize_rel(rel_path);
        let (master_key, blob_id, size_bytes) = {
            let guard = self.sessions.read().map_err(|_| FsError::Io {
                path: vault_root.to_path_buf(),
                message: "lock de sessão indisponível".to_owned(),
            })?;
            let Some(sess) = guard.get(vault_root) else {
                return Err(FsError::VaultLocked(vault_root.to_path_buf()));
            };
            let Some(node) = sess.index.entries.get(&key) else {
                return Err(FsError::NotFound(vault_root.join(rel_path)));
            };
            if node.is_dir {
                return Err(FsError::Io {
                    path: vault_root.join(rel_path),
                    message: "não é possível ler bytes de um diretório".to_owned(),
                });
            }
            let Some(blob_id) = node.blob_id.clone() else {
                return Ok(Vec::new());
            };
            (sess.master_key.clone(), blob_id, node.size_bytes)
        };

        let blob_path = vault_root
            .join(VAULT_BLOBS_DIRNAME)
            .join(format!("{blob_id}.vgn"));
        let limit = max_bytes.min(size_bytes as usize);
        let mut out = Vec::with_capacity(limit.min(1024 * 1024));
        decrypt_blob_to_writer(&blob_path, &master_key, &mut out, Some(max_bytes), cancel)?;
        Ok(out)
    }

    /// Verifica se o cofre na raiz `vault_root` pode ser excluído (exige estar desbloqueado e vazio).
    pub fn check_vault_deletable(&self, vault_root: &Path) -> Result<(), FsError> {
        let guard = self.sessions.read().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get(vault_root) else {
            return Err(FsError::VaultProtected {
                path: vault_root.to_path_buf(),
                locked: true,
            });
        };
        if !sess.index.entries.is_empty() {
            return Err(FsError::VaultProtected {
                path: vault_root.to_path_buf(),
                locked: false,
            });
        }
        let blobs_dir = vault_root.join(VAULT_BLOBS_DIRNAME);
        if let Ok(rd) = std::fs::read_dir(&blobs_dir) {
            for entry in rd.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("vgn") {
                    return Err(FsError::VaultProtected {
                        path: vault_root.to_path_buf(),
                        locked: false,
                    });
                }
            }
        }
        Ok(())
    }

    /// Importa um arquivo do host para dentro do cofre criptografado em chunks de 64 KiB.
    pub fn import_host_file(
        &self,
        vault_root: &Path,
        rel_path: &str,
        host_src: &Path,
        cancel: &CancellationToken,
    ) -> Result<u64, FsError> {
        self.import_host_file_with_progress(vault_root, rel_path, host_src, cancel, &mut |_| {})
    }

    /// Versão com callback por chunk de 64 KiB para animar progresso em tempo real.
    pub fn import_host_file_with_progress(
        &self,
        vault_root: &Path,
        rel_path: &str,
        host_src: &Path,
        cancel: &CancellationToken,
        on_chunk: &mut dyn FnMut(u64),
    ) -> Result<u64, FsError> {
        self.touch(vault_root);
        let rel = normalize_rel_str(rel_path);
        let (master_key, meta) = {
            let guard = self.sessions.read().map_err(|_| FsError::Io {
                path: vault_root.to_path_buf(),
                message: "lock de sessão indisponível".to_owned(),
            })?;
            let Some(sess) = guard.get(vault_root) else {
                return Err(FsError::VaultLocked(vault_root.to_path_buf()));
            };
            let meta = std::fs::metadata(host_src).map_err(|e| map_io(host_src, e))?;
            (sess.master_key.clone(), meta)
        };

        let blob_id = random_hex_id();
        let blob_path = vault_root
            .join(VAULT_BLOBS_DIRNAME)
            .join(format!("{blob_id}.vgn"));
        let mut reader = open_shared_read_file(host_src)?;
        let written = encrypt_reader_to_blob_with_progress(
            &mut reader,
            &blob_path,
            &master_key,
            cancel,
            on_chunk,
        )?;

        let modified_unix = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or_else(now_unix_secs);
        let created_unix = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(modified_unix);

        let mut guard = self.sessions.write().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get_mut(vault_root) else {
            let _ = std::fs::remove_file(&blob_path);
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        if let Some(prev) = sess.index.entries.insert(
            rel,
            VaultNode {
                is_dir: false,
                blob_id: Some(blob_id),
                size_bytes: written,
                modified_unix,
                created_unix,
            },
        ) && let Some(old_blob) = prev.blob_id
        {
            let _ = std::fs::remove_file(
                vault_root
                    .join(VAULT_BLOBS_DIRNAME)
                    .join(format!("{old_blob}.vgn")),
            );
        }
        write_encrypted_index(vault_root, &sess.master_key, &sess.index)?;
        Ok(written)
    }

    /// Exporta um arquivo decifrado do cofre para um caminho de destino no host.
    pub fn export_file_to_host(
        &self,
        vault_root: &Path,
        rel_path: &Path,
        host_dst: &Path,
        cancel: &CancellationToken,
    ) -> Result<u64, FsError> {
        self.export_file_to_host_with_progress(vault_root, rel_path, host_dst, cancel, &mut |_| {})
    }

    /// Exporta um arquivo decifrado do cofre notificando o progresso por chunk.
    pub fn export_file_to_host_with_progress(
        &self,
        vault_root: &Path,
        rel_path: &Path,
        host_dst: &Path,
        cancel: &CancellationToken,
        on_chunk: &mut dyn FnMut(u64),
    ) -> Result<u64, FsError> {
        self.touch(vault_root);
        let key = normalize_rel(rel_path);
        let (master_key, blob_id) = {
            let guard = self.sessions.read().map_err(|_| FsError::Io {
                path: vault_root.to_path_buf(),
                message: "lock de sessão indisponível".to_owned(),
            })?;
            let Some(sess) = guard.get(vault_root) else {
                return Err(FsError::VaultLocked(vault_root.to_path_buf()));
            };
            let Some(node) = sess.index.entries.get(&key) else {
                return Err(FsError::NotFound(vault_root.join(rel_path)));
            };
            if node.is_dir {
                return Err(FsError::Io {
                    path: vault_root.join(rel_path),
                    message: "entrada é diretório".to_owned(),
                });
            }
            (
                sess.master_key.clone(),
                node.blob_id.clone().unwrap_or_default(),
            )
        };

        if let Some(parent) = host_dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| map_io(host_dst, e))?;
        }
        let mut out = File::create(host_dst).map_err(|e| map_io(host_dst, e))?;
        if blob_id.is_empty() {
            return Ok(0);
        }
        let blob_path = vault_root
            .join(VAULT_BLOBS_DIRNAME)
            .join(format!("{blob_id}.vgn"));
        decrypt_blob_to_writer_with_progress(
            &blob_path,
            &master_key,
            &mut out,
            None,
            cancel,
            on_chunk,
        )
    }

    /// Verifica se uma entrada dentro do cofre existe e se é diretório ou arquivo.
    pub fn inspect_rel_entry(
        &self,
        vault_root: &Path,
        rel_path: &Path,
    ) -> Result<(bool, u64), FsError> {
        let key = normalize_rel(rel_path);
        let guard = self.sessions.read().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        if key.is_empty() {
            return Ok((true, 0));
        }
        let Some(node) = sess.index.entries.get(&key) else {
            return Err(FsError::NotFound(vault_root.join(rel_path)));
        };
        Ok((node.is_dir, node.size_bytes))
    }

    /// Lista recursivamente todos os subcaminhos relativos (diretórios primeiro, depois arquivos) sob `rel_prefix`.
    pub fn list_rel_subtree(
        &self,
        vault_root: &Path,
        rel_prefix: &Path,
    ) -> Result<Vec<(String, bool, u64)>, FsError> {
        let key = normalize_rel(rel_prefix);
        let guard = self.sessions.read().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        let prefix = if key.is_empty() {
            String::new()
        } else {
            format!("{key}/")
        };
        let mut out = Vec::new();
        for (k, node) in &sess.index.entries {
            if prefix.is_empty() {
                out.push((k.clone(), node.is_dir, node.size_bytes));
            } else if let Some(rest) = k.strip_prefix(&prefix) {
                out.push((rest.to_owned(), node.is_dir, node.size_bytes));
            }
        }
        out.sort_by_key(|(rel, is_dir, _)| (!*is_dir, rel.clone()));
        Ok(out)
    }

    /// Calcula tamanho lógico total, contagem de itens e ocultos a partir do índice em RAM.
    ///
    /// Retorna `VaultLocked` se o cofre não estiver autenticado, nunca tocando no cache em disco.
    pub fn logical_recursive_size(
        &self,
        vault_root: &Path,
        rel_prefix: &Path,
    ) -> Result<fm_core::RecursiveSize, FsError> {
        let items = self.list_rel_subtree(vault_root, rel_prefix)?;
        let mut total_bytes = 0u64;
        let mut hidden_count = 0u64;
        for (rel, is_dir, size_bytes) in &items {
            if !*is_dir {
                total_bytes = total_bytes.saturating_add(*size_bytes);
            }
            let file_name = rel.rsplit('/').next().unwrap_or(rel.as_str());
            if file_name.starts_with('.') {
                hidden_count = hidden_count.saturating_add(1);
            }
        }
        Ok(fm_core::RecursiveSize {
            total_bytes,
            item_count: items.len() as u64,
            hidden_count,
            truncated: false,
        })
    }

    /// Resolve um caminho relativo livre dentro de `rel_dir`, aplicando sufixo ` (1)`, ` (2)` em caso de colisão.
    pub fn next_available_rel_path(
        &self,
        vault_root: &Path,
        rel_dir: &Path,
        file_name: &str,
    ) -> Result<String, FsError> {
        let parent_key = normalize_rel(rel_dir);
        let guard = self.sessions.read().map_err(|_| FsError::Io {
            path: vault_root.to_path_buf(),
            message: "lock de sessão indisponível".to_owned(),
        })?;
        let Some(sess) = guard.get(vault_root) else {
            return Err(FsError::VaultLocked(vault_root.to_path_buf()));
        };
        let candidate = join_rel(&parent_key, file_name);
        if !sess.index.entries.contains_key(&candidate) {
            return Ok(candidate);
        }
        let path_name = Path::new(file_name);
        let stem = path_name
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_name.to_owned());
        let ext = path_name
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        for n in 1..10_000 {
            let next_name = format!("{stem} ({n}){ext}");
            let next_rel = join_rel(&parent_key, &next_name);
            if !sess.index.entries.contains_key(&next_rel) {
                return Ok(next_rel);
            }
        }
        Err(FsError::Io {
            path: vault_root.join(file_name),
            message: "limite de renomeação automática excedido no cofre".to_owned(),
        })
    }

    /// Extrai um arquivo para diretório temporário privado para abertura externa controlada,
    /// registrando-o para limpeza/sobrescrita ao bloquear o cofre ou encerrar o app.
    pub fn stage_temp_file_for_external_open(
        &self,
        vault_root: &Path,
        rel_path: &Path,
    ) -> Result<PathBuf, FsError> {
        let vid = VaultId::from_root(vault_root).0;
        let file_name = rel_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "vault_item".to_owned());
        let dir = resolve_vault_staging_base_dir()
            .join(format!("vagnarok_vault_open_{vid}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| map_io(&dir, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let staged = dir.join(format!("{}_{}", random_hex_id(), file_name));
        self.export_file_to_host(vault_root, rel_path, &staged, &CancellationToken::new())?;
        if let Ok(mut guard) = self.staged_files.lock() {
            guard
                .entry(vault_root.to_path_buf())
                .or_default()
                .push(staged.clone());
        }
        Ok(staged)
    }
}

#[allow(clippy::too_many_arguments)]
fn build_public_header(
    passphrase: &str,
    master_key: &Zeroizing<[u8; 32]>,
    salt: &[u8; 16],
    auto_lock: VaultAutoLock,
    mem_kib: u32,
    iters: u32,
    parallelism: u32,
    vault_root: &Path,
) -> Result<VaultPublicHeader, FsError> {
    let kek = derive_kek(passphrase, salt, mem_kib, iters, parallelism, vault_root)?;
    let mut wrap_nonce = [0u8; 24];
    rand::rng().fill_bytes(&mut wrap_nonce);
    let cipher = XChaCha20Poly1305::new((&*kek).into());
    let wrapped_ct = cipher
        .encrypt(
            XNonce::from_slice(&wrap_nonce),
            Payload {
                msg: master_key.as_slice(),
                aad: AAD_WRAP_KEY,
            },
        )
        .map_err(|e| FsError::VaultCorrupted {
            path: vault_root.to_path_buf(),
            message: format!("falha ao embrulhar chave mestra: {e}"),
        })?;
    Ok(VaultPublicHeader {
        version: HEADER_VERSION,
        cipher: "XChaCha20-Poly1305".to_owned(),
        kdf: "Argon2id".to_owned(),
        kdf_mem_kib: mem_kib,
        kdf_iters: iters,
        kdf_parallelism: parallelism,
        salt_hex: hex_encode(salt),
        wrapped_key_nonce_hex: hex_encode(&wrap_nonce),
        wrapped_key_ct_hex: hex_encode(&wrapped_ct),
        auto_lock,
    })
}

fn derive_kek(
    passphrase: &str,
    salt: &[u8],
    mem_kib: u32,
    iters: u32,
    parallelism: u32,
    vault_root: &Path,
) -> Result<Zeroizing<[u8; 32]>, FsError> {
    let params = Params::new(mem_kib, iters, parallelism, Some(32)).map_err(|e| {
        FsError::VaultCorrupted {
            path: vault_root.to_path_buf(),
            message: format!("parâmetros Argon2id inválidos: {e}"),
        }
    })?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut kek = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut *kek)
        .map_err(|e| FsError::VaultCorrupted {
            path: vault_root.to_path_buf(),
            message: format!("falha KDF Argon2id: {e}"),
        })?;
    Ok(kek)
}

fn read_header(vault_root: &Path) -> Result<VaultPublicHeader, FsError> {
    let path = vault_root.join(VAULT_META_FILENAME);
    let mut file = open_shared_read_file(&path)?;
    let mut raw = String::new();
    file.read_to_string(&mut raw)
        .map_err(|e| map_io(&path, e))?;
    serde_json::from_str(&raw).map_err(|e| FsError::VaultCorrupted {
        path,
        message: format!("cabeçalho JSON inválido: {e}"),
    })
}

fn write_header_atomic(vault_root: &Path, header: &VaultPublicHeader) -> Result<(), FsError> {
    let path = vault_root.join(VAULT_META_FILENAME);
    let tmp = vault_root.join("vault.vgnmeta.tmp");
    let raw = serde_json::to_string_pretty(header).map_err(|e| FsError::Io {
        path: path.clone(),
        message: e.to_string(),
    })?;
    std::fs::write(&tmp, raw.as_bytes()).map_err(|e| map_io(&tmp, e))?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        map_io(&path, e)
    })
}

fn read_encrypted_index(
    vault_root: &Path,
    master_key: &Zeroizing<[u8; 32]>,
) -> Result<VaultIndex, FsError> {
    let path = vault_root.join(VAULT_INDEX_FILENAME);
    let mut file = open_shared_read_file(&path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| map_io(&path, e))?;
    if bytes.len() < 24 {
        return Err(FsError::VaultCorrupted {
            path,
            message: "índice criptografado truncado".to_owned(),
        });
    }
    let (nonce_bytes, ct) = bytes.split_at(24);
    let cipher = XChaCha20Poly1305::new((&**master_key).into());
    let pt = cipher
        .decrypt(
            XNonce::from_slice(nonce_bytes),
            Payload {
                msg: ct,
                aad: AAD_INDEX,
            },
        )
        .map_err(|_| FsError::VaultCorrupted {
            path: path.clone(),
            message: "falha de autenticação no índice do cofre".to_owned(),
        })?;
    serde_json::from_slice(&pt).map_err(|e| FsError::VaultCorrupted {
        path,
        message: format!("índice interno inválido: {e}"),
    })
}

fn write_encrypted_index(
    vault_root: &Path,
    master_key: &Zeroizing<[u8; 32]>,
    index: &VaultIndex,
) -> Result<(), FsError> {
    let path = vault_root.join(VAULT_INDEX_FILENAME);
    let tmp = vault_root.join("index.vgn.tmp");
    let json = Zeroizing::new(serde_json::to_vec(index).map_err(|e| FsError::Io {
        path: path.clone(),
        message: e.to_string(),
    })?);
    let mut nonce_bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let cipher = XChaCha20Poly1305::new((&**master_key).into());
    let ct = cipher
        .encrypt(
            XNonce::from_slice(&nonce_bytes),
            Payload {
                msg: &json,
                aad: AAD_INDEX,
            },
        )
        .map_err(|e| FsError::Io {
            path: path.clone(),
            message: format!("falha ao cifrar índice: {e}"),
        })?;

    let mut out = Vec::with_capacity(24 + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    std::fs::write(&tmp, &out).map_err(|e| map_io(&tmp, e))?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        map_io(&path, e)
    })
}

fn encrypt_reader_to_blob(
    reader: &mut dyn Read,
    blob_path: &Path,
    master_key: &Zeroizing<[u8; 32]>,
    cancel: &CancellationToken,
) -> Result<u64, FsError> {
    encrypt_reader_to_blob_with_progress(reader, blob_path, master_key, cancel, &mut |_| {})
}

fn encrypt_reader_to_blob_with_progress(
    reader: &mut dyn Read,
    blob_path: &Path,
    master_key: &Zeroizing<[u8; 32]>,
    cancel: &CancellationToken,
    on_chunk: &mut dyn FnMut(u64),
) -> Result<u64, FsError> {
    let mut out = File::create(blob_path).map_err(|e| map_io(blob_path, e))?;
    let mut file_id = [0u8; 16];
    rand::rng().fill_bytes(&mut file_id);
    out.write_all(BLOB_MAGIC)
        .map_err(|e| map_io(blob_path, e))?;
    out.write_all(&file_id).map_err(|e| map_io(blob_path, e))?;

    let cipher = XChaCha20Poly1305::new((&**master_key).into());
    let mut buf = Zeroizing::new(vec![0u8; VAULT_CHUNK_SIZE]);
    let mut chunk_idx = 0u64;
    let mut total_plain = 0u64;

    loop {
        if cancel.is_cancelled() {
            let _ = std::fs::remove_file(blob_path);
            return Err(FsError::Cancelled);
        }
        let read_len = read_full_chunk(reader, &mut buf).map_err(|e| map_io(blob_path, e))?;
        let is_final = read_len < VAULT_CHUNK_SIZE;
        let aad = build_chunk_aad(&file_id, chunk_idx, is_final);
        let mut nonce = [0u8; 24];
        rand::rng().fill_bytes(&mut nonce);
        let ct = cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &buf[..read_len],
                    aad: &aad,
                },
            )
            .map_err(|e| FsError::Io {
                path: blob_path.to_path_buf(),
                message: format!("falha ao cifrar chunk {chunk_idx}: {e}"),
            })?;
        out.write_all(&nonce).map_err(|e| map_io(blob_path, e))?;
        out.write_all(&(ct.len() as u32).to_le_bytes())
            .map_err(|e| map_io(blob_path, e))?;
        out.write_all(&ct).map_err(|e| map_io(blob_path, e))?;

        total_plain = total_plain.saturating_add(read_len as u64);
        if read_len > 0 {
            on_chunk(read_len as u64);
        }
        chunk_idx = chunk_idx.saturating_add(1);
        if is_final {
            break;
        }
    }
    out.flush().map_err(|e| map_io(blob_path, e))?;
    Ok(total_plain)
}

fn decrypt_blob_to_writer(
    blob_path: &Path,
    master_key: &Zeroizing<[u8; 32]>,
    writer: &mut dyn Write,
    max_plain_bytes: Option<usize>,
    cancel: &CancellationToken,
) -> Result<u64, FsError> {
    decrypt_blob_to_writer_with_progress(
        blob_path,
        master_key,
        writer,
        max_plain_bytes,
        cancel,
        &mut |_| {},
    )
}

fn decrypt_blob_to_writer_with_progress(
    blob_path: &Path,
    master_key: &Zeroizing<[u8; 32]>,
    writer: &mut dyn Write,
    max_plain_bytes: Option<usize>,
    cancel: &CancellationToken,
    on_chunk: &mut dyn FnMut(u64),
) -> Result<u64, FsError> {
    let mut file = open_shared_read_file(blob_path)?;
    let mut header = [0u8; 24];
    file.read_exact(&mut header)
        .map_err(|e| map_io(blob_path, e))?;
    if &header[..8] != BLOB_MAGIC {
        return Err(FsError::VaultCorrupted {
            path: blob_path.to_path_buf(),
            message: "assinatura mágica de blob inválida".to_owned(),
        });
    }
    let mut file_id = [0u8; 16];
    file_id.copy_from_slice(&header[8..24]);

    let cipher = XChaCha20Poly1305::new((&**master_key).into());
    let mut chunk_idx = 0u64;
    let mut written_total = 0u64;

    loop {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let mut nonce = [0u8; 24];
        match file.read_exact(&mut nonce) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(err) => return Err(map_io(blob_path, err)),
        }
        let mut len_buf = [0u8; 4];
        file.read_exact(&mut len_buf)
            .map_err(|e| map_io(blob_path, e))?;
        let ct_len = u32::from_le_bytes(len_buf) as usize;
        if ct_len > VAULT_CHUNK_SIZE + 64 {
            return Err(FsError::VaultCorrupted {
                path: blob_path.to_path_buf(),
                message: "chunk cifrado excede o tamanho máximo".to_owned(),
            });
        }
        let mut ct = vec![0u8; ct_len];
        file.read_exact(&mut ct).map_err(|e| map_io(blob_path, e))?;

        // Tenta autenticar como não-final quando possui tamanho cheio; caso contrário, como final.
        let mut next_peek = [0u8; 1];
        let has_more = match file.read(&mut next_peek) {
            Ok(0) => false,
            Ok(_) => {
                // Rewind 1 byte com seek relativo para preservar o fluxo exato.
                use std::io::Seek;
                file.seek(std::io::SeekFrom::Current(-1))
                    .map_err(|e| map_io(blob_path, e))?;
                true
            }
            Err(err) => return Err(map_io(blob_path, err)),
        };
        let is_final = !has_more;
        let aad = build_chunk_aad(&file_id, chunk_idx, is_final);
        let pt = Zeroizing::new(
            cipher
                .decrypt(
                    XNonce::from_slice(&nonce),
                    Payload {
                        msg: &ct,
                        aad: &aad,
                    },
                )
                .map_err(|_| FsError::VaultCorrupted {
                    path: blob_path.to_path_buf(),
                    message: format!("falha de autenticação no chunk {chunk_idx}"),
                })?,
        );

        let to_write = if let Some(cap) = max_plain_bytes {
            let rem = cap.saturating_sub(written_total as usize);
            pt.len().min(rem)
        } else {
            pt.len()
        };
        if to_write > 0 {
            writer
                .write_all(&pt[..to_write])
                .map_err(|e| map_io(blob_path, e))?;
            written_total = written_total.saturating_add(to_write as u64);
            on_chunk(to_write as u64);
        }
        if let Some(cap) = max_plain_bytes
            && written_total as usize >= cap
        {
            break;
        }
        chunk_idx = chunk_idx.saturating_add(1);
        if is_final {
            break;
        }
    }
    Ok(written_total)
}

fn read_full_chunk(reader: &mut dyn Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0usize;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

fn build_chunk_aad(file_id: &[u8; 16], chunk_idx: u64, is_final: bool) -> [u8; 25] {
    let mut aad = [0u8; 25];
    aad[..16].copy_from_slice(file_id);
    aad[16..24].copy_from_slice(&chunk_idx.to_le_bytes());
    aad[24] = u8::from(is_final);
    aad
}

fn open_shared_read_file(path: &Path) -> Result<File, FsError> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
    }
    opts.open(path).map_err(|e| map_io(path, e))
}

fn resolve_vault_staging_base_dir() -> PathBuf {
    if std::env::var_os("FLATPAK_ID").is_some()
        && let Some(dirs) = directories::BaseDirs::new()
    {
        // Dentro do Flatpak, `/tmp` fica isolado no container; `$XDG_CACHE_HOME`
        // (~/.var/app/<id>/cache) compartilha o mesmo caminho real com o host (--filesystem=host).
        return dirs.cache_dir().join("vault-stage");
    }
    std::env::temp_dir()
}

fn wipe_and_remove_file(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path)
        && let Ok(mut f) = OpenOptions::new().write(true).open(path)
    {
        let zeros = vec![0u8; (meta.len() as usize).min(64 * 1024)];
        let _ = f.write_all(&zeros);
        let _ = f.flush();
    }
    let _ = std::fs::remove_file(path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::remove_dir(parent);
    }
}

fn random_hex_id() -> String {
    let mut raw = [0u8; 16];
    rand::rng().fill_bytes(&mut raw);
    hex_encode(&raw)
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn normalize_rel(rel: &Path) -> String {
    normalize_rel_str(&rel.to_string_lossy())
}

fn normalize_rel_str(raw: &str) -> String {
    raw.replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect::<Vec<_>>()
        .join("/")
}

fn join_rel(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        normalize_rel_str(name)
    } else {
        format!("{prefix}/{}", normalize_rel_str(name))
    }
}

fn split_parent_name(key: &str) -> Option<(&str, &str)> {
    if let Some((parent, name)) = key.rsplit_once('/') {
        Some((parent, name))
    } else if !key.is_empty() {
        Some(("", key))
    } else {
        None
    }
}

fn map_io(path: &Path, err: std::io::Error) -> FsError {
    match err.kind() {
        std::io::ErrorKind::NotFound => FsError::NotFound(path.to_path_buf()),
        std::io::ErrorKind::PermissionDenied => FsError::PermissionDenied(path.to_path_buf()),
        _ => FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        },
    }
}

fn compute_key_fingerprint(master_key: &[u8; 32]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(master_key);
    hasher.update(b"vagnarok-vault-v1-fp");
    let digest = hasher.finalize();
    hex_encode(&digest[..8])
}

/// Salva o arquivo `.vgnkey` de forma atômica fora da pasta do cofre, com permissões restritas (`0600` no Linux).
pub fn write_key_backup_file(
    vault_root: &Path,
    dest_path: &Path,
    backup: &VaultKeyBackup,
) -> Result<(), FsError> {
    let canon_vault =
        std::fs::canonicalize(vault_root).unwrap_or_else(|_| vault_root.to_path_buf());
    let dest_parent = dest_path.parent().unwrap_or_else(|| Path::new("."));
    let canon_parent =
        std::fs::canonicalize(dest_parent).unwrap_or_else(|_| dest_parent.to_path_buf());
    if dest_path.starts_with(vault_root)
        || canon_parent == canon_vault
        || canon_parent.starts_with(&canon_vault)
    {
        return Err(FsError::Io {
            path: dest_path.to_path_buf(),
            message: "Não é permitido salvar o backup da chave dentro do próprio cofre.".to_owned(),
        });
    }

    if let Some(parent) = dest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| map_io(parent, e))?;
    }

    let raw = serde_json::to_string_pretty(backup).map_err(|e| FsError::Io {
        path: dest_path.to_path_buf(),
        message: e.to_string(),
    })?;
    let tmp_path = dest_path.with_extension("vgnkey.tmp");
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| map_io(&tmp_path, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.write_all(raw.as_bytes())
            .map_err(|e| map_io(&tmp_path, e))?;
        let _ = file.sync_all();
    }
    std::fs::rename(&tmp_path, dest_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        map_io(dest_path, e)
    })
}

/// Lê e valida um arquivo `.vgnkey` (limite seguro de 64 KiB).
pub fn read_key_backup_file(path: &Path) -> Result<VaultKeyBackup, FsError> {
    let file = open_shared_read_file(path)?;
    let mut limited = file.take(64 * 1024 + 1);
    let mut buf = Vec::new();
    limited.read_to_end(&mut buf).map_err(|e| map_io(path, e))?;
    if buf.len() > 64 * 1024 {
        return Err(FsError::Io {
            path: path.to_path_buf(),
            message: "Arquivo de chave muito grande ou inválido.".to_owned(),
        });
    }
    let backup: VaultKeyBackup = serde_json::from_slice(&buf).map_err(|e| FsError::Io {
        path: path.to_path_buf(),
        message: format!("Arquivo .vgnkey inválido: {e}"),
    })?;
    if backup.format != VAULT_KEY_BACKUP_FORMAT {
        return Err(FsError::Io {
            path: path.to_path_buf(),
            message: "Formato de arquivo de chave não reconhecido.".to_owned(),
        });
    }
    decode_recovery_code(&backup.recovery_code).map_err(|message| FsError::Io {
        path: path.to_path_buf(),
        message,
    })?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_lifecycle_crypto_crud_and_partial_read() {
        let base = std::env::temp_dir().join(format!("fm_vault_fs_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create temp base");

        let vault_root = base.join("Segredos.vault");
        let mgr = VaultSessionManager::new();
        mgr.create_vault_with_kdf(
            &vault_root,
            "S3nh@Forte!",
            VaultAutoLock::Minutes5,
            4096,
            1,
            1,
        )
        .expect("create vault");
        assert!(mgr.is_unlocked(&vault_root));

        // Cria pasta e importa arquivo > 2 chunks (150 KiB) para validar stream/chunks.
        mgr.create_rel_dir(&vault_root, "Docs").expect("mkdir");
        assert!(matches!(
            mgr.create_rel_dir(&vault_root, "Docs"),
            Err(FsError::AlreadyExists {
                existing_is_dir: Some(true),
                ..
            })
        ));
        assert!(matches!(
            mgr.create_rel_file(&vault_root, "Docs"),
            Err(FsError::AlreadyExists {
                existing_is_dir: Some(true),
                ..
            })
        ));
        mgr.create_rel_file(&vault_root, "nota").expect("mkfile");
        assert!(matches!(
            mgr.create_rel_dir(&vault_root, "nota"),
            Err(FsError::AlreadyExists {
                existing_is_dir: Some(false),
                ..
            })
        ));
        mgr.delete_rel(&vault_root, &[PathBuf::from("nota")])
            .expect("delete test file");
        let payload: Vec<u8> = (0..(150 * 1024)).map(|i| (i % 251) as u8).collect();
        let host_src = base.join("grande.bin");
        std::fs::write(&host_src, &payload).expect("write src");

        let cancel = CancellationToken::new();
        mgr.import_host_file(&vault_root, "Docs/grande.bin", &host_src, &cancel)
            .expect("import");

        // Verifica ocultação em disco (não existe nome legível em blobs/).
        assert!(!vault_root.join("Docs/grande.bin").exists());
        assert!(vault_root.join(VAULT_BLOBS_DIRNAME).exists());

        // Leitura parcial (1000 bytes) e completa após bloquear e desbloquear.
        mgr.lock_vault(&vault_root);
        assert!(!mgr.is_unlocked(&vault_root));
        assert!(matches!(
            mgr.list_rel_dir(&vault_root, Path::new(""), 1),
            Err(FsError::VaultLocked(_))
        ));

        // Senha incorreta falha limpo.
        assert!(matches!(
            mgr.unlock_vault(&vault_root, "errada", None),
            Err(FsError::InvalidPassword(_))
        ));
        assert!(!mgr.is_unlocked(&vault_root));

        // Senha correta restaura índice e conteúdo íntegro.
        mgr.unlock_vault(&vault_root, "S3nh@Forte!", None)
            .expect("unlock");
        let root_snap = mgr
            .list_rel_dir(&vault_root, Path::new(""), 2)
            .expect("list root");
        assert_eq!(root_snap.entries.len(), 1);
        assert_eq!(root_snap.entries[0].name, "Docs");
        assert_eq!(root_snap.entries[0].child_count, Some(1));

        let head = mgr
            .read_rel_bytes(&vault_root, Path::new("Docs/grande.bin"), 1000, &cancel)
            .expect("partial read");
        assert_eq!(head, &payload[..1000]);

        let host_out = base.join("grande_out.bin");
        mgr.export_file_to_host(
            &vault_root,
            Path::new("Docs/grande.bin"),
            &host_out,
            &cancel,
        )
        .expect("export");
        assert_eq!(std::fs::read(&host_out).expect("read out"), payload);

        // Troca de senha e renomeação.
        mgr.change_vault_password(&vault_root, "S3nh@Forte!", "Nova#Senha99")
            .expect("change password");
        mgr.rename_rel(
            &vault_root,
            Path::new("Docs/grande.bin"),
            Path::new("Docs/renomeado.bin"),
        )
        .expect("rename");
        mgr.lock_vault(&vault_root);
        assert!(mgr.unlock_vault(&vault_root, "S3nh@Forte!", None).is_err());
        mgr.unlock_vault(&vault_root, "Nova#Senha99", None)
            .expect("unlock with new password");
        let docs_snap = mgr
            .list_rel_dir(&vault_root, Path::new("Docs"), 3)
            .expect("list docs");
        assert_eq!(docs_snap.entries[0].name, "renomeado.bin");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn encrypt_folder_tamper_detection_and_staging_wipe() {
        let base = std::env::temp_dir().join(format!("fm_vault_stress_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src_dir = base.join("MinhaPasta");
        std::fs::create_dir_all(src_dir.join("sub")).expect("mkdir src");
        std::fs::write(src_dir.join("vazio.txt"), b"").expect("write empty");
        std::fs::write(src_dir.join(".oculto"), b"hidden-secret").expect("write hidden");
        let big: Vec<u8> = (0..(190 * 1024)).map(|i| (i % 199) as u8).collect();
        std::fs::write(src_dir.join("sub/dados.bin"), &big).expect("write big");

        let vault_root = base.join("MinhaPasta.vault");
        let mgr = VaultSessionManager::new();
        let cancel = CancellationToken::new();
        mgr.encrypt_folder_into_vault(
            &src_dir,
            &vault_root,
            "Chave@123",
            VaultAutoLock::Minutes5,
            true,
            &cancel,
        )
        .expect("encrypt folder removing source");

        // Pasta original removida e conteúdo oculto em blobs/.
        assert!(!src_dir.exists());
        assert!(vault_root.join(VAULT_META_FILENAME).is_file());

        // Estatísticas lógicas em RAM refletem os arquivos reais do índice descriptografado.
        let root_stats = mgr
            .logical_recursive_size(&vault_root, Path::new(""))
            .expect("logical root stats");
        assert_eq!(root_stats.item_count, 4);
        assert_eq!(root_stats.hidden_count, 1);
        assert_eq!(root_stats.total_bytes, (13 + 190 * 1024) as u64);
        let sub_stats = mgr
            .logical_recursive_size(&vault_root, Path::new("sub"))
            .expect("logical sub stats");
        assert_eq!(sub_stats.item_count, 1);
        assert_eq!(sub_stats.total_bytes, (190 * 1024) as u64);

        // Staging temporário externo é apagado quando o cofre é bloqueado.
        let staged = mgr
            .stage_temp_file_for_external_open(&vault_root, Path::new(".oculto"))
            .expect("stage file");
        assert!(staged.is_file());
        assert_eq!(
            std::fs::read(&staged).expect("staged bytes"),
            b"hidden-secret"
        );
        mgr.lock_vault(&vault_root);
        assert!(!staged.exists());
        assert!(matches!(
            mgr.logical_recursive_size(&vault_root, Path::new("")),
            Err(FsError::VaultLocked(_))
        ));

        // Adulteração de um blob é detectada pela tag Poly1305.
        mgr.unlock_vault(&vault_root, "Chave@123", None)
            .expect("re-unlock");
        let blob = std::fs::read_dir(vault_root.join(VAULT_BLOBS_DIRNAME))
            .expect("read blobs")
            .flatten()
            .map(|e| e.path())
            .next()
            .expect("blob exists");
        let mut raw = std::fs::read(&blob).expect("read blob");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        std::fs::write(&blob, &raw).expect("corrupt blob");

        let mut any_corrupted = false;
        for rel in [
            Path::new("vazio.txt"),
            Path::new(".oculto"),
            Path::new("sub/dados.bin"),
        ] {
            if matches!(
                mgr.read_rel_bytes(&vault_root, rel, 1024 * 1024, &cancel),
                Err(FsError::VaultCorrupted { .. })
            ) {
                any_corrupted = true;
            }
        }
        assert!(any_corrupted, "tampered blob must trigger VaultCorrupted");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn key_backup_export_blocks_saving_inside_vault_and_recovers_even_without_meta() {
        let base = std::env::temp_dir().join(format!(
            "fm_vault_key_backup_test_{}_{}",
            std::process::id(),
            now_unix_secs()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let vault_root = base.join("Documentos.vault");
        let backup_file = base.join("Documentos.vgnkey");
        let mgr = VaultSessionManager::new();
        let cancel = CancellationToken::new();

        mgr.create_vault(&vault_root, "SenhaAntiga@1", VaultAutoLock::Minutes5)
            .expect("create vault");
        let src_plain = base.join("contrato_src.txt");
        std::fs::write(&src_plain, b"conteudo-critico-recuperavel").expect("write plain src");
        mgr.import_host_file(&vault_root, "contrato.txt", &src_plain, &cancel)
            .expect("import secret");

        // Senha incorreta deve falhar na exportação.
        assert!(matches!(
            mgr.export_vault_key_backup(&vault_root, "SenhaErrada"),
            Err(FsError::InvalidPassword(_))
        ));

        // Exportação com senha correta gera backup válido.
        let backup = mgr
            .export_vault_key_backup(&vault_root, "SenhaAntiga@1")
            .expect("export backup");
        assert_eq!(backup.format, VAULT_KEY_BACKUP_FORMAT);
        assert_eq!(backup.key_fingerprint.len(), 16);

        // Bloqueia salvar o arquivo `.vgnkey` dentro do próprio cofre.
        assert!(
            write_key_backup_file(&vault_root, &vault_root.join("chave.vgnkey"), &backup).is_err()
        );

        // Salva fora do cofre e relê com sucesso.
        write_key_backup_file(&vault_root, &backup_file, &backup).expect("write backup outside");
        let loaded = read_key_backup_file(&backup_file).expect("read backup file");
        assert_eq!(loaded.recovery_code, backup.recovery_code);

        // Simula desastre: bloqueia cofre E remove `vault.vgnmeta` completamente!
        mgr.lock_vault(&vault_root);
        std::fs::remove_file(vault_root.join(VAULT_META_FILENAME)).expect("delete meta");
        assert!(!fm_core::is_vault_root_dir(&vault_root));
        assert!(fm_core::is_recoverable_vault_dir(&vault_root));

        // Recupera usando a chave de backup e define nova senha.
        mgr.recover_vault_with_recovery_code(
            &vault_root,
            &loaded.recovery_code,
            "NovaSenha@2026",
            VaultAutoLock::Minutes15,
        )
        .expect("recover vault without meta");

        assert!(fm_core::is_vault_root_dir(&vault_root));
        let recovered_bytes = mgr
            .read_rel_bytes(&vault_root, Path::new("contrato.txt"), 1024 * 1024, &cancel)
            .expect("read recovered file");
        assert_eq!(recovered_bytes, b"conteudo-critico-recuperavel");

        // Rebloqueia e confirma que a nova senha abre normalmente.
        mgr.lock_vault(&vault_root);
        mgr.unlock_vault(&vault_root, "NovaSenha@2026", None)
            .expect("unlock with new password");

        let _ = std::fs::remove_dir_all(&base);
    }
}
