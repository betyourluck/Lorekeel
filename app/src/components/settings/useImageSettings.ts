/** 設定ダイアログの状態: 画像生成 タブ (spec 24 / 26 / 27)。 */
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { t } from "../../i18n";
import {
  currentSlot,
  genericComfyWorkflow,
  workflowAcceptsRefs,
  withWorkflowText,
  WORKFLOW_SLOTS,
  workflowAcceptsSeed,
  workflowAcceptsNegative,
  toBackendConfig,
  type ImageGenSettings,
  type ImageProvider,
  type ProviderSlot,
} from "../../imageGen";
import { useGameStore } from "../../stores/game";
import type { SecretStatus } from "./useSecretStatus";

export function useImageSettings(secrets: SecretStatus) {
  const game = useGameStore();
  const { loadSecretStatus } = secrets;

  // --- 画像生成 / 挿絵 (spec 24) ---
  // 非秘密は store (localStorage)、API キーは backend の .env (契約 config_sources)。
  const img = computed(() => game.imageGen);
  function setImg(patch: Partial<ImageGenSettings>) {
    game.setImageGen(patch);
  }
  // 現プロバイダのスロット (spec 26)。プロバイダ別欄 (URL/モデル/様式/ネガ/ワークフロー/タイムアウト)
  // はここへ読み書きする。
  const slot = computed(() => currentSlot(img.value));
  function setSlot(patch: Partial<ProviderSlot>) {
    game.setImageGenSlot(patch);
  }
  // プロバイダ切替は表示スロットの切替だけ (spec 26) — 旧「既定値なら差し替え」ヒューリスティックは
  // 撤去 (カスタム URL の温存が A→B 切替で漏れを生んだ。各スロットが自分の値を持つので推測不要)。
  function onImageProviderChange(p: ImageProvider) {
    setImg({ provider: p });
  }
  const imageKeys = ref<{ openai: string; gemini: string; meta: string; xai: string }>({
    openai: "",
    gemini: "",
    meta: "",
    xai: "",
  });
  const imageKeyStatus = ref("");
  async function loadImageKeys() {
    try {
      imageKeys.value = await invoke<{ openai: string; gemini: string; meta: string; xai: string }>("get_image_api_keys");
    } catch {
      /* 読めなくても欄が空になるだけ */
    }
  }
  async function saveImageKey() {
    const p = img.value.provider;
    if (p === "comfy") return;
    try {
      await invoke("set_image_api_key", { provider: p, apiKey: imageKeys.value[p].trim() });
      imageKeyStatus.value = t("settings.image.keySaved");
      void loadSecretStatus();
    } catch (e) {
      imageKeyStatus.value = t("settings.status.saveFailed", { error: String(e) });
    }
  }
  const imageProbeStatus = ref("");
  const imageProbing = ref(false);
  async function probeImageGen() {
    imageProbing.value = true;
    imageProbeStatus.value = "";
    try {
      imageProbeStatus.value = await invoke<string>("image_gen_probe", { config: toBackendConfig(img.value) });
    } catch (e) {
      imageProbeStatus.value = String(e);
    } finally {
      imageProbing.value = false;
    }
  }
  const defaultImageDir = ref("");
  async function loadDefaultImageDir() {
    try {
      defaultImageDir.value = await invoke<string>("get_default_image_dir");
    } catch {
      /* placeholder が空になるだけ */
    }
  }
  function insertGenericWorkflow() {
    setSlot(withWorkflowText(slot.value, genericComfyWorkflow()));
  }
  // ワークフローの保管枠 (2026-10-15、3 つまで)。生成に使うのは選んでいる枠。
  const workflowSlotIndexes = Array.from({ length: WORKFLOW_SLOTS }, (_, i) => i);
  function workflowSlotLabel(i: number): string {
    const name = slot.value.workflowNames?.[i]?.trim();
    if (name) return name;
    const body = i === slot.value.workflowIndex ? slot.value.workflowJson : slot.value.workflowSlots?.[i] ?? "";
    return body.trim() ? String(i + 1) : t("settings.image.workflowSlotEmpty", { n: i + 1 });
  }
  // ワークフローに差し込み先が無い = 送られても使われない沈黙の失敗を見せる。**落ちる値が実際に
  // 在るときだけ**鳴らす (画集 0 枚・seed 非固定・negative 空欄なら何も失われないので誤警告になる)。
  const hasComfyWorkflow = computed(
    () => img.value.provider === "comfy" && slot.value.workflowJson.trim() !== "",
  );
  const workflowIgnoresSheets = computed(
    () =>
      hasComfyWorkflow.value &&
      (sheets.value?.picked.length ?? 0) > 0 &&
      !workflowAcceptsRefs(slot.value.workflowJson),
  );
  // seed を固定したのにワークフローに %seed% が無いと、ComfyUI 側の乱数で毎回別の絵になる
  // (2026-08-26: A/B が立たない原因の切り分けで実際に候補になった)。
  const workflowIgnoresSeed = computed(
    () => hasComfyWorkflow.value && img.value.lockSeed && !workflowAcceptsSeed(slot.value.workflowJson),
  );
  // negative を書いたのに %negative% が無ければ、その一行は届かない。
  const workflowIgnoresNegative = computed(
    () =>
      hasComfyWorkflow.value &&
      slot.value.negative.trim() !== "" &&
      !workflowAcceptsNegative(slot.value.workflowJson),
  );
  // 設定画集 (spec 25): 今の盤面で見つかったもの。置いたのに効かないとき理由が見える。
  // spec 27: dir は**セッションフォルダ** (package の settings_sheets は種として写し取り済み)。
  // max はプロバイダ別の枠数 (Phase D の入れ替えダイアログが使う)。
  const sheets = ref<{
    dir: string;
    picked: [string, number][];
    skipped: [string, string][];
    max: number;
  } | null>(null);
  const sheetsError = ref("");
  async function refreshSheets() {
    sheetsError.value = "";
    if (!game.started) {
      sheets.value = null;
      return;
    }
    try {
      sheets.value = await invoke("list_settings_sheets", { provider: img.value.provider });
    } catch (e) {
      sheets.value = null;
      sheetsError.value = String(e);
    }
  }
  function sheetSkipLabel(reason: string): string {
    if (reason === "oversize") return t("settings.image.sheetsOversize");
    if (reason === "unrecognized") return t("settings.image.sheetsUnrecognized");
    return t("settings.image.sheetsOverLimit");
  }
  async function openSheetsFolder() {
    if (!sheets.value) return;
    try {
      await invoke("open_image_folder", { folder: sheets.value.dir });
    } catch (e) {
      sheetsError.value = String(e);
    }
  }

  return {
    img,
    setImg,
    slot,
    setSlot,
    onImageProviderChange,
    imageKeys,
    imageKeyStatus,
    loadImageKeys,
    saveImageKey,
    imageProbeStatus,
    imageProbing,
    probeImageGen,
    defaultImageDir,
    loadDefaultImageDir,
    insertGenericWorkflow,
    workflowSlotIndexes,
    workflowSlotLabel,
    workflowIgnoresSheets,
    workflowIgnoresSeed,
    workflowIgnoresNegative,
    sheets,
    sheetsError,
    refreshSheets,
    sheetSkipLabel,
    openSheetsFolder,
  };
}

export type ImageSettings = ReturnType<typeof useImageSettings>;
