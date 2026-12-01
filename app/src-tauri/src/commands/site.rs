//! 配布サイト「書庫」(spec 05 Phase C) とパッケージ更新 (spec 17 Phase C)・アプリの更新確認。

use std::path::Path;

use harness::read_manifest;
use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::{site, update};
use crate::commands::saves::resolve_pkg_dir;
use crate::session::SharedSession;

/// 書庫 API `/api/packages` の一覧 1 項目 (サーバ応答の写し。outcast Spec 23)。
/// 必須フィールドで受ける — 形が合わなければ沈黙の空欄でなくエラーにする (寛容な
/// deserialize は失敗を隠す)。サーバ側の追加フィールドは serde が黙って無視する。
#[derive(Serialize, Deserialize)]
pub(crate) struct RemotePackage {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) category: String,
    /// 性・流血描写の自己申告。倫理制約の強い LLM ではプレイできない可能性の目印。
    pub(crate) is_mature: bool,
    pub(crate) file_size: i64,
    pub(crate) uploader_display_name: String,
    pub(crate) download_count: i64,
    pub(crate) avg_rating: Option<f64>,
    pub(crate) review_count: i64,
    /// 作者が納本時に自己申告する対応 Kataribe バージョン (例 "v0.2.0")。未申告なら None
    /// (Option ゆえ古い版の書庫や未申告パッケージでも deserialize は通る)。
    pub(crate) kataribe_version: Option<String>,
    /// 配布物 (正規化済み zip) の sha256 (spec 17 機構②)。install 時の一致検証と
    /// 更新検知の一次ソース。未対応の古い書庫/自前サーバは None (更新検知は静かに無効)。
    #[serde(default)]
    pub(crate) sha256: Option<String>,
    /// 配布物の差し替え日時 (ISO8601)。更新バッジの hover 表示に使う人間値
    /// (版番号はサーバに無い = manifest 非 parse 原則の維持。spec 17 表示設計)。
    #[serde(default)]
    pub(crate) file_updated_at: Option<String>,
}

/// 書庫の一覧応答 (items + ページネーション)。
#[derive(Serialize, Deserialize)]
pub(crate) struct RemoteList {
    pub(crate) items: Vec<RemotePackage>,
    pub(crate) total: i64,
    pub(crate) page: i64,
    pub(crate) page_size: i64,
}

/// サイト URL を検証して正規形 (末尾スラッシュなし) に整える。
pub(crate) fn normalize_site_url(site_url: &str) -> Result<String, String> {
    let base = site_url.trim().trim_end_matches('/').to_string();
    if base.starts_with("http://") || base.starts_with("https://") {
        Ok(base)
    } else {
        Err("サイト URL は http:// または https:// で始めてください".to_string())
    }
}

/// 書庫クライアント (一覧 fetch / zip DL 共用)。呼び出しはユーザー操作の頻度なので都度生成。
pub(crate) fn site_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗: {e}"))
}

/// 配布サイトのパッケージ一覧を取得する (無認証の公開 API)。
/// q/category/sort は空文字なら送らない (サーバ既定 = 全件・新着順)。
#[tauri::command]
pub(crate) async fn fetch_site_packages(
    site_url: String,
    page: Option<i64>,
    q: Option<String>,
    category: Option<String>,
    sort: Option<String>,
) -> Result<RemoteList, String> {
    let base = normalize_site_url(&site_url)?;
    let mut query: Vec<(&str, String)> = vec![("page", page.unwrap_or(1).max(1).to_string())];
    if let Some(v) = q.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        query.push(("q", v));
    }
    if let Some(v) = category.filter(|s| !s.is_empty()) {
        query.push(("category", v));
    }
    if let Some(v) = sort.filter(|s| !s.is_empty()) {
        query.push(("sort", v));
    }
    let res = site_client()?
        .get(format!("{base}/api/packages"))
        .query(&query)
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("配布サイトがエラーを返しました: {}", res.status()));
    }
    res.json::<RemoteList>()
        .await
        .map_err(|e| format!("一覧の形式が読めません (配布サイトではない URL の可能性): {e}"))
}

/// アプリ更新情報 API (`GET /api/app`) の応答。必要なフィールドだけ拾い残りは無視。
#[derive(Deserialize)]
pub(crate) struct AppInfo {
    /// 配布が有効か (サーバがリリースを取り下げていれば false → 通知しない)。
    #[serde(default)]
    pub(crate) available: bool,
    /// 配布サイトの最新版タグ。例 "v0.3.3"。
    #[serde(default)]
    pub(crate) version: String,
}

/// フロントへ返す更新判定 (表示は提示層が決める)。
#[derive(Serialize)]
pub(crate) struct AppUpdateStatus {
    /// 現在版が配布版より古く、かつ配布が有効なら true (= 「最新版があります」を出す)。
    pub(crate) update_available: bool,
    /// 配布サイトの最新版 (表示用)。例 "v0.3.3"。
    pub(crate) latest_version: String,
}

/// "v0.3.3" / "0.3.3" 等を数値成分列 `[0, 3, 3]` へ。`v`/`V` 前置は剥がし、各成分は
/// 先頭の連続する数字だけを採る (`3-rc1` → 3)。非数値・欠損は 0 扱いで比較を壊さない。
pub(crate) fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|p| {
            let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u64>().unwrap_or(0)
        })
        .collect()
}

/// `latest` が `current` より新しいか。成分ごとに数値比較し、長さ違いは 0 埋め
/// (`0.3` と `0.3.0` は同値)。純関数 = PoC でテストする更新判定の核。
pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse_version(latest), parse_version(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// 配布サイトの最新版を問い合わせ、現在版 (git タグ = フロントの `__APP_VERSION__`) と比較する。
/// `current_version` が空 (タグ無しの開発ビルド) の時は判定不能 = 通知しない。
/// オフライン/未設定サイトはエラーを返すのでフロントが静かに握り潰す (更新通知は非必須)。
#[tauri::command]
pub(crate) async fn fetch_app_update(
    site_url: String,
    current_version: String,
) -> Result<AppUpdateStatus, String> {
    let base = normalize_site_url(&site_url)?;
    let res = site_client()?
        .get(format!("{base}/api/app"))
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("配布サイトがエラーを返しました: {}", res.status()));
    }
    let info = res
        .json::<AppInfo>()
        .await
        .map_err(|e| format!("更新情報の形式が読めません: {e}"))?;
    let update_available = info.available
        && !current_version.trim().is_empty()
        && is_newer(&info.version, &current_version);
    Ok(AppUpdateStatus {
        update_available,
        latest_version: info.version,
    })
}

/// 取得結果 (packagePaths へ登録する絶対パス + 表示用 title)。
#[derive(Serialize)]
pub(crate) struct InstalledPackage {
    pub(crate) path: String,
    pub(crate) title: String,
    /// 出所メタ (spec 17) を書けなかったときの理由。パッケージは使えるが**更新検知が効かない**
    /// (「更新あり」バッジが永久に出ない) ので、eprintln だけで済ませず frontend がトーストへ
    /// (failures #98 の棚卸し)。正常時は None。
    pub(crate) warning: Option<String>,
}

/// DL 受入上限 — サーバのファイル上限 100MB + 余裕 (無限ストリームへの蓋)。
pub(crate) const MAX_DOWNLOAD_BYTES: u64 = 110 * 1024 * 1024;

/// パッケージ zip を `tmp` へストリーム DL する (新規取得・更新の共用)。上限超過で即中断。
pub(crate) async fn download_package_zip(base: &str, id: &str, tmp: &Path) -> Result<(), String> {
    let mut res = site_client()?
        .get(format!("{base}/api/packages/{id}/download"))
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("ダウンロードに失敗しました: {}", res.status()));
    }
    let mut out =
        std::fs::File::create(tmp).map_err(|e| format!("一時ファイルを作成できません: {e}"))?;
    let mut written: u64 = 0;
    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| format!("ダウンロード中に切断されました: {e}"))?
    {
        written += chunk.len() as u64;
        if written > MAX_DOWNLOAD_BYTES {
            return Err("ファイルが大きすぎます (110MB 超)".to_string());
        }
        std::io::Write::write_all(&mut out, &chunk)
            .map_err(|e| format!("一時ファイルへの書き込みに失敗: {e}"))?;
    }
    Ok(())
}

/// 配布サイトからパッケージ zip を DL し、検証・展開して packages 置き場に据える。
/// 展開先は `app_data_dir/packages/<フォルダ名>` (spec 07 saves と同じ流儀 — repo を汚さず、
/// 配布 zip の差し替えでも消えない)。zip 検証は `site::extract_package_zip`
/// (クライアント側でも zip slip 遮断 = サーバを信用しない二層)。
#[tauri::command]
pub(crate) async fn install_site_package(
    app: tauri::AppHandle,
    site_url: String,
    id: String,
    sha256: Option<String>,
) -> Result<InstalledPackage, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("アプリデータ置き場を解決できません: {e}"))?;
    install_from_site(&site_url, &id, sha256.as_deref(), &data_dir).await
}

/// install_site_package の本体 (Tauri 非依存 = 実サーバ相手の統合テストが書ける)。
/// `expected_sha256` はサーバ申告 (一覧の `RemotePackage.sha256`、spec 17 rev2 A-1) —
/// Some なら受信バイト列の自前計算と一致検証し、不一致は DL 破損として中止する
/// (壊れた基準を SourceMeta に記録すると更新検知が恒常的に狂うため)。None (古い書庫) は
/// 検証なしで自前計算値を記録する。
pub(crate) async fn install_from_site(
    site_url: &str,
    id: &str,
    expected_sha256: Option<&str>,
    data_dir: &Path,
) -> Result<InstalledPackage, String> {
    let base = normalize_site_url(site_url)?;
    // id は URL 片に乗る。UUID の字種 (hex + ハイフン) のみ許す。
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("不正なパッケージ id です".to_string());
    }

    let packages_dir = data_dir.join("packages");
    let dl_dir = data_dir.join("downloads");
    std::fs::create_dir_all(&packages_dir).map_err(|e| format!("展開先を作成できません: {e}"))?;
    std::fs::create_dir_all(&dl_dir).map_err(|e| format!("一時置き場を作成できません: {e}"))?;
    let tmp = dl_dir.join(format!("{id}.zip.part"));

    // --- DL (ストリームで一時ファイルへ。上限超過で即中断) ---
    if let Err(e) = download_package_zip(&base, id, &tmp).await {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    // --- 受信バイト列の指紋 (spec 17 rev2 A-1) ---
    // サーバ申告 (一覧の sha256) と一致検証してから基準として採用する。不一致 = DL 破損。
    let content_hash = match update::sha256_file(&tmp) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("ダウンロードの検証に失敗: {e}"));
        }
    };
    if let Some(expected) = expected_sha256 {
        if !expected.eq_ignore_ascii_case(&content_hash) {
            let _ = std::fs::remove_file(&tmp);
            return Err("ダウンロードが破損しています (ハッシュ不一致)。もう一度お試しください".to_string());
        }
    }

    // --- 検証 + 展開 (同期 IO/CPU なので blocking プールへ) ---
    let tmp2 = tmp.clone();
    let pk2 = packages_dir.clone();
    let extracted = tokio::task::spawn_blocking(move || site::extract_package_zip(&tmp2, &pk2))
        .await
        .map_err(|e| format!("展開タスクの実行に失敗: {e}"));
    let _ = std::fs::remove_file(&tmp); // 一時 zip は常に破棄
    let installed = extracted??;

    // --- 受領側検証の入口: manifest が読めるか (深い検証は new_game 時の validate) ---
    let mut warning: Option<String> = None;
    match read_manifest(&installed) {
        Ok(m) => {
            // --- 出所メタ (spec 17 機構①): 更新検知・編集検知の基準をフォルダ自身に記録。
            // 書けなくてもパッケージは使える (更新だけ効かない) = 非致命の警告どまり — ただし
            // 返りの `warning` に載せて frontend が見せる (黙ると更新が来ないことに気づけない)。
            match update::tree_hash(&installed) {
                Ok(tree) => {
                    let meta = update::SourceMeta {
                        site_url: base.clone(),
                        id: id.to_string(),
                        version: (!m.version.trim().is_empty()).then(|| m.version.clone()),
                        content_hash,
                        tree_hash: tree,
                        installed_at_unix: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0),
                    };
                    if let Err(e) = update::write_source_meta(&installed, &meta) {
                        let w = format!("出所メタを書けませんでした (更新検知は無効): {e}");
                        eprintln!("[警告] {w}");
                        warning = Some(w);
                    }
                }
                Err(e) => {
                    let w = format!("tree_hash を計算できませんでした (更新検知は無効): {e}");
                    eprintln!("[警告] {w}");
                    warning = Some(w);
                }
            }
            Ok(InstalledPackage {
                path: installed.to_string_lossy().into_owned(),
                title: m.title,
                warning,
            })
        }
        Err(e) => {
            // パッケージとして読めない配布物は据え置かない (一覧の恒久エラー行を作らない)。
            let _ = std::fs::remove_dir_all(&installed);
            Err(format!("パッケージとして読めません: {e}"))
        }
    }
}

// =============================================================================
// パッケージ更新 (spec 17 Phase C) — 更新検知と上書き取得
// =============================================================================

/// 「更新あり」1 件 (frontend のバッジ素材)。判定は hash の**相違**のみ (新旧の順序は無い)。
#[derive(Serialize)]
pub(crate) struct PackageUpdate {
    /// `packagePaths` が持つパス (frontend のキー = 表示行との突き合わせに使う)。
    pub(crate) path: String,
    /// 書庫のパッケージ id。
    pub(crate) id: String,
    /// サイト側の差し替え日時 (ISO8601)。版番号はサーバに無いので日時で示す。
    pub(crate) file_updated_at: Option<String>,
    /// 手元の版 (取得時 package.yaml の写し)。欠落は None → 表示は「(不明)」。
    pub(crate) local_version: Option<String>,
    /// 手元の取得時刻 (unix 秒)。表示の locale 変換は提示層。
    pub(crate) installed_at_unix: u64,
}

/// 更新完了の報告 (トースト素材)。版は人間向け表示のみで、判定には一切使わない。
#[derive(Serialize)]
pub(crate) struct UpdateResult {
    pub(crate) title: String,
    pub(crate) from_version: Option<String>,
    pub(crate) to_version: Option<String>,
    /// 出所メタを更新できなかった理由 (次回の更新検知が無効)。`InstalledPackage.warning` と同じ線。
    pub(crate) warning: Option<String>,
}

/// 更新の排他 (rev2 B-10): 同時に 1 件だけ。実行中は検知もスキップする
/// (スワップ中のフォルダを走査して誤判定しない)。
pub(crate) static UPDATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 更新中フラグの RAII ガード (どの return でも必ず降りる)。
pub(crate) struct UpdateGuard;
impl UpdateGuard {
    /// 取れなければ None (既に別の更新が進行中)。
    pub(crate) fn acquire() -> Option<Self> {
        UPDATING
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .ok()
            .map(|_| UpdateGuard)
    }
}
impl Drop for UpdateGuard {
    fn drop(&mut self) {
        UPDATING.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// 書庫の詳細 (`GET /api/packages/{id}`) を引く。更新検知・更新取得の共通経路。
pub(crate) async fn fetch_package_detail(base: &str, id: &str) -> Result<RemotePackage, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("不正なパッケージ id です".to_string());
    }
    let res = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .connect_timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗: {e}"))?
        .get(format!("{base}/api/packages/{id}"))
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("配布サイトがエラーを返しました: {}", res.status()));
    }
    res.json::<RemotePackage>()
        .await
        .map_err(|e| format!("詳細の形式が読めません: {e}"))
}

/// 公式書庫の**同一実体を指すホスト名**。2026-08-28 の改名で `lorekeel.outcasts.jp` を足し、
/// 旧 `kataribe.outcasts.jp` は退役させていない (同じ DB を配っている — 実測で両方が同一の
/// `/api/packages` を返すことを確認済み)。
///
/// **これが要る理由**: 既定サイトを新ホストへ替えると、旧ホストから取得した出所メタを持つ
/// パッケージは [`meta_matches_site`] が偽になり、**更新照会もサイトタブの「取得済み」判定も
/// 沈黙で止まる** (照会の失敗は仕様上すべて沈黙 = 誰も気づけない)。設定を手で新ホストへ
/// 移した人にも同じことが起きる。
///
/// **SSRF 姿勢は変わらない** — この別名が効くのは「照会するかどうか」の判断だけで、
/// 実際の接続先は常にユーザーが設定した `normalized_site` の方 (`check_package_updates` /
/// `update_site_package` はどちらも `base` へ出る)。
///
/// **frontend にも同じ表がある** (`app/src/stores/game.ts` の `ARCHIVE_ALIASES`) — サイトタブの
/// 「取得済み」判定が localStorage の設定値と突き合わせるため。増やすときは両方触ること。
pub(crate) const ARCHIVE_ALIASES: [&str; 2] =
    ["https://kataribe.outcasts.jp", "https://lorekeel.outcasts.jp"];

/// 別名を正規形へ畳む。**完全一致の表引き**であって置換ではない — `kataribe.outcasts.jp.evil.example`
/// のような接尾辞細工はどの別名とも一致しないのでそのまま返り、従来どおり弾かれる。
pub(crate) fn canonical_site(normalized: &str) -> &str {
    if ARCHIVE_ALIASES.contains(&normalized) {
        ARCHIVE_ALIASES[1]
    } else {
        normalized
    }
}

/// 出所メタが「いま設定中のサイト由来」かを判定する (rev2 A-4 SSRF 遮断)。
/// 一致する時だけネットワークに出る — 細工メタを手動配置されても照会先はユーザー自身が
/// 登録したサイトだけ (`open_external_url` の原則と同じ)。
/// 公式書庫の 2 ホストは同一実体として扱う ([`ARCHIVE_ALIASES`])。
pub(crate) fn meta_matches_site(meta: &update::SourceMeta, normalized_site: &str) -> bool {
    canonical_site(meta.site_url.trim_end_matches('/')) == canonical_site(normalized_site)
}

/// `packagePaths` の各フォルダについて更新の有無を照会する (spec 17 機構③)。
///
/// **失敗はすべて沈黙** (rev2 B-8): オフライン・404・5xx・パース失敗はその項目について
/// 何も主張せず、単に結果に載せない。検知は best-effort であり、一覧を壊さない。
#[tauri::command]
pub(crate) async fn check_package_updates(site_url: String, paths: Vec<String>) -> Vec<PackageUpdate> {
    // 更新の実行中は走査しない (スワップ中のフォルダを見て誤判定しない)。
    if UPDATING.load(std::sync::atomic::Ordering::Acquire) {
        return Vec::new();
    }
    let Ok(base) = normalize_site_url(&site_url) else {
        return Vec::new();
    };
    // メタが在り、かつ現在のサイト由来のものだけを照会対象にする。
    let targets: Vec<(String, update::SourceMeta)> = paths
        .into_iter()
        .filter_map(|p| {
            let meta = update::read_source_meta(&resolve_pkg_dir(&p))?;
            meta_matches_site(&meta, &base).then_some((p, meta))
        })
        .collect();

    // 並列照会 (件数はユーザーの登録数 = 高々数十)。
    let mut tasks = Vec::with_capacity(targets.len());
    for (path, meta) in targets {
        let base = base.clone();
        tasks.push(tokio::spawn(async move {
            let remote = fetch_package_detail(&base, &meta.id).await.ok()?;
            let server_hash = remote.sha256?; // 未対応の書庫 → 検知は静かに無効
            (!server_hash.eq_ignore_ascii_case(&meta.content_hash)).then_some(PackageUpdate {
                path,
                id: meta.id,
                file_updated_at: remote.file_updated_at,
                local_version: meta.version,
                installed_at_unix: meta.installed_at_unix,
            })
        }));
    }
    let mut out = Vec::new();
    for t in tasks {
        if let Ok(Some(u)) = t.await {
            out.push(u);
        }
    }
    out
}

/// 手元のフォルダが取得後に編集されているか (機構④ 2.)。更新前の確認ダイアログの判定材料。
/// メタが無い/計算不能は false (触らない側に倒す — 聖域は聖域のまま)。
#[tauri::command]
pub(crate) fn package_is_locally_edited(path: String) -> bool {
    let dir = resolve_pkg_dir(&path);
    let Some(meta) = update::read_source_meta(&dir) else {
        return false;
    };
    update::tree_hash(&dir).map(|h| h != meta.tree_hash).unwrap_or(false)
}

/// 書庫の最新版でパッケージを**同じ場所へ**上書き更新する (spec 17 機構④)。
///
/// 守りは三重: (a) プレイ中は拒否、(b) ローカル編集は frontend が確認済み (`force`)、
/// (c) スワップは失敗時に旧フォルダへ復旧。**メタの更新はスワップ成功後のみ** (rev2 B-7) —
/// 失敗した hash を書くと「更新あり」が二度と点かなくなる。
#[tauri::command]
pub(crate) async fn update_site_package(
    session: tauri::State<'_, SharedSession>,
    site_url: String,
    path: String,
    force: bool,
) -> Result<UpdateResult, String> {
    let Some(_guard) = UpdateGuard::acquire() else {
        return Err("別のパッケージを更新中です。完了までお待ちください".to_string());
    };
    let dir = resolve_pkg_dir(&path);
    let meta = update::read_source_meta(&dir)
        .ok_or_else(|| "このパッケージは配布サイトから取得したものではありません".to_string())?;
    let base = normalize_site_url(&site_url)?;
    if !meta_matches_site(&meta, &base) {
        return Err("取得元サイトが現在の設定と異なります".to_string());
    }

    // (a) プレイ中ガード: Windows は再生中の BGM 等がフォルダの rename を失敗させる。
    // frontend もボタンを disable するが、正本の在り処を握る backend が最終判断する。
    {
        let guard = session.lock().await;
        if let Some(s) = guard.as_ref() {
            if s.package_root == dir {
                return Err("プレイ中のパッケージは更新できません。プレイを終了してからお試しください".to_string());
            }
        }
    }

    // (b) ローカル編集: force が無ければここで止める (frontend が確認ダイアログを出す)。
    if !force {
        let current = update::tree_hash(&dir)?;
        if current != meta.tree_hash {
            return Err("このパッケージはローカルで編集されています".to_string());
        }
    }

    // --- サーバの現在値を引く (sha256 = DL 検証の expected、version は表示に使わない) ---
    let remote = fetch_package_detail(&base, &meta.id).await?;

    let parent = dir
        .parent()
        .ok_or_else(|| "パッケージの親フォルダを解決できません".to_string())?
        .to_path_buf();
    let tmp_zip = parent.join(format!(".{}.zip.part", meta.id));
    let staging = parent.join(format!(".update_tmp_{}", meta.id));

    // 一時物は成功・失敗を問わず必ず片付ける (rev2 B-7)。
    let cleanup = |zip: &Path, stage: &Path| {
        let _ = std::fs::remove_file(zip);
        let _ = std::fs::remove_dir_all(stage);
    };

    if let Err(e) = download_package_zip(&base, &meta.id, &tmp_zip).await {
        cleanup(&tmp_zip, &staging);
        return Err(e);
    }
    let content_hash = match update::sha256_file(&tmp_zip) {
        Ok(h) => h,
        Err(e) => {
            cleanup(&tmp_zip, &staging);
            return Err(format!("ダウンロードの検証に失敗: {e}"));
        }
    };
    if let Some(expected) = remote.sha256.as_deref() {
        if !expected.eq_ignore_ascii_case(&content_hash) {
            cleanup(&tmp_zip, &staging);
            return Err("ダウンロードが破損しています (ハッシュ不一致)。もう一度お試しください".to_string());
        }
    }

    // --- 展開は staging へ (rev2 A-2: tmp 自体が package root = 二重構造を作らない) ---
    let (zip2, stage2) = (tmp_zip.clone(), staging.clone());
    let extracted = tokio::task::spawn_blocking(move || {
        site::extract_package_zip_to(&zip2, &stage2)?;
        // 据える前に「パッケージとして読めるか」を確認する (壊れた配布物で旧を潰さない)。
        read_manifest(&stage2).map_err(|e| format!("パッケージとして読めません: {e}"))
    })
    .await
    .map_err(|e| format!("展開タスクの実行に失敗: {e}"));
    let _ = std::fs::remove_file(&tmp_zip); // zip はここで用済み
    let new_manifest = match extracted.and_then(|r| r) {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };

    // --- スワップ (失敗時は旧フォルダへ復旧。パス・フォルダ名は不変) ---
    if let Err(e) = update::swap_in_place(&staging, &dir) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    // --- メタ更新はここまで来た時だけ (rev2 B-7) ---
    let to_version = (!new_manifest.version.trim().is_empty()).then(|| new_manifest.version.clone());
    let new_meta = update::SourceMeta {
        site_url: base,
        id: meta.id,
        version: to_version.clone(),
        content_hash,
        tree_hash: update::tree_hash(&dir)?,
        installed_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let warning = update::write_source_meta(&dir, &new_meta).err().map(|e| {
        let w = format!("出所メタを更新できませんでした (次回の更新検知は無効): {e}");
        eprintln!("[警告] {w}");
        w
    });
    Ok(UpdateResult {
        title: new_manifest.title,
        warning,
        from_version: meta.version,
        to_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 【SSRF 遮断 (spec 17 rev2 A-4)】照会に出るのは**現在設定の siteUrl と一致する
    /// 出所メタだけ**。細工メタ (別サイト) を手動配置されても、Kataribe が触りに行く先は
    /// 常にユーザー自身が登録したサイトに限られる。末尾スラッシュの揺れは吸収する。
    #[test]
    fn only_meta_from_the_configured_site_is_queried() {
        let site = normalize_site_url("https://kataribe.outcasts.jp/").unwrap();
        let meta = |url: &str| super::update::SourceMeta {
            site_url: url.to_string(),
            id: "id".into(),
            version: None,
            content_hash: "h".into(),
            tree_hash: "t".into(),
            installed_at_unix: 0,
        };
        assert!(meta_matches_site(&meta("https://kataribe.outcasts.jp"), &site));
        assert!(
            meta_matches_site(&meta("https://kataribe.outcasts.jp/"), &site),
            "末尾スラッシュの揺れは吸収する"
        );
        assert!(
            !meta_matches_site(&meta("https://evil.example"), &site),
            "別サイト由来のメタは照会に出ない"
        );
        assert!(
            !meta_matches_site(&meta("https://kataribe.outcasts.jp.evil.example"), &site),
            "前方一致では通さない (部分文字列の罠)"
        );

        // 【公式書庫の別名 (2026-09-01)】改名で lorekeel.outcasts.jp を足し旧ホストは
        // 残した。既定サイトを新ホストへ替えると、旧メタを持つパッケージの更新照会が
        // **沈黙で**止まる (照会の失敗はすべて沈黙 = 誰も気づけない) ので、2 ホストは
        // 同一実体として扱う。**両向き**に効くことを固定する。
        let lorekeel = normalize_site_url("https://lorekeel.outcasts.jp").unwrap();
        assert!(
            meta_matches_site(&meta("https://kataribe.outcasts.jp"), &lorekeel),
            "旧ホストで取得したパッケージは新既定でも更新照会に載る"
        );
        assert!(
            meta_matches_site(&meta("https://lorekeel.outcasts.jp"), &site),
            "新ホストで取得したパッケージは旧設定のままでも載る"
        );
        // 別名は**完全一致の表引き**であって置換ではない — 接尾辞細工は通らないまま。
        assert!(
            !meta_matches_site(&meta("https://lorekeel.outcasts.jp.evil.example"), &lorekeel),
            "新ホスト名の接尾辞細工も通さない"
        );
        assert!(
            !meta_matches_site(&meta("https://kataribe.outcasts.jp"), &normalize_site_url("https://other.example").unwrap()),
            "無関係なサイトを設定している人には別名は効かない"
        );
    }

    /// 【更新判定 PoC (2026-07-15)】`/api/app` の version と現在版 (git タグ) の比較。
    /// `v` 前置・成分長の違い・非数値サフィックスに寛容で、真に新しい時だけ true。
    #[test]
    fn is_newer_detects_available_update_across_formats() {
        use super::is_newer;
        // 配布版が新しい → 更新あり (v 前置の有無混在も比較できる)。
        assert!(is_newer("v0.3.3", "v0.3.2"), "patch 上がり");
        assert!(is_newer("0.4.0", "v0.3.9"), "minor 上がり (v 前置混在)");
        assert!(is_newer("v1.0.0", "v0.9.9"), "major 上がり");
        // 同値・古い → 更新なし。
        assert!(!is_newer("v0.3.3", "v0.3.3"), "同一版は通知しない");
        assert!(!is_newer("v0.3", "v0.3.0"), "0.3 と 0.3.0 は同値 (0 埋め)");
        assert!(!is_newer("v0.3.2", "v0.3.3"), "現在版の方が新しければ通知しない");
        // 非数値サフィックスは数字先頭だけ採る (0-rc1 → 0)。プレリリース序列は扱わない割り切り。
        assert!(is_newer("v0.4.1", "v0.4.0-rc1"), "0-rc1 は patch 0 扱い → 0.4.1 が新しい");
        assert!(!is_newer("v0.4.0-rc2", "v0.4.0"), "0-rc2 も patch 0 扱い → 同値で通知しない");
    }

    /// 【統合・opt-in】実書庫の一覧 API が RemoteList へ deserialize できる (DTO の契約確認)。
    /// 実行: cargo test --lib -- --ignored fetch_site_packages_deserializes
    #[tokio::test]
    #[ignore = "稼働中の書庫サーバ (localhost:4000) が要る"]
    async fn fetch_site_packages_deserializes_live_list() {
        let base = std::env::var("LOREKEEL_SITE_TEST_URL")
            .unwrap_or_else(|_| "http://localhost:4000".to_string());
        let list = super::fetch_site_packages(base, Some(1), None, None, Some("popular".into()))
            .await
            .expect("一覧が RemoteList へ deserialize できる");
        assert!(list.page >= 1 && list.page_size > 0, "ページネーション情報がある");
        // items が空でも契約違反ではない (dev の中身次第)。在れば必須フィールドが埋まっている。
        if let Some(p) = list.items.first() {
            assert!(!p.id.is_empty() && !p.title.is_empty());
        }
    }

    /// 【統合・opt-in】書庫 (実 dev サーバ or モック) から DL→検証→展開→manifest 読みの
    /// 全経路が通る。実行:
    ///   LOREKEEL_SITE_TEST_URL=<base> LOREKEEL_SITE_TEST_ID=<uuid> \
    ///     cargo test --lib -- --ignored install_from_site
    #[tokio::test]
    #[ignore = "稼働中の書庫サーバ (LOREKEEL_SITE_TEST_URL) が要る"]
    async fn install_from_site_end_to_end() {
        let base = std::env::var("LOREKEEL_SITE_TEST_URL")
            .unwrap_or_else(|_| "http://localhost:4000".to_string());
        let id = std::env::var("LOREKEEL_SITE_TEST_ID").expect("LOREKEEL_SITE_TEST_ID を設定");
        let data_dir = std::env::temp_dir().join(format!(
            "kataribe_site_e2e_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let installed = super::install_from_site(&base, &id, None, &data_dir)
            .await
            .expect("DL→検証→展開→manifest 読みが通る");
        assert!(
            Path::new(&installed.path).join("package.yaml").is_file(),
            "展開先に package.yaml がある"
        );
        assert!(!installed.title.is_empty(), "manifest の title が読めている");
        // spec 17 Phase A: 書庫取得物には出所メタが書かれ、tree_hash が現状と一致する
        // (install 直後 = 編集なし)。
        let meta = crate::update::read_source_meta(Path::new(&installed.path))
            .expect("出所メタが書かれている");
        assert!(!meta.content_hash.is_empty());
        assert_eq!(
            meta.tree_hash,
            crate::update::tree_hash(Path::new(&installed.path)).unwrap(),
            "install 直後の tree_hash は再計算と一致 (編集なし)"
        );
    }
}
