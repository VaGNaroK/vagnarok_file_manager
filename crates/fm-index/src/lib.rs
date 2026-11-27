//! Watchers de sistema de arquivos com debounce, filtros rápidos e busca avançada.

pub mod quick_filter;
pub mod search;
pub mod watcher;

pub use quick_filter::{quick_filter_entries, quick_filter_entries_with_notes};
pub use search::{
    AdvancedSearchQuery, ContentMatchSnippet, DEFAULT_MAX_CONTENT_FILE_BYTES, DateFilter,
    FileTypeFilter, QuickJumpDirHit, SearchHit, SizeFilter, advanced_search, deep_search,
    deep_search_with_hidden, fuzzy_rank_entries, fuzzy_rank_indices, quick_jump_dirs,
};
pub use watcher::{WatchEvent, WatchEventKind, start_directory_watcher};
