//! テスト専用の小道具 (`#[cfg(test)]` でだけ組まれる)。
//!
//! **テストの一時フォルダは [`unique_temp_dir`] で切る** (failures #120)。OS の一時フォルダは
//! 同時に走る別の `cargo test` (別の worktree を含む) と共有なので、固定名
//! (`temp_dir().join("x")`) だと片方の `remove_dir_all` がもう片方の途中の中身を消す。
//! pid だけの名前は同じプロセスで同じ札を 2 度使うとぶつかり、時刻 (ns) だけの名前は
//! 並列のスレッドが同じ刻みを引きうる。pid とプロセス内の通し番号の組なら、生きている
//! プロセスどうし・同じプロセスのスレッドどうしのどちらでも重ならない。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

/// `{一時フォルダ}/lorekeel_test_{tag}_{pid}_{通し番号}` を返す。**作らない** (作るかどうかは
/// テストが決める。「無い」から始めたいテストもある)。
///
/// 同じ名前の古い残骸 (落ちた過去の実行が同じ pid を使っていた) は消してから返す。
/// 生きているプロセスどうしで pid は重ならないので、消えるのは死んだ実行の残りだけ。
pub fn unique_temp_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lorekeel_test_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}
