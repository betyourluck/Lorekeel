/**
 * 設定ダイアログの状態: API キーの保存先 (spec 34)。AI モデル・画像生成・Jev の保存がここを
 * 読み直し、鍵の一括削除 (SettingsDialog) がここへ結果を書く。
 */
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { persistProfiles } from "../../profileSecrets";
import type { AiModelProfile } from "../../stores/game";

export function useSecretStatus() {
  // --- API キーの保存先 (spec 34) ---
  // 鍵は OS の資格情報ストアに置く。使えない環境では .env / localStorage に平文で退避するので、
  // **退避中であることを画面で言う** (真実は backend が .env から数える + 登録モデルの退避はこの画面が知る)。
  const secretFallbackKeys = ref<string[]>([]);
  const profileKeyFallback = ref(false);
  const deleteKeysStatus = ref("");
  async function loadSecretStatus() {
    try {
      const st = await invoke<{ fallback_keys: string[] }>("secret_store_status");
      secretFallbackKeys.value = st.fallback_keys;
    } catch {
      /* Tauri 外 */
    }
  }
  /** 登録の保存 (3 経路共通)。退避したら状態行に出す。 */
  async function saveProfiles(list: AiModelProfile[]) {
    profileKeyFallback.value = (await persistProfiles(list)) === "fallback";
  }
  return {
    secretFallbackKeys,
    profileKeyFallback,
    deleteKeysStatus,
    loadSecretStatus,
    saveProfiles,
  };
}

export type SecretStatus = ReturnType<typeof useSecretStatus>;
