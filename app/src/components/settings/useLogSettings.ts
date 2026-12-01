/** 設定ダイアログの状態: ログ タブ (会話ログの保存先フォルダ)。 */
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { useGameStore } from "../../stores/game";

export function useLogSettings() {
  const game = useGameStore();

  // --- ログ (保存先フォルダ) ---
  const logDirInput = ref(game.logDir);
  const defaultLogDir = ref("");
  async function loadDefaultLogDir() {
    try {
      defaultLogDir.value = await invoke<string>("get_default_log_dir");
    } catch {
      /* 取得できなくても placeholder が空になるだけ */
    }
  }
  function applyLogDir() {
    game.setLogDir(logDirInput.value);
    logDirInput.value = game.logDir; // 正規化 (trim) を反映
  }

  return {
    logDirInput,
    defaultLogDir,
    loadDefaultLogDir,
    applyLogDir,
  };
}

export type LogSettings = ReturnType<typeof useLogSettings>;
