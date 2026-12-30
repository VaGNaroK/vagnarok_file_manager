use std::fmt::Write as _;
use std::sync::OnceLock;
use std::time::SystemTime;

use compact_str::CompactString;
use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

use crate::domain::{
    EntryKind, FileEntry, LocalTimestampKind, LocaleFormatSpec, format_grouped_u64,
    local_timestamp_kind,
};
use crate::state::Language;

const FTL_EN_US: &str = include_str!("../locales/en-US.ftl");
const FTL_PT_BR: &str = include_str!("../locales/pt-BR.ftl");
const FTL_ES_ES: &str = include_str!("../locales/es-ES.ftl");
const FTL_FR_FR: &str = include_str!("../locales/fr-FR.ftl");
const FTL_DE_DE: &str = include_str!("../locales/de-DE.ftl");
const FTL_IT_IT: &str = include_str!("../locales/it-IT.ftl");

struct StringsInner {
    language: Language,
    format: LocaleFormatSpec,
    bundle: FluentBundle<FluentResource>,
}

static CACHE_EN_US: OnceLock<Strings> = OnceLock::new();
static CACHE_PT_BR: OnceLock<Strings> = OnceLock::new();
static CACHE_ES_ES: OnceLock<Strings> = OnceLock::new();
static CACHE_FR_FR: OnceLock<Strings> = OnceLock::new();
static CACHE_DE_DE: OnceLock<Strings> = OnceLock::new();
static CACHE_IT_IT: OnceLock<Strings> = OnceLock::new();

/// Catálogo localizado de textos da interface backed por Project Fluent (`include_str!`).
///
/// Mantido como handle `Copy` apoiado em caches `OnceLock` estáticos por idioma
/// para zero alocações e zero I/O de disco na thread de UI.
#[derive(Clone, Copy)]
pub struct Strings {
    inner: &'static StringsInner,
    pub quick_access: &'static str,
    pub drives: &'static str,
    pub tags_and_system: &'static str,
    pub documents: &'static str,
    pub home: &'static str,
    pub desktop: &'static str,
    pub downloads: &'static str,
    pub pictures: &'static str,
    pub code_dev: &'static str,
    pub starred: &'static str,
    pub trash: &'static str,
    pub preferences: &'static str,
    pub search_placeholder: &'static str,
    pub no_active_tab: &'static str,
    pub follow_system: &'static str,
    pub new_item: &'static str,
    pub sort: &'static str,
    pub hidden: &'static str,
    pub folders: &'static str,
    pub files: &'static str,
    pub total_size: &'static str,
    pub inspector_title: &'static str,
    pub inspector_empty: &'static str,
    pub permissions: &'static str,
    pub modified: &'static str,
    pub checksum: &'static str,
    pub mime_type: &'static str,
    pub selected_none: &'static str,
    pub quicklook_hint: &'static str,
    pub quicklook_title: &'static str,
    pub pdf_page_label: &'static str,
    pub pdf_prev_page: &'static str,
    pub pdf_next_page: &'static str,
    pub pdf_loading_page: &'static str,
    pub pdf_password_protected: &'static str,
    pub pdf_too_large: &'static str,
    pub pdf_invalid_error: &'static str,
    pub pdf_open_external: &'static str,
    pub close: &'static str,
    pub col_name: &'static str,
    pub col_size: &'static str,
    pub col_type: &'static str,
    pub col_perms: &'static str,
    pub col_modified: &'static str,
    pub free_of: &'static str,
    pub loading: &'static str,
    pub empty_dir: &'static str,
    pub go_back: &'static str,
    pub retry: &'static str,
    pub root_fs: &'static str,
    pub dir_badge: &'static str,
    pub file_badge: &'static str,
    pub binary_preview_hint: &'static str,
    pub deep_search: &'static str,
    pub deep_search_title: &'static str,
    pub deep_search_empty: &'static str,
    pub search_name_label: &'static str,
    pub search_containing_label: &'static str,
    pub search_containing_placeholder: &'static str,
    pub search_size_label: &'static str,
    pub search_date_label: &'static str,
    pub search_type_label: &'static str,
    pub search_hidden_label: &'static str,
    pub search_streaming_hint: &'static str,
    pub search_any: &'static str,
    pub search_today: &'static str,
    pub search_last_7d: &'static str,
    pub search_last_30d: &'static str,
    pub search_type_code: &'static str,
    pub search_type_docs: &'static str,
    pub search_type_images: &'static str,
    pub search_type_audio: &'static str,
    pub search_type_video: &'static str,
    pub search_type_archives: &'static str,
    pub cmd_palette_title: &'static str,
    pub cmd_palette_placeholder: &'static str,
    pub cmd_palette_empty: &'static str,
    pub cmd_palette_hint: &'static str,
    pub cmd_cat_nav: &'static str,
    pub cmd_cat_search: &'static str,
    pub cmd_cat_files: &'static str,
    pub cmd_cat_view: &'static str,
    pub cmd_cat_tools: &'static str,
    pub cmd_focus_quick_filter: &'static str,
    pub cmd_search_containing: &'static str,
    pub cmd_clear_filters: &'static str,
    pub cmd_check_updates: &'static str,
    pub cmd_toggle_theme: &'static str,
    pub cmd_view_grid: &'static str,
    pub cmd_view_list: &'static str,
    pub quick_jump_title: &'static str,
    pub quick_jump_placeholder: &'static str,
    pub quick_jump_empty: &'static str,
    pub quick_jump_hint: &'static str,
    pub quick_jump_src_current: &'static str,
    pub quick_jump_src_favorite: &'static str,
    pub quick_jump_src_recent: &'static str,
    pub quick_jump_src_subfolder: &'static str,
    pub quick_jump_new_tab: &'static str,
    pub notes_section_title: &'static str,
    pub notes_placeholder: &'static str,
    pub notes_add_tag_placeholder: &'static str,
    pub notes_saved: &'static str,
    pub notes_saving: &'static str,
    pub notes_edit_action: &'static str,
    pub notes_storage_sidecar: &'static str,
    pub notes_storage_localdb: &'static str,
    pub vault_locked_label: &'static str,
    pub vault_unlocked_label: &'static str,
    pub vault_lock_now: &'static str,
    pub vault_unlock_btn: &'static str,
    pub vault_unlock_hint: &'static str,
    pub vault_password_placeholder: &'static str,
    pub vault_invalid_password: &'static str,
    pub vault_new_action: &'static str,
    pub vault_encrypt_folder_action: &'static str,
    pub vault_new_title: &'static str,
    pub vault_name_label: &'static str,
    pub vault_confirm_password: &'static str,
    pub vault_password_mismatch: &'static str,
    pub vault_autolock_label: &'static str,
    pub vault_autolock_5m: &'static str,
    pub vault_autolock_15m: &'static str,
    pub vault_autolock_close: &'static str,
    pub vault_create_btn: &'static str,
    pub vault_lock_all_action: &'static str,
    pub vault_metadata_hidden: &'static str,
    pub vault_props_locked_notice: &'static str,
    pub vault_ram_session_note: &'static str,
    pub tg_drive_title: &'static str,
    pub tg_cloud_section: &'static str,
    pub p2p_title: &'static str,
    pub p2p_ctx_send: &'static str,
    pub p2p_tab_lan: &'static str,
    pub p2p_tab_code: &'static str,
    pub p2p_tab_session: &'static str,
    pub p2p_tab_history: &'static str,
    pub p2p_lan_visible: &'static str,
    pub p2p_lan_no_peers: &'static str,
    pub p2p_send_code_title: &'static str,
    pub p2p_receive_code_title: &'static str,
    pub p2p_generate_code: &'static str,
    pub p2p_copy_code: &'static str,
    pub p2p_connect_code: &'static str,
    pub p2p_accept_receive: &'static str,
    pub p2p_decline: &'static str,
    pub p2p_disconnect: &'static str,
    pub p2p_show_in_folder: &'static str,
    pub p2p_footer_return: &'static str,
    pub tg_new_btn: &'static str,
    pub tg_my_drive: &'static str,
    pub tg_recent: &'static str,
    pub tg_starred: &'static str,
    pub tg_archived: &'static str,
    pub tg_trash: &'static str,
    pub tg_backups: &'static str,
    pub tg_storage_label: &'static str,
    pub tg_storage_sub: &'static str,
    pub tg_used_of_unlimited: &'static str,
    pub tg_search_placeholder: &'static str,
    pub tg_filter_all: &'static str,
    pub tg_filter_docs: &'static str,
    pub tg_filter_images: &'static str,
    pub tg_filter_videos: &'static str,
    pub tg_filter_audio: &'static str,
    pub tg_filter_any_time: &'static str,
    pub tg_filter_any_size: &'static str,
    pub tg_upload_file: &'static str,
    pub tg_new_folder: &'static str,
    pub tg_download: &'static str,
    pub tg_open: &'static str,
    pub tg_star: &'static str,
    pub tg_unstar: &'static str,
    pub tg_archive: &'static str,
    pub tg_unarchive: &'static str,
    pub tg_restore: &'static str,
    pub tg_empty_trash: &'static str,
    pub tg_setup_title: &'static str,
    pub tg_setup_subtitle: &'static str,
    pub tg_open_my_telegram: &'static str,
    pub tg_save_credentials: &'static str,
    pub tg_change_credentials: &'static str,
    pub tg_login_title: &'static str,
    pub tg_login_qr_tab: &'static str,
    pub tg_login_phone_tab: &'static str,
    pub tg_login_qr_hint: &'static str,
    pub tg_login_phone_placeholder: &'static str,
    pub tg_login_send_code: &'static str,
    pub tg_login_code_placeholder: &'static str,
    pub tg_login_verify: &'static str,
    pub tg_login_2fa_placeholder: &'static str,
    pub tg_sign_out: &'static str,
    pub tg_refresh: &'static str,
    pub tg_empty_state: &'static str,
    pub tg_backups_soon: &'static str,
    pub searching: &'static str,
    pub computing_hash: &'static str,
    pub new_folder: &'static str,
    pub new_file: &'static str,
    pub rename: &'static str,
    pub copy: &'static str,
    pub cut: &'static str,
    pub paste: &'static str,
    pub move_to_trash: &'static str,
    pub delete_permanent: &'static str,
    pub confirm: &'static str,
    pub cancel: &'static str,
    pub create: &'static str,
    pub name_label: &'static str,
    pub invalid_name: &'static str,
    pub confirm_trash_msg: &'static str,
    pub confirm_delete_msg: &'static str,
    pub vault_confirm_delete_msg: &'static str,
    pub clipboard_copy_tag: &'static str,
    pub clipboard_cut_tag: &'static str,
    pub transferring: &'static str,
    pub syncing_device: &'static str,
    pub device_synced_safe: &'static str,
    pub prefs_title: &'static str,
    pub theme_label: &'static str,
    pub lang_label: &'static str,
    pub hero_card_label: &'static str,
    pub decorations_label: &'static str,
    pub default_view_label: &'static str,
    pub view_grid: &'static str,
    pub view_list: &'static str,
    pub window_bar_native: &'static str,
    pub window_bar_csd: &'static str,
    pub pin_favorite: &'static str,
    pub unpin_favorite: &'static str,
    pub remove_favorite: &'static str,
    pub empty_subdir: &'static str,
    pub open_terminal: &'static str,
    pub git_status_label: &'static str,
    pub conflict_title: &'static str,
    pub conflict_msg: &'static str,
    pub conflict_rename: &'static str,
    pub conflict_overwrite: &'static str,
    pub conflict_skip: &'static str,
    pub created: &'static str,
    pub open_item: &'static str,
    pub open_in_new_tab: &'static str,
    pub copy_path: &'static str,
    pub select_all: &'static str,
    pub path_copied: &'static str,
    pub properties: &'static str,
    pub filter_all: &'static str,
    pub filter_ext: &'static str,
    pub directories_only: &'static str,
    pub archive_readonly: &'static str,
    pub grid_group_label: &'static str,
    pub dirs_first_label: &'static str,
    pub recursive_size_label: &'static str,
    pub empty_trash: &'static str,
    pub restore_item: &'static str,
    pub confirm_empty_trash_msg: &'static str,
    pub trash_emptied: &'static str,
    pub trash_restored: &'static str,
    pub location_label: &'static str,
    pub copy_sha256: &'static str,
    pub hash_copied: &'static str,
    pub properties_header_prefix: &'static str,
    pub prop_tab_general: &'static str,
    pub prop_tab_security: &'static str,
    pub prop_tab_history: &'static str,
    pub prop_tab_metadata: &'static str,
    pub prop_tab_permissions: &'static str,
    pub prop_kind_label: &'static str,
    pub prop_system_mime_label: &'static str,
    pub prop_accessed_label: &'static str,
    pub prop_quick_props: &'static str,
    pub prop_readonly: &'static str,
    pub prop_hidden: &'static str,
    pub prop_advanced_settings: &'static str,
    pub prop_confirm: &'static str,
    pub prop_apply: &'static str,
    pub prop_open_default: &'static str,
    pub prop_owner: &'static str,
    pub prop_group: &'static str,
    pub prop_others: &'static str,
    pub prop_octal_mode: &'static str,
    pub prop_symlink_target: &'static str,
    pub prop_archive_notice: &'static str,
    pub prop_applied_notice: &'static str,
    pub prop_pending_changes: &'static str,
    pub prop_calculating: &'static str,
    pub prop_sha_na_folders: &'static str,
    pub prop_sha_computing: &'static str,
    pub yes_label: &'static str,
    pub no_label: &'static str,
    pub ext_label: &'static str,
    pub perm_read: &'static str,
    pub perm_write: &'static str,
    pub perm_execute: &'static str,
    pub prefs_tab_general: &'static str,
    pub about_tab: &'static str,
    pub about_subtitle: &'static str,
    pub about_version_label: &'static str,
    pub about_developer_label: &'static str,
    pub about_developer_value: &'static str,
    pub about_contact_label: &'static str,
    pub about_stage_label: &'static str,
    pub about_stage_alpha: &'static str,
    pub about_stage_beta: &'static str,
    pub about_stage_stable: &'static str,
    pub about_license_label: &'static str,
    pub about_stack_label: &'static str,
    pub about_copy_info: &'static str,
    pub about_info_copied: &'static str,
    pub prop_contents_label: &'static str,
    pub prop_free_space_label: &'static str,
    pub tip_new_tab: &'static str,
    pub tip_close_tab: &'static str,
    pub tip_language: &'static str,
    pub tip_theme: &'static str,
    pub tip_back: &'static str,
    pub tip_forward: &'static str,
    pub tip_up: &'static str,
    pub tip_home: &'static str,
    pub tip_edit_path: &'static str,
    pub tip_deep_search: &'static str,
    pub tip_view_grid: &'static str,
    pub tip_view_list: &'static str,
    pub tip_new_item: &'static str,
    pub tip_group_folders: &'static str,
    pub tip_zoom_out: &'static str,
    pub tip_zoom_reset: &'static str,
    pub tip_zoom_in: &'static str,
    pub tip_sort: &'static str,
    pub tip_sort_dir: &'static str,
    pub tip_filter: &'static str,
    pub tip_hidden: &'static str,
    pub tip_terminal: &'static str,
    pub tip_favorite: &'static str,
    pub tip_inspector: &'static str,
    pub tip_preferences: &'static str,
    pub tip_toggle_sidebar: &'static str,
    pub music: &'static str,
    pub videos: &'static str,
    pub public_dir: &'static str,
    pub templates: &'static str,
    pub filesystem_root: &'static str,
    pub mount_drive: &'static str,
    pub unmount_drive: &'static str,
    pub unmounted_label: &'static str,
    pub refresh_drives: &'static str,
    pub tip_expand_home: &'static str,
    pub open_as_root: &'static str,
    pub set_as_wallpaper: &'static str,
    pub wallpaper_applied: &'static str,
    pub root_mode_badge: &'static str,
    pub grid_center_label: &'static str,
    pub grid_align_left: &'static str,
    pub grid_align_center: &'static str,
    pub tip_grid_alignment: &'static str,
    pub tip_system_icons: &'static str,
    pub perm_allow_exec: &'static str,
    pub open_with: &'static str,
    pub prop_tab_open_with: &'static str,
    pub open_with_prompt: &'static str,
    pub open_with_default_app: &'static str,
    pub open_with_recommended_apps: &'static str,
    pub open_with_other_apps: &'static str,
    pub open_with_custom_hint: &'static str,
    pub open_with_custom_placeholder: &'static str,
    pub open_with_add_to_list: &'static str,
    pub open_with_set_default: &'static str,
    pub open_with_reset_default: &'static str,
    pub open_with_open_once: &'static str,
    pub open_with_loading: &'static str,
    pub open_with_empty: &'static str,
    pub open_with_saved: &'static str,
    pub open_with_reset_done: &'static str,
    pub open_with_pick_exec: &'static str,
    pub br_title: &'static str,
    pub br_menu_item: &'static str,
    pub br_clear_rules: &'static str,
    pub br_rules_header: &'static str,
    pub br_preview_header: &'static str,
    pub br_col_status: &'static str,
    pub br_col_original: &'static str,
    pub br_col_new: &'static str,
    pub br_unchanged: &'static str,
    pub br_skipped_folder: &'static str,
    pub br_conflict_internal: &'static str,
    pub br_conflict_external: &'static str,
    pub br_invalid_name: &'static str,
    pub br_replace_title: &'static str,
    pub br_find_label: &'static str,
    pub br_replace_label: &'static str,
    pub br_where_label: &'static str,
    pub br_scope_anywhere: &'static str,
    pub br_scope_start_name: &'static str,
    pub br_scope_end_name: &'static str,
    pub br_scope_word_start: &'static str,
    pub br_scope_word_end: &'static str,
    pub br_scope_whole_word: &'static str,
    pub br_match_case: &'static str,
    pub br_first_only: &'static str,
    pub br_advanced_regex: &'static str,
    pub br_use_regex: &'static str,
    pub br_remove_title: &'static str,
    pub br_remove_first: &'static str,
    pub br_remove_last: &'static str,
    pub br_remove_text_label: &'static str,
    pub br_remove_digits: &'static str,
    pub br_remove_symbols: &'static str,
    pub br_collapse_spaces: &'static str,
    pub br_insert_title: &'static str,
    pub br_insert_text_label: &'static str,
    pub br_insert_pos_label: &'static str,
    pub br_insert_start: &'static str,
    pub br_insert_end: &'static str,
    pub br_insert_offset_start: &'static str,
    pub br_insert_offset_end: &'static str,
    pub br_case_title: &'static str,
    pub br_case_keep: &'static str,
    pub br_case_upper: &'static str,
    pub br_case_lower: &'static str,
    pub br_case_title_words: &'static str,
    pub br_case_sentence: &'static str,
    pub br_number_title: &'static str,
    pub br_number_append: &'static str,
    pub br_number_prepend: &'static str,
    pub br_number_replace: &'static str,
    pub br_number_start: &'static str,
    pub br_number_step: &'static str,
    pub br_number_digits: &'static str,
    pub br_number_sep: &'static str,
    pub br_sort_label: &'static str,
    pub br_sort_selection: &'static str,
    pub br_sort_name_asc: &'static str,
    pub br_sort_name_desc: &'static str,
    pub br_sort_date_desc: &'static str,
    pub br_sort_date_asc: &'static str,
    pub br_sort_size_asc: &'static str,
    pub br_sort_size_desc: &'static str,
    pub br_media_title: &'static str,
    pub br_media_exif_ymd: &'static str,
    pub br_media_exif_datetime: &'static str,
    pub br_media_exif_camera: &'static str,
    pub br_media_id3_track: &'static str,
    pub br_media_id3_artist: &'static str,
    pub br_media_id3_album: &'static str,
    pub br_media_id3_title: &'static str,
    pub br_media_id3_year: &'static str,
    pub br_media_loading: &'static str,
    pub br_ext_title: &'static str,
    pub br_ext_keep: &'static str,
    pub br_ext_lower: &'static str,
    pub br_ext_upper: &'static str,
    pub br_ext_replace: &'static str,
    pub br_ext_remove: &'static str,
    pub br_include_folders: &'static str,
    pub br_apply: &'static str,
    pub br_applying: &'static str,
    pub br_undo_last: &'static str,
    pub br_readonly_error: &'static str,
    pub arch_extract_here: &'static str,
    pub arch_extract_subdir: &'static str,
    pub arch_compress_as: &'static str,
    pub arch_add_7z: &'static str,
    pub arch_modal_title: &'static str,
    pub arch_output_name: &'static str,
    pub arch_destination: &'static str,
    pub arch_format_label: &'static str,
    pub arch_level_label: &'static str,
    pub arch_format_7z: &'static str,
    pub arch_format_zip: &'static str,
    pub arch_format_tar: &'static str,
    pub arch_format_targz: &'static str,
    pub arch_format_tarxz: &'static str,
    pub arch_format_tarbz2: &'static str,
    pub arch_level_store: &'static str,
    pub arch_level_min: &'static str,
    pub arch_level_normal: &'static str,
    pub arch_level_max: &'static str,
    pub arch_tar_store_hint: &'static str,
    pub arch_conflict_label: &'static str,
    pub arch_conflict_rename: &'static str,
    pub arch_conflict_overwrite: &'static str,
    pub arch_conflict_skip: &'static str,
    pub arch_split_label: &'static str,
    pub arch_split_none: &'static str,
    pub arch_split_custom: &'static str,
    pub arch_split_placeholder: &'static str,
    pub arch_split_invalid: &'static str,
    pub arch_split_hint: &'static str,
    pub arch_start_compress: &'static str,
    pub arch_minimize: &'static str,
    pub arch_restore: &'static str,
    pub arch_compressing: &'static str,
    pub arch_extracting: &'static str,
    pub arch_done_compress: &'static str,
    pub arch_done_extract: &'static str,
    pub arch_cancelled: &'static str,
    pub arch_password_title: &'static str,
    pub arch_password_hint: &'static str,
    pub arch_password_placeholder: &'static str,
    pub arch_password_wrong: &'static str,
    pub arch_password_submit: &'static str,
    pub arch_password_toggle: &'static str,
    pub dup_menu_action: &'static str,
    pub dup_modal_title: &'static str,
    pub dup_readonly_error: &'static str,
    pub dup_confirm_level_label: &'static str,
    pub dup_level_quick: &'static str,
    pub dup_level_standard: &'static str,
    pub dup_level_sha256: &'static str,
    pub dup_level_byte: &'static str,
    pub dup_min_size_label: &'static str,
    pub dup_min_size_any: &'static str,
    pub dup_min_size_1kb: &'static str,
    pub dup_min_size_1mb: &'static str,
    pub dup_min_size_10mb: &'static str,
    pub dup_start_scan: &'static str,
    pub dup_rescan: &'static str,
    pub dup_stop_scan: &'static str,
    pub dup_opt_subfolders: &'static str,
    pub dup_opt_hidden: &'static str,
    pub dup_opt_ignore_empty: &'static str,
    pub dup_opt_ignore_hardlinks: &'static str,
    pub dup_quick_warning: &'static str,
    pub dup_quick_select_label: &'static str,
    pub dup_keep_oldest: &'static str,
    pub dup_keep_newest: &'static str,
    pub dup_keep_shortest: &'static str,
    pub dup_clear_selection: &'static str,
    pub dup_badge_oldest: &'static str,
    pub dup_badge_hardlink: &'static str,
    pub dup_verify_partial: &'static str,
    pub dup_verify_md5: &'static str,
    pub dup_verify_sha256: &'static str,
    pub dup_verify_byte: &'static str,
    pub dup_stage_walking: &'static str,
    pub dup_stage_partial: &'static str,
    pub dup_stage_full: &'static str,
    pub dup_stage_sha256: &'static str,
    pub dup_stage_byte: &'static str,
    pub dup_all_selected_warning: &'static str,
    pub dup_delete_permanent: &'static str,
    pub dup_move_to_trash: &'static str,
    pub dup_confirm_perm_delete: &'static str,
    pub dup_empty_idle: &'static str,
    pub dup_empty_none: &'static str,
    pub dup_group_prefix: &'static str,
    pub dup_copies_word: &'static str,
    pub dup_each_word: &'static str,
    pub dup_selected_word: &'static str,
    pub dup_groups_found: &'static str,
    pub dup_reclaimable: &'static str,
    pub dup_footer_prefix: &'static str,
    pub dup_cancelled: &'static str,
    pub dup_stale_skipped: &'static str,
    pub dup_last_copy_protected: &'static str,
    pub dup_delete_done: &'static str,
    pub ctx_send_to: &'static str,
    pub ctx_shortcut_desktop: &'static str,
    pub ctx_shortcut_here_unix: &'static str,
    pub ctx_shortcut_here_win: &'static str,
    pub shortcut_desktop_missing: &'static str,
    pub filter_ext_placeholder: &'static str,
    pub undo_action: &'static str,
    pub undo_trash_action: &'static str,
    pub moved_to_trash_undo_hint: &'static str,
    pub undo_nothing_in_trash: &'static str,
    pub undo_rename_done: &'static str,
    pub mount_disk_image: &'static str,
    pub unmount_disk_image: &'static str,
    pub eject_safely: &'static str,
    pub image_mounted: &'static str,
    pub drive_ejected: &'static str,
    pub drive_free_label: &'static str,
    pub drive_click_to_mount: &'static str,
    pub tip_split_view: &'static str,
    pub close_split_pane: &'static str,
    pub drag_move_prefix: &'static str,
    pub drag_copy_prefix: &'static str,
    pub drag_extract_prefix: &'static str,
    pub drag_ctrl_copy_hint: &'static str,
    pub update_available_banner: &'static str,
    pub update_download_btn: &'static str,
    pub update_ignore_btn: &'static str,
    pub update_check_btn: &'static str,
    pub update_checking: &'static str,
    pub update_up_to_date: &'static str,
    pub update_check_failed: &'static str,
    pub update_auto_check_label: &'static str,
    pub update_open_releases: &'static str,
    pub tip_update_available: &'static str,
    pub recent_files: &'static str,
    pub prefs_recent_files_label: &'static str,
    pub clear_recent_files: &'static str,
    pub remove_from_recent: &'static str,
    pub open_file_location: &'static str,
    pub open_target_location: &'static str,
    pub prefs_startup_location_label: &'static str,
    pub startup_home: &'static str,
    pub startup_last_visited: &'static str,
    pub startup_restore_session: &'static str,
    pub ntfs_object_name: &'static str,
    pub ntfs_principals_label: &'static str,
    pub ntfs_edit_hint: &'static str,
    pub ntfs_edit_active_hint: &'static str,
    pub ntfs_edit_btn: &'static str,
    pub ntfs_done_edit_btn: &'static str,
    pub ntfs_add_btn: &'static str,
    pub ntfs_remove_btn: &'static str,
    pub ntfs_permissions_for: &'static str,
    pub ntfs_allow_col: &'static str,
    pub ntfs_deny_col: &'static str,
    pub ntfs_full_control: &'static str,
    pub ntfs_list_folder: &'static str,
    pub ntfs_delete_modify: &'static str,
    pub ntfs_inherited_badge: &'static str,
    pub ntfs_explicit_badge: &'static str,
    pub ntfs_owner_label: &'static str,
    pub ntfs_inheritance_label: &'static str,
    pub ntfs_inheritance_on: &'static str,
    pub ntfs_inheritance_off: &'static str,
    pub ntfs_add_placeholder: &'static str,
    pub ntfs_loading: &'static str,
    pub posix_owner_group_header: &'static str,
    pub posix_octal_symbolic_header: &'static str,
    pub posix_presets_label: &'static str,
    pub posix_preset_default: &'static str,
    pub posix_preset_exec: &'static str,
    pub posix_preset_private: &'static str,
    pub posix_preset_readonly: &'static str,
    pub posix_preset_group: &'static str,
    pub posix_preset_shared: &'static str,
    pub posix_scope_col: &'static str,
    pub posix_summary_col: &'static str,
    pub posix_others_sub: &'static str,
    pub posix_special_bits_header: &'static str,
    pub posix_quick_action_header: &'static str,
    pub posix_recursive_header: &'static str,
    pub posix_apply_recursive: &'static str,
    pub analyze_space: &'static str,
    pub tip_analyze_space: &'static str,
    pub disk_scan_eyebrow: &'static str,
    pub disk_scan_title: &'static str,
    pub disk_scan_current_item: &'static str,
    pub disk_scan_files_checked: &'static str,
    pub disk_scan_data_checked: &'static str,
    pub disk_scan_elapsed: &'static str,
    pub disk_scan_hint: &'static str,
    pub disk_results_title: &'static str,
    pub disk_root_crumb: &'static str,
    pub disk_treemap_title: &'static str,
    pub disk_top_consumers: &'static str,
    pub disk_by_type: &'static str,
    pub disk_mark_cleanup: &'static str,
    pub disk_reanalyze: &'static str,
    pub disk_clear_selection: &'static str,
    pub disk_reclaim_suffix: &'static str,
    pub disk_mode_files: &'static str,
    pub disk_mode_folders: &'static str,
    pub disk_cat_iso: &'static str,
    pub disk_cat_build: &'static str,
    pub disk_cat_archives: &'static str,
    pub disk_cat_media: &'static str,
    pub disk_cat_docs: &'static str,
    pub disk_cat_other: &'static str,
    pub file_in_use_title: &'static str,
    pub file_in_use_desc_delete: &'static str,
    pub file_in_use_desc_rename: &'static str,
    pub file_in_use_desc_move: &'static str,
    pub file_in_use_items_label: &'static str,
    pub file_in_use_holders_label: &'static str,
    pub file_in_use_kind_app: &'static str,
    pub file_in_use_kind_service: &'static str,
    pub file_in_use_kind_system: &'static str,
    pub file_in_use_unknown_holder: &'static str,
    pub file_in_use_retry: &'static str,
    pub file_in_use_skip_locked: &'static str,
    pub vault_backup_key_action: &'static str,
    pub vault_backup_key_banner: &'static str,
    pub vault_backup_key_title: &'static str,
    pub vault_backup_key_auth_hint: &'static str,
    pub vault_backup_key_verify_btn: &'static str,
    pub vault_backup_key_warning: &'static str,
    pub vault_backup_key_code_label: &'static str,
    pub vault_backup_key_dest_label: &'static str,
    pub vault_backup_key_save_btn: &'static str,
    pub vault_backup_key_copy_btn: &'static str,
    pub vault_backup_key_copied: &'static str,
    pub vault_backup_key_saved: &'static str,
    pub vault_recover_key_action: &'static str,
    pub vault_recover_key_title: &'static str,
    pub vault_recover_key_hint: &'static str,
    pub vault_recover_key_file_label: &'static str,
    pub vault_recover_key_load_btn: &'static str,
    pub vault_recover_key_submit_btn: &'static str,
    pub view_popover_layout: &'static str,
    pub view_popover_grid: &'static str,
    pub view_popover_details: &'static str,
    pub view_popover_item_size: &'static str,
    pub view_popover_show_hidden: &'static str,
    pub view_popover_system_icons: &'static str,
    pub view_popover_group_grid: &'static str,
    pub view_popover_center_grid: &'static str,
    pub view_popover_show_extensions: &'static str,
    pub sort_popover_title: &'static str,
    pub sort_folders_first: &'static str,
    pub sort_folders_mixed: &'static str,
    pub prefs_tab_appearance: &'static str,
    pub appearance_reset_page: &'static str,
    pub appearance_section_theme: &'static str,
    pub appearance_section_font: &'static str,
    pub appearance_dark_style: &'static str,
    pub appearance_dark_style_desc: &'static str,
    pub appearance_accent_color: &'static str,
    pub appearance_accent_desc: &'static str,
    pub appearance_surface_tint: &'static str,
    pub appearance_surface_tint_desc: &'static str,
    pub appearance_bg_image: &'static str,
    pub appearance_bg_image_desc: &'static str,
    pub appearance_bg_opacity: &'static str,
    pub appearance_bg_use_selected: &'static str,
    pub appearance_bg_remove: &'static str,
    pub appearance_icons_title: &'static str,
    pub appearance_icons_desc: &'static str,
    pub appearance_font_title: &'static str,
    pub appearance_ui_scale: &'static str,
    pub appearance_list_density: &'static str,
    pub appearance_layout_title: &'static str,
    pub appearance_reset_layout: &'static str,
    pub appearance_none: &'static str,
    pub layout_edit_tip: &'static str,
    pub layout_edit_btn: &'static str,
    pub layout_edit_banner: &'static str,
    pub layout_edit_confirm: &'static str,
    pub layout_edit_reset: &'static str,
    pub layout_edit_palette: &'static str,
    pub layout_edit_drop_remove: &'static str,
    pub layout_panel_sidebar: &'static str,
    pub layout_panel_inspector: &'static str,
    pub layout_panel_tabs: &'static str,
    pub layout_panel_actions: &'static str,
    pub layout_dock_left: &'static str,
    pub layout_dock_right: &'static str,
    pub layout_dock_top: &'static str,
    pub layout_dock_bottom: &'static str,
    pub layout_dock_hide: &'static str,
    pub layout_toggle_footer: &'static str,
    pub layout_spacer: &'static str,
    pub audio_prev_track: &'static str,
    pub audio_next_track: &'static str,
    pub audio_play: &'static str,
    pub audio_pause: &'static str,
    pub audio_loading: &'static str,
    pub audio_track_label: &'static str,
    pub audio_exit_hint: &'static str,
    pub quicklook_unsaved_badge: &'static str,
    pub quicklook_save: &'static str,
    pub quicklook_saving: &'static str,
    pub quicklook_saved: &'static str,
    pub quicklook_discard: &'static str,
    pub quicklook_unsaved_prompt: &'static str,
    pub quicklook_save_and_continue: &'static str,
    pub quicklook_readonly_vault: &'static str,
    pub quicklook_readonly_archive: &'static str,
    pub quicklook_readonly_truncated: &'static str,
    pub quicklook_readonly_encoding: &'static str,
    pub quicklook_readonly_file: &'static str,
    pub quicklook_loading: &'static str,
    pub quicklook_image_error: &'static str,
    pub delete_checking_locks: &'static str,
    pub delete_permanent_in_progress: &'static str,
    pub delete_trash_in_progress: &'static str,
    pub delete_emptying_trash: &'static str,
    pub delete_items_removed: &'static str,
    pub delete_working_hint: &'static str,
    pub delete_already_running: &'static str,
    pub delete_completed_notice: &'static str,
    pub delete_cancelled_notice: &'static str,
    pub delete_cancelling: &'static str,
    pub quicklook_minimize: &'static str,
    pub quicklook_restore: &'static str,
    pub video_prev_clip: &'static str,
    pub video_next_clip: &'static str,
    pub video_label: &'static str,
    pub video_loading: &'static str,
    pub video_mute: &'static str,
    pub video_unmute: &'static str,
    pub video_ffmpeg_missing: &'static str,
    pub video_external_hint: &'static str,
    pub tip_view_options: &'static str,
    pub tip_refresh: &'static str,
    pub theme_silver_mist: &'static str,
}

impl std::fmt::Debug for Strings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Strings")
            .field("language", &self.inner.language)
            .finish()
    }
}

impl Strings {
    pub fn for_language(lang: Language) -> Self {
        match lang {
            Language::EnUs => *CACHE_EN_US.get_or_init(|| Self::build(Language::EnUs)),
            Language::PtBr => *CACHE_PT_BR.get_or_init(|| Self::build(Language::PtBr)),
            Language::EsEs => *CACHE_ES_ES.get_or_init(|| Self::build(Language::EsEs)),
            Language::FrFr => *CACHE_FR_FR.get_or_init(|| Self::build(Language::FrFr)),
            Language::DeDe => *CACHE_DE_DE.get_or_init(|| Self::build(Language::DeDe)),
            Language::ItIt => *CACHE_IT_IT.get_or_init(|| Self::build(Language::ItIt)),
        }
    }

    pub fn language(self) -> Language {
        self.inner.language
    }

    pub fn format_spec(self) -> LocaleFormatSpec {
        self.inner.format
    }

    /// Formata um inteiro usando o separador de milhares do idioma ativo.
    pub fn format_grouped(self, value: u64) -> CompactString {
        format_grouped_u64(value, self.inner.format.thousands_sep)
    }

    /// Formata a contagem exata de bytes (`"(14.931.200 bytes)"`).
    pub fn format_exact_bytes(self, value: u64) -> String {
        let grouped = self.format_grouped(value);
        let mut args = FluentArgs::new();
        args.set("bytes", grouped.as_str());
        self.format_msg("exact-bytes", Some(&args))
    }

    /// Formata contagem de itens usando regras plurais CLDR do Fluent.
    pub fn format_items_count(self, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        let formatted = self.format_msg("items-count", Some(&args));
        if count >= 1000 {
            let grouped = self.format_grouped(count as u64);
            formatted.replacen(&count.to_string(), grouped.as_str(), 1)
        } else {
            formatted
        }
    }

    /// Formata contagem de itens ocultos (`"1 oculto"` / `"2.783 ocultos"`).
    pub fn format_hidden_items_count(self, count: u64) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        let formatted = self.format_msg("hidden-items-count", Some(&args));
        if count >= 1000 {
            let grouped = self.format_grouped(count);
            formatted.replacen(&count.to_string(), grouped.as_str(), 1)
        } else {
            formatted
        }
    }

    /// Formata contagem de pastas usando regras plurais CLDR do Fluent.
    pub fn format_folders_count(self, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        self.format_msg("folders-count", Some(&args))
    }

    /// Formata contagem de arquivos usando regras plurais CLDR do Fluent.
    pub fn format_files_count(self, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        self.format_msg("files-count", Some(&args))
    }

    /// Formata mensagem de sucesso na criação de 1 ou mais atalhos usando regras plurais CLDR.
    pub fn format_shortcuts_created(self, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        self.format_msg("shortcuts-created", Some(&args))
    }

    /// Formata mensagem de itens restaurados da Lixeira via Desfazer (`Ctrl+Z`).
    pub fn format_undo_restored(self, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        self.format_msg("undo-restored-count", Some(&args))
    }

    /// Formata mensagem de colisão quando já existe pasta/arquivo com o mesmo nome.
    pub fn format_name_exists_error(self, name: &str, existing_is_dir: Option<bool>) -> String {
        let mut args = FluentArgs::new();
        args.set("name", name);
        let key = match existing_is_dir {
            Some(true) => "name-exists-dir",
            Some(false) => "name-exists-file",
            None => "name-exists-generic",
        };
        self.format_msg(key, Some(&args))
    }

    /// Formata mensagem de proteção ao tentar excluir/enviar à Lixeira um cofre protegido.
    pub fn format_vault_protected_error(self, name: &str, locked: bool) -> String {
        let mut args = FluentArgs::new();
        args.set("name", name);
        let key = if locked {
            "vault-protected-locked"
        } else {
            "vault-protected-nonempty"
        };
        self.format_msg(key, Some(&args))
    }

    /// Formata resumo de seleção múltipla no rodapé (`"3 itens (12.4 KB)"`).
    pub fn format_selected_multi(self, count: usize, size_label: &str) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        args.set("size", size_label);
        self.format_msg("selected-multi", Some(&args))
    }

    /// Formata idade relativa (`agora`, `há 14m`, `2h ago`, `vor 3 Tg.`).
    pub fn format_age(self, modified: SystemTime) -> String {
        let Ok(elapsed) = SystemTime::now().duration_since(modified) else {
            return self.format_msg("age-now", None);
        };
        let secs = elapsed.as_secs();
        if secs < 60 {
            self.format_msg("age-now", None)
        } else if secs < 3600 {
            let mut args = FluentArgs::new();
            args.set("m", (secs / 60) as i64);
            self.format_msg("age-minutes", Some(&args))
        } else if secs < 86_400 {
            let mut args = FluentArgs::new();
            args.set("h", (secs / 3600) as i64);
            self.format_msg("age-hours", Some(&args))
        } else {
            let mut args = FluentArgs::new();
            args.set("d", (secs / 86_400) as i64);
            self.format_msg("age-days", Some(&args))
        }
    }

    /// Formata data/hora local curta (`Hoje, 17:45`, `Yesterday, 18:05`, `10 Nov 2026, 14:32`).
    pub fn format_timestamp_short(self, ts: SystemTime) -> String {
        match local_timestamp_kind(ts) {
            LocalTimestampKind::Today { hour, minute } => {
                let mut time = String::with_capacity(5);
                let _ = write!(&mut time, "{hour:02}:{minute:02}");
                let mut args = FluentArgs::new();
                args.set("time", time.as_str());
                self.format_msg("ts-today", Some(&args))
            }
            LocalTimestampKind::Yesterday { hour, minute } => {
                let mut time = String::with_capacity(5);
                let _ = write!(&mut time, "{hour:02}:{minute:02}");
                let mut args = FluentArgs::new();
                args.set("time", time.as_str());
                self.format_msg("ts-yesterday", Some(&args))
            }
            LocalTimestampKind::Date {
                day,
                month_idx,
                year,
                hour,
                minute,
            } => {
                let month = self
                    .inner
                    .format
                    .months_short
                    .get(month_idx)
                    .copied()
                    .unwrap_or("Jan");
                format!("{day:02} {month} {year:04}, {hour:02}:{minute:02}")
            }
        }
    }

    /// Descreve o tipo do item localizado para a janela de Propriedades.
    pub fn describe_entry_kind(self, entry: &FileEntry) -> String {
        match &entry.kind {
            EntryKind::Directory => self.format_msg("kind-folder", None),
            EntryKind::Symlink {
                target_is_dir: true,
            } => self.format_msg("kind-symlink-dir", None),
            EntryKind::Symlink {
                target_is_dir: false,
            } => self.format_msg("kind-symlink-file", None),
            EntryKind::Special => self.format_msg("kind-special", None),
            EntryKind::File => match &entry.extension {
                Some(ext) => {
                    let low = ext.to_ascii_lowercase();
                    let mut args = FluentArgs::new();
                    args.set("ext", low.as_str());
                    self.format_msg("kind-file-ext", Some(&args))
                }
                None => self.format_msg("kind-file", None),
            },
        }
    }

    fn format_msg(self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        if let Some(res) = try_format_in_bundle(&self.inner.bundle, id, args) {
            return res;
        }
        if self.inner.language != Language::EnUs {
            let en = Self::for_language(Language::EnUs);
            if let Some(res) = try_format_in_bundle(&en.inner.bundle, id, args) {
                return res;
            }
        }
        id.to_owned()
    }

    fn build(lang: Language) -> Self {
        let bundle = build_bundle(lang);
        let fallback = if lang == Language::EnUs {
            None
        } else {
            Some(&Self::for_language(Language::EnUs).inner.bundle)
        };
        let format = locale_format_spec(lang);

        let resolve = |id: &str| -> &'static str {
            let s = try_format_in_bundle(&bundle, id, None)
                .or_else(|| fallback.and_then(|fb| try_format_in_bundle(fb, id, None)))
                .unwrap_or_else(|| id.to_owned());
            Box::leak(s.into_boxed_str())
        };

        let quick_access = resolve("quick-access");
        let drives = resolve("drives");
        let tags_and_system = resolve("tags-and-system");
        let documents = resolve("documents");
        let home = resolve("home");
        let desktop = resolve("desktop");
        let downloads = resolve("downloads");
        let pictures = resolve("pictures");
        let code_dev = resolve("code-dev");
        let starred = resolve("starred");
        let trash = resolve("trash");
        let preferences = resolve("preferences");
        let search_placeholder = resolve("search-placeholder");
        let no_active_tab = resolve("no-active-tab");
        let follow_system = resolve("follow-system");
        let new_item = resolve("new-item");
        let sort = resolve("sort");
        let hidden = resolve("hidden");
        let folders = resolve("folders");
        let files = resolve("files");
        let total_size = resolve("total-size");
        let inspector_title = resolve("inspector-title");
        let inspector_empty = resolve("inspector-empty");
        let permissions = resolve("permissions");
        let modified = resolve("modified");
        let checksum = resolve("checksum");
        let mime_type = resolve("mime-type");
        let selected_none = resolve("selected-none");
        let quicklook_hint = resolve("quicklook-hint");
        let quicklook_title = resolve("quicklook-title");
        let pdf_page_label = resolve("pdf-page-label");
        let pdf_prev_page = resolve("pdf-prev-page");
        let pdf_next_page = resolve("pdf-next-page");
        let pdf_loading_page = resolve("pdf-loading-page");
        let pdf_password_protected = resolve("pdf-password-protected");
        let pdf_too_large = resolve("pdf-too-large");
        let pdf_invalid_error = resolve("pdf-invalid-error");
        let pdf_open_external = resolve("pdf-open-external");
        let close = resolve("close");
        let col_name = resolve("col-name");
        let col_size = resolve("col-size");
        let col_type = resolve("col-type");
        let col_perms = resolve("col-perms");
        let col_modified = resolve("col-modified");
        let free_of = resolve("free-of");
        let loading = resolve("loading");
        let empty_dir = resolve("empty-dir");
        let go_back = resolve("go-back");
        let retry = resolve("retry");
        let root_fs = resolve("root-fs");
        let dir_badge = resolve("dir-badge");
        let file_badge = resolve("file-badge");
        let binary_preview_hint = resolve("binary-preview-hint");
        let deep_search = resolve("deep-search");
        let deep_search_title = resolve("deep-search-title");
        let deep_search_empty = resolve("deep-search-empty");
        let search_name_label = resolve("search-name-label");
        let search_containing_label = resolve("search-containing-label");
        let search_containing_placeholder = resolve("search-containing-placeholder");
        let search_size_label = resolve("search-size-label");
        let search_date_label = resolve("search-date-label");
        let search_type_label = resolve("search-type-label");
        let search_hidden_label = resolve("search-hidden-label");
        let search_streaming_hint = resolve("search-streaming-hint");
        let search_any = resolve("search-any");
        let search_today = resolve("search-today");
        let search_last_7d = resolve("search-last-7d");
        let search_last_30d = resolve("search-last-30d");
        let search_type_code = resolve("search-type-code");
        let search_type_docs = resolve("search-type-docs");
        let search_type_images = resolve("search-type-images");
        let search_type_audio = resolve("search-type-audio");
        let search_type_video = resolve("search-type-video");
        let search_type_archives = resolve("search-type-archives");
        let cmd_palette_title = resolve("cmd-palette-title");
        let cmd_palette_placeholder = resolve("cmd-palette-placeholder");
        let cmd_palette_empty = resolve("cmd-palette-empty");
        let cmd_palette_hint = resolve("cmd-palette-hint");
        let cmd_cat_nav = resolve("cmd-cat-nav");
        let cmd_cat_search = resolve("cmd-cat-search");
        let cmd_cat_files = resolve("cmd-cat-files");
        let cmd_cat_view = resolve("cmd-cat-view");
        let cmd_cat_tools = resolve("cmd-cat-tools");
        let cmd_focus_quick_filter = resolve("cmd-focus-quick-filter");
        let cmd_search_containing = resolve("cmd-search-containing");
        let cmd_clear_filters = resolve("cmd-clear-filters");
        let cmd_check_updates = resolve("cmd-check-updates");
        let cmd_toggle_theme = resolve("cmd-toggle-theme");
        let cmd_view_grid = resolve("cmd-view-grid");
        let cmd_view_list = resolve("cmd-view-list");
        let quick_jump_title = resolve("quick-jump-title");
        let quick_jump_placeholder = resolve("quick-jump-placeholder");
        let quick_jump_empty = resolve("quick-jump-empty");
        let quick_jump_hint = resolve("quick-jump-hint");
        let quick_jump_src_current = resolve("quick-jump-src-current");
        let quick_jump_src_favorite = resolve("quick-jump-src-favorite");
        let quick_jump_src_recent = resolve("quick-jump-src-recent");
        let quick_jump_src_subfolder = resolve("quick-jump-src-subfolder");
        let quick_jump_new_tab = resolve("quick-jump-new-tab");
        let notes_section_title = resolve("notes-section-title");
        let notes_placeholder = resolve("notes-placeholder");
        let notes_add_tag_placeholder = resolve("notes-add-tag-placeholder");
        let notes_saved = resolve("notes-saved");
        let notes_saving = resolve("notes-saving");
        let notes_edit_action = resolve("notes-edit-action");
        let notes_storage_sidecar = resolve("notes-storage-sidecar");
        let notes_storage_localdb = resolve("notes-storage-localdb");
        let vault_locked_label = resolve("vault-locked-label");
        let vault_unlocked_label = resolve("vault-unlocked-label");
        let vault_lock_now = resolve("vault-lock-now");
        let vault_unlock_btn = resolve("vault-unlock-btn");
        let vault_unlock_hint = resolve("vault-unlock-hint");
        let vault_password_placeholder = resolve("vault-password-placeholder");
        let vault_invalid_password = resolve("vault-invalid-password");
        let vault_new_action = resolve("vault-new-action");
        let vault_encrypt_folder_action = resolve("vault-encrypt-folder-action");
        let vault_new_title = resolve("vault-new-title");
        let vault_name_label = resolve("vault-name-label");
        let vault_confirm_password = resolve("vault-confirm-password");
        let vault_password_mismatch = resolve("vault-password-mismatch");
        let vault_autolock_label = resolve("vault-autolock-label");
        let vault_autolock_5m = resolve("vault-autolock-5m");
        let vault_autolock_15m = resolve("vault-autolock-15m");
        let vault_autolock_close = resolve("vault-autolock-close");
        let vault_create_btn = resolve("vault-create-btn");
        let vault_lock_all_action = resolve("vault-lock-all-action");
        let vault_metadata_hidden = resolve("vault-metadata-hidden");
        let vault_props_locked_notice = resolve("vault-props-locked-notice");
        let vault_ram_session_note = resolve("vault-ram-session-note");
        let tg_drive_title = resolve("tg-drive-title");
        let tg_cloud_section = resolve("tg-cloud-section");
        let p2p_title = resolve("p2p-title");
        let p2p_ctx_send = resolve("p2p-ctx-send");
        let p2p_tab_lan = resolve("p2p-tab-lan");
        let p2p_tab_code = resolve("p2p-tab-code");
        let p2p_tab_session = resolve("p2p-tab-session");
        let p2p_tab_history = resolve("p2p-tab-history");
        let p2p_lan_visible = resolve("p2p-lan-visible");
        let p2p_lan_no_peers = resolve("p2p-lan-no-peers");
        let p2p_send_code_title = resolve("p2p-send-code-title");
        let p2p_receive_code_title = resolve("p2p-receive-code-title");
        let p2p_generate_code = resolve("p2p-generate-code");
        let p2p_copy_code = resolve("p2p-copy-code");
        let p2p_connect_code = resolve("p2p-connect-code");
        let p2p_accept_receive = resolve("p2p-accept-receive");
        let p2p_decline = resolve("p2p-decline");
        let p2p_disconnect = resolve("p2p-disconnect");
        let p2p_show_in_folder = resolve("p2p-show-in-folder");
        let p2p_footer_return = resolve("p2p-footer-return");
        let tg_new_btn = resolve("tg-new-btn");
        let tg_my_drive = resolve("tg-my-drive");
        let tg_recent = resolve("tg-recent");
        let tg_starred = resolve("tg-starred");
        let tg_archived = resolve("tg-archived");
        let tg_trash = resolve("tg-trash");
        let tg_backups = resolve("tg-backups");
        let tg_storage_label = resolve("tg-storage-label");
        let tg_storage_sub = resolve("tg-storage-sub");
        let tg_used_of_unlimited = resolve("tg-used-of-unlimited");
        let tg_search_placeholder = resolve("tg-search-placeholder");
        let tg_filter_all = resolve("tg-filter-all");
        let tg_filter_docs = resolve("tg-filter-docs");
        let tg_filter_images = resolve("tg-filter-images");
        let tg_filter_videos = resolve("tg-filter-videos");
        let tg_filter_audio = resolve("tg-filter-audio");
        let tg_filter_any_time = resolve("tg-filter-any-time");
        let tg_filter_any_size = resolve("tg-filter-any-size");
        let tg_upload_file = resolve("tg-upload-file");
        let tg_new_folder = resolve("tg-new-folder");
        let tg_download = resolve("tg-download");
        let tg_open = resolve("tg-open");
        let tg_star = resolve("tg-star");
        let tg_unstar = resolve("tg-unstar");
        let tg_archive = resolve("tg-archive");
        let tg_unarchive = resolve("tg-unarchive");
        let tg_restore = resolve("tg-restore");
        let tg_empty_trash = resolve("tg-empty-trash");
        let tg_setup_title = resolve("tg-setup-title");
        let tg_setup_subtitle = resolve("tg-setup-subtitle");
        let tg_open_my_telegram = resolve("tg-open-my-telegram");
        let tg_save_credentials = resolve("tg-save-credentials");
        let tg_change_credentials = resolve("tg-change-credentials");
        let tg_login_title = resolve("tg-login-title");
        let tg_login_qr_tab = resolve("tg-login-qr-tab");
        let tg_login_phone_tab = resolve("tg-login-phone-tab");
        let tg_login_qr_hint = resolve("tg-login-qr-hint");
        let tg_login_phone_placeholder = resolve("tg-login-phone-placeholder");
        let tg_login_send_code = resolve("tg-login-send-code");
        let tg_login_code_placeholder = resolve("tg-login-code-placeholder");
        let tg_login_verify = resolve("tg-login-verify");
        let tg_login_2fa_placeholder = resolve("tg-login-2fa-placeholder");
        let tg_sign_out = resolve("tg-sign-out");
        let tg_refresh = resolve("tg-refresh");
        let tg_empty_state = resolve("tg-empty-state");
        let tg_backups_soon = resolve("tg-backups-soon");
        let searching = resolve("searching");
        let computing_hash = resolve("computing-hash");
        let new_folder = resolve("new-folder");
        let new_file = resolve("new-file");
        let rename = resolve("rename");
        let copy = resolve("copy");
        let cut = resolve("cut");
        let paste = resolve("paste");
        let move_to_trash = resolve("move-to-trash");
        let delete_permanent = resolve("delete-permanent");
        let confirm = resolve("confirm");
        let cancel = resolve("cancel");
        let create = resolve("create");
        let name_label = resolve("name-label");
        let invalid_name = resolve("invalid-name");
        let confirm_trash_msg = resolve("confirm-trash-msg");
        let confirm_delete_msg = resolve("confirm-delete-msg");
        let vault_confirm_delete_msg = resolve("vault-confirm-delete-msg");
        let clipboard_copy_tag = resolve("clipboard-copy-tag");
        let clipboard_cut_tag = resolve("clipboard-cut-tag");
        let transferring = resolve("transferring");
        let syncing_device = resolve("syncing-device");
        let device_synced_safe = resolve("device-synced-safe");
        let prefs_title = resolve("prefs-title");
        let theme_label = resolve("theme-label");
        let lang_label = resolve("lang-label");
        let hero_card_label = resolve("hero-card-label");
        let decorations_label = resolve("decorations-label");
        let default_view_label = resolve("default-view-label");
        let view_grid = resolve("view-grid");
        let view_list = resolve("view-list");
        let window_bar_native = resolve("window-bar-native");
        let window_bar_csd = resolve("window-bar-csd");
        let pin_favorite = resolve("pin-favorite");
        let unpin_favorite = resolve("unpin-favorite");
        let remove_favorite = resolve("remove-favorite");
        let empty_subdir = resolve("empty-subdir");
        let open_terminal = resolve("open-terminal");
        let git_status_label = resolve("git-status-label");
        let conflict_title = resolve("conflict-title");
        let conflict_msg = resolve("conflict-msg");
        let conflict_rename = resolve("conflict-rename");
        let conflict_overwrite = resolve("conflict-overwrite");
        let conflict_skip = resolve("conflict-skip");
        let created = resolve("created");
        let open_item = resolve("open-item");
        let open_in_new_tab = resolve("open-in-new-tab");
        let copy_path = resolve("copy-path");
        let select_all = resolve("select-all");
        let path_copied = resolve("path-copied");
        let properties = resolve("properties");
        let filter_all = resolve("filter-all");
        let filter_ext = resolve("filter-ext");
        let directories_only = resolve("directories-only");
        let archive_readonly = resolve("archive-readonly");
        let grid_group_label = resolve("grid-group-label");
        let dirs_first_label = resolve("dirs-first-label");
        let recursive_size_label = resolve("recursive-size-label");
        let empty_trash = resolve("empty-trash");
        let restore_item = resolve("restore-item");
        let confirm_empty_trash_msg = resolve("confirm-empty-trash-msg");
        let trash_emptied = resolve("trash-emptied");
        let trash_restored = resolve("trash-restored");
        let location_label = resolve("location-label");
        let copy_sha256 = resolve("copy-sha256");
        let hash_copied = resolve("hash-copied");
        let properties_header_prefix = resolve("properties-header-prefix");
        let prop_tab_general = resolve("prop-tab-general");
        let prop_tab_security = resolve("prop-tab-security");
        let prop_tab_history = resolve("prop-tab-history");
        let prop_tab_metadata = resolve("prop-tab-metadata");
        let prop_tab_permissions = resolve("prop-tab-permissions");
        let prop_kind_label = resolve("prop-kind-label");
        let prop_system_mime_label = resolve("prop-system-mime-label");
        let prop_accessed_label = resolve("prop-accessed-label");
        let prop_quick_props = resolve("prop-quick-props");
        let prop_readonly = resolve("prop-readonly");
        let prop_hidden = resolve("prop-hidden");
        let prop_advanced_settings = resolve("prop-advanced-settings");
        let prop_confirm = resolve("prop-confirm");
        let prop_apply = resolve("prop-apply");
        let prop_open_default = resolve("prop-open-default");
        let prop_owner = resolve("prop-owner");
        let prop_group = resolve("prop-group");
        let prop_others = resolve("prop-others");
        let prop_octal_mode = resolve("prop-octal-mode");
        let prop_symlink_target = resolve("prop-symlink-target");
        let prop_archive_notice = resolve("prop-archive-notice");
        let prop_applied_notice = resolve("prop-applied-notice");
        let prop_pending_changes = resolve("prop-pending-changes");
        let prop_calculating = resolve("prop-calculating");
        let prop_sha_na_folders = resolve("prop-sha-na-folders");
        let prop_sha_computing = resolve("prop-sha-computing");
        let yes_label = resolve("yes-label");
        let no_label = resolve("no-label");
        let ext_label = resolve("ext-label");
        let perm_read = resolve("perm-read");
        let perm_write = resolve("perm-write");
        let perm_execute = resolve("perm-execute");
        let prefs_tab_general = resolve("prefs-tab-general");
        let about_tab = resolve("about-tab");
        let about_subtitle = resolve("about-subtitle");
        let about_version_label = resolve("about-version-label");
        let about_developer_label = resolve("about-developer-label");
        let about_developer_value = resolve("about-developer-value");
        let about_contact_label = resolve("about-contact-label");
        let about_stage_label = resolve("about-stage-label");
        let about_stage_alpha = resolve("about-stage-alpha");
        let about_stage_beta = resolve("about-stage-beta");
        let about_stage_stable = resolve("about-stage-stable");
        let about_license_label = resolve("about-license-label");
        let about_stack_label = resolve("about-stack-label");
        let about_copy_info = resolve("about-copy-info");
        let about_info_copied = resolve("about-info-copied");
        let prop_contents_label = resolve("prop-contents-label");
        let prop_free_space_label = resolve("prop-free-space-label");
        let tip_new_tab = resolve("tip-new-tab");
        let tip_close_tab = resolve("tip-close-tab");
        let tip_language = resolve("tip-language");
        let tip_theme = resolve("tip-theme");
        let tip_back = resolve("tip-back");
        let tip_forward = resolve("tip-forward");
        let tip_up = resolve("tip-up");
        let tip_home = resolve("tip-home");
        let tip_edit_path = resolve("tip-edit-path");
        let tip_deep_search = resolve("tip-deep-search");
        let tip_view_grid = resolve("tip-view-grid");
        let tip_view_list = resolve("tip-view-list");
        let tip_new_item = resolve("tip-new-item");
        let tip_group_folders = resolve("tip-group-folders");
        let tip_zoom_out = resolve("tip-zoom-out");
        let tip_zoom_reset = resolve("tip-zoom-reset");
        let tip_zoom_in = resolve("tip-zoom-in");
        let tip_sort = resolve("tip-sort");
        let tip_sort_dir = resolve("tip-sort-dir");
        let tip_filter = resolve("tip-filter");
        let tip_hidden = resolve("tip-hidden");
        let tip_terminal = resolve("tip-terminal");
        let tip_favorite = resolve("tip-favorite");
        let tip_inspector = resolve("tip-inspector");
        let tip_preferences = resolve("tip-preferences");
        let tip_toggle_sidebar = resolve("tip-toggle-sidebar");
        let music = resolve("music");
        let videos = resolve("videos");
        let public_dir = resolve("public-dir");
        let templates = resolve("templates");
        let filesystem_root = resolve("filesystem-root");
        let mount_drive = resolve("mount-drive");
        let unmount_drive = resolve("unmount-drive");
        let unmounted_label = resolve("unmounted-label");
        let refresh_drives = resolve("refresh-drives");
        let tip_expand_home = resolve("tip-expand-home");
        let open_as_root = resolve("open-as-root");
        let set_as_wallpaper = resolve("set-as-wallpaper");
        let wallpaper_applied = resolve("wallpaper-applied");
        let root_mode_badge = resolve("root-mode-badge");
        let grid_center_label = resolve("grid-center-label");
        let grid_align_left = resolve("grid-align-left");
        let grid_align_center = resolve("grid-align-center");
        let tip_grid_alignment = resolve("tip-grid-alignment");
        let tip_system_icons = resolve("tip-system-icons");
        let perm_allow_exec = resolve("perm-allow-exec");
        let open_with = resolve("open-with");
        let prop_tab_open_with = resolve("prop-tab-open-with");
        let open_with_prompt = resolve("open-with-prompt");
        let open_with_default_app = resolve("open-with-default-app");
        let open_with_recommended_apps = resolve("open-with-recommended-apps");
        let open_with_other_apps = resolve("open-with-other-apps");
        let open_with_custom_hint = resolve("open-with-custom-hint");
        let open_with_custom_placeholder = resolve("open-with-custom-placeholder");
        let open_with_add_to_list = resolve("open-with-add-to-list");
        let open_with_set_default = resolve("open-with-set-default");
        let open_with_reset_default = resolve("open-with-reset-default");
        let open_with_open_once = resolve("open-with-open-once");
        let open_with_loading = resolve("open-with-loading");
        let open_with_empty = resolve("open-with-empty");
        let open_with_saved = resolve("open-with-saved");
        let open_with_reset_done = resolve("open-with-reset-done");
        let open_with_pick_exec = resolve("open-with-pick-exec");
        let br_title = resolve("br-title");
        let br_menu_item = resolve("br-menu-item");
        let br_clear_rules = resolve("br-clear-rules");
        let br_rules_header = resolve("br-rules-header");
        let br_preview_header = resolve("br-preview-header");
        let br_col_status = resolve("br-col-status");
        let br_col_original = resolve("br-col-original");
        let br_col_new = resolve("br-col-new");
        let br_unchanged = resolve("br-unchanged");
        let br_skipped_folder = resolve("br-skipped-folder");
        let br_conflict_internal = resolve("br-conflict-internal");
        let br_conflict_external = resolve("br-conflict-external");
        let br_invalid_name = resolve("br-invalid-name");
        let br_replace_title = resolve("br-replace-title");
        let br_find_label = resolve("br-find-label");
        let br_replace_label = resolve("br-replace-label");
        let br_where_label = resolve("br-where-label");
        let br_scope_anywhere = resolve("br-scope-anywhere");
        let br_scope_start_name = resolve("br-scope-start-name");
        let br_scope_end_name = resolve("br-scope-end-name");
        let br_scope_word_start = resolve("br-scope-word-start");
        let br_scope_word_end = resolve("br-scope-word-end");
        let br_scope_whole_word = resolve("br-scope-whole-word");
        let br_match_case = resolve("br-match-case");
        let br_first_only = resolve("br-first-only");
        let br_advanced_regex = resolve("br-advanced-regex");
        let br_use_regex = resolve("br-use-regex");
        let br_remove_title = resolve("br-remove-title");
        let br_remove_first = resolve("br-remove-first");
        let br_remove_last = resolve("br-remove-last");
        let br_remove_text_label = resolve("br-remove-text-label");
        let br_remove_digits = resolve("br-remove-digits");
        let br_remove_symbols = resolve("br-remove-symbols");
        let br_collapse_spaces = resolve("br-collapse-spaces");
        let br_insert_title = resolve("br-insert-title");
        let br_insert_text_label = resolve("br-insert-text-label");
        let br_insert_pos_label = resolve("br-insert-pos-label");
        let br_insert_start = resolve("br-insert-start");
        let br_insert_end = resolve("br-insert-end");
        let br_insert_offset_start = resolve("br-insert-offset-start");
        let br_insert_offset_end = resolve("br-insert-offset-end");
        let br_case_title = resolve("br-case-title");
        let br_case_keep = resolve("br-case-keep");
        let br_case_upper = resolve("br-case-upper");
        let br_case_lower = resolve("br-case-lower");
        let br_case_title_words = resolve("br-case-title-words");
        let br_case_sentence = resolve("br-case-sentence");
        let br_number_title = resolve("br-number-title");
        let br_number_append = resolve("br-number-append");
        let br_number_prepend = resolve("br-number-prepend");
        let br_number_replace = resolve("br-number-replace");
        let br_number_start = resolve("br-number-start");
        let br_number_step = resolve("br-number-step");
        let br_number_digits = resolve("br-number-digits");
        let br_number_sep = resolve("br-number-sep");
        let br_sort_label = resolve("br-sort-label");
        let br_sort_selection = resolve("br-sort-selection");
        let br_sort_name_asc = resolve("br-sort-name-asc");
        let br_sort_name_desc = resolve("br-sort-name-desc");
        let br_sort_date_desc = resolve("br-sort-date-desc");
        let br_sort_date_asc = resolve("br-sort-date-asc");
        let br_sort_size_asc = resolve("br-sort-size-asc");
        let br_sort_size_desc = resolve("br-sort-size-desc");
        let br_media_title = resolve("br-media-title");
        let br_media_exif_ymd = resolve("br-media-exif-ymd");
        let br_media_exif_datetime = resolve("br-media-exif-datetime");
        let br_media_exif_camera = resolve("br-media-exif-camera");
        let br_media_id3_track = resolve("br-media-id3-track");
        let br_media_id3_artist = resolve("br-media-id3-artist");
        let br_media_id3_album = resolve("br-media-id3-album");
        let br_media_id3_title = resolve("br-media-id3-title");
        let br_media_id3_year = resolve("br-media-id3-year");
        let br_media_loading = resolve("br-media-loading");
        let br_ext_title = resolve("br-ext-title");
        let br_ext_keep = resolve("br-ext-keep");
        let br_ext_lower = resolve("br-ext-lower");
        let br_ext_upper = resolve("br-ext-upper");
        let br_ext_replace = resolve("br-ext-replace");
        let br_ext_remove = resolve("br-ext-remove");
        let br_include_folders = resolve("br-include-folders");
        let br_apply = resolve("br-apply");
        let br_applying = resolve("br-applying");
        let br_undo_last = resolve("br-undo-last");
        let br_readonly_error = resolve("br-readonly-error");
        let arch_extract_here = resolve("arch-extract-here");
        let arch_extract_subdir = resolve("arch-extract-subdir");
        let arch_compress_as = resolve("arch-compress-as");
        let arch_add_7z = resolve("arch-add-7z");
        let arch_modal_title = resolve("arch-modal-title");
        let arch_output_name = resolve("arch-output-name");
        let arch_destination = resolve("arch-destination");
        let arch_format_label = resolve("arch-format-label");
        let arch_level_label = resolve("arch-level-label");
        let arch_format_7z = resolve("arch-format-7z");
        let arch_format_zip = resolve("arch-format-zip");
        let arch_format_tar = resolve("arch-format-tar");
        let arch_format_targz = resolve("arch-format-targz");
        let arch_format_tarxz = resolve("arch-format-tarxz");
        let arch_format_tarbz2 = resolve("arch-format-tarbz2");
        let arch_level_store = resolve("arch-level-store");
        let arch_level_min = resolve("arch-level-min");
        let arch_level_normal = resolve("arch-level-normal");
        let arch_level_max = resolve("arch-level-max");
        let arch_tar_store_hint = resolve("arch-tar-store-hint");
        let arch_conflict_label = resolve("arch-conflict-label");
        let arch_conflict_rename = resolve("arch-conflict-rename");
        let arch_conflict_overwrite = resolve("arch-conflict-overwrite");
        let arch_conflict_skip = resolve("arch-conflict-skip");
        let arch_split_label = resolve("arch-split-label");
        let arch_split_none = resolve("arch-split-none");
        let arch_split_custom = resolve("arch-split-custom");
        let arch_split_placeholder = resolve("arch-split-placeholder");
        let arch_split_invalid = resolve("arch-split-invalid");
        let arch_split_hint = resolve("arch-split-hint");
        let arch_start_compress = resolve("arch-start-compress");
        let arch_minimize = resolve("arch-minimize");
        let arch_restore = resolve("arch-restore");
        let arch_compressing = resolve("arch-compressing");
        let arch_extracting = resolve("arch-extracting");
        let arch_done_compress = resolve("arch-done-compress");
        let arch_done_extract = resolve("arch-done-extract");
        let arch_cancelled = resolve("arch-cancelled");
        let arch_password_title = resolve("arch-password-title");
        let arch_password_hint = resolve("arch-password-hint");
        let arch_password_placeholder = resolve("arch-password-placeholder");
        let arch_password_wrong = resolve("arch-password-wrong");
        let arch_password_submit = resolve("arch-password-submit");
        let arch_password_toggle = resolve("arch-password-toggle");
        let dup_menu_action = resolve("dup-menu-action");
        let dup_modal_title = resolve("dup-modal-title");
        let dup_readonly_error = resolve("dup-readonly-error");
        let dup_confirm_level_label = resolve("dup-confirm-level-label");
        let dup_level_quick = resolve("dup-level-quick");
        let dup_level_standard = resolve("dup-level-standard");
        let dup_level_sha256 = resolve("dup-level-sha256");
        let dup_level_byte = resolve("dup-level-byte");
        let dup_min_size_label = resolve("dup-min-size-label");
        let dup_min_size_any = resolve("dup-min-size-any");
        let dup_min_size_1kb = resolve("dup-min-size-1kb");
        let dup_min_size_1mb = resolve("dup-min-size-1mb");
        let dup_min_size_10mb = resolve("dup-min-size-10mb");
        let dup_start_scan = resolve("dup-start-scan");
        let dup_rescan = resolve("dup-rescan");
        let dup_stop_scan = resolve("dup-stop-scan");
        let dup_opt_subfolders = resolve("dup-opt-subfolders");
        let dup_opt_hidden = resolve("dup-opt-hidden");
        let dup_opt_ignore_empty = resolve("dup-opt-ignore-empty");
        let dup_opt_ignore_hardlinks = resolve("dup-opt-ignore-hardlinks");
        let dup_quick_warning = resolve("dup-quick-warning");
        let dup_quick_select_label = resolve("dup-quick-select-label");
        let dup_keep_oldest = resolve("dup-keep-oldest");
        let dup_keep_newest = resolve("dup-keep-newest");
        let dup_keep_shortest = resolve("dup-keep-shortest");
        let dup_clear_selection = resolve("dup-clear-selection");
        let dup_badge_oldest = resolve("dup-badge-oldest");
        let dup_badge_hardlink = resolve("dup-badge-hardlink");
        let dup_verify_partial = resolve("dup-verify-partial");
        let dup_verify_md5 = resolve("dup-verify-md5");
        let dup_verify_sha256 = resolve("dup-verify-sha256");
        let dup_verify_byte = resolve("dup-verify-byte");
        let dup_stage_walking = resolve("dup-stage-walking");
        let dup_stage_partial = resolve("dup-stage-partial");
        let dup_stage_full = resolve("dup-stage-full");
        let dup_stage_sha256 = resolve("dup-stage-sha256");
        let dup_stage_byte = resolve("dup-stage-byte");
        let dup_all_selected_warning = resolve("dup-all-selected-warning");
        let dup_delete_permanent = resolve("dup-delete-permanent");
        let dup_move_to_trash = resolve("dup-move-to-trash");
        let dup_confirm_perm_delete = resolve("dup-confirm-perm-delete");
        let dup_empty_idle = resolve("dup-empty-idle");
        let dup_empty_none = resolve("dup-empty-none");
        let dup_group_prefix = resolve("dup-group-prefix");
        let dup_copies_word = resolve("dup-copies-word");
        let dup_each_word = resolve("dup-each-word");
        let dup_selected_word = resolve("dup-selected-word");
        let dup_groups_found = resolve("dup-groups-found");
        let dup_reclaimable = resolve("dup-reclaimable");
        let dup_footer_prefix = resolve("dup-footer-prefix");
        let dup_cancelled = resolve("dup-cancelled");
        let dup_stale_skipped = resolve("dup-stale-skipped");
        let dup_last_copy_protected = resolve("dup-last-copy-protected");
        let dup_delete_done = resolve("dup-delete-done");
        let ctx_send_to = resolve("ctx-send-to");
        let ctx_shortcut_desktop = resolve("ctx-shortcut-desktop");
        let ctx_shortcut_here_unix = resolve("ctx-shortcut-here-unix");
        let ctx_shortcut_here_win = resolve("ctx-shortcut-here-win");
        let shortcut_desktop_missing = resolve("shortcut-desktop-missing");
        let filter_ext_placeholder = resolve("filter-ext-placeholder");
        let undo_action = resolve("undo-action");
        let undo_trash_action = resolve("undo-trash-action");
        let moved_to_trash_undo_hint = resolve("moved-to-trash-undo-hint");
        let undo_nothing_in_trash = resolve("undo-nothing-in-trash");
        let undo_rename_done = resolve("undo-rename-done");
        let mount_disk_image = resolve("mount-disk-image");
        let unmount_disk_image = resolve("unmount-disk-image");
        let eject_safely = resolve("eject-safely");
        let image_mounted = resolve("image-mounted");
        let drive_ejected = resolve("drive-ejected");
        let drive_free_label = resolve("drive-free-label");
        let drive_click_to_mount = resolve("drive-click-to-mount");
        let tip_split_view = resolve("tip-split-view");
        let close_split_pane = resolve("close-split-pane");
        let drag_move_prefix = resolve("drag-move-prefix");
        let drag_copy_prefix = resolve("drag-copy-prefix");
        let drag_extract_prefix = resolve("drag-extract-prefix");
        let drag_ctrl_copy_hint = resolve("drag-ctrl-copy-hint");
        let update_available_banner = resolve("update-available-banner");
        let update_download_btn = resolve("update-download-btn");
        let update_ignore_btn = resolve("update-ignore-btn");
        let update_check_btn = resolve("update-check-btn");
        let update_checking = resolve("update-checking");
        let update_up_to_date = resolve("update-up-to-date");
        let update_check_failed = resolve("update-check-failed");
        let update_auto_check_label = resolve("update-auto-check-label");
        let update_open_releases = resolve("update-open-releases");
        let tip_update_available = resolve("tip-update-available");
        let recent_files = resolve("recent-files");
        let prefs_recent_files_label = resolve("prefs-recent-files-label");
        let clear_recent_files = resolve("clear-recent-files");
        let remove_from_recent = resolve("remove-from-recent");
        let open_file_location = resolve("open-file-location");
        let open_target_location = resolve("open-target-location");
        let prefs_startup_location_label = resolve("prefs-startup-location-label");
        let startup_home = resolve("startup-home");
        let startup_last_visited = resolve("startup-last-visited");
        let startup_restore_session = resolve("startup-restore-session");
        let ntfs_object_name = resolve("ntfs-object-name");
        let ntfs_principals_label = resolve("ntfs-principals-label");
        let ntfs_edit_hint = resolve("ntfs-edit-hint");
        let ntfs_edit_active_hint = resolve("ntfs-edit-active-hint");
        let ntfs_edit_btn = resolve("ntfs-edit-btn");
        let ntfs_done_edit_btn = resolve("ntfs-done-edit-btn");
        let ntfs_add_btn = resolve("ntfs-add-btn");
        let ntfs_remove_btn = resolve("ntfs-remove-btn");
        let ntfs_permissions_for = resolve("ntfs-permissions-for");
        let ntfs_allow_col = resolve("ntfs-allow-col");
        let ntfs_deny_col = resolve("ntfs-deny-col");
        let ntfs_full_control = resolve("ntfs-full-control");
        let ntfs_list_folder = resolve("ntfs-list-folder");
        let ntfs_delete_modify = resolve("ntfs-delete-modify");
        let ntfs_inherited_badge = resolve("ntfs-inherited-badge");
        let ntfs_explicit_badge = resolve("ntfs-explicit-badge");
        let ntfs_owner_label = resolve("ntfs-owner-label");
        let ntfs_inheritance_label = resolve("ntfs-inheritance-label");
        let ntfs_inheritance_on = resolve("ntfs-inheritance-on");
        let ntfs_inheritance_off = resolve("ntfs-inheritance-off");
        let ntfs_add_placeholder = resolve("ntfs-add-placeholder");
        let ntfs_loading = resolve("ntfs-loading");
        let posix_owner_group_header = resolve("posix-owner-group-header");
        let posix_octal_symbolic_header = resolve("posix-octal-symbolic-header");
        let posix_presets_label = resolve("posix-presets-label");
        let posix_preset_default = resolve("posix-preset-default");
        let posix_preset_exec = resolve("posix-preset-exec");
        let posix_preset_private = resolve("posix-preset-private");
        let posix_preset_readonly = resolve("posix-preset-readonly");
        let posix_preset_group = resolve("posix-preset-group");
        let posix_preset_shared = resolve("posix-preset-shared");
        let posix_scope_col = resolve("posix-scope-col");
        let posix_summary_col = resolve("posix-summary-col");
        let posix_others_sub = resolve("posix-others-sub");
        let posix_special_bits_header = resolve("posix-special-bits-header");
        let posix_quick_action_header = resolve("posix-quick-action-header");
        let posix_recursive_header = resolve("posix-recursive-header");
        let posix_apply_recursive = resolve("posix-apply-recursive");
        let analyze_space = resolve("analyze-space");
        let tip_analyze_space = resolve("tip-analyze-space");
        let disk_scan_eyebrow = resolve("disk-scan-eyebrow");
        let disk_scan_title = resolve("disk-scan-title");
        let disk_scan_current_item = resolve("disk-scan-current-item");
        let disk_scan_files_checked = resolve("disk-scan-files-checked");
        let disk_scan_data_checked = resolve("disk-scan-data-checked");
        let disk_scan_elapsed = resolve("disk-scan-elapsed");
        let disk_scan_hint = resolve("disk-scan-hint");
        let disk_results_title = resolve("disk-results-title");
        let disk_root_crumb = resolve("disk-root-crumb");
        let disk_treemap_title = resolve("disk-treemap-title");
        let disk_top_consumers = resolve("disk-top-consumers");
        let disk_by_type = resolve("disk-by-type");
        let disk_mark_cleanup = resolve("disk-mark-cleanup");
        let disk_reanalyze = resolve("disk-reanalyze");
        let disk_clear_selection = resolve("disk-clear-selection");
        let disk_reclaim_suffix = resolve("disk-reclaim-suffix");
        let disk_mode_files = resolve("disk-mode-files");
        let disk_mode_folders = resolve("disk-mode-folders");
        let disk_cat_iso = resolve("disk-cat-iso");
        let disk_cat_build = resolve("disk-cat-build");
        let disk_cat_archives = resolve("disk-cat-archives");
        let disk_cat_media = resolve("disk-cat-media");
        let disk_cat_docs = resolve("disk-cat-docs");
        let disk_cat_other = resolve("disk-cat-other");
        let file_in_use_title = resolve("file-in-use-title");
        let file_in_use_desc_delete = resolve("file-in-use-desc-delete");
        let file_in_use_desc_rename = resolve("file-in-use-desc-rename");
        let file_in_use_desc_move = resolve("file-in-use-desc-move");
        let file_in_use_items_label = resolve("file-in-use-items-label");
        let file_in_use_holders_label = resolve("file-in-use-holders-label");
        let file_in_use_kind_app = resolve("file-in-use-kind-app");
        let file_in_use_kind_service = resolve("file-in-use-kind-service");
        let file_in_use_kind_system = resolve("file-in-use-kind-system");
        let file_in_use_unknown_holder = resolve("file-in-use-unknown-holder");
        let file_in_use_retry = resolve("file-in-use-retry");
        let file_in_use_skip_locked = resolve("file-in-use-skip-locked");
        let vault_backup_key_action = resolve("vault-backup-key-action");
        let vault_backup_key_banner = resolve("vault-backup-key-banner");
        let vault_backup_key_title = resolve("vault-backup-key-title");
        let vault_backup_key_auth_hint = resolve("vault-backup-key-auth-hint");
        let vault_backup_key_verify_btn = resolve("vault-backup-key-verify-btn");
        let vault_backup_key_warning = resolve("vault-backup-key-warning");
        let vault_backup_key_code_label = resolve("vault-backup-key-code-label");
        let vault_backup_key_dest_label = resolve("vault-backup-key-dest-label");
        let vault_backup_key_save_btn = resolve("vault-backup-key-save-btn");
        let vault_backup_key_copy_btn = resolve("vault-backup-key-copy-btn");
        let vault_backup_key_copied = resolve("vault-backup-key-copied");
        let vault_backup_key_saved = resolve("vault-backup-key-saved");
        let vault_recover_key_action = resolve("vault-recover-key-action");
        let vault_recover_key_title = resolve("vault-recover-key-title");
        let vault_recover_key_hint = resolve("vault-recover-key-hint");
        let vault_recover_key_file_label = resolve("vault-recover-key-file-label");
        let vault_recover_key_load_btn = resolve("vault-recover-key-load-btn");
        let vault_recover_key_submit_btn = resolve("vault-recover-key-submit-btn");
        let view_popover_layout = resolve("view-popover-layout");
        let view_popover_grid = resolve("view-popover-grid");
        let view_popover_details = resolve("view-popover-details");
        let view_popover_item_size = resolve("view-popover-item-size");
        let view_popover_show_hidden = resolve("view-popover-show-hidden");
        let view_popover_system_icons = resolve("view-popover-system-icons");
        let view_popover_group_grid = resolve("view-popover-group-grid");
        let view_popover_center_grid = resolve("view-popover-center-grid");
        let view_popover_show_extensions = resolve("view-popover-show-extensions");
        let sort_popover_title = resolve("sort-popover-title");
        let sort_folders_first = resolve("sort-folders-first");
        let sort_folders_mixed = resolve("sort-folders-mixed");
        let prefs_tab_appearance = resolve("prefs-tab-appearance");
        let appearance_reset_page = resolve("appearance-reset-page");
        let appearance_section_theme = resolve("appearance-section-theme");
        let appearance_section_font = resolve("appearance-section-font");
        let appearance_dark_style = resolve("appearance-dark-style");
        let appearance_dark_style_desc = resolve("appearance-dark-style-desc");
        let appearance_accent_color = resolve("appearance-accent-color");
        let appearance_accent_desc = resolve("appearance-accent-desc");
        let appearance_surface_tint = resolve("appearance-surface-tint");
        let appearance_surface_tint_desc = resolve("appearance-surface-tint-desc");
        let appearance_bg_image = resolve("appearance-bg-image");
        let appearance_bg_image_desc = resolve("appearance-bg-image-desc");
        let appearance_bg_opacity = resolve("appearance-bg-opacity");
        let appearance_bg_use_selected = resolve("appearance-bg-use-selected");
        let appearance_bg_remove = resolve("appearance-bg-remove");
        let appearance_icons_title = resolve("appearance-icons-title");
        let appearance_icons_desc = resolve("appearance-icons-desc");
        let appearance_font_title = resolve("appearance-font-title");
        let appearance_ui_scale = resolve("appearance-ui-scale");
        let appearance_list_density = resolve("appearance-list-density");
        let appearance_layout_title = resolve("appearance-layout-title");
        let appearance_reset_layout = resolve("appearance-reset-layout");
        let appearance_none = resolve("appearance-none");
        let layout_edit_tip = resolve("layout-edit-tip");
        let layout_edit_btn = resolve("layout-edit-btn");
        let layout_edit_banner = resolve("layout-edit-banner");
        let layout_edit_confirm = resolve("layout-edit-confirm");
        let layout_edit_reset = resolve("layout-edit-reset");
        let layout_edit_palette = resolve("layout-edit-palette");
        let layout_edit_drop_remove = resolve("layout-edit-drop-remove");
        let layout_panel_sidebar = resolve("layout-panel-sidebar");
        let layout_panel_inspector = resolve("layout-panel-inspector");
        let layout_panel_tabs = resolve("layout-panel-tabs");
        let layout_panel_actions = resolve("layout-panel-actions");
        let layout_dock_left = resolve("layout-dock-left");
        let layout_dock_right = resolve("layout-dock-right");
        let layout_dock_top = resolve("layout-dock-top");
        let layout_dock_bottom = resolve("layout-dock-bottom");
        let layout_dock_hide = resolve("layout-dock-hide");
        let layout_toggle_footer = resolve("layout-toggle-footer");
        let layout_spacer = resolve("layout-spacer");
        let audio_prev_track = resolve("audio-prev-track");
        let audio_next_track = resolve("audio-next-track");
        let audio_play = resolve("audio-play");
        let audio_pause = resolve("audio-pause");
        let audio_loading = resolve("audio-loading");
        let audio_track_label = resolve("audio-track-label");
        let audio_exit_hint = resolve("audio-exit-hint");
        let quicklook_unsaved_badge = resolve("quicklook-unsaved-badge");
        let quicklook_save = resolve("quicklook-save");
        let quicklook_saving = resolve("quicklook-saving");
        let quicklook_saved = resolve("quicklook-saved");
        let quicklook_discard = resolve("quicklook-discard");
        let quicklook_unsaved_prompt = resolve("quicklook-unsaved-prompt");
        let quicklook_save_and_continue = resolve("quicklook-save-and-continue");
        let quicklook_readonly_vault = resolve("quicklook-readonly-vault");
        let quicklook_readonly_archive = resolve("quicklook-readonly-archive");
        let quicklook_readonly_truncated = resolve("quicklook-readonly-truncated");
        let quicklook_readonly_encoding = resolve("quicklook-readonly-encoding");
        let quicklook_readonly_file = resolve("quicklook-readonly-file");
        let quicklook_loading = resolve("quicklook-loading");
        let quicklook_image_error = resolve("quicklook-image-error");
        let delete_checking_locks = resolve("delete-checking-locks");
        let delete_permanent_in_progress = resolve("delete-permanent-in-progress");
        let delete_trash_in_progress = resolve("delete-trash-in-progress");
        let delete_emptying_trash = resolve("delete-emptying-trash");
        let delete_items_removed = resolve("delete-items-removed");
        let delete_working_hint = resolve("delete-working-hint");
        let delete_already_running = resolve("delete-already-running");
        let delete_completed_notice = resolve("delete-completed-notice");
        let delete_cancelled_notice = resolve("delete-cancelled-notice");
        let delete_cancelling = resolve("delete-cancelling");
        let quicklook_minimize = resolve("quicklook-minimize");
        let quicklook_restore = resolve("quicklook-restore");
        let video_prev_clip = resolve("video-prev-clip");
        let video_next_clip = resolve("video-next-clip");
        let video_label = resolve("video-label");
        let video_loading = resolve("video-loading");
        let video_mute = resolve("video-mute");
        let video_unmute = resolve("video-unmute");
        let video_ffmpeg_missing = resolve("video-ffmpeg-missing");
        let video_external_hint = resolve("video-external-hint");
        let tip_view_options = resolve("tip-view-options");
        let tip_refresh = resolve("tip-refresh");
        let theme_silver_mist = resolve("theme-silver-mist");

        let inner = Box::leak(Box::new(StringsInner {
            language: lang,
            format,
            bundle,
        }));

        Self {
            inner,
            quick_access,
            drives,
            tags_and_system,
            documents,
            home,
            desktop,
            downloads,
            pictures,
            code_dev,
            starred,
            trash,
            preferences,
            search_placeholder,
            no_active_tab,
            follow_system,
            new_item,
            sort,
            hidden,
            folders,
            files,
            total_size,
            inspector_title,
            inspector_empty,
            permissions,
            modified,
            checksum,
            mime_type,
            selected_none,
            quicklook_hint,
            quicklook_title,
            pdf_page_label,
            pdf_prev_page,
            pdf_next_page,
            pdf_loading_page,
            pdf_password_protected,
            pdf_too_large,
            pdf_invalid_error,
            pdf_open_external,
            close,
            col_name,
            col_size,
            col_type,
            col_perms,
            col_modified,
            free_of,
            loading,
            empty_dir,
            go_back,
            retry,
            root_fs,
            dir_badge,
            file_badge,
            binary_preview_hint,
            deep_search,
            deep_search_title,
            deep_search_empty,
            search_name_label,
            search_containing_label,
            search_containing_placeholder,
            search_size_label,
            search_date_label,
            search_type_label,
            search_hidden_label,
            search_streaming_hint,
            search_any,
            search_today,
            search_last_7d,
            search_last_30d,
            search_type_code,
            search_type_docs,
            search_type_images,
            search_type_audio,
            search_type_video,
            search_type_archives,
            cmd_palette_title,
            cmd_palette_placeholder,
            cmd_palette_empty,
            cmd_palette_hint,
            cmd_cat_nav,
            cmd_cat_search,
            cmd_cat_files,
            cmd_cat_view,
            cmd_cat_tools,
            cmd_focus_quick_filter,
            cmd_search_containing,
            cmd_clear_filters,
            cmd_check_updates,
            cmd_toggle_theme,
            cmd_view_grid,
            cmd_view_list,
            quick_jump_title,
            quick_jump_placeholder,
            quick_jump_empty,
            quick_jump_hint,
            quick_jump_src_current,
            quick_jump_src_favorite,
            quick_jump_src_recent,
            quick_jump_src_subfolder,
            quick_jump_new_tab,
            notes_section_title,
            notes_placeholder,
            notes_add_tag_placeholder,
            notes_saved,
            notes_saving,
            notes_edit_action,
            notes_storage_sidecar,
            notes_storage_localdb,
            vault_locked_label,
            vault_unlocked_label,
            vault_lock_now,
            vault_unlock_btn,
            vault_unlock_hint,
            vault_password_placeholder,
            vault_invalid_password,
            vault_new_action,
            vault_encrypt_folder_action,
            vault_new_title,
            vault_name_label,
            vault_confirm_password,
            vault_password_mismatch,
            vault_autolock_label,
            vault_autolock_5m,
            vault_autolock_15m,
            vault_autolock_close,
            vault_create_btn,
            vault_lock_all_action,
            vault_metadata_hidden,
            vault_props_locked_notice,
            vault_ram_session_note,
            tg_drive_title,
            tg_cloud_section,
            p2p_title,
            p2p_ctx_send,
            p2p_tab_lan,
            p2p_tab_code,
            p2p_tab_session,
            p2p_tab_history,
            p2p_lan_visible,
            p2p_lan_no_peers,
            p2p_send_code_title,
            p2p_receive_code_title,
            p2p_generate_code,
            p2p_copy_code,
            p2p_connect_code,
            p2p_accept_receive,
            p2p_decline,
            p2p_disconnect,
            p2p_show_in_folder,
            p2p_footer_return,
            tg_new_btn,
            tg_my_drive,
            tg_recent,
            tg_starred,
            tg_archived,
            tg_trash,
            tg_backups,
            tg_storage_label,
            tg_storage_sub,
            tg_used_of_unlimited,
            tg_search_placeholder,
            tg_filter_all,
            tg_filter_docs,
            tg_filter_images,
            tg_filter_videos,
            tg_filter_audio,
            tg_filter_any_time,
            tg_filter_any_size,
            tg_upload_file,
            tg_new_folder,
            tg_download,
            tg_open,
            tg_star,
            tg_unstar,
            tg_archive,
            tg_unarchive,
            tg_restore,
            tg_empty_trash,
            tg_setup_title,
            tg_setup_subtitle,
            tg_open_my_telegram,
            tg_save_credentials,
            tg_change_credentials,
            tg_login_title,
            tg_login_qr_tab,
            tg_login_phone_tab,
            tg_login_qr_hint,
            tg_login_phone_placeholder,
            tg_login_send_code,
            tg_login_code_placeholder,
            tg_login_verify,
            tg_login_2fa_placeholder,
            tg_sign_out,
            tg_refresh,
            tg_empty_state,
            tg_backups_soon,
            searching,
            computing_hash,
            new_folder,
            new_file,
            rename,
            copy,
            cut,
            paste,
            move_to_trash,
            delete_permanent,
            confirm,
            cancel,
            create,
            name_label,
            invalid_name,
            confirm_trash_msg,
            confirm_delete_msg,
            vault_confirm_delete_msg,
            clipboard_copy_tag,
            clipboard_cut_tag,
            transferring,
            syncing_device,
            device_synced_safe,
            prefs_title,
            theme_label,
            lang_label,
            hero_card_label,
            decorations_label,
            default_view_label,
            view_grid,
            view_list,
            window_bar_native,
            window_bar_csd,
            pin_favorite,
            unpin_favorite,
            remove_favorite,
            empty_subdir,
            open_terminal,
            git_status_label,
            conflict_title,
            conflict_msg,
            conflict_rename,
            conflict_overwrite,
            conflict_skip,
            created,
            open_item,
            open_in_new_tab,
            copy_path,
            select_all,
            path_copied,
            properties,
            filter_all,
            filter_ext,
            directories_only,
            archive_readonly,
            grid_group_label,
            dirs_first_label,
            recursive_size_label,
            empty_trash,
            restore_item,
            confirm_empty_trash_msg,
            trash_emptied,
            trash_restored,
            location_label,
            copy_sha256,
            hash_copied,
            properties_header_prefix,
            prop_tab_general,
            prop_tab_security,
            prop_tab_history,
            prop_tab_metadata,
            prop_tab_permissions,
            prop_kind_label,
            prop_system_mime_label,
            prop_accessed_label,
            prop_quick_props,
            prop_readonly,
            prop_hidden,
            prop_advanced_settings,
            prop_confirm,
            prop_apply,
            prop_open_default,
            prop_owner,
            prop_group,
            prop_others,
            prop_octal_mode,
            prop_symlink_target,
            prop_archive_notice,
            prop_applied_notice,
            prop_pending_changes,
            prop_calculating,
            prop_sha_na_folders,
            prop_sha_computing,
            yes_label,
            no_label,
            ext_label,
            perm_read,
            perm_write,
            perm_execute,
            prefs_tab_general,
            about_tab,
            about_subtitle,
            about_version_label,
            about_developer_label,
            about_developer_value,
            about_contact_label,
            about_stage_label,
            about_stage_alpha,
            about_stage_beta,
            about_stage_stable,
            about_license_label,
            about_stack_label,
            about_copy_info,
            about_info_copied,
            prop_contents_label,
            prop_free_space_label,
            tip_new_tab,
            tip_close_tab,
            tip_language,
            tip_theme,
            tip_back,
            tip_forward,
            tip_up,
            tip_home,
            tip_edit_path,
            tip_deep_search,
            tip_view_grid,
            tip_view_list,
            tip_new_item,
            tip_group_folders,
            tip_zoom_out,
            tip_zoom_reset,
            tip_zoom_in,
            tip_sort,
            tip_sort_dir,
            tip_filter,
            tip_hidden,
            tip_terminal,
            tip_favorite,
            tip_inspector,
            tip_preferences,
            tip_toggle_sidebar,
            music,
            videos,
            public_dir,
            templates,
            filesystem_root,
            mount_drive,
            unmount_drive,
            unmounted_label,
            refresh_drives,
            tip_expand_home,
            open_as_root,
            set_as_wallpaper,
            wallpaper_applied,
            root_mode_badge,
            grid_center_label,
            grid_align_left,
            grid_align_center,
            tip_grid_alignment,
            tip_system_icons,
            perm_allow_exec,
            open_with,
            prop_tab_open_with,
            open_with_prompt,
            open_with_default_app,
            open_with_recommended_apps,
            open_with_other_apps,
            open_with_custom_hint,
            open_with_custom_placeholder,
            open_with_add_to_list,
            open_with_set_default,
            open_with_reset_default,
            open_with_open_once,
            open_with_loading,
            open_with_empty,
            open_with_saved,
            open_with_reset_done,
            open_with_pick_exec,
            br_title,
            br_menu_item,
            br_clear_rules,
            br_rules_header,
            br_preview_header,
            br_col_status,
            br_col_original,
            br_col_new,
            br_unchanged,
            br_skipped_folder,
            br_conflict_internal,
            br_conflict_external,
            br_invalid_name,
            br_replace_title,
            br_find_label,
            br_replace_label,
            br_where_label,
            br_scope_anywhere,
            br_scope_start_name,
            br_scope_end_name,
            br_scope_word_start,
            br_scope_word_end,
            br_scope_whole_word,
            br_match_case,
            br_first_only,
            br_advanced_regex,
            br_use_regex,
            br_remove_title,
            br_remove_first,
            br_remove_last,
            br_remove_text_label,
            br_remove_digits,
            br_remove_symbols,
            br_collapse_spaces,
            br_insert_title,
            br_insert_text_label,
            br_insert_pos_label,
            br_insert_start,
            br_insert_end,
            br_insert_offset_start,
            br_insert_offset_end,
            br_case_title,
            br_case_keep,
            br_case_upper,
            br_case_lower,
            br_case_title_words,
            br_case_sentence,
            br_number_title,
            br_number_append,
            br_number_prepend,
            br_number_replace,
            br_number_start,
            br_number_step,
            br_number_digits,
            br_number_sep,
            br_sort_label,
            br_sort_selection,
            br_sort_name_asc,
            br_sort_name_desc,
            br_sort_date_desc,
            br_sort_date_asc,
            br_sort_size_asc,
            br_sort_size_desc,
            br_media_title,
            br_media_exif_ymd,
            br_media_exif_datetime,
            br_media_exif_camera,
            br_media_id3_track,
            br_media_id3_artist,
            br_media_id3_album,
            br_media_id3_title,
            br_media_id3_year,
            br_media_loading,
            br_ext_title,
            br_ext_keep,
            br_ext_lower,
            br_ext_upper,
            br_ext_replace,
            br_ext_remove,
            br_include_folders,
            br_apply,
            br_applying,
            br_undo_last,
            br_readonly_error,
            arch_extract_here,
            arch_extract_subdir,
            arch_compress_as,
            arch_add_7z,
            arch_modal_title,
            arch_output_name,
            arch_destination,
            arch_format_label,
            arch_level_label,
            arch_format_7z,
            arch_format_zip,
            arch_format_tar,
            arch_format_targz,
            arch_format_tarxz,
            arch_format_tarbz2,
            arch_level_store,
            arch_level_min,
            arch_level_normal,
            arch_level_max,
            arch_tar_store_hint,
            arch_conflict_label,
            arch_conflict_rename,
            arch_conflict_overwrite,
            arch_conflict_skip,
            arch_split_label,
            arch_split_none,
            arch_split_custom,
            arch_split_placeholder,
            arch_split_invalid,
            arch_split_hint,
            arch_start_compress,
            arch_minimize,
            arch_restore,
            arch_compressing,
            arch_extracting,
            arch_done_compress,
            arch_done_extract,
            arch_cancelled,
            arch_password_title,
            arch_password_hint,
            arch_password_placeholder,
            arch_password_wrong,
            arch_password_submit,
            arch_password_toggle,
            dup_menu_action,
            dup_modal_title,
            dup_readonly_error,
            dup_confirm_level_label,
            dup_level_quick,
            dup_level_standard,
            dup_level_sha256,
            dup_level_byte,
            dup_min_size_label,
            dup_min_size_any,
            dup_min_size_1kb,
            dup_min_size_1mb,
            dup_min_size_10mb,
            dup_start_scan,
            dup_rescan,
            dup_stop_scan,
            dup_opt_subfolders,
            dup_opt_hidden,
            dup_opt_ignore_empty,
            dup_opt_ignore_hardlinks,
            dup_quick_warning,
            dup_quick_select_label,
            dup_keep_oldest,
            dup_keep_newest,
            dup_keep_shortest,
            dup_clear_selection,
            dup_badge_oldest,
            dup_badge_hardlink,
            dup_verify_partial,
            dup_verify_md5,
            dup_verify_sha256,
            dup_verify_byte,
            dup_stage_walking,
            dup_stage_partial,
            dup_stage_full,
            dup_stage_sha256,
            dup_stage_byte,
            dup_all_selected_warning,
            dup_delete_permanent,
            dup_move_to_trash,
            dup_confirm_perm_delete,
            dup_empty_idle,
            dup_empty_none,
            dup_group_prefix,
            dup_copies_word,
            dup_each_word,
            dup_selected_word,
            dup_groups_found,
            dup_reclaimable,
            dup_footer_prefix,
            dup_cancelled,
            dup_stale_skipped,
            dup_last_copy_protected,
            dup_delete_done,
            ctx_send_to,
            ctx_shortcut_desktop,
            ctx_shortcut_here_unix,
            ctx_shortcut_here_win,
            shortcut_desktop_missing,
            filter_ext_placeholder,
            undo_action,
            undo_trash_action,
            moved_to_trash_undo_hint,
            undo_nothing_in_trash,
            undo_rename_done,
            mount_disk_image,
            unmount_disk_image,
            eject_safely,
            image_mounted,
            drive_ejected,
            drive_free_label,
            drive_click_to_mount,
            tip_split_view,
            close_split_pane,
            drag_move_prefix,
            drag_copy_prefix,
            drag_extract_prefix,
            drag_ctrl_copy_hint,
            update_available_banner,
            update_download_btn,
            update_ignore_btn,
            update_check_btn,
            update_checking,
            update_up_to_date,
            update_check_failed,
            update_auto_check_label,
            update_open_releases,
            tip_update_available,
            recent_files,
            prefs_recent_files_label,
            clear_recent_files,
            remove_from_recent,
            open_file_location,
            open_target_location,
            prefs_startup_location_label,
            startup_home,
            startup_last_visited,
            startup_restore_session,
            ntfs_object_name,
            ntfs_principals_label,
            ntfs_edit_hint,
            ntfs_edit_active_hint,
            ntfs_edit_btn,
            ntfs_done_edit_btn,
            ntfs_add_btn,
            ntfs_remove_btn,
            ntfs_permissions_for,
            ntfs_allow_col,
            ntfs_deny_col,
            ntfs_full_control,
            ntfs_list_folder,
            ntfs_delete_modify,
            ntfs_inherited_badge,
            ntfs_explicit_badge,
            ntfs_owner_label,
            ntfs_inheritance_label,
            ntfs_inheritance_on,
            ntfs_inheritance_off,
            ntfs_add_placeholder,
            ntfs_loading,
            posix_owner_group_header,
            posix_octal_symbolic_header,
            posix_presets_label,
            posix_preset_default,
            posix_preset_exec,
            posix_preset_private,
            posix_preset_readonly,
            posix_preset_group,
            posix_preset_shared,
            posix_scope_col,
            posix_summary_col,
            posix_others_sub,
            posix_special_bits_header,
            posix_quick_action_header,
            posix_recursive_header,
            posix_apply_recursive,
            analyze_space,
            tip_analyze_space,
            disk_scan_eyebrow,
            disk_scan_title,
            disk_scan_current_item,
            disk_scan_files_checked,
            disk_scan_data_checked,
            disk_scan_elapsed,
            disk_scan_hint,
            disk_results_title,
            disk_root_crumb,
            disk_treemap_title,
            disk_top_consumers,
            disk_by_type,
            disk_mark_cleanup,
            disk_reanalyze,
            disk_clear_selection,
            disk_reclaim_suffix,
            disk_mode_files,
            disk_mode_folders,
            disk_cat_iso,
            disk_cat_build,
            disk_cat_archives,
            disk_cat_media,
            disk_cat_docs,
            disk_cat_other,
            file_in_use_title,
            file_in_use_desc_delete,
            file_in_use_desc_rename,
            file_in_use_desc_move,
            file_in_use_items_label,
            file_in_use_holders_label,
            file_in_use_kind_app,
            file_in_use_kind_service,
            file_in_use_kind_system,
            file_in_use_unknown_holder,
            file_in_use_retry,
            file_in_use_skip_locked,
            vault_backup_key_action,
            vault_backup_key_banner,
            vault_backup_key_title,
            vault_backup_key_auth_hint,
            vault_backup_key_verify_btn,
            vault_backup_key_warning,
            vault_backup_key_code_label,
            vault_backup_key_dest_label,
            vault_backup_key_save_btn,
            vault_backup_key_copy_btn,
            vault_backup_key_copied,
            vault_backup_key_saved,
            vault_recover_key_action,
            vault_recover_key_title,
            vault_recover_key_hint,
            vault_recover_key_file_label,
            vault_recover_key_load_btn,
            vault_recover_key_submit_btn,
            view_popover_layout,
            view_popover_grid,
            view_popover_details,
            view_popover_item_size,
            view_popover_show_hidden,
            view_popover_system_icons,
            view_popover_group_grid,
            view_popover_center_grid,
            view_popover_show_extensions,
            sort_popover_title,
            sort_folders_first,
            sort_folders_mixed,
            prefs_tab_appearance,
            appearance_reset_page,
            appearance_section_theme,
            appearance_section_font,
            appearance_dark_style,
            appearance_dark_style_desc,
            appearance_accent_color,
            appearance_accent_desc,
            appearance_surface_tint,
            appearance_surface_tint_desc,
            appearance_bg_image,
            appearance_bg_image_desc,
            appearance_bg_opacity,
            appearance_bg_use_selected,
            appearance_bg_remove,
            appearance_icons_title,
            appearance_icons_desc,
            appearance_font_title,
            appearance_ui_scale,
            appearance_list_density,
            appearance_layout_title,
            appearance_reset_layout,
            appearance_none,
            layout_edit_tip,
            layout_edit_btn,
            layout_edit_banner,
            layout_edit_confirm,
            layout_edit_reset,
            layout_edit_palette,
            layout_edit_drop_remove,
            layout_panel_sidebar,
            layout_panel_inspector,
            layout_panel_tabs,
            layout_panel_actions,
            layout_dock_left,
            layout_dock_right,
            layout_dock_top,
            layout_dock_bottom,
            layout_dock_hide,
            layout_toggle_footer,
            layout_spacer,
            audio_prev_track,
            audio_next_track,
            audio_play,
            audio_pause,
            audio_loading,
            audio_track_label,
            audio_exit_hint,
            quicklook_unsaved_badge,
            quicklook_save,
            quicklook_saving,
            quicklook_saved,
            quicklook_discard,
            quicklook_unsaved_prompt,
            quicklook_save_and_continue,
            quicklook_readonly_vault,
            quicklook_readonly_archive,
            quicklook_readonly_truncated,
            quicklook_readonly_encoding,
            quicklook_readonly_file,
            quicklook_loading,
            quicklook_image_error,
            delete_checking_locks,
            delete_permanent_in_progress,
            delete_trash_in_progress,
            delete_emptying_trash,
            delete_items_removed,
            delete_working_hint,
            delete_already_running,
            delete_completed_notice,
            delete_cancelled_notice,
            delete_cancelling,
            quicklook_minimize,
            quicklook_restore,
            video_prev_clip,
            video_next_clip,
            video_label,
            video_loading,
            video_mute,
            video_unmute,
            video_ffmpeg_missing,
            video_external_hint,
            tip_view_options,
            tip_refresh,
            theme_silver_mist,
        }
    }
}

fn ftl_source(lang: Language) -> &'static str {
    match lang {
        Language::EnUs => FTL_EN_US,
        Language::PtBr => FTL_PT_BR,
        Language::EsEs => FTL_ES_ES,
        Language::FrFr => FTL_FR_FR,
        Language::DeDe => FTL_DE_DE,
        Language::ItIt => FTL_IT_IT,
    }
}

fn locale_format_spec(lang: Language) -> LocaleFormatSpec {
    match lang {
        Language::PtBr => LocaleFormatSpec {
            thousands_sep: '.',
            months_short: [
                "Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez",
            ],
        },
        Language::EnUs => LocaleFormatSpec {
            thousands_sep: ',',
            months_short: [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ],
        },
        Language::EsEs => LocaleFormatSpec {
            thousands_sep: '.',
            months_short: [
                "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic",
            ],
        },
        Language::FrFr => LocaleFormatSpec {
            thousands_sep: ' ',
            months_short: [
                "Jan", "Fév", "Mar", "Avr", "Mai", "Jun", "Jul", "Aoû", "Sep", "Oct", "Nov", "Déc",
            ],
        },
        Language::DeDe => LocaleFormatSpec {
            thousands_sep: '.',
            months_short: [
                "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez",
            ],
        },
        Language::ItIt => LocaleFormatSpec {
            thousands_sep: '.',
            months_short: [
                "Gen", "Feb", "Mar", "Apr", "Mag", "Giu", "Lug", "Ago", "Set", "Ott", "Nov", "Dic",
            ],
        },
    }
}

fn build_bundle(lang: Language) -> FluentBundle<FluentResource> {
    let langid: LanguageIdentifier = lang
        .bcp47()
        .parse()
        .expect("embedded BCP-47 locale identifier must parse");
    let mut bundle = FluentBundle::new_concurrent(vec![langid]);
    // Disable Unicode BiDi isolation marks so Iced renders cleanly without box glyphs.
    bundle.set_use_isolating(false);
    let res = FluentResource::try_new(ftl_source(lang).to_owned())
        .expect("embedded FTL resource must parse cleanly");
    bundle
        .add_resource(res)
        .expect("embedded FTL resource has no duplicate IDs");
    bundle
}

fn try_format_in_bundle(
    bundle: &FluentBundle<FluentResource>,
    id: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    let msg = bundle.get_message(id)?;
    let pattern = msg.value()?;
    let mut errors = Vec::new();
    let formatted = bundle.format_pattern(pattern, args, &mut errors);
    if errors.is_empty() {
        Some(formatted.into_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluent_syntax::ast::{Entry, Expression, InlineExpression, PatternElement};
    use std::collections::{BTreeMap, BTreeSet};

    fn collect_ftl_keys_and_vars(source: &str) -> BTreeMap<String, BTreeSet<String>> {
        let ast = fluent_syntax::parser::parse(source).expect("FTL must parse");
        let mut out = BTreeMap::new();
        for entry in ast.body {
            if let Entry::Message(msg) = entry {
                let mut vars = BTreeSet::new();
                if let Some(pattern) = msg.value {
                    collect_pattern_vars(&pattern.elements, &mut vars);
                }
                out.insert(msg.id.name.to_owned(), vars);
            }
        }
        out
    }

    fn collect_pattern_vars<S: AsRef<str>>(
        elements: &[PatternElement<S>],
        vars: &mut BTreeSet<String>,
    ) {
        for elem in elements {
            if let PatternElement::Placeable { expression } = elem {
                collect_expr_vars(expression, vars);
            }
        }
    }

    fn collect_expr_vars<S: AsRef<str>>(expr: &Expression<S>, vars: &mut BTreeSet<String>) {
        match expr {
            Expression::Select { selector, variants } => {
                collect_inline_vars(selector, vars);
                for variant in variants {
                    collect_pattern_vars(&variant.value.elements, vars);
                }
            }
            Expression::Inline(inline) => collect_inline_vars(inline, vars),
        }
    }

    fn collect_inline_vars<S: AsRef<str>>(
        inline: &InlineExpression<S>,
        vars: &mut BTreeSet<String>,
    ) {
        if let InlineExpression::VariableReference { id } = inline {
            vars.insert(id.name.as_ref().to_owned());
        }
    }

    #[test]
    fn all_locales_match_canonical_keys_and_variables() {
        let base = collect_ftl_keys_and_vars(ftl_source(Language::EnUs));
        assert!(!base.is_empty());

        for lang in Language::ALL {
            let cur = collect_ftl_keys_and_vars(ftl_source(lang));
            let missing: Vec<_> = base.keys().filter(|k| !cur.contains_key(*k)).collect();
            let extra: Vec<_> = cur.keys().filter(|k| !base.contains_key(*k)).collect();
            assert!(
                missing.is_empty(),
                "{} missing keys: {missing:?}",
                lang.bcp47()
            );
            assert!(extra.is_empty(), "{} extra keys: {extra:?}", lang.bcp47());

            for (key, base_vars) in &base {
                let cur_vars = &cur[key];
                assert_eq!(
                    cur_vars,
                    base_vars,
                    "{} variable mismatch for key '{key}'",
                    lang.bcp47()
                );
            }

            let strings = Strings::for_language(lang);
            assert_ne!(strings.format_items_count(1), "");
            assert_ne!(strings.format_items_count(5), "");
            assert_ne!(strings.format_folders_count(2), "");
            assert_ne!(strings.format_files_count(3), "");
            assert_ne!(strings.format_shortcuts_created(1), "");
            assert_ne!(strings.format_shortcuts_created(3), "");
            assert_ne!(strings.format_undo_restored(1), "");
            assert_ne!(strings.format_undo_restored(3), "");
            assert_ne!(strings.format_selected_multi(2, "4.0 KB"), "");
            assert_ne!(strings.format_exact_bytes(1024), "");
            assert_ne!(strings.format_age(SystemTime::now()), "");
            assert_ne!(strings.format_timestamp_short(SystemTime::now()), "");
        }
    }

    #[test]
    fn resolves_locale_tags_and_plural_forms() {
        assert_eq!(
            Language::from_locale_tag("pt_BR.UTF-8"),
            Some(Language::PtBr)
        );
        assert_eq!(Language::from_locale_tag("es-419"), Some(Language::EsEs));
        assert_eq!(Language::from_locale_tag("de"), Some(Language::DeDe));
        assert_eq!(Language::from_locale_tag("unknown"), None);

        let pt = Strings::for_language(Language::PtBr);
        assert_eq!(pt.format_items_count(1), "1 item");
        assert_eq!(pt.format_items_count(4), "4 itens");
        assert_eq!(pt.format_grouped(14_931_200), "14.931.200");

        let en = Strings::for_language(Language::EnUs);
        assert_eq!(en.format_items_count(1), "1 item");
        assert_eq!(en.format_items_count(4), "4 items");
        assert_eq!(en.format_grouped(14_931_200), "14,931,200");

        let de = Strings::for_language(Language::DeDe);
        assert_eq!(de.format_items_count(1), "1 Element");
        assert_eq!(de.format_items_count(4), "4 Elemente");
    }
}
