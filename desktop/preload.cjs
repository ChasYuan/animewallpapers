const { contextBridge, ipcRenderer } = require('electron');
const commands = new Set([
  'set_window_theme',
  'has_saved_account_login', 'restore_account_login',
  'get_account_vote_scope', 'get_account_vote_availability', 'review_account_vote', 'confirm_account_vote', 'cancel_account_vote_review',
  'open_post_link', 'close_webpage_window', 'prepare_site_api', 'get_webpage_session_security', 'get_webpage_account_recovery',
  'launch_recovery_profile',
  'get_account_read_status', 'connect_account_read', 'disconnect_account_read', 'cancel_account_read', 'get_login_persistence_notice',
  'get_account_mirror', 'refresh_account_mirror', 'continue_account_mirror',
  'probe_account_post', 'verify_account_mirror', 'probe_account_unvoted', 'probe_account_pagination',
  'begin_account_previews',
  'get_account_sync_history', 'clear_account_sync_history', 'inspect_account_sync',
  'get_recovery_selection', 'review_recovery_selection', 'confirm_recovery_selection', 'cancel_recovery_selection',
  'open_database_snapshot_directory', 'get_database_snapshots', 'create_database_snapshot', 'verify_database_snapshot', 'rehearse_database_snapshot', 'create_snapshot_preview_backup', 'verify_snapshot_preview_backup', 'rehearse_snapshot_preview_backup', 'get_recovery_profiles', 'create_recovery_profile', 'create_database_recovery_profile', 'verify_recovery_profile',
  'suggest_tags', 'cancel_tag_suggestions', 'get_uploader_profile',
  'get_preview_cache_status', 'get_capabilities', 'get_settings', 'get_running_build', 'list_posts',
  'cancel_list_request', 'cancel_requests', 'acquire_preview', 'release_preview',
  'acquire_viewer_sample', 'acquire_viewer_image',
  'set_preview_priority', 'get_preview_failure', 'save_rating', 'save_display',
  'save_cache_limit', 'clear_preview_cache', 'save_search', 'get_saved_searches',
  'change_saved_search', 'checkpoint_navigation', 'restore_navigation', 'is_local_favorite',
  'add_local_favorite', 'remove_local_favorite', 'remove_local_favorites', 'get_local_favorites',
  'begin_favorite_previews', 'load_favorite_preview', 'cancel_favorite_previews', 'reopen_saved_post',
  'release_saved_post', 'cancel_saved_post', 'record_view', 'get_view_history',
  'clear_view_history', 'get_search_history', 'clear_search_history', 'get_download_preference',
  'save_download_preference', 'get_favorite_export_directory', 'use_default_favorite_export_directory', 'export_local_favorites',
  'choose_favorite_export_directory', 'preview_favorite_import', 'import_local_favorites',
  'save_post_preview', 'save_post_sample', 'save_post_jpeg', 'save_post_original', 'get_download_tasks',
  'get_download_activity', 'get_download_recovery', 'verify_download', 'cancel_download', 'retry_download',
  'choose_download_directory', 'get_download_directory', 'get_download_directory_preferences', 'use_default_download_directory',
  'open_download_file', 'open_download_directory',
  'remember_download_directory', 'review_download_history', 'clear_download_history', 'cancel_download_history_review',
]);
// 独立副本不递归启动其他副本；其他恢复材料仍由原界面管理。
if (typeof process === 'undefined' || !process.argv.includes('--animewallpaper-custom-titlebar')) commands.delete('set_window_theme');
if (typeof process !== 'undefined' && process.argv.includes('--animewallpaper-recovery-window')) commands.delete('launch_recovery_profile');
contextBridge.exposeInMainWorld('animeDesktop', Object.freeze({
  version: 1,
  supports: command => commands.has(command),
  onSiteApiReady: callback => {
    if (typeof callback !== 'function') return () => {};
    const listener = (_event, site) => { if (site === 'konachan') callback(site); };
    ipcRenderer.on('desktop:site-api-ready', listener);
    return () => ipcRenderer.removeListener('desktop:site-api-ready', listener);
  },
  invoke: async (command, args) => {
    if (!commands.has(command)) throw { code: 'migration_pending', message: '此操作尚未接入迁移入口，请使用原日常版本。' };
    const response = await ipcRenderer.invoke('desktop:invoke', command, args);
    if (response.error) throw response.error;
    return response.result;
  },
}));
