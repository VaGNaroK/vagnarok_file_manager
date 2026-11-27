use std::path::{Path, PathBuf};

use compact_str::CompactString;
use serde::{Deserialize, Serialize};

/// Nome da pasta sidecar oculta compatível com o padrão TagSpaces.
pub const NOTES_SIDECAR_DIR: &str = ".ts";

/// Modo de persistência para notas e tags anexadas a arquivos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NotesStorageMode {
    /// Salva em arquivo JSON oculto na própria pasta (`.ts/<nome>.json`), portátil com a pasta.
    #[default]
    Sidecar,
    /// Salva apenas no banco local `redb` (não cria pasta oculta `.ts/`).
    LocalDb,
}

/// Cor semântica associada a uma tag de anotação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagColor {
    #[default]
    Blue,
    Green,
    Amber,
    Red,
    Purple,
}

impl TagColor {
    pub const ALL: [Self; 5] = [
        Self::Blue,
        Self::Green,
        Self::Amber,
        Self::Red,
        Self::Purple,
    ];
}

/// Tag individual anexada a um arquivo ou pasta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnotationTag {
    pub title: CompactString,
    #[serde(default)]
    pub color: TagColor,
}

/// Nota/anotação e conjunto de tags anexados a um arquivo ou pasta (estilo TagSpaces).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FileAnnotation {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<AnnotationTag>,
    #[serde(default)]
    pub updated_at: u64,
}

impl FileAnnotation {
    /// Retorna `true` quando não há texto de nota nem tags associadas.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.description.trim().is_empty() && self.tags.is_empty()
    }
}

/// Retorna a pasta sidecar `.ts` dentro do diretório pai informado.
#[must_use]
pub fn sidecar_dir_for_parent(parent: &Path) -> PathBuf {
    parent.join(NOTES_SIDECAR_DIR)
}

/// Retorna o caminho do arquivo JSON sidecar (`.ts/<nome>.json`) para uma entrada.
#[must_use]
pub fn sidecar_path_for_entry(entry_path: &Path) -> Option<PathBuf> {
    let parent = entry_path.parent()?;
    let file_name = entry_path.file_name()?;
    let mut json_name = file_name.to_os_string();
    json_name.push(".json");
    Some(sidecar_dir_for_parent(parent).join(json_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_path_preserves_original_filename_plus_json() {
        let p = Path::new("/tmp/docs/contrato_2026.pdf");
        assert_eq!(
            sidecar_path_for_entry(p),
            Some(PathBuf::from("/tmp/docs/.ts/contrato_2026.pdf.json"))
        );
    }

    #[test]
    fn empty_annotation_is_detected_accurately() {
        let empty = FileAnnotation {
            description: "   \n ".to_owned(),
            tags: Vec::new(),
            updated_at: 0,
        };
        assert!(empty.is_empty());

        let with_tag = FileAnnotation {
            description: String::new(),
            tags: vec![AnnotationTag {
                title: CompactString::new("Importante"),
                color: TagColor::Red,
            }],
            updated_at: 1,
        };
        assert!(!with_tag.is_empty());
    }
}
