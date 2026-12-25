//! ローカルのモデル (spec 43・data_contract `LocalLlm`) — 取得・起動と停止・削除の口。
//!
//! 中身は `local_llm` crate が持つ。ここは「どのモデルがどの役割に割り当てられているか」を足して渡すだけ。
//! **外へ出るのは [`local_llm_download`] だけ** (人が押したとき)。進みは画面が [`local_llm_view`] を読み直す
//! (event にしない — 卓の中継表に載せる値ではない)。

use std::collections::HashSet;
use std::sync::Arc;

use llm_client::local::{LocalModelRef, LocalTarget};
use local_llm::manage::{DownloadSource, LocalLlmView, LocalModels, StartOutcome, TrashOutcome};
use local_llm::server::{LocalServers, ServerOptions};
use local_llm::LocalLlmPaths;
use serde::Serialize;
use tauri::Manager;

/// 役割ごとの接続先の env 名。**どれかが指すモデル = 使用中** (消せない・サーバーを残す)。
const ASSIGNED_ENV: [&str; 3] = ["LLM_BASE_URL", "SUMMARY_LLM_BASE_URL", "EDITOR_LLM_BASE_URL"];

pub(crate) struct LocalLlm {
    servers: Arc<LocalServers>,
    models: LocalModels,
}

/// 画面へ渡す全体。報告の文に要る「アプリの版」と「OS」を添える。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalLlmScreen {
    #[serde(flatten)]
    view: LocalLlmView,
    app_version: String,
    os: String,
}

/// 接続先の並びが指すローカルのモデル (形の違うものと外の接続先は数えない)。
fn assigned_in(urls: impl IntoIterator<Item = String>) -> HashSet<LocalModelRef> {
    urls.into_iter()
        .filter_map(|url| LocalTarget::parse(&url)?.ok())
        .map(|target| target.model)
        .collect()
}

fn assigned() -> HashSet<LocalModelRef> {
    assigned_in(ASSIGNED_ENV.iter().filter_map(|key| std::env::var(key).ok()))
}

/// 起動時に 1 回。置き場を決め、`llm_client` へホストを登録する。**何も取らず、何も起こさない。**
pub(crate) fn setup(app: &tauri::AppHandle) {
    let Ok(dir) = app.path().app_local_data_dir() else {
        eprintln!("[local_llm] 置き場が決まらないので、ローカルのモデルは使えない");
        return;
    };
    let servers = Arc::new(LocalServers::new(LocalLlmPaths::new(dir), ServerOptions::default()));
    let version = app.package_info().version.to_string();
    let models = LocalModels::new(Arc::clone(&servers), DownloadSource::official(), version);
    llm_client::local::install_local_host(servers.clone());
    app.manage(LocalLlm { servers, models });
}

/// アプリの終了。取得を取り消し、サーバーを必ず止める。
pub(crate) fn shutdown(app: &tauri::AppHandle) {
    if let Some(local) = app.try_state::<LocalLlm>() {
        tauri::async_runtime::block_on(async {
            // サーバーが先 — 取得の取り消しは最大 5 秒待つ。
            local.servers.stop_all().await;
            local.models.shutdown().await;
        });
    }
}

/// 割り当てが変わった後に呼ぶ。どの役割からも外れたモデルのサーバーを、答え終わってから止める (待たせない)。
pub(crate) fn assignments_changed(app: &tauri::AppHandle) {
    if let Some(local) = app.try_state::<LocalLlm>() {
        let servers = Arc::clone(&local.servers);
        tauri::async_runtime::spawn(async move { servers.retain(&assigned()).await });
    }
}

fn state(app: &tauri::AppHandle) -> Result<tauri::State<'_, LocalLlm>, String> {
    app.try_state::<LocalLlm>().ok_or_else(|| "ローカルのモデルの置き場が決まりません".to_string())
}

/// 手元のファイルだけを見る。
#[tauri::command]
pub(crate) async fn local_llm_view(app: tauri::AppHandle) -> Result<LocalLlmScreen, String> {
    Ok(LocalLlmScreen {
        view: state(&app)?.models.view(&assigned()),
        app_version: app.package_info().version.to_string(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    })
}

/// 取得を始める (`model` が無ければ推論サーバーだけ)。終わりは待たない。
#[tauri::command]
pub(crate) async fn local_llm_download(
    app: tauri::AppHandle,
    model: Option<LocalModelRef>,
) -> Result<StartOutcome, String> {
    Ok(state(&app)?.models.start(model))
}

#[tauri::command]
pub(crate) async fn local_llm_cancel(app: tauri::AppHandle) -> Result<(), String> {
    state(&app)?.models.cancel();
    Ok(())
}

/// 終わった取得の結末を片付ける。
#[tauri::command]
pub(crate) async fn local_llm_dismiss(app: tauri::AppHandle) -> Result<(), String> {
    state(&app)?.models.dismiss();
    Ok(())
}

#[tauri::command]
pub(crate) async fn local_llm_set_gpu(app: tauri::AppHandle, use_gpu: bool) -> Result<(), String> {
    state(&app)?.models.set_use_gpu(use_gpu)
}

/// サーバーを今すぐ止める。次の呼び出しでまた起きる。
#[tauri::command]
pub(crate) async fn local_llm_stop(app: tauri::AppHandle, model: LocalModelRef) -> Result<(), String> {
    let servers = Arc::clone(&state(&app)?.servers);
    servers.stop(&model).await;
    Ok(())
}

/// ごみ箱へ送る。割り当てられているモデルは断る。
#[tauri::command]
pub(crate) async fn local_llm_trash(app: tauri::AppHandle, model: LocalModelRef) -> Result<TrashOutcome, String> {
    let local = state(&app)?;
    Ok(local.models.trash(&assigned(), &model).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_addresses_count_as_assigned() {
        let got = assigned_in(
            [
                "local://o/n/m.gguf?ctx=4096",
                "local://o/n/m.gguf",
                "local://broken",
                "https://api.x.ai/v1",
                "",
            ]
            .map(String::from),
        );
        assert_eq!(got, HashSet::from([LocalModelRef { repo: "o/n".into(), file: "m.gguf".into() }]));
    }

    /// 終了の経路と、割り当てを書く 2 つの口が、サーバーを止める側へ繋がっていること。
    /// 繋ぎ忘れは「閉じてもサーバーが残る」になり、どの単体テストにも出ない。
    #[test]
    fn exit_and_assignment_changes_are_wired() {
        let lib = include_str!("../lib.rs");
        assert!(lib.contains("RunEvent::Exit") && lib.contains("commands::local_llm::shutdown("));
        assert!(lib.contains("commands::local_llm::setup("));
        let config = include_str!("config.rs");
        let body = config.split("#[cfg(test)]").next().unwrap();
        assert_eq!(body.matches("local_llm::assignments_changed(").count(), 2, "GM と、要約・編集の共通の口");
    }
}
