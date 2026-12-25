//! `local_llm/` の JSON の読み書き。
//!
//! **「ファイルが無い」だけが未作成。** それ以外の読み取りエラーは「読めない」として返し、呼び手は既定値で
//! 動くが**書き戻さない** (読めない一覧を空で上書きすると、入れたモデルが画面から消える)。

use std::io::ErrorKind;
use std::path::Path;

use serde::de::DeserializeOwned;

/// 読む。`Ok(None)` = ファイルが無い。`Err` = 読めない (理由の文)。
pub(crate) fn load<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.to_string()),
    };
    serde_json::from_str(&raw).map(Some).map_err(|err| err.to_string())
}

/// 一時ファイルへ書いてから本名へ rename する (書く途中で落ちても壊れた JSON を残さない)。
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
