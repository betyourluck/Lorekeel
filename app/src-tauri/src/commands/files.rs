//! ファイルとフォルダ — 会話ログの保存・フォルダ選択・OS で開く。

use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::commands::saves::resolve_pkg_dir;

/// ログの既定置き場: `app_data_dir/logs`。設定でフォルダを指定しなければここへ書く。
pub(crate) fn default_log_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("logs"))
}

/// 有効なログフォルダを解決する (指定が空なら既定へ)。
pub(crate) fn resolve_log_dir(app: &tauri::AppHandle, folder: &str) -> Result<PathBuf, String> {
    if folder.trim().is_empty() {
        default_log_dir(app).ok_or_else(|| "アプリデータ置き場を解決できません".to_string())
    } else {
        Ok(PathBuf::from(folder.trim()))
    }
}

/// 既定ログフォルダのパス (設定ダイアログの placeholder 表示用)。
#[tauri::command]
pub(crate) fn get_default_log_dir(app: tauri::AppHandle) -> String {
    default_log_dir(&app).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 会話ログを 1 テキストファイルへ保存する。ファイル名は frontend が組む
/// (日時 + パッケージ名。locale-aware な日時整形は JS 側が得意)。返り値は書いた絶対パス。
/// **ファイル名はパス要素を含まない単一名に限る** (トラバーサル遮断 = zip 展開と同じ思想)。
#[tauri::command]
pub(crate) fn save_log_file(
    app: tauri::AppHandle,
    folder: String,
    file_name: String,
    content: String,
) -> Result<String, String> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return Err("不正なファイル名です".to_string());
    }
    let dir = resolve_log_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    let path = dir.join(&file_name);
    std::fs::write(&path, content).map_err(|e| format!("書き込みに失敗しました: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// パッケージフォルダを OS のフォルダ選択ダイアログで選ばせる (パッケージ一覧の「参照」)。
/// tauri-plugin-dialog を足さず rfd (ネイティブダイアログ) を custom command で完結させる
/// (open_log_folder が tauri-plugin-shell を避けたのと同じ「追加権限ゼロ」方針)。**同期コマンド
/// ゆえメインスレッドで走る** (Tauri v2) — モーダルダイアログのメッセージポンプが正しく回る。
/// `start` が実在フォルダなら初期ディレクトリに使う (前回追加したパッケージの親フォルダ)。
/// 返り値は選ばれた絶対パス、キャンセルなら None。
#[tauri::command]
pub(crate) fn pick_package_folder(start: Option<String>) -> Option<String> {
    let mut dialog = rfd::FileDialog::new().set_title("パッケージフォルダを選択");
    if let Some(dir) = start
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new)
        .filter(|p| p.is_dir())
    {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder().map(|p| p.to_string_lossy().into_owned())
}

/// ログフォルダを OS のファイルマネージャで開く (設定ダイアログのボタン)。
#[tauri::command]
pub(crate) fn open_log_folder(app: tauri::AppHandle, folder: String) -> Result<(), String> {
    let dir = resolve_log_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    open_in_file_manager(&dir)
}

/// パッケージのフォルダを OS 標準のファイルマネージャで開く (一覧の「フォルダ」ボタン)。
///
/// 中身を直接いじって遊ぶ (改変・自作の下敷きにする) ための導線。パスは一覧が持つ登録済みの
/// ものなので、`list_packages` と**同じ解決** (`resolve_pkg_dir`) を通して同じ場所を指す。
/// 実在するフォルダのときだけ開く (存在しないパスをファイルマネージャに渡さない)。
///
/// 留意 (spec 17): 書庫から取得したパッケージを手で書き換えると tree_hash が変わり、
/// 更新時に「編集されています」の警告が出る (上書きで自分の改変が消えるのを防ぐ守り)。
#[tauri::command]
pub(crate) fn open_package_folder(path: String) -> Result<(), String> {
    let dir = resolve_pkg_dir(&path);
    if !dir.is_dir() {
        return Err(format!("フォルダが見つかりません: {}", dir.display()));
    }
    open_in_file_manager(&dir)
}

/// フォルダを OS 標準のファイルマネージャで開く (プラットフォーム別)。
pub(crate) fn open_in_file_manager(dir: &Path) -> Result<(), String> {
    os_open(&dir.to_string_lossy()).map_err(|e| format!("フォルダを開けません: {e}"))
}

/// フォルダ or URL を OS 標準ハンドラ (ファイルマネージャ / 既定ブラウザ) で開く。
/// tauri-plugin-shell を足さず std::process で完結させる (custom command ゆえ追加権限不要)。
/// Windows の `explorer <url>` / macOS の `open <url>` / Linux の `xdg-open <url>` は
/// いずれも URL を既定ブラウザへ委譲する。explorer は成功時も非0を返すので spawn の成否だけ見る。
pub(crate) fn os_open(target: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("開けません: {e}"))
}

/// URL を既定ブラウザで開く (更新通知のクリック等)。http/https のみ受理。
/// URL は呼び出し側 (フロント) が持つ設定値 = 配布サイト。API 応答由来の URL は開かない
/// (攻撃者が誘導する外部 URL を踏まない — 開くのは常にユーザーが登録した siteUrl)。
#[tauri::command]
pub(crate) fn open_external_url(url: String) -> Result<(), String> {
    let u = url.trim();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("http:// または https:// の URL のみ開けます".to_string());
    }
    os_open(u)
}
