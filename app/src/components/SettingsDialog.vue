<script setup lang="ts">
/**
 * 設定ダイアログ (TitleBar の Cog ボタンから開く)。左ペインにタブ:
 * - 表示: UI フォントサイズ (localStorage、即時適用)
 * - グラフィック: 背景画像の明るさ (暗幕の濃さ、localStorage、即時適用)
 * - 言語設定: 却下理由などの表示言語 ja/en (localStorage、次の新しいゲームから)
 * - AIモデル: .env の LLM 設定 (base_url/model/api_key) を編集 → backend が env 即時反映 + .env 永続化
 * - ヘルプ: 操作の手引き
 *
 * 各タブの中身は `settings/` の部品 (`Settings*Section.vue`)。状態とローダーはタブごとの composable
 * (`settings/use*.ts`) に置き、**ここで 1 度だけ作って部品へ props で渡す**: 部品は v-if でタブを
 * 切り替えるたびに作り直されるが、状態はダイアログの寿命のまま (打ちかけの入力がタブ移動で消えない)、
 * 開いた瞬間のローダーも一斉に走る (2026-12-01 の分割の前と同じ挙動)。ここに残すのはタブ・ローダーの
 * 順序・タブをまたぐ操作 (鍵の一括削除) だけ。
 */
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { t } from "../i18n";
import { hydrateProfiles } from "../profileSecrets";
import { loadAiProfiles, useGameStore } from "../stores/game";
import SettingsDevSection from "./settings/SettingsDevSection.vue";
import SettingsDisplaySection from "./settings/SettingsDisplaySection.vue";
import SettingsGraphicsSection from "./settings/SettingsGraphicsSection.vue";
import SettingsHelpSection from "./settings/SettingsHelpSection.vue";
import SettingsImageSection from "./settings/SettingsImageSection.vue";
import SettingsLanguageSection from "./settings/SettingsLanguageSection.vue";
import SettingsLogSection from "./settings/SettingsLogSection.vue";
import SettingsModelSection from "./settings/SettingsModelSection.vue";
import SettingsSoundSection from "./settings/SettingsSoundSection.vue";
import { useDevSettings } from "./settings/useDevSettings";
import { useImageSettings } from "./settings/useImageSettings";
import { useLogSettings } from "./settings/useLogSettings";
import { useModelSettings } from "./settings/useModelSettings";
import { useSecretStatus } from "./settings/useSecretStatus";
import { useSoundSettings } from "./settings/useSoundSettings";
import { useUsagePanel } from "./settings/useUsagePanel";

const emit = defineEmits<{ (e: "close"): void; (e: "open-tour"): void }>();
const game = useGameStore();

type Tab = "display" | "graphics" | "sound" | "image" | "log" | "language" | "model" | "dev" | "help";
const tab = ref<Tab>("display");
// ラベルは i18n（`settings.tabs.<id>`）。id は機械用のまま。
// 並びはユーザー決定 (2026-08-26): 最初に決めるもの (表示・言語・AI モデル) を上へ、
// 演出まわり (グラフィック・画像生成・サウンド) を中、道具 (ログ・開発者・ヘルプ) を下へ。
const tabs: Tab[] = ["display", "language", "model", "graphics", "image", "sound", "log", "dev", "help"];

// --- タブごとの状態 (ダイアログの寿命。部品へは props で渡す) ---
const secrets = useSecretStatus();
const sound = useSoundSettings();
const dev = useDevSettings(secrets);
const image = useImageSettings(secrets);
const log = useLogSettings();
const model = useModelSettings(secrets);
const usage = useUsagePanel(model.profiles);
// ローダーと鍵の一括削除が触る値 (下の本文が分割前と同じ名前で読めるように取り出す)。
const { profiles, llm, loadLlm, syncSelectionToConfig, loadSummaryTimeout, loadRecentTurns, loadEditorProfile } =
  model;
const { imageKeys, loadImageKeys, loadDefaultImageDir, refreshSheets } = image;
const { jevToken, jevSaved, loadJev } = dev;
const { deleteKeysStatus, loadSecretStatus, saveProfiles } = secrets;
const { loadDefaultLogDir } = log;
const { loadUsage } = usage;
const { refreshMicDevices } = sound;

// 鍵の一括削除 (spec 34)。AI モデル・画像生成・Jev の 3 タブの鍵をまとめて消す = タブをまたぐのでここに置く。
async function deleteAllKeys() {
  if (!(await game.askConfirm(t("settings.model.deleteKeysConfirm"), t("store.deleteConfirmOk")))) return;
  try {
    await invoke("delete_all_secrets", { profileIds: profiles.value.map((p) => p.id) });
    profiles.value = profiles.value.map((p) => ({ ...p, apiKey: "" }));
    await saveProfiles(profiles.value);
    llm.value = { ...llm.value, api_key: "" };
    imageKeys.value = { openai: "", gemini: "", meta: "", xai: "" };
    jevToken.value = "";
    jevSaved.value = { ...jevSaved.value, token: "" };
    deleteKeysStatus.value = t("settings.model.deleteKeysDone");
  } catch (e) {
    deleteKeysStatus.value = t("settings.status.saveFailed", { error: String(e) });
  }
  await loadSecretStatus();
}

onMounted(async () => {
  // spec 34: 鍵は localStorage に無いので資格情報ストアから取り寄せてから突き合わせる
  // (取り寄せる前に syncSelectionToConfig を走らせると、鍵が空の登録はどれも .env と一致しない)。
  profiles.value = await hydrateProfiles(loadAiProfiles());
  await loadLlm(); // .env を読んでから一致プロファイルを選択状態にする
  syncSelectionToConfig();
  loadDefaultLogDir();
  loadDefaultImageDir();
  void loadImageKeys();
  void loadSummaryTimeout();
  void loadRecentTurns();
  void loadUsage();
  void loadEditorProfile();
  void refreshSheets();
  game.refreshDevMode();
  void loadJev();
  void loadSecretStatus();
  void refreshMicDevices(); // 開いた時点で候補を出す (権限前は名前が空 = 案内を出す)
});
</script>

<template>
  <!-- 幕のクリックでは閉じない (2026-09-13 ユーザーFB): 器が小さく外を押しやすいうえ、閉じると v-if で
       部品ごと捨てられ打ちかけの入力が消える。閉じるのは ✕ だけ。器も 46×32rem → 64×44rem へ。 -->
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/60">
    <div class="w-[64rem] max-w-[94vw] h-[44rem] max-h-[90vh] flex flex-col rounded-lg border border-ash bg-ink shadow-2xl">
      <header class="flex items-center px-4 py-3 border-b border-ash">
        <h2 class="text-glow font-bold tracking-wide">{{ t("settings.title") }}</h2>
        <button class="ml-auto text-parchment/50 hover:text-parchment" :aria-label="t('settings.close')" @click="emit('close')">✕</button>
      </header>

      <div class="flex flex-1 min-h-0">
        <!-- 左ペイン: タブ (loop 変数は i18n の t() と衝突しないよう tb) -->
        <nav class="w-40 shrink-0 border-r border-ash py-2">
          <button
            v-for="tb in tabs"
            :key="tb"
            class="block w-full text-left px-4 py-2 text-sm"
            :class="tab === tb ? 'bg-ash/40 text-glow font-bold' : 'text-parchment/60 hover:text-parchment hover:bg-ash/20'"
            @click="tab = tb"
          >
            {{ t(`settings.tabs.${tb}`) }}
          </button>
        </nav>

        <!-- 右ペイン: ページ -->
        <div class="flex-1 overflow-y-auto p-5 min-w-0">
          <!-- 表示 -->
          <SettingsDisplaySection v-if="tab === 'display'" />

          <!-- グラフィック -->
          <SettingsGraphicsSection v-else-if="tab === 'graphics'" />

          <!-- サウンド -->
          <SettingsSoundSection v-else-if="tab === 'sound'" :state="sound" />

          <!-- 画像生成 / 挿絵 (spec 24) -->
          <SettingsImageSection v-else-if="tab === 'image'" :state="image" />

          <!-- ログ (会話ログのテキスト保存) -->
          <SettingsLogSection v-else-if="tab === 'log'" :state="log" />

          <!-- 言語設定 -->
          <SettingsLanguageSection v-else-if="tab === 'language'" />

          <!-- AIモデル (.env 連動) -->
          <SettingsModelSection
            v-else-if="tab === 'model'"
            :state="model"
            :secrets="secrets"
            :usage="usage"
            @delete-all-keys="deleteAllKeys"
          />

          <!-- 開発者 -->
          <SettingsDevSection v-else-if="tab === 'dev'" :state="dev" />

          <!-- ヘルプ -->
          <SettingsHelpSection v-else @open-tour="emit('open-tour')" />
        </div>
      </div>
    </div>
  </div>
</template>
