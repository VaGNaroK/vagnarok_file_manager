use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use directories::ProjectDirs;
use fm_core::{FileAnnotation, NotesStorageMode, sidecar_dir_for_parent, sidecar_path_for_entry};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

use crate::open_shared::open_shared_read;

const NOTES_TABLE: TableDefinition<&str, &str> = TableDefinition::new("file_annotations_v1");

/// Armazenamento híbrido (sidecar `.ts/` portátil + banco local `redb`) para notas e tags.
#[derive(Debug)]
pub struct NotesStore {
    db: Option<Arc<Database>>,
}

impl NotesStore {
    /// Abre o banco local padrão para notas no diretório de dados do usuário.
    pub fn open_default() -> Self {
        let db = ProjectDirs::from("dev", "vagnarok", "vagnarok-file-manager")
            .and_then(|dirs| {
                let dir = dirs.data_local_dir();
                std::fs::create_dir_all(dir).ok()?;
                let path = dir.join("notes_v1.redb");
                Database::create(&path).ok()
            })
            .map(Arc::new);
        Self { db }
    }

    /// Abre o banco `redb` em um caminho específico (útil para testes).
    pub fn open_at(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let db = Database::create(db_path).map_err(|e| e.to_string())?;
        Ok(Self {
            db: Some(Arc::new(db)),
        })
    }

    /// Carrega em lote todas as anotações de um diretório (`dir`) para os `entry_paths` informados.
    pub fn load_directory_notes(
        &self,
        dir: &Path,
        entry_paths: &[PathBuf],
        mode: NotesStorageMode,
    ) -> HashMap<PathBuf, FileAnnotation> {
        let mut map = HashMap::new();
        if fm_core::is_inside_vault_path(dir) {
            return map;
        }

        if mode == NotesStorageMode::Sidecar {
            let sidecar_dir = sidecar_dir_for_parent(dir);
            if let Ok(entries) = std::fs::read_dir(&sidecar_dir) {
                for entry_res in entries {
                    let Ok(entry) = entry_res else {
                        continue;
                    };
                    let sc_path = entry.path();
                    let Some(sc_name) = sc_path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    let Some(target_name) = sc_name.strip_suffix(".json") else {
                        continue;
                    };
                    if let Some(note) = read_sidecar_file(&sc_path)
                        && !note.is_empty()
                    {
                        map.insert(dir.join(target_name), note);
                    }
                }
            }
        }

        // Mescla entradas do banco local `redb` (usado em modo LocalDb ou fallback somente-leitura).
        if let Some(db) = &self.db
            && let Ok(tx) = db.begin_read()
            && let Ok(table) = tx.open_table(NOTES_TABLE)
        {
            for path in entry_paths {
                if map.contains_key(path) {
                    continue;
                }
                let key = path.to_string_lossy();
                if let Ok(Some(guard)) = table.get(key.as_ref())
                    && let Ok(note) = serde_json::from_str::<FileAnnotation>(guard.value())
                    && !note.is_empty()
                {
                    map.insert(path.clone(), note);
                }
            }
        }

        map
    }

    /// Salva (ou remove, se vazia) uma anotação respeitando o modo configurado.
    pub fn save_annotation(
        &self,
        entry_path: &Path,
        annotation: &FileAnnotation,
        mode: NotesStorageMode,
    ) -> Result<NotesStorageMode, String> {
        if fm_core::is_inside_vault_path(entry_path) {
            return Err("anotações externas em disco são bloqueadas dentro de cofres".to_owned());
        }
        if annotation.is_empty() {
            if let Some(sc) = sidecar_path_for_entry(entry_path) {
                let _ = std::fs::remove_file(&sc);
                if let Some(sc_dir) = sc.parent() {
                    let _ = std::fs::remove_dir(sc_dir);
                }
            }
            self.delete_from_db(entry_path);
            return Ok(mode);
        }

        if mode == NotesStorageMode::Sidecar
            && let Some(sc) = sidecar_path_for_entry(entry_path)
        {
            if write_sidecar_atomic(&sc, annotation).is_ok() {
                self.delete_from_db(entry_path);
                return Ok(NotesStorageMode::Sidecar);
            }
            // Fallback transparente para `redb` se a pasta for somente-leitura.
            self.write_to_db(entry_path, annotation)?;
            return Ok(NotesStorageMode::LocalDb);
        }

        self.write_to_db(entry_path, annotation)?;
        Ok(NotesStorageMode::LocalDb)
    }

    /// Sincroniza a nota/tags quando um arquivo ou pasta é renomeado ou movido.
    pub fn relocate_annotation(&self, old_path: &Path, new_path: &Path) {
        if let (Some(old_sc), Some(new_sc)) = (
            sidecar_path_for_entry(old_path),
            sidecar_path_for_entry(new_path),
        ) && old_sc.is_file()
        {
            if let Some(new_dir) = new_sc.parent() {
                let _ = ensure_hidden_sidecar_dir(new_dir);
            }
            if std::fs::rename(&old_sc, &new_sc).is_err()
                && let Some(note) = read_sidecar_file(&old_sc)
                && write_sidecar_atomic(&new_sc, &note).is_ok()
            {
                let _ = std::fs::remove_file(&old_sc);
            }
            if let Some(old_dir) = old_sc.parent() {
                let _ = std::fs::remove_dir(old_dir);
            }
        }

        if let Some(db) = &self.db
            && let Ok(tx) = db.begin_write()
        {
            {
                if let Ok(mut table) = tx.open_table(NOTES_TABLE) {
                    let old_key = old_path.to_string_lossy().into_owned();
                    let new_key = new_path.to_string_lossy().into_owned();
                    let existing = table
                        .get(old_key.as_str())
                        .ok()
                        .flatten()
                        .map(|g| g.value().to_owned());
                    if let Some(json) = existing {
                        let _ = table.remove(old_key.as_str());
                        let _ = table.insert(new_key.as_str(), json.as_str());
                    }
                }
            }
            let _ = tx.commit();
        }
    }

    fn write_to_db(&self, entry_path: &Path, annotation: &FileAnnotation) -> Result<(), String> {
        let Some(db) = &self.db else {
            return Err("banco local de notas indisponível".to_owned());
        };
        let json = serde_json::to_string(annotation).map_err(|e| e.to_string())?;
        let key = entry_path.to_string_lossy();
        let tx = db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = tx.open_table(NOTES_TABLE).map_err(|e| e.to_string())?;
            table
                .insert(key.as_ref(), json.as_str())
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    fn delete_from_db(&self, entry_path: &Path) {
        let Some(db) = &self.db else {
            return;
        };
        let key = entry_path.to_string_lossy();
        if let Ok(tx) = db.begin_write() {
            if let Ok(mut table) = tx.open_table(NOTES_TABLE) {
                let _ = table.remove(key.as_ref());
            }
            let _ = tx.commit();
        }
    }
}

fn read_sidecar_file(path: &Path) -> Option<FileAnnotation> {
    let mut file = open_shared_read(path).ok()?;
    let mut raw = String::new();
    file.read_to_string(&mut raw).ok()?;
    serde_json::from_str::<FileAnnotation>(&raw).ok()
}

fn ensure_hidden_sidecar_dir(dir: &Path) -> std::io::Result<()> {
    let created = !dir.exists();
    std::fs::create_dir_all(dir)?;
    #[cfg(target_os = "windows")]
    if created {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
        };
        use windows::core::PCWSTR;

        let wide: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let attrs = GetFileAttributesW(PCWSTR(wide.as_ptr()));
            if attrs != INVALID_FILE_ATTRIBUTES {
                let _ = SetFileAttributesW(
                    PCWSTR(wide.as_ptr()),
                    windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(
                        attrs | FILE_ATTRIBUTE_HIDDEN.0,
                    ),
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = created;
    Ok(())
}

fn write_sidecar_atomic(sidecar_path: &Path, annotation: &FileAnnotation) -> Result<(), String> {
    let Some(dir) = sidecar_path.parent() else {
        return Err("caminho de sidecar inválido".to_owned());
    };
    ensure_hidden_sidecar_dir(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(annotation).map_err(|e| e.to_string())?;
    let tmp = sidecar_path.with_extension("json.tmp");
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    if let Err(err) = std::fs::rename(&tmp, sidecar_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use compact_str::CompactString;
    use fm_core::{AnnotationTag, TagColor};

    #[test]
    fn sidecar_and_local_db_roundtrip_and_relocate() {
        let dir = std::env::temp_dir().join(format!("fm_notes_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file_a = dir.join("contrato.pdf");
        let file_b = dir.join("contrato_v2.pdf");
        std::fs::write(&file_a, b"pdf").expect("write");

        let store = NotesStore::open_at(&dir.join("db/notes.redb")).expect("store");
        let note = FileAnnotation {
            description: "Revisado pelo jurídico".to_owned(),
            tags: vec![AnnotationTag {
                title: CompactString::new("Importante"),
                color: TagColor::Red,
            }],
            updated_at: 123,
        };

        let used_mode = store
            .save_annotation(&file_a, &note, NotesStorageMode::Sidecar)
            .expect("save sidecar");
        assert_eq!(used_mode, NotesStorageMode::Sidecar);

        let loaded = store.load_directory_notes(
            &dir,
            std::slice::from_ref(&file_a),
            NotesStorageMode::Sidecar,
        );
        assert_eq!(loaded.get(&file_a), Some(&note));

        // Renomeia e verifica relocação automática
        std::fs::rename(&file_a, &file_b).expect("rename");
        store.relocate_annotation(&file_a, &file_b);
        let loaded_after = store.load_directory_notes(
            &dir,
            std::slice::from_ref(&file_b),
            NotesStorageMode::Sidecar,
        );
        assert_eq!(loaded_after.get(&file_b), Some(&note));

        // Limpar nota remove arquivo sidecar e pasta .ts vazia
        store
            .save_annotation(
                &file_b,
                &FileAnnotation::default(),
                NotesStorageMode::Sidecar,
            )
            .expect("clear");
        assert!(!sidecar_dir_for_parent(&dir).exists());

        // Testa modo LocalDb
        let used_db = store
            .save_annotation(&file_b, &note, NotesStorageMode::LocalDb)
            .expect("save db");
        assert_eq!(used_db, NotesStorageMode::LocalDb);
        let loaded_db = store.load_directory_notes(
            &dir,
            std::slice::from_ref(&file_b),
            NotesStorageMode::LocalDb,
        );
        assert_eq!(loaded_db.get(&file_b), Some(&note));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
