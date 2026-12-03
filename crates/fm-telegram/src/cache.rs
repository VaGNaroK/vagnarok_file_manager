use std::path::PathBuf;

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};

use crate::backup::{BackupFolderConfig, BackupManifest};
use crate::error::TelegramError;
use crate::types::{CloudCatalog, UploadCheckpoint};

const SNAPSHOTS_TABLE: TableDefinition<i64, &[u8]> = TableDefinition::new("catalog_snapshots");
const THUMBNAILS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("thumbnails");
const CHECKPOINTS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("upload_checkpoints");
const BACKUP_CONFIGS_TABLE: TableDefinition<i64, &[u8]> = TableDefinition::new("backup_configs");
const BACKUP_MANIFESTS_TABLE: TableDefinition<&str, &[u8]> =
    TableDefinition::new("backup_manifests");
const FLOOD_COOLDOWNS_TABLE: TableDefinition<i64, i64> =
    TableDefinition::new("channel_flood_cooldowns");

/// Snapshot salvo localmente em `redb` para renderização instantânea (< 5 ms) no cold boot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedDriveSnapshot {
    pub channel_id: i64,
    pub channel_access_hash: i64,
    pub manifest_msg_id: i32,
    pub catalog: CloudCatalog,
}

/// Cache persistente 100% Rust (`redb`) para catálogo offline e miniaturas do Telegram Drive.
pub struct TelegramLocalCache {
    db: Database,
    path: PathBuf,
}

impl TelegramLocalCache {
    pub fn open(path: PathBuf) -> Result<Self, TelegramError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| TelegramError::Io {
                path: parent.to_path_buf(),
                message: e.to_string(),
            })?;
        }
        let db = Database::create(&path)
            .map_err(|e| TelegramError::Cache(format!("falha ao abrir redb: {e}")))?;

        // Garante que as tabelas existam desde a inicialização.
        let write_txn = db
            .begin_write()
            .map_err(|e| TelegramError::Cache(format!("falha begin_write redb: {e}")))?;
        {
            let _ = write_txn
                .open_table(SNAPSHOTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = write_txn
                .open_table(THUMBNAILS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = write_txn
                .open_table(CHECKPOINTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = write_txn
                .open_table(BACKUP_CONFIGS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = write_txn
                .open_table(BACKUP_MANIFESTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = write_txn
                .open_table(FLOOD_COOLDOWNS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;

        Ok(Self { db, path })
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn load_snapshot(
        &self,
        user_id: i64,
    ) -> Result<Option<CachedDriveSnapshot>, TelegramError> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(SNAPSHOTS_TABLE)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let Some(value) = table
            .get(user_id)
            .map_err(|e| TelegramError::Cache(e.to_string()))?
        else {
            return Ok(None);
        };
        let snap = serde_json::from_slice(value.value())
            .map_err(|e| TelegramError::Cache(format!("snapshot local corrompido: {e}")))?;
        Ok(Some(snap))
    }

    pub fn save_snapshot(
        &self,
        user_id: i64,
        snapshot: &CachedDriveSnapshot,
    ) -> Result<(), TelegramError> {
        let json = serde_json::to_vec(snapshot)
            .map_err(|e| TelegramError::Cache(format!("falha serialização snapshot: {e}")))?;
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(SNAPSHOTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            table
                .insert(user_id, json.as_slice())
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn load_thumbnail(
        &self,
        user_id: i64,
        message_id: i32,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        let key = format!("{user_id}:{message_id}");
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(THUMBNAILS_TABLE)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let Some(value) = table
            .get(key.as_str())
            .map_err(|e| TelegramError::Cache(e.to_string()))?
        else {
            return Ok(None);
        };
        Ok(Some(value.value().to_vec()))
    }

    pub fn save_thumbnail(
        &self,
        user_id: i64,
        message_id: i32,
        bytes: &[u8],
    ) -> Result<(), TelegramError> {
        let key = format!("{user_id}:{message_id}");
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(THUMBNAILS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            table
                .insert(key.as_str(), bytes)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn load_checkpoint(
        &self,
        user_id: i64,
        fingerprint: &str,
    ) -> Result<Option<UploadCheckpoint>, TelegramError> {
        let key = format!("{user_id}:{fingerprint}");
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(CHECKPOINTS_TABLE)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let Some(value) = table
            .get(key.as_str())
            .map_err(|e| TelegramError::Cache(e.to_string()))?
        else {
            return Ok(None);
        };
        let cp = serde_json::from_slice(value.value())
            .map_err(|e| TelegramError::Cache(format!("checkpoint corrompido: {e}")))?;
        Ok(Some(cp))
    }

    pub fn save_checkpoint(
        &self,
        user_id: i64,
        checkpoint: &UploadCheckpoint,
    ) -> Result<(), TelegramError> {
        let key = format!("{user_id}:{}", checkpoint.fingerprint);
        let json = serde_json::to_vec(checkpoint)
            .map_err(|e| TelegramError::Cache(format!("falha serialização checkpoint: {e}")))?;
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(CHECKPOINTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            table
                .insert(key.as_str(), json.as_slice())
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn delete_checkpoint(&self, user_id: i64, fingerprint: &str) -> Result<(), TelegramError> {
        let key = format!("{user_id}:{fingerprint}");
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(CHECKPOINTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = table.remove(key.as_str());
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn load_backup_configs(
        &self,
        user_id: i64,
    ) -> Result<Vec<BackupFolderConfig>, TelegramError> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(BACKUP_CONFIGS_TABLE)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let Some(value) = table
            .get(user_id)
            .map_err(|e| TelegramError::Cache(e.to_string()))?
        else {
            return Ok(Vec::new());
        };
        serde_json::from_slice(value.value())
            .map_err(|e| TelegramError::Cache(format!("configurações de backup corrompidas: {e}")))
    }

    pub fn save_backup_configs(
        &self,
        user_id: i64,
        configs: &[BackupFolderConfig],
    ) -> Result<(), TelegramError> {
        let json = serde_json::to_vec(configs)
            .map_err(|e| TelegramError::Cache(format!("falha serialização backup configs: {e}")))?;
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(BACKUP_CONFIGS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            table
                .insert(user_id, json.as_slice())
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn load_backup_manifest(
        &self,
        user_id: i64,
        folder_id: &str,
    ) -> Result<BackupManifest, TelegramError> {
        let key = format!("{user_id}:{folder_id}");
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(BACKUP_MANIFESTS_TABLE)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let Some(value) = table
            .get(key.as_str())
            .map_err(|e| TelegramError::Cache(e.to_string()))?
        else {
            return Ok(BackupManifest::new(folder_id.to_owned()));
        };
        serde_json::from_slice(value.value())
            .map_err(|e| TelegramError::Cache(format!("manifesto de backup corrompido: {e}")))
    }

    pub fn save_backup_manifest(
        &self,
        user_id: i64,
        manifest: &BackupManifest,
    ) -> Result<(), TelegramError> {
        let key = format!("{user_id}:{}", manifest.folder_id);
        let json = serde_json::to_vec(manifest).map_err(|e| {
            TelegramError::Cache(format!("falha serialização manifesto backup: {e}"))
        })?;
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(BACKUP_MANIFESTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            table
                .insert(key.as_str(), json.as_slice())
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn delete_backup_manifest(
        &self,
        user_id: i64,
        folder_id: &str,
    ) -> Result<(), TelegramError> {
        let key = format!("{user_id}:{folder_id}");
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(BACKUP_MANIFESTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = table.remove(key.as_str());
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn load_channel_flood_until_ms(
        &self,
        channel_id: i64,
    ) -> Result<Option<i64>, TelegramError> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(FLOOD_COOLDOWNS_TABLE)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        let value = table
            .get(channel_id)
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(value.map(|v| v.value()))
    }

    pub fn save_channel_flood_until_ms(
        &self,
        channel_id: i64,
        retry_at_ms: i64,
    ) -> Result<(), TelegramError> {
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(FLOOD_COOLDOWNS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            table
                .insert(channel_id, retry_at_ms)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn clear_channel_flood_until(&self, channel_id: i64) -> Result<(), TelegramError> {
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(FLOOD_COOLDOWNS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = table.remove(channel_id);
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }

    pub fn clear_user(&self, user_id: i64) -> Result<(), TelegramError> {
        let prefix = format!("{user_id}:");
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        {
            let mut snaps = write_txn
                .open_table(SNAPSHOTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let _ = snaps.remove(user_id);

            let mut thumbs = write_txn
                .open_table(THUMBNAILS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let keys_to_remove: Vec<String> = thumbs
                .iter()
                .map_err(|e| TelegramError::Cache(e.to_string()))?
                .filter_map(|res| {
                    let (k, _) = res.ok()?;
                    let key_str = k.value();
                    key_str.starts_with(&prefix).then(|| key_str.to_owned())
                })
                .collect();
            for key in keys_to_remove {
                let _ = thumbs.remove(key.as_str());
            }

            let mut cps = write_txn
                .open_table(CHECKPOINTS_TABLE)
                .map_err(|e| TelegramError::Cache(e.to_string()))?;
            let cp_keys: Vec<String> = cps
                .iter()
                .map_err(|e| TelegramError::Cache(e.to_string()))?
                .filter_map(|res| {
                    let (k, _) = res.ok()?;
                    let key_str = k.value();
                    key_str.starts_with(&prefix).then(|| key_str.to_owned())
                })
                .collect();
            for key in cp_keys {
                let _ = cps.remove(key.as_str());
            }
        }
        write_txn
            .commit()
            .map_err(|e| TelegramError::Cache(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redb_cache_roundtrips_snapshot_and_thumbnails() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = TelegramLocalCache::open(dir.path().join("tg.redb")).expect("open");

        let snap = CachedDriveSnapshot {
            channel_id: 999_001,
            channel_access_hash: 123_456_789,
            manifest_msg_id: 42,
            catalog: CloudCatalog::default(),
        };
        cache.save_snapshot(77, &snap).expect("save snap");
        let loaded = cache
            .load_snapshot(77)
            .expect("load")
            .expect("snapshot exists");
        assert_eq!(loaded.channel_id, 999_001);
        assert_eq!(loaded.manifest_msg_id, 42);

        cache
            .save_thumbnail(77, 100, b"jpeg-bytes")
            .expect("save thumb");
        assert_eq!(
            cache.load_thumbnail(77, 100).expect("load thumb"),
            Some(b"jpeg-bytes".to_vec())
        );

        cache.clear_user(77).expect("clear");
        assert!(cache.load_snapshot(77).expect("after clear").is_none());
        assert!(
            cache
                .load_thumbnail(77, 100)
                .expect("thumb cleared")
                .is_none()
        );

        cache
            .save_channel_flood_until_ms(999_001, 1_796_225_000_000)
            .expect("save cooldown");
        assert_eq!(
            cache
                .load_channel_flood_until_ms(999_001)
                .expect("load cooldown"),
            Some(1_796_225_000_000)
        );
        cache
            .clear_channel_flood_until(999_001)
            .expect("clear cooldown");
        assert_eq!(
            cache
                .load_channel_flood_until_ms(999_001)
                .expect("after clear cooldown"),
            None
        );
    }
}
