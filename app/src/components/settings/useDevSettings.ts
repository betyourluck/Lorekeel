/** 設定ダイアログの状態: 開発者 タブ (開発者モード・Jev の一貫性チェック)。 */
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { t } from "../../i18n";
import { useGameStore } from "../../stores/game";
import type { SecretStatus } from "./useSecretStatus";

export function useDevSettings(secrets: SecretStatus) {
  const game = useGameStore();
  const { loadSecretStatus } = secrets;

  // --- 開発者モード (KATARIBE_DEV_MODE) ---
  const devStatus = ref("");
  async function toggleDevMode(enabled: boolean) {
    devStatus.value = t("settings.status.saving");
    try {
      await game.setDevMode(enabled);
      devStatus.value = enabled ? t("settings.status.devOn") : t("settings.status.devOff");
    } catch (e) {
      devStatus.value = t("settings.status.saveFailed", { error: String(e) });
    }
  }

  // --- Jev による一貫性チェック (spec 32) ---
  // 鍵は backend の .env (JEV_ACCOUNT_ID / JEV_API_TOKEN)。**動くのは開発者モード ON かつ鍵が 2 つとも
  // あるときだけ** (判定は backend の play_turn が持つ。ここは状態を表示するだけ)。
  const jevAccount = ref("");
  const jevToken = ref("");
  const jevSaved = ref({ account: "", token: "" });
  const jevStatus = ref("");
  async function loadJev() {
    try {
      const v = await invoke<{ account_id: string; api_token: string }>("get_jev_config");
      jevAccount.value = v.account_id;
      jevToken.value = v.api_token;
      jevSaved.value = { account: v.account_id, token: v.api_token };
    } catch {
      /* Tauri 外では空のまま */
    }
  }
  async function saveJev() {
    jevStatus.value = t("settings.status.saving");
    try {
      await invoke("set_jev_config", { accountId: jevAccount.value, apiToken: jevToken.value });
      jevSaved.value = { account: jevAccount.value.trim(), token: jevToken.value.trim() };
      jevStatus.value = t("settings.dev.jevSaved");
      void loadSecretStatus();
    } catch (e) {
      jevStatus.value = t("settings.status.saveFailed", { error: String(e) });
    }
  }
  /** いま動くか。保存済みの鍵で判定する (打ちかけの欄では判定しない = 保存前に「有効」と見せない)。 */
  const jevState = computed<"noKeys" | "devOff" | "on">(() =>
    !jevSaved.value.account || !jevSaved.value.token ? "noKeys" : !game.devMode ? "devOff" : "on",
  );

  return {
    devStatus,
    toggleDevMode,
    jevAccount,
    jevToken,
    jevSaved,
    jevStatus,
    loadJev,
    saveJev,
    jevState,
  };
}

export type DevSettings = ReturnType<typeof useDevSettings>;
