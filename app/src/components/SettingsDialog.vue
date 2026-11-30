<script setup lang="ts">
/**
 * 設定ダイアログ (TitleBar の Cog ボタンから開く)。左ペインにタブ:
 * - 表示: UI フォントサイズ (localStorage、即時適用)
 * - グラフィック: 背景画像の明るさ (暗幕の濃さ、localStorage、即時適用)
 * - 言語設定: 却下理由などの表示言語 ja/en (localStorage、次の新しいゲームから)
 * - AIモデル: .env の LLM 設定 (base_url/model/api_key) を編集 → backend が env 即時反映 + .env 永続化
 * - ヘルプ: 操作の手引き
 */
import { computed, defineAsyncComponent, ref, onMounted } from "vue";
import { invoke } from "@tauri-apps/api/core";
import HelpNote from "./HelpNote.vue";
import Icon from "./Icon.vue";

// CodeMirror は重い (+400KB raw)。**値の import は動的だけ**にして、設定を開かない
// セッションでは一切ロードしない (TTS の `@aituber-onair/voice` と同じ規律)。
const CodeEditor = defineAsyncComponent(() => import("./CodeEditor.vue"));
import { t, setLocale, locale, type Locale } from "../i18n";
import {
  DEFAULT_MSG_COLOR,
  DEFAULT_AUTHORED_COLOR,
  MESSAGE_FONTS,
  useGameStore,
  loadAiProfiles,
  newProfileId,
  selectionAfterSave,
  type AiModelProfile,
  type PaneTheme,
} from "../stores/game";
import {
  DEFAULT_PRICE_TABLE_URL,
  PRICE_TABLE_URL_KEY,
  describeCandidate,
  matchPrice,
  parseContextTokens,
  pricingFormFromEntry,
  type PriceTable,
} from "../prices";
import * as tts from "../tts";
import {
  costOf,
  formatTokens,
  formatUsd,
  imageTokensLabel,
  parsePricing,
  pricingFor,
  type CostView,
  type Pricing,
  type RoleUsage,
  type UsageSnapshot,
} from "../usage";
import {
  currentSlot,
  DEFAULT_BASE_URL,
  DEFAULT_MODEL,
  genericComfyWorkflow,
  workflowAcceptsRefs,
  withWorkflowText,
  withWorkflowIndex,
  withWorkflowName,
  WORKFLOW_SLOTS,
  workflowAcceptsSeed,
  workflowAcceptsNegative,
  supportsNegative,
  supportsDetail,
  supportsHighestDetail,
  toBackendConfig,
  type ImageGenSettings,
  type ImageProvider,
  type ProviderSlot,
} from "../imageGen";
// 卓の音声 (mesh)。この file の `voice` は TTS 設定の ref なので別名で取る。
import { listMicDevices, micDeviceId, voice as voiceMesh } from "../voice";
import { deleteProfileSecret, hydrateProfiles, persistProfiles } from "../profileSecrets";

const emit = defineEmits<{ (e: "close"): void; (e: "open-tour"): void }>();
const game = useGameStore();

// --- 卓のマイク選択 (spec 23 Phase D)。複数マイクを挿した端末でどれを使うか ---
// ラベルは**マイク権限が降りるまで空**なので、名前が出ないときはその旨を案内する
// (ブラウザ共通の仕様であって、こちらの不具合ではない)。
const micDevices = ref<MediaDeviceInfo[]>([]);
const micDevice = ref(micDeviceId());
const micLabelsHidden = computed(
  () => micDevices.value.length > 0 && micDevices.value.every((d) => !d.label),
);
async function refreshMicDevices() {
  micDevices.value = await listMicDevices();
}
async function applyMicDevice() {
  await voiceMesh.setDevice(micDevice.value);
}

// --- 読み上げ (TTS) --------------------------------------------------------
// 設定は localStorage に閉じる (backend も正本も関与しない = 提示層の設定)。
const voice = ref<tts.TtsSettings>(tts.loadSettings());
// 一覧はキャッシュから復元する。話者 ID だけ保存しても選択肢が無ければ select は
// 空白に見える (開き直すと選択が消えたように見えた症状の正体)。
const voiceList = ref<tts.VoiceOption[]>(tts.loadVoiceList(voice.value));
const voiceStatus = ref("");
const voiceBusy = ref(false);
const voiceNeedsServer = computed(() => tts.needsServer(voice.value.engine));
const voiceHasList = computed(() => tts.supportsVoiceList(voice.value.engine));
const voiceHasPitch = computed(() => tts.supportsPitchAndVolume(voice.value.engine));

function persistVoice() {
  tts.saveSettings(voice.value);
}

/** エンジンを変えたら話者と一覧を捨てる (別エンジンの ID は通用しない)。 */
function onVoiceEngineChange() {
  voice.value.speaker = "";
  voice.value.serverUrl = "";
  voiceList.value = [];
  tts.clearVoiceList();
  voiceStatus.value = "";
  persistVoice();
}

/** サーバー URL を変えたら一覧は別サーバーのものになる → 捨てる。 */
function onVoiceUrlChange() {
  voiceList.value = [];
  tts.clearVoiceList();
  persistVoice();
}

/**
 * 保存済みの話者が一覧に無いとき用のフォールバック選択肢。一覧を取り直す前でも
 * 「何が選ばれているか」が見える (空白の select を作らない)。
 */
const orphanSpeaker = computed(() =>
  voice.value.speaker && !voiceList.value.some((v) => v.id === voice.value.speaker)
    ? voice.value.speaker
    : "",
);

/** 話者一覧の取得。ローカルエンジンはサーバーへ問い合わせるので失敗を表に出す。 */
async function loadVoiceList() {
  voiceBusy.value = true;
  voiceStatus.value = "";
  try {
    voiceList.value = await tts.listVoices(voice.value);
    tts.saveVoiceList(voice.value, voiceList.value);
    voiceStatus.value = t("settings.voice.ok");
  } catch (e) {
    voiceStatus.value = t("settings.voice.failed", { msg: tts.describeError(e, t) });
  } finally {
    voiceBusy.value = false;
  }
}

/** 試聴。**失敗をそのまま見せる** (サーバー未起動を無音で誤魔化さない)。 */
async function testVoice() {
  voiceBusy.value = true;
  voiceStatus.value = "";
  try {
    persistVoice();
    await tts.test(t("settings.voice.testSample"));
    voiceStatus.value = t("settings.voice.ok");
  } catch (e) {
    voiceStatus.value = t("settings.voice.failed", { msg: tts.describeError(e, t) });
  } finally {
    voiceBusy.value = false;
  }
}

function resetVoice() {
  voice.value = { ...tts.DEFAULT_SETTINGS };
  voiceList.value = [];
  tts.clearVoiceList();
  voiceStatus.value = "";
  persistVoice();
}

type Tab = "display" | "graphics" | "sound" | "image" | "log" | "language" | "model" | "dev" | "help";
const tab = ref<Tab>("display");
// ラベルは i18n（`settings.tabs.<id>`）。id は機械用のまま。
// 並びはユーザー決定 (2026-08-26): 最初に決めるもの (表示・言語・AI モデル) を上へ、
// 演出まわり (グラフィック・画像生成・サウンド) を中、道具 (ログ・開発者・ヘルプ) を下へ。
const tabs: Tab[] = ["display", "language", "model", "graphics", "image", "sound", "log", "dev", "help"];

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

// --- 表示 (フォント) ---
const FONT_KEY = "kataribe.fontScale";
const fontScale = ref<number>(Number(localStorage.getItem(FONT_KEY)) || 18);
function applyFont() {
  document.documentElement.style.fontSize = `${fontScale.value}px`;
  localStorage.setItem(FONT_KEY, String(fontScale.value));
}

// --- 本文テキスト (フォント/色/影 — store が localStorage 永続を担う) ---
const messageFonts = MESSAGE_FONTS;
// カラーピッカーは常に具体値が要る (空 = テーマ既定 parchment を表示)。
const msgColorValue = computed(() => game.msgColor || DEFAULT_MSG_COLOR);
const authoredColorValue = computed(() => game.authoredColor || DEFAULT_AUTHORED_COLOR);
// プレビュー: 本文フォント + サイズ + 色/影を実際の見た目で確認する。
const previewStyle = computed(() => ({
  ...game.messageAreaStyle,
  ...game.narrationStyle,
}));

// --- 言語設定 ---
// UI ロケールは i18n の共有 ref に一元化 (localStorage kataribe.lang と同期)。select は
// locale を直接 v-model し、変更で setLocale → UI が即時に切り替わる。engine 由来メッセージ
// (却下理由) は従来どおり次の new_game で反映される (lang を new_game 時に backend へ渡す経路)。
const lang = locale;
function applyLang() {
  setLocale(lang.value as Locale);
}

// --- AIモデル (.env 連動) ---
interface LlmConfigView {
  base_url: string;
  model: string;
  api_key: string;
  use_tools: boolean;
  /** LLM_EFFORT ("" = 未設定 = 送らない)。**GM だけに効く** (要約・編集には継がない)。 */
  effort: string;
  /** LLM_MAX_TOKENS ("" = llm_client の既定 4096)。思考は**この上限を食う**。 */
  max_tokens: string;
}
const llm = ref<LlmConfigView>({
  base_url: "",
  model: "",
  api_key: "",
  use_tools: true,
  effort: "",
  max_tokens: "",
});
const llmStatus = ref("");
/** 保存時に backend (`LlmConfig::warnings`) が返す組み合わせの警告。 */
const llmWarnings = ref<string[]>([]);
// spec 30 Phase C: 単価 (登録モデルの欄。.env には書かない)。3 欄揃ったときだけ Pricing になる。
const pricingForm = ref({ input: "", cacheRead: "", output: "" });
function pricingToForm(p?: Pricing): { input: string; cacheRead: string; output: string } {
  return p
    ? { input: String(p.inputPerMtokUsd), cacheRead: String(p.cacheReadPerMtokUsd), output: String(p.outputPerMtokUsd) }
    : { input: "", cacheRead: "", output: "" };
}
// spec 30 追補: コンテキスト長 (登録モデルの欄。単価と同じく .env には書かない)。
const contextForm = ref("");
function contextToForm(n?: number): string {
  return n ? String(n) : "";
}
// spec 30 追補: 価格表 (prices.json) の取り込み。**押したときだけ**取りに行き、単価 3 欄とコンテキスト長を
// フォームに埋めるだけ — 保存は従来の「保存 + 登録モデルを更新」を通る (黙って登録を書き換えない)。
// URL はユーザーが差し替えられる (自分で保守する表を指せる)。
const priceTableUrl = ref(localStorage.getItem(PRICE_TABLE_URL_KEY) || DEFAULT_PRICE_TABLE_URL);
const importingPrices = ref(false);
function savePriceTableUrl() {
  const u = priceTableUrl.value.trim();
  if (!u || u === DEFAULT_PRICE_TABLE_URL) localStorage.removeItem(PRICE_TABLE_URL_KEY);
  else localStorage.setItem(PRICE_TABLE_URL_KEY, u);
}
async function importPricing() {
  const model = llm.value.model.trim();
  if (!model) {
    llmStatus.value = t("settings.status.pricingImportModelRequired");
    return;
  }
  importingPrices.value = true;
  try {
    const table = await invoke<PriceTable>("fetch_price_table", { url: priceTableUrl.value.trim() || DEFAULT_PRICE_TABLE_URL });
    const m = matchPrice(model, table);
    const fetched = table.fetched || "?";
    if (m.kind === "none") {
      llmStatus.value = t("settings.status.pricingImportNone", { model, count: table.models.length, fetched });
      return;
    }
    if (m.kind === "ambiguous") {
      llmStatus.value = t("settings.status.pricingImportAmbiguous", { list: m.candidates.map(describeCandidate).join(" / ") });
      return;
    }
    const f = pricingFormFromEntry(m.entry);
    pricingForm.value = { input: f.input, cacheRead: f.cacheRead, output: f.output };
    if (m.contextTokens) contextForm.value = String(m.contextTokens);
    llmStatus.value = f.complete
      ? t("settings.status.pricingImported", { key: m.entry.key, fetched })
      : t("settings.status.pricingImportedNoCache", { key: m.entry.key, fetched });
  } catch (e) {
    llmStatus.value = t("settings.status.pricingImportFailed", { error: String(e) });
  } finally {
    importingPrices.value = false;
  }
}
// spec 30 Phase C: このセッションの利用量 (役割別・画像・合計)。開いたときと「更新」で取り直す。
const usage = ref<UsageSnapshot | null>(null);
async function loadUsage() {
  try {
    usage.value = await invoke<UsageSnapshot>("usage_snapshot");
  } catch {
    usage.value = null;
  }
}
const USAGE_ROLES = ["gm", "summary", "epilogue", "editor", "image_prompt", "illustration"];
function roleLabel(role: string): string {
  return USAGE_ROLES.includes(role) ? t(`settings.usage.roles.${role}`) : role;
}
function costText(c: CostView): string {
  switch (c.kind) {
    case "reported":
      return formatUsd(c.usd);
    case "partial":
      return `${formatUsd(c.usd)} (${t("settings.usage.partial", { reported: c.reported, requests: c.requests })})`;
    case "estimated":
      return `≈ ${formatUsd(c.usd)}`;
    default:
      return "-";
  }
}
// spec 30 追補: その model_id を持つ登録モデルのコンテキスト長 (無ければ undefined = 表示なし)。
function contextFor(modelId: string): number | undefined {
  const id = modelId.trim();
  return profiles.value.find((p) => p.contextTokens && p.model.trim() === id)?.contextTokens;
}
function costLabel(r: RoleUsage): string {
  return costText(costOf(r.ledger, pricingFor(r.model_id, profiles.value)));
}
// 合計の金額: 出せる役割だけ足す。出せない役割が 1 つでもあれば「≥」で下限であることを示す
// (見積もれない分を 0 と見せると、合計が本当の額より小さいのに確定値に見える)。
function totalCostLabel(): string {
  if (!usage.value) return "-";
  let sum = 0;
  let any = false;
  let missing = false;
  for (const r of usage.value.llm) {
    const c = costOf(r.ledger, pricingFor(r.model_id, profiles.value));
    if (c.kind === "none") {
      missing = true;
      continue;
    }
    sum += c.usd;
    any = true;
  }
  if (!any) return "-";
  return `${missing ? "≥ " : "≈ "}${formatUsd(sum)}`;
}
async function loadLlm() {
  try {
    llm.value = await invoke<LlmConfigView>("get_llm_config");
  } catch (e) {
    llmStatus.value = t("settings.status.loadFailed", { error: String(e) });
  }
}

// --- AI モデルプロファイル (複数登録・切替。localStorage) ---
// 流れ: コンボで選ぶ → 下のフォームに即反映 (表示のみ) → 既存の「保存」で .env へ書込。
// 決定ボタンは廃止 (選択→保存の二度手間を無くし、選択=表示・保存=.env 反映に分離)。
const profiles = ref<AiModelProfile[]>([]);
const selectedProfileId = ref("");
// 新規追加フォーム (➕ で開く)。設定は下のフォーム値を使うので、ここでは表示名だけ入力する。
const showAddForm = ref(false);
const draftName = ref("");

// 現在の .env と一致するプロファイルを選択状態にする (初期表示・保存後の同期)。
function syncSelectionToConfig() {
  // 単価とコンテキスト長のフォームは**別の登録に一致したときだけ**差し替える (規則と経緯は
  // selectionAfterSave の doc。#103 = 同じ登録のまま / 2026-09-14 = 一致が外れた経路)。
  const r = selectionAfterSave(profiles.value, llm.value, selectedProfileId.value);
  selectedProfileId.value = r.selectedId;
  if (r.fill) {
    pricingForm.value = pricingToForm(r.fill.pricing);
    contextForm.value = contextToForm(r.fill.contextTokens);
  }
}

// コンボで選んだら、下のフォームへ即反映する (表示のみ・.env には書かない)。
function onSelectProfile() {
  const p = profiles.value.find((x) => x.id === selectedProfileId.value);
  if (!p) return;
  llm.value = {
    base_url: p.baseUrl,
    model: p.model,
    api_key: p.apiKey,
    use_tools: p.useTools,
    effort: p.effort,
    max_tokens: p.maxTokens,
  };
  llmWarnings.value = []; // 表示を替えただけ = まだ書いていないので前の警告は当たらない
  pricingForm.value = pricingToForm(p.pricing);
  contextForm.value = contextToForm(p.contextTokens);
  llmStatus.value = t("settings.status.profileShowing", { name: p.name });
}

// [➕] 表示名の入力欄を開く。設定は下のフォームの現在値を登録する。
function openAddForm() {
  draftName.value = "";
  showAddForm.value = true;
}
function cancelAddForm() {
  showAddForm.value = false;
}
// 下のフォームの現在値 + 入力した表示名で新規プロファイルを登録し、選択状態にする。
async function saveDraft() {
  const name = draftName.value.trim();
  if (!name) {
    llmStatus.value = t("settings.status.nameRequired");
    return;
  }
  const profile: AiModelProfile = {
    id: newProfileId(),
    name,
    model: llm.value.model.trim(),
    baseUrl: llm.value.base_url.trim(),
    apiKey: llm.value.api_key.trim(),
    useTools: llm.value.use_tools,
    effort: llm.value.effort.trim(),
    maxTokens: llm.value.max_tokens.trim(),
    pricing: parsePricing(pricingForm.value),
    contextTokens: parseContextTokens(contextForm.value),
  };
  profiles.value = [...profiles.value, profile];
  await saveProfiles(profiles.value);
  selectedProfileId.value = profile.id;
  showAddForm.value = false;
  const typed = [pricingForm.value.input, pricingForm.value.cacheRead, pricingForm.value.output].some((s) => s.trim() !== "");
  llmStatus.value =
    typed && !profile.pricing
      ? t("settings.status.profileAddedPricingIncomplete", { name })
      : t("settings.status.profileAdded", { name });
}

// [🗑] 選択中プロファイルを削除する (確認あり)。.env には触れない。
async function deleteProfile() {
  const p = profiles.value.find((x) => x.id === selectedProfileId.value);
  if (!p) {
    llmStatus.value = t("settings.status.selectToDelete");
    return;
  }
  if (!(await game.askConfirm(t("settings.status.confirmDelete", { name: p.name }), t("store.deleteConfirmOk")))) return;
  profiles.value = profiles.value.filter((x) => x.id !== p.id);
  await deleteProfileSecret(p.id);
  await saveProfiles(profiles.value);
  selectedProfileId.value = "";
  llmStatus.value = t("settings.status.profileDeleted", { name: p.name });
}
// --- あらすじ要約用モデル (spec 10) ---
// 実体は env (SUMMARY_LLM_*、app_data/.env)。localStorage の選択 id は UI 表示用。
// 空 = GM と同じ client を共用 (既定)。選択 = 即保存 (フォーム編集が無いので選択が決定)。
const SUMMARY_PROFILE_KEY = "kataribe.summaryProfileId";
const summaryProfileId = ref(localStorage.getItem(SUMMARY_PROFILE_KEY) || "");
const summaryStatus = ref("");
async function applySummaryProfile() {
  try {
    if (!summaryProfileId.value) {
      await invoke("set_summary_llm_config", { baseUrl: "", model: "", apiKey: "" });
      localStorage.removeItem(SUMMARY_PROFILE_KEY);
      summaryStatus.value = t("settings.status.summarySameAsGm");
      return;
    }
    const p = profiles.value.find((x) => x.id === summaryProfileId.value);
    if (!p) return;
    await invoke("set_summary_llm_config", {
      baseUrl: p.baseUrl.trim(),
      model: p.model.trim(),
      apiKey: p.apiKey.trim(),
    });
    localStorage.setItem(SUMMARY_PROFILE_KEY, summaryProfileId.value);
    summaryStatus.value = t("settings.status.summaryUsing", { name: p.name });
  } catch (e) {
    summaryStatus.value = t("settings.status.saveFailed", { error: String(e) });
  }
}
// 直前の語りを何ターン分そのまま GM に渡すか (2026-09-13)。**0 = 既定** (harness 側の 3)。
// あらすじの待ち時間と同じく独立した command で保存する。
const recentTurns = ref(0);
async function loadRecentTurns() {
  try {
    recentTurns.value = (await invoke<number>("get_recent_turns")) ?? 0;
  } catch {
    recentTurns.value = 0;
  }
}
async function applyRecentTurns() {
  try {
    await invoke("set_recent_turns", { turns: recentTurns.value });
    summaryStatus.value =
      recentTurns.value > 0
        ? t("settings.status.recentTurnsSet", { turns: recentTurns.value })
        : t("settings.status.recentTurnsDefault");
  } catch (e) {
    summaryStatus.value = t("settings.status.saveFailed", { error: String(e) });
  }
}
// 要約 1 回のタイムアウト秒。**0 = 既定** (既定値は harness 側の単一定義なので frontend に焼かない)。
// プロファイル選択とは別 command = 片方の保存でもう片方を巻き添えで消さない。
const summaryTimeout = ref(0);
async function loadSummaryTimeout() {
  try {
    const v = await invoke<{ timeout_secs: number }>("get_summary_llm_config");
    summaryTimeout.value = v.timeout_secs ?? 0;
  } catch {
    summaryTimeout.value = 0;
  }
}
async function applySummaryTimeout() {
  try {
    await invoke("set_summary_timeout", { secs: summaryTimeout.value });
    summaryStatus.value =
      summaryTimeout.value > 0
        ? t("settings.status.summaryTimeoutSet", { secs: summaryTimeout.value })
        : t("settings.status.summaryTimeoutDefault");
  } catch (e) {
    summaryStatus.value = t("settings.status.saveFailed", { error: String(e) });
  }
}

// --- AI 編集用モデル (spec 29 決定 10) ---
// 実体は env (EDITOR_LLM_*、app_data/.env)。あらすじ用と同じ機構で、選択 = 即保存。
// 空 = GM と同じ (既定)。edit_assist_run は毎回 env を読むので次の実行から効く。
const EDITOR_PROFILE_KEY = "kataribe.editorProfileId";
const editorProfileId = ref(localStorage.getItem(EDITOR_PROFILE_KEY) || "");
const editorStatus = ref("");
// .env に手書きされた EDITOR_LLM_* が有効なのに、登録モデルのどれとも一致しないとき
// (Phase E までは手書きしか経路が無かった) のモデル名。select は「GM と同じ」に見えるが
// 実体は別モデル、という嘘を画面に出さないための注記。
const editorEnvModel = ref("");
async function loadEditorProfile() {
  try {
    const v = await invoke<{ base_url: string; model: string; enabled: boolean }>("get_editor_llm_config");
    editorEnvModel.value = "";
    if (!v.enabled) {
      // env は空 = GM と同じ。localStorage の選択が残っていれば古いので捨てる。
      editorProfileId.value = "";
      localStorage.removeItem(EDITOR_PROFILE_KEY);
      return;
    }
    const stored = profiles.value.find((x) => x.id === editorProfileId.value);
    if (stored && stored.model.trim() === v.model && stored.baseUrl.trim() === v.base_url) return;
    // 選択が無いか食い違う: env の中身と一致する登録モデルを探して選択状態にする (表示のみ・書かない)。
    const match = profiles.value.find((x) => x.model.trim() === v.model && x.baseUrl.trim() === v.base_url);
    if (match) {
      editorProfileId.value = match.id;
      localStorage.setItem(EDITOR_PROFILE_KEY, match.id);
    } else {
      editorProfileId.value = "";
      editorEnvModel.value = v.model || v.base_url;
    }
  } catch {
    /* Tauri 外 */
  }
}
async function applyEditorProfile() {
  try {
    if (!editorProfileId.value) {
      await invoke("set_editor_llm_config", { baseUrl: "", model: "", apiKey: "" });
      localStorage.removeItem(EDITOR_PROFILE_KEY);
      editorEnvModel.value = "";
      editorStatus.value = t("settings.status.editorSameAsGm");
      return;
    }
    const p = profiles.value.find((x) => x.id === editorProfileId.value);
    if (!p) return;
    await invoke("set_editor_llm_config", {
      baseUrl: p.baseUrl.trim(),
      model: p.model.trim(),
      apiKey: p.apiKey.trim(),
    });
    localStorage.setItem(EDITOR_PROFILE_KEY, editorProfileId.value);
    editorEnvModel.value = "";
    editorStatus.value = t("settings.status.editorUsing", { name: p.name });
  } catch (e) {
    editorStatus.value = t("settings.status.saveFailed", { error: String(e) });
  }
}

// 選択中の登録モデルがあるか (「登録モデルも更新」の可否)。
const canUpdateProfile = computed(() => profiles.value.some((p) => p.id === selectedProfileId.value));

// `sync` = 書いた .env と一致する登録を選択状態にする。「保存 + 登録モデルを更新」は
// 自分で選択を決めるので false で呼ぶ (書き換える前の登録簿で同期すると、偶然一致した
// **別の**登録へ選択とフォームが飛ぶ)。
async function saveLlm(sync = true): Promise<boolean> {
  llmStatus.value = t("settings.status.saving");
  try {
    llmWarnings.value = await invoke<string[]>("set_llm_config", {
      baseUrl: llm.value.base_url.trim(),
      model: llm.value.model.trim(),
      apiKey: llm.value.api_key.trim(),
      useTools: llm.value.use_tools,
      effort: llm.value.effort.trim(),
      maxTokens: llm.value.max_tokens.trim(),
    });
    llmStatus.value = t("settings.status.llmSaved");
    if (sync) syncSelectionToConfig(); // 直接編集が登録済みと一致すればコンボの選択に反映
    game.refreshLlmModel(); // TitleBar のバッジ + ウィンドウタイトルへ即時反映
    void loadSecretStatus(); // spec 34: 鍵が資格情報ストアに入ったか (.env へ退避したか)
    return true;
  } catch (e) {
    llmWarnings.value = []; // 書けていないので前回の警告は嘘になる
    llmStatus.value = t("settings.status.saveFailed", { error: String(e) });
    return false;
  }
}

// .env に加えて**選択中の登録モデルも**書き換える (2026-08-26 ユーザー要望)。
// 従来は API キーを変えるのに一度消して作り直すしかなかった — 登録は id と表示名を保ったまま
// 中身だけ差し替える。id を保つので、あらすじ要約用に選ばれている場合の紐づきも切れない。
async function saveLlmAndProfile() {
  const p = profiles.value.find((x) => x.id === selectedProfileId.value);
  if (!p) {
    llmStatus.value = t("settings.status.selectToUpdate");
    return;
  }
  // 単価は .env を書く**前**にフォームから取る (saveLlm の中の同期がフォームに触りうるため)。
  const pricing = parsePricing(pricingForm.value);
  const contextTokens = parseContextTokens(contextForm.value);
  const pricingTyped = [pricingForm.value.input, pricingForm.value.cacheRead, pricingForm.value.output].some((s) => s.trim() !== "");
  // **.env を先に書き、成功したときだけ登録を書き換える** — 失敗したのに登録簿だけ新しくすると、
  // 一度も適用されていない値が「登録済み」として残る。
  if (!(await saveLlm(false))) return;
  const updated: AiModelProfile = {
    ...p,
    model: llm.value.model.trim(),
    baseUrl: llm.value.base_url.trim(),
    apiKey: llm.value.api_key.trim(),
    useTools: llm.value.use_tools,
    effort: llm.value.effort.trim(),
    maxTokens: llm.value.max_tokens.trim(),
    pricing,
    contextTokens,
  };
  profiles.value = profiles.value.map((x) => (x.id === p.id ? updated : x));
  await saveProfiles(profiles.value);
  selectedProfileId.value = p.id; // 一致するようになったので選択が戻る
  // このモデルをあらすじ要約に使っているなら、そちらの env も追随させる。
  // (追随させないと GM だけ直り、要約は古いキーのまま静かに失敗し続ける)
  if (summaryProfileId.value === p.id) await applySummaryProfile();
  if (editorProfileId.value === p.id) await applyEditorProfile();
  // 3 欄揃っていない単価は保存されない (部分見積もりを作らない)。黙って落とさず告げる。
  llmStatus.value =
    pricingTyped && !pricing
      ? t("settings.status.profileUpdatedPricingIncomplete", { name: p.name })
      : t("settings.status.profileUpdated", { name: p.name });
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
          <section v-if="tab === 'display'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.display.heading") }}</h3>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.display.fontSize") }}
              <select
                v-model.number="fontScale"
                class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="applyFont"
              >
                <option :value="16">{{ t("settings.display.fontSmall") }}</option>
                <option :value="18">{{ t("settings.display.fontNormal") }}</option>
                <option :value="20">{{ t("settings.display.fontLarge") }}</option>
                <option :value="24">{{ t("settings.display.fontXlarge") }}</option>
              </select>
            </label>
            <p class="text-parchment/40 text-xs">{{ t("settings.display.fontNote") }}</p>

            <hr class="border-ash/60" />
            <h3 class="text-parchment font-bold">{{ t("settings.display.bodyHeading") }}</h3>
            <!-- 本文サイズ。0 = UI に合わせる (従来挙動)。UI の基準フォントと独立に選べる。 -->
            <label class="block text-sm text-parchment/70">
              {{ t("settings.display.msgSize") }}
              <select
                :value="game.msgSize"
                class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="game.setMsgSize(Number(($event.target as HTMLSelectElement).value))"
              >
                <option :value="0">{{ t("settings.display.msgSizeFollow") }}</option>
                <option :value="14">14px</option>
                <option :value="16">{{ t("settings.display.fontSmall") }}</option>
                <option :value="18">{{ t("settings.display.fontNormal") }}</option>
                <option :value="20">{{ t("settings.display.fontLarge") }}</option>
                <option :value="22">22px</option>
                <option :value="24">{{ t("settings.display.fontXlarge") }}</option>
                <option :value="28">28px</option>
              </select>
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.display.font") }}
              <select
                :value="game.msgFont"
                class="mt-1 block w-56 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="game.setMsgFont(($event.target as HTMLSelectElement).value)"
              >
                <option v-for="f in messageFonts" :key="f.id" :value="f.id">{{ t(`settings.display.fonts.${f.id}`) }}</option>
              </select>
            </label>
            <div class="flex items-end gap-3">
              <label class="block text-sm text-parchment/70">
                {{ t("settings.display.color") }}
                <input
                  type="color"
                  :value="msgColorValue"
                  class="mt-1 block h-8 w-16 cursor-pointer rounded bg-ash/40 p-0.5"
                  @input="game.setMsgColor(($event.target as HTMLInputElement).value)"
                />
              </label>
              <button
                class="rounded bg-ash/40 hover:bg-ash/70 px-2 py-1 text-xs text-parchment/70"
                :disabled="!game.msgColor"
                :class="{ 'opacity-40': !game.msgColor }"
                @click="game.setMsgColor('')"
              >
                {{ t("settings.display.resetDefault") }}
              </button>
            </div>
            <div class="flex items-end gap-3">
              <label class="block text-sm text-parchment/70">
                {{ t("settings.display.authoredColor") }}
                <input
                  type="color"
                  :value="authoredColorValue"
                  class="mt-1 block h-8 w-16 cursor-pointer rounded bg-ash/40 p-0.5"
                  @input="game.setAuthoredColor(($event.target as HTMLInputElement).value)"
                />
              </label>
              <button
                class="rounded bg-ash/40 hover:bg-ash/70 px-2 py-1 text-xs text-parchment/70"
                :disabled="!game.authoredColor"
                :class="{ 'opacity-40': !game.authoredColor }"
                @click="game.setAuthoredColor('')"
              >
                {{ t("settings.display.resetDefault") }}
              </button>
            </div>
            <p class="text-parchment/40 text-xs">{{ t("settings.display.authoredNote") }}</p>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.display.shadow", { value: game.msgShadow }) }}
              <input
                type="range"
                min="0"
                max="100"
                step="5"
                :value="game.msgShadow"
                class="mt-2 block w-64 accent-ember"
                @input="game.setMsgShadow(+($event.target as HTMLInputElement).value)"
              />
            </label>
            <!-- プレビュー: 現在の背景 (あれば) の上に本文サンプルを敷いて実際の見え方を確認 -->
            <div class="mt-1 w-full max-w-md rounded border border-ash px-4 py-3" :style="game.backgroundStyle">
              <p class="whitespace-pre-wrap leading-relaxed text-parchment" :style="previewStyle">
                {{ t("settings.display.preview") }}
              </p>
            </div>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.display.bodyNote") }}
            </p>

            <hr class="border-ash/60" />
            <h3 class="text-parchment font-bold">{{ t("settings.display.beatHeading") }}</h3>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.display.beatOpacity", { value: game.beatBgOpacity }) }}
              <input
                type="range"
                min="0"
                max="100"
                step="5"
                :value="game.beatBgOpacity"
                class="mt-2 block w-64 accent-ember"
                @input="game.setBeatBgOpacity(+($event.target as HTMLInputElement).value)"
              />
            </label>
            <!-- プレビュー: 現在の背景の上にビート/想起ブロックを敷いて実際の見え方を確認 -->
            <div class="mt-1 w-full max-w-md rounded border border-ash px-4 py-3" :style="game.backgroundStyle">
              <div class="border-l-2 border-ember/60 pl-3 space-y-1 rounded-r py-1.5 pr-3" :style="game.beatBgStyle">
                <p class="text-ember">{{ t("settings.display.previewBeat") }}</p>
                <p class="text-glow/70 text-sm pl-3 border-l border-ash">{{ t("settings.display.previewRecall") }}</p>
              </div>
            </div>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.display.beatNote") }}
            </p>
          </section>

          <!-- グラフィック -->
          <section v-else-if="tab === 'graphics'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.graphics.heading") }}</h3>
            <!-- 会話ペインの配色。舞台 (語りが読まれる場所) を UI テーマから切り離す。 -->
            <label class="block text-sm text-parchment/70">
              {{ t("settings.graphics.paneTheme") }}
              <select
                :value="game.paneTheme"
                class="mt-1 block w-64 rounded border border-ash bg-ash/30 px-2 py-1 text-sm"
                @change="game.setPaneTheme(($event.target as HTMLSelectElement).value as PaneTheme)"
              >
                <option value="dark">{{ t("settings.graphics.paneDark") }}</option>
                <option value="light">{{ t("settings.graphics.paneLight") }}</option>
                <option value="auto">{{ t("settings.graphics.paneAuto") }}</option>
              </select>
            </label>
            <HelpNote>{{ t("settings.graphics.paneNote") }}</HelpNote>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.graphics.brightness", { value: game.bgBrightness }) }}
              <input
                type="range"
                min="0"
                max="100"
                step="5"
                :value="game.bgBrightness"
                class="mt-2 block w-64 accent-ember"
                @input="game.setBgBrightness(+($event.target as HTMLInputElement).value)"
              />
            </label>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.graphics.note") }}
            </p>
            <!-- プレビュー: 現在の背景に暗幕を重ねたサンプル -->
            <div
              v-if="game.background"
              class="mt-2 h-24 w-64 rounded border border-ash"
              :style="game.backgroundStyle"
            />
            <p v-else class="text-parchment/40 text-xs">{{ t("settings.graphics.noPreview") }}</p>

            <!-- ダイスの開帳演出 (spec 18 Phase A) -->
            <label class="flex items-center gap-2 text-sm text-parchment/70 pt-2">
              <input
                type="checkbox"
                :checked="game.diceReveal"
                class="accent-ember"
                @change="game.setDiceReveal(($event.target as HTMLInputElement).checked)"
              />
              {{ t("settings.graphics.diceReveal") }}
            </label>
            <p class="text-parchment/40 text-xs">{{ t("settings.graphics.diceRevealNote") }}</p>
          </section>

          <!-- サウンド -->
          <section v-else-if="tab === 'sound'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.sound.heading") }}</h3>
            <label class="flex items-center gap-2 text-sm text-parchment/70">
              <input
                type="checkbox"
                class="accent-ember"
                :checked="game.audioMuted"
                @change="game.setAudioMuted(($event.target as HTMLInputElement).checked)"
              />
              {{ t("settings.sound.mute") }}
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.sound.volume", { value: game.audioVolume }) }}
              <input
                type="range"
                min="0"
                max="100"
                step="5"
                :value="game.audioVolume"
                :disabled="game.audioMuted"
                class="mt-2 block w-64 accent-ember disabled:opacity-40"
                @input="game.setAudioVolume(+($event.target as HTMLInputElement).value)"
              />
            </label>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.sound.note") }}
            </p>

            <!-- 卓の音声 (spec 23 Phase D)。複数マイクを挿した端末でどれを使うか。 -->
            <hr class="border-ash/40" />
            <h3 class="text-parchment font-bold pt-1">{{ t("settings.mic.heading") }}</h3>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.mic.device") }}
              <span class="mt-1 flex items-center gap-2">
                <select
                  v-model="micDevice"
                  class="w-64 rounded border border-ash bg-ash/30 px-2 py-1 text-sm"
                  @change="applyMicDevice"
                >
                  <option value="">{{ t("settings.mic.deviceDefault") }}</option>
                  <option v-for="d in micDevices" :key="d.deviceId" :value="d.deviceId">
                    {{ d.label || t("settings.mic.unnamed") }}
                  </option>
                </select>
                <button
                  class="rounded border border-ash px-2 py-1 text-xs hover:bg-ash/40"
                  @click="refreshMicDevices"
                >
                  {{ t("settings.voice.loadVoices") }}
                </button>
              </span>
            </label>
            <p class="text-parchment/40 text-xs">{{ t("settings.mic.note") }}</p>
            <p v-if="micLabelsHidden" class="text-ember text-xs">{{ t("settings.mic.needPermission") }}</p>

            <!-- 読み上げ (TTS)。プレイヤー側のチェックボックス一本で有効化 (imageGen と同型。
                 旧 use_tts 作者ゲートは 2026-08-31 撤去)。 -->
            <hr class="border-ash/40" />
            <h3 class="text-parchment font-bold pt-1">{{ t("settings.voice.heading") }}</h3>
            <label class="flex items-center gap-2 text-sm text-parchment/70">
              <input
                type="checkbox"
                class="accent-ember"
                :checked="game.ttsFeature"
                @change="game.setTtsFeature(($event.target as HTMLInputElement).checked)"
              />
              {{ t("settings.voice.enabled") }}
            </label>
            <p class="text-parchment/50 text-xs leading-relaxed">{{ t("settings.voice.enabledNote") }}</p>

            <label class="block text-sm text-parchment/70">
              {{ t("settings.voice.engine") }}
              <select
                v-model="voice.engine"
                class="mt-1 block w-64 rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
                @change="onVoiceEngineChange"
              >
                <option value="webSpeech">{{ t("settings.voice.engineWebSpeech") }}</option>
                <option value="voicevox">{{ t("settings.voice.engineVoicevox") }}</option>
                <option value="aivisSpeech">{{ t("settings.voice.engineAivis") }}</option>
                <option value="openaiCompatible">{{ t("settings.voice.engineOpenai") }}</option>
              </select>
            </label>
            <p class="text-parchment/40 text-xs">
              {{ voiceNeedsServer ? t("settings.voice.serverNote") : t("settings.voice.webSpeechNote") }}
            </p>

            <label v-if="voiceNeedsServer" class="block text-sm text-parchment/70">
              {{ t("settings.voice.serverUrl") }}
              <input
                v-model="voice.serverUrl"
                type="text"
                :placeholder="tts.DEFAULT_SERVER_URL[voice.engine]"
                class="mt-1 block w-full rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
                @change="onVoiceUrlChange"
              />
            </label>
            <p v-if="voice.engine === 'openaiCompatible'" class="text-warn/70 text-xs leading-relaxed">
              {{ t("settings.voice.openaiNote") }}
            </p>
            <label v-if="voice.engine === 'openaiCompatible'" class="block text-sm text-parchment/70">
              {{ t("settings.voice.model") }}
              <input
                v-model="voice.model"
                type="text"
                placeholder="irodori-tts"
                class="mt-1 block w-full rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
                @change="persistVoice"
              />
              <span class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.modelNote") }}</span>
            </label>
            <!-- 1 文の待ち時間 (spec 36 D6)。0 = 既定 (backend の 120 秒)。初回のモデル読み込みは試聴が温める。 -->
            <label v-if="voice.engine === 'openaiCompatible'" class="block text-sm text-parchment/70">
              {{ t("settings.voice.timeout") }}
              <select
                v-model.number="voice.timeoutSecs"
                class="mt-1 block w-64 rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
                data-testid="voice-timeout"
                @change="persistVoice"
              >
                <option :value="0">{{ t("settings.voice.timeoutDefault") }}</option>
                <option v-for="sec in [60, 180, 300, 600]" :key="sec" :value="sec">
                  {{ t("settings.voice.timeoutSecs", { secs: sec }) }}
                </option>
              </select>
              <span class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.timeoutNote") }}</span>
            </label>

            <!-- 話者は**インラインのリストボックス** (size 付き)。ネイティブの select は
                 ポップアップを OS が描くので CSS で高さを縛れず、話者が多いと画面外へ
                 はみ出して下まで届かない。size を付けると枠内描画になり、高さ固定 +
                 スクロールが効く。 -->
            <!-- 話者一覧を持たないエンジン (OpenAI 互換) は自由入力。voice の語彙は
                 サーバー実装ごとに違い、共通の列挙 API が無い。 -->
            <label v-if="!voiceHasList" class="block text-sm text-parchment/70">
              {{ t("settings.voice.speakerFree") }}
              <input
                v-model="voice.speaker"
                type="text"
                placeholder="none"
                class="mt-1 block w-full rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
                @change="persistVoice"
              />
              <span class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.speakerFreeNote") }}</span>
            </label>
            <label v-else class="block text-sm text-parchment/70">
              {{ t("settings.voice.speaker") }}
              <select
                v-model="voice.speaker"
                size="8"
                class="mt-1 block w-full h-44 overflow-y-auto rounded bg-ink border border-ash/60 px-1 py-1 text-parchment"
                @change="persistVoice"
              >
                <option value="">{{ t("settings.voice.speakerAuto") }}</option>
                <option v-if="orphanSpeaker" :value="orphanSpeaker" :title="orphanSpeaker">{{ orphanSpeaker }}</option>
                <!-- 話者名は長くなりうる (「れな(現実20代女子AIボイチェン@…」等)。option は
                     折り返さず切れるので、全文は title (hover) で読めるようにする。 -->
                <option v-for="v in voiceList" :key="v.id" :value="v.id" :title="v.label">{{ v.label }}</option>
              </select>
            </label>
            <button
              v-if="voiceHasList"
              type="button"
              class="px-2 py-1 text-xs rounded bg-ash/40 text-parchment/80 hover:bg-ash/60 disabled:opacity-40"
              :disabled="voiceBusy"
              @click="loadVoiceList"
            >
              {{ t("settings.voice.loadVoices") }}
            </button>

            <!-- 読み上げる範囲 (spec 35)。台詞だけなら地の文を読まない。 -->
            <label class="block text-sm text-parchment/70">
              {{ t("settings.voice.scope") }}
              <select
                v-model="voice.scope"
                class="mt-1 block w-64 rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
                data-testid="voice-scope"
                @change="persistVoice"
              >
                <option value="all">{{ t("settings.voice.scopeAll") }}</option>
                <option value="dialogue">{{ t("settings.voice.scopeDialogue") }}</option>
              </select>
              <span v-if="voice.scope === 'dialogue'" class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.scopeNote") }}</span>
            </label>

            <!-- キャラクターの声 (spec 35) は会話ペイン右下の読み上げの操作から開く (ユーザーFB 2026-10-15)。 -->
            <p class="text-parchment/50 text-xs" data-testid="character-voices-moved">{{ t("settings.voice.charactersMoved") }}</p>

            <label class="block text-sm text-parchment/70">
              {{ t("settings.voice.rate", { value: voice.rate.toFixed(1) }) }}
              <input
                v-model.number="voice.rate"
                type="range" min="0.5" max="2" step="0.1"
                class="mt-1 block w-64 accent-ember"
                @change="persistVoice"
              />
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.voice.pitch", { value: voice.pitch.toFixed(1) }) }}
              <input
                v-model.number="voice.pitch"
                type="range" min="-1" max="1" step="0.1"
                :disabled="!voiceHasPitch"
                class="mt-1 block w-64 accent-ember disabled:opacity-30"
                @change="persistVoice"
              />
            </label>
            <p
              v-if="voice.engine === 'aivisSpeech' && voice.pitch !== 0"
              class="text-warn/80 text-xs"
            >
              {{ t("settings.voice.pitchWarnAivis") }}
            </p>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.voice.volume", { value: Math.round(voice.volume * 100) }) }}
              <input
                v-model.number="voice.volume"
                type="range" min="0" max="1" step="0.05"
                :disabled="!voiceHasPitch"
                class="mt-1 block w-64 accent-ember disabled:opacity-30"
                @change="persistVoice"
              />
            </label>

            <div class="flex items-center gap-2">
              <button
                type="button"
                class="px-3 py-1 text-sm rounded bg-ember/80 text-ink font-bold hover:bg-ember disabled:opacity-40"
                :disabled="voiceBusy"
                @click="testVoice"
              >
                {{ t("settings.voice.test") }}
              </button>
              <button
                type="button"
                class="px-2 py-1 text-xs rounded bg-ash/40 text-parchment/80 hover:bg-ash/60"
                @click="resetVoice"
              >
                {{ t("settings.voice.reset") }}
              </button>
              <span v-if="voiceStatus" class="text-xs text-parchment/60 break-all">{{ voiceStatus }}</span>
            </div>
          </section>

          <!-- 画像生成 / 挿絵 (spec 24) -->
          <section v-else-if="tab === 'image'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.image.heading") }}</h3>
            <p class="text-parchment/60 text-sm">{{ t("settings.image.intro") }}</p>
            <label class="flex items-center gap-2 text-sm text-parchment/70">
              <input
                type="checkbox"
                class="accent-ember"
                :checked="img.enabled"
                @change="setImg({ enabled: ($event.target as HTMLInputElement).checked })"
              />
              {{ t("settings.image.enabled") }}
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.image.provider") }}
              <select
                :value="img.provider"
                class="mt-1 block w-56 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="onImageProviderChange(($event.target as HTMLSelectElement).value as ImageProvider)"
              >
                <option value="openai">{{ t("settings.image.providerOpenai") }}</option>
                <option value="gemini">{{ t("settings.image.providerGemini") }}</option>
                <option value="comfy">{{ t("settings.image.providerComfy") }}</option>
                <option value="meta">{{ t("settings.image.providerMeta") }}</option>
                <option value="xai">{{ t("settings.image.providerXai") }}</option>
              </select>
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.image.baseUrl") }}
              <input
                :value="slot.baseUrl"
                :placeholder="DEFAULT_BASE_URL[img.provider]"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="setSlot({ baseUrl: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <label v-if="img.provider !== 'comfy'" class="block text-sm text-parchment/70">
              {{ t("settings.image.model") }}
              <input
                :value="slot.model"
                :placeholder="DEFAULT_MODEL[img.provider]"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="setSlot({ model: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <div v-if="img.provider !== 'comfy'" class="space-y-1">
              <label class="block text-sm text-parchment/70">
                {{ t("settings.image.apiKey") }}
                <input
                  v-model="imageKeys[img.provider]"
                  type="password"
                  :placeholder="t('settings.model.apiKeyPlaceholder')"
                  class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                  @change="saveImageKey"
                />
              </label>
              <p class="text-parchment/40 text-xs">{{ imageKeyStatus || t("settings.image.keyNote") }}</p>
            </div>
            <div class="flex flex-wrap gap-3">
              <label class="block text-sm text-parchment/70">
                {{ t("settings.image.shape") }}
                <select
                  :value="img.shape"
                  class="mt-1 block w-36 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                  @change="setImg({ shape: ($event.target as HTMLSelectElement).value as ImageGenSettings['shape'] })"
                >
                  <option value="square">{{ t("settings.image.shapeSquare") }}</option>
                  <option value="landscape">{{ t("settings.image.shapeLandscape") }}</option>
                  <option value="portrait">{{ t("settings.image.shapePortrait") }}</option>
                </select>
              </label>
              <label
                class="block text-sm text-parchment/70"
                :class="{ 'opacity-40': !supportsDetail(img.provider) }"
                :title="supportsDetail(img.provider) ? undefined : t('settings.image.detailNotSupported')"
              >
                {{ t("settings.image.detail") }}
                <select
                  :value="img.detail"
                  :disabled="!supportsDetail(img.provider)"
                  class="mt-1 block w-44 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                  @change="setImg({ detail: ($event.target as HTMLSelectElement).value as ImageGenSettings['detail'] })"
                >
                  <option value="standard">{{ t("settings.image.detailStandard") }}</option>
                  <option value="high">{{ t("settings.image.detailHigh") }}</option>
                  <option v-if="supportsHighestDetail(img.provider)" value="highest">{{ t("settings.image.detailHighest") }}</option>
                </select>
              </label>
              <label class="block text-sm text-parchment/70">
                {{ t("settings.image.style") }}
                <select
                  :value="slot.style"
                  class="mt-1 block w-44 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                  @change="setSlot({ style: ($event.target as HTMLSelectElement).value as ProviderSlot['style'] })"
                >
                  <option value="">{{ t("settings.image.styleAuto", { style: img.provider === 'comfy' ? t('settings.image.styleTags') : t('settings.image.styleProse') }) }}</option>
                  <option value="prose">{{ t("settings.image.styleProse") }}</option>
                  <option value="tags">{{ t("settings.image.styleTags") }}</option>
                </select>
              </label>
            </div>
            <!-- seed 固定 (spec 27 B-4): 参照やプロンプトを差し替えて比べるための道具。
                 seed を持つのは ComfyUI だけなので、他プロバイダでは無効表示にする
                 (押せるのに効かない状態を作らない = ネガティブ欄と同じ流儀)。 -->
            <div class="flex items-end gap-3" :class="{ 'opacity-40': img.provider !== 'comfy' }">
              <label class="flex items-center gap-2 text-sm text-parchment/70">
                <input
                  type="checkbox"
                  :checked="img.lockSeed"
                  :disabled="img.provider !== 'comfy'"
                  class="accent-ember"
                  @change="setImg({ lockSeed: ($event.target as HTMLInputElement).checked })"
                />
                {{ t("settings.image.lockSeed") }}
              </label>
              <label class="text-sm text-parchment/70">
                {{ t("settings.image.seed") }}
                <input
                  type="number"
                  min="0"
                  :value="img.seed"
                  :disabled="img.provider !== 'comfy' || !img.lockSeed"
                  class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none disabled:opacity-50"
                  @change="setImg({ seed: Math.max(0, Math.floor(Number(($event.target as HTMLInputElement).value) || 0)) })"
                />
              </label>
            </div>
            <p class="text-xs text-parchment/40 -mt-1">{{ t("settings.image.lockSeedHint") }}</p>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.image.userPrefix") }}
              <input
                :value="img.userPrefix"
                :placeholder="t('settings.image.userPrefixPlaceholder')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="setImg({ userPrefix: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <label class="block text-sm text-parchment/70" :class="{ 'opacity-40': !supportsNegative(img.provider) }">
              {{ t("settings.image.negative") }}
              <input
                :value="slot.negative"
                :disabled="!supportsNegative(img.provider)"
                :placeholder="supportsNegative(img.provider) ? 'lowres, bad anatomy' : t('settings.image.negativeUnsupported')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none disabled:cursor-not-allowed"
                @change="setSlot({ negative: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <div v-if="img.provider === 'comfy'" class="space-y-1">
              <div class="block text-sm text-parchment/70">
                {{ t("settings.image.workflow") }}
                <!-- 保管枠 (3 つまで)。選んだ枠が下のエディタに出て、生成にもそれが使われる。 -->
                <div class="mt-1 flex flex-wrap items-center gap-1" role="radiogroup" data-testid="workflow-slots">
                  <button
                    v-for="i in workflowSlotIndexes"
                    :key="i"
                    type="button"
                    role="radio"
                    :aria-checked="slot.workflowIndex === i"
                    class="max-w-[10rem] truncate rounded px-2 py-0.5 text-xs transition-colors"
                    :class="
                      slot.workflowIndex === i
                        ? 'bg-ember/80 text-ink'
                        : 'bg-ash/40 text-parchment/70 hover:bg-ash/70'
                    "
                    :title="t('settings.image.workflowSlot', { n: i + 1 })"
                    data-testid="workflow-slot"
                    @click="setSlot(withWorkflowIndex(slot, i))"
                  >
                    {{ workflowSlotLabel(i) }}
                  </button>
                  <input
                    :value="slot.workflowNames?.[slot.workflowIndex] ?? ''"
                    :placeholder="t('settings.image.workflowName')"
                    class="ml-1 min-w-0 flex-1 rounded bg-ash/40 px-2 py-0.5 text-xs text-parchment focus:outline-none"
                    data-testid="workflow-name"
                    @change="setSlot(withWorkflowName(slot, ($event.target as HTMLInputElement).value))"
                  />
                </div>
                <span class="block text-parchment/40 text-xs mt-0.5">{{ t("settings.image.workflowSlotsNote") }}</span>
                <!-- spec 27 Phase C: 数百行の JSON を貼る欄なので、行番号・検索・構文エラーの
                     lint が効く CodeMirror にする (%ref_1% を目で探す欄でもある)。 -->
                <CodeEditor
                  class="mt-1"
                  language="json"
                  height="14rem"
                  :model-value="slot.workflowJson"
                  :placeholder="t('settings.image.workflowPlaceholder')"
                  @update:model-value="setSlot(withWorkflowText(slot, $event))"
                />
              </div>
              <div class="flex items-center gap-2">
                <button
                  class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
                  @click="insertGenericWorkflow"
                >
                  {{ t("settings.image.insertGeneric") }}
                </button>
                <span class="text-parchment/40 text-xs">{{ t("settings.image.workflowNote") }}</span>
              </div>
              <p v-if="workflowIgnoresSheets" class="text-xs text-ember">{{ t("settings.image.workflowNoRefs") }}</p>
              <p v-if="workflowIgnoresSeed" class="text-xs text-ember">{{ t("settings.image.workflowNoSeed") }}</p>
              <p v-if="workflowIgnoresNegative" class="text-xs text-ember">
                {{ t("settings.image.workflowNoNegative") }}
              </p>
            </div>
            <div class="flex flex-wrap gap-3 items-end">
              <label class="block text-sm text-parchment/70">
                {{ t("settings.image.timeout") }}
                <input
                  type="number"
                  min="0"
                  :value="slot.timeoutSecs || ''"
                  :placeholder="img.provider === 'comfy' ? '600' : img.provider === 'gemini' ? '90' : '120'"
                  class="mt-1 block w-28 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                  @change="setSlot({ timeoutSecs: Number(($event.target as HTMLInputElement).value) || 0 })"
                />
              </label>
              <label class="block text-sm text-parchment/70 flex-1 min-w-[12rem]">
                {{ t("settings.image.opacity", { value: Math.round(img.opacity * 100) }) }}
                <input
                  type="range"
                  min="30"
                  max="100"
                  :value="Math.round(img.opacity * 100)"
                  class="mt-1 block w-full accent-ember"
                  @input="setImg({ opacity: Number(($event.target as HTMLInputElement).value) / 100 })"
                />
              </label>
            </div>
            <div class="flex items-center gap-2">
              <button
                class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold disabled:opacity-50"
                :disabled="imageProbing"
                @click="probeImageGen"
              >
                {{ imageProbing ? t("settings.image.probing") : t("settings.image.probe") }}
              </button>
              <span class="text-parchment/60 text-xs">{{ imageProbeStatus }}</span>
            </div>
            <h4 class="text-parchment/80 font-bold text-sm pt-2">{{ t("settings.image.sheetsHeading") }}</h4>
            <p class="text-parchment/60 text-xs">{{ t("settings.image.sheetsIntro") }}</p>
            <div v-if="!game.started" class="text-parchment/40 text-xs">{{ t("settings.image.sheetsNoGame") }}</div>
            <template v-else>
              <div class="flex items-center gap-2">
                <button class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80" @click="refreshSheets">
                  {{ t("settings.image.sheetsRefresh") }}
                </button>
                <button
                  class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
                  :disabled="!sheets"
                  :class="{ 'opacity-40': !sheets }"
                  @click="openSheetsFolder"
                >
                  {{ t("settings.log.openFolder") }}
                </button>
                <span v-if="sheetsError" class="text-ember text-xs">{{ sheetsError }}</span>
              </div>
              <ul v-if="sheets" class="text-xs text-parchment/70 space-y-0.5">
                <li v-for="[name, size] in sheets.picked" :key="'p' + name">
                  <span class="text-glow">✓</span> {{ name }} <span class="text-parchment/40">({{ Math.round(size / 1024) }} KB)</span>
                </li>
                <li v-for="[name, reason] in sheets.skipped" :key="'s' + name" class="text-parchment/40">
                  ✗ {{ name }} — {{ sheetSkipLabel(reason) }}
                </li>
                <li v-if="!sheets.picked.length && !sheets.skipped.length" class="text-parchment/40">
                  {{ t("settings.image.sheetsNone", { dir: sheets.dir }) }}
                </li>
              </ul>
            </template>
            <h4 class="text-parchment/80 font-bold text-sm pt-2">{{ t("settings.image.folderHeading") }}</h4>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.image.folder") }}
              <input
                :value="img.folder"
                :placeholder="defaultImageDir || t('settings.log.folderPlaceholder')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="setImg({ folder: ($event.target as HTMLInputElement).value.trim() })"
              />
            </label>
            <div class="flex items-center gap-2">
              <button
                class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
                :disabled="!img.folder"
                :class="{ 'opacity-40': !img.folder }"
                @click="setImg({ folder: '' })"
              >
                {{ t("settings.log.resetDefault") }}
              </button>
              <button
                class="ml-auto rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
                @click="game.openImageFolder()"
              >
                {{ t("settings.log.openFolder") }}
              </button>
            </div>
            <p class="text-parchment/40 text-xs">{{ t("settings.image.note") }}</p>
          </section>

          <!-- ログ (会話ログのテキスト保存) -->
          <section v-else-if="tab === 'log'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.log.heading") }}</h3>
            <p class="text-parchment/60 text-sm">
              {{ t("settings.log.introPre") }}
              <span class="text-glow">{{ t("settings.log.recordIcon") }}</span>
              {{ t("settings.log.introPost") }}
            </p>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.log.folder") }}
              <input
                v-model="logDirInput"
                :placeholder="defaultLogDir || t('settings.log.folderPlaceholder')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @keyup.enter="applyLogDir"
              />
            </label>
            <div class="flex items-center gap-2">
              <button
                class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold"
                @click="applyLogDir"
              >
                {{ t("settings.log.apply") }}
              </button>
              <button
                class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
                :disabled="!game.logDir"
                :class="{ 'opacity-40': !game.logDir }"
                @click="((logDirInput = ''), applyLogDir())"
              >
                {{ t("settings.log.resetDefault") }}
              </button>
              <button
                class="ml-auto rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
                @click="game.openLogFolder()"
              >
                {{ t("settings.log.openFolder") }}
              </button>
            </div>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.log.note", { dir: defaultLogDir || t("settings.log.defaultDir") }) }}
            </p>
          </section>

          <!-- 言語設定 -->
          <section v-else-if="tab === 'language'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.language") }}</h3>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.displayLanguage") }}
              <select
                v-model="lang"
                class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
                @change="applyLang"
              >
                <option value="ja">日本語</option>
                <option value="en">English</option>
              </select>
            </label>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.languageNote") }}
            </p>
          </section>

          <!-- AIモデル (.env 連動) -->
          <section v-else-if="tab === 'model'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.model.heading") }}</h3>

            <!-- 登録モデル (localStorage)。選ぶと下のフォームに即反映 → 「保存」で .env へ書込。 -->
            <div class="space-y-2">
              <div class="flex items-center gap-1">
                <!-- min-w-0 + truncate: flex アイテムは既定 min-width:auto = **最長 option より
                     細くなれない**ので、長いモデル名 (「Claude-sonnet-5（claude-sonnet-5）」等) が
                     select を押し広げ、右ペインごと横スクロールしていた。 -->
                <select v-model="selectedProfileId" @change="onSelectProfile"
                  class="min-w-0 flex-1 truncate rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none">
                  <option value="" disabled>{{ t("settings.model.selectPlaceholder") }}</option>
                  <option v-for="p in profiles" :key="p.id" :value="p.id">
                    {{ p.name }}（{{ p.model || t("settings.model.modelUnset") }}）
                  </option>
                </select>
                <button
                  class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment"
                  :title="t('settings.model.addTitle')" :aria-label="t('settings.model.addAria')" @click="openAddForm">
                  <Icon name="plus" :size="16" />
                </button>
                <button
                  class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment disabled:opacity-40"
                  :disabled="!selectedProfileId" :title="t('settings.model.deleteTitle')" :aria-label="t('settings.model.deleteAria')"
                  @click="deleteProfile">
                  <Icon name="trash" :size="16" />
                </button>
              </div>

              <!-- 追加: 表示名だけ入力 (設定は下のフォームの現在値を使う)。 -->
              <div v-if="showAddForm" class="flex items-center gap-1">
                <input v-model="draftName" :placeholder="t('settings.model.draftPlaceholder')"
                  class="min-w-0 flex-1 rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
                  @keydown.enter="saveDraft" />
                <button class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold"
                  @click="saveDraft">{{ t("settings.model.register") }}</button>
                <button class="rounded px-2 py-1 text-sm text-parchment/60 hover:text-parchment"
                  @click="cancelAddForm">{{ t("settings.model.cancel") }}</button>
              </div>
            </div>

            <p class="text-parchment/50 text-xs">
              {{ t("settings.model.intro") }}
            </p>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.model.modelName") }}
              <input v-model="llm.model" :placeholder="t('settings.model.modelPlaceholder')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.model.endpoint") }}
              <input v-model="llm.base_url" :placeholder="t('settings.model.endpointPlaceholder')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
            </label>
            <label class="block text-sm text-parchment/70">
              {{ t("settings.model.apiKey") }}
              <input v-model="llm.api_key" type="password" :placeholder="t('settings.model.apiKeyPlaceholder')"
                class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
            </label>
            <!-- spec 34: 鍵の保存先。退避中 (資格情報ストアが使えない) なら何が平文かを言う。 -->
            <div class="flex flex-wrap items-center gap-2 text-xs" data-testid="key-store-status">
              <span v-if="secretFallbackKeys.length === 0 && !profileKeyFallback" class="text-parchment/60">
                {{ t("settings.model.keysInStore") }}
              </span>
              <span v-else class="text-warn">
                {{ t("settings.model.keysFallback", { keys: [...secretFallbackKeys, ...(profileKeyFallback ? [t("settings.model.keysFallbackProfiles")] : [])].join(", ") }) }}
              </span>
              <button type="button" class="ml-auto rounded px-2 py-0.5 text-parchment/70 hover:text-warn hover:bg-warn/10"
                data-testid="delete-all-keys" @click="deleteAllKeys">
                {{ t("settings.model.deleteKeys") }}
              </button>
            </div>
            <p v-if="deleteKeysStatus" class="text-xs text-parchment/60">{{ deleteKeysStatus }}</p>
            <label class="flex items-center gap-2 text-sm text-parchment/70">
              <input v-model="llm.use_tools" type="checkbox" class="accent-ember" />
              {{ t("settings.model.useTools") }}
            </label>
            <HelpNote>{{ t("settings.model.useToolsNote") }}</HelpNote>
            <!-- 思考の深さと出力上限 (2026-09-10 ユーザー要望「他のモデルでは効かせて Opus では
                 効かせない」)。**登録モデルごとの値**で、保存でこのモデルの .env に書かれる。
                 対にしてあるのは、思考が出力上限を食うため — 深さだけ選べると上限 4096 の
                 まま本文が空になる経路を UI から作れてしまう。 -->
            <div class="grid grid-cols-2 gap-2">
              <label class="block text-sm text-parchment/70">
                {{ t("settings.model.effort") }}
                <select v-model="llm.effort"
                  class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none">
                  <option value="">{{ t("settings.model.effortOff") }}</option>
                  <option value="low">low</option>
                  <option value="medium">medium</option>
                  <option value="high">high</option>
                  <option value="xhigh">xhigh</option>
                  <option value="max">max</option>
                </select>
              </label>
              <label class="block text-sm text-parchment/70">
                {{ t("settings.model.maxTokens") }}
                <input v-model="llm.max_tokens" inputmode="numeric"
                  :placeholder="t('settings.model.maxTokensPlaceholder')"
                  class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
              </label>
            </div>
            <HelpNote>{{ t("settings.model.effortNote") }}</HelpNote>
            <!-- 単価 (spec 30 Phase C)。**登録モデルの欄** (.env には書かない)。3 欄揃ったときだけ
                 利用量の見積もりに使う。既定値は無い (間違った金額は無いより悪い)。 -->
            <p class="text-parchment/70 text-sm pt-1">{{ t("settings.model.pricingHeading") }}</p>
            <div class="grid grid-cols-3 gap-2">
              <label class="block text-xs text-parchment/60">
                {{ t("settings.model.pricingInput") }}
                <input v-model="pricingForm.input" inputmode="decimal" placeholder="3.00"
                  class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
              </label>
              <label class="block text-xs text-parchment/60">
                {{ t("settings.model.pricingCacheRead") }}
                <input v-model="pricingForm.cacheRead" inputmode="decimal" placeholder="0.30"
                  class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
              </label>
              <label class="block text-xs text-parchment/60">
                {{ t("settings.model.pricingOutput") }}
                <input v-model="pricingForm.output" inputmode="decimal" placeholder="15.00"
                  class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
              </label>
            </div>
            <!-- spec 30 追補: コンテキスト長 + 価格表からの取り込み (opt-in・フォームに埋めるだけ)。 -->
            <div class="grid grid-cols-3 gap-2 items-end">
              <label class="block text-xs text-parchment/60">
                {{ t("settings.model.contextTokens") }}
                <input v-model="contextForm" inputmode="numeric" placeholder="200000"
                  class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
              </label>
              <label class="block text-xs text-parchment/60 col-span-2">
                {{ t("settings.model.priceTableUrl") }}
                <div class="mt-1 flex gap-2">
                  <input v-model="priceTableUrl" @change="savePriceTableUrl" :placeholder="DEFAULT_PRICE_TABLE_URL"
                    class="block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
                  <button
                    class="shrink-0 rounded bg-ash/60 hover:bg-ash px-3 py-1 text-xs text-parchment disabled:opacity-40"
                    :disabled="importingPrices"
                    :title="t('settings.model.pricingImportTitle')"
                    @click="importPricing"
                  >
                    {{ importingPrices ? t("settings.model.pricingImporting") : t("settings.model.pricingImport") }}
                  </button>
                </div>
              </label>
            </div>
            <HelpNote>{{ t("settings.model.pricingNote") }}</HelpNote>
            <p v-for="(w, i) in llmWarnings" :key="i" class="text-warn/90 text-xs">⚠ {{ w }}</p>
            <!-- 保存は 2 種類 (2026-08-26): .env だけ / .env と登録モデルの両方。
                 後者は選択中の登録が無ければ押せない (書き換える先が無い)。 -->
            <div class="flex flex-wrap items-center gap-2 pt-1">
              <button class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold" @click="saveLlm()">
                {{ t("settings.model.save") }}
              </button>
              <button
                class="rounded bg-ash/60 hover:bg-ash px-3 py-1 text-sm text-parchment disabled:opacity-40"
                :disabled="!canUpdateProfile"
                :title="t('settings.model.saveWithProfileTitle')"
                @click="saveLlmAndProfile"
              >
                {{ t("settings.model.saveWithProfile") }}
              </button>
              <span class="w-full text-xs text-parchment/60">{{ llmStatus }}</span>
            </div>
            <p class="text-parchment/40 text-xs">
              {{ t("settings.model.saveNote") }}
            </p>

            <!-- あらすじ要約用モデル (spec 10)。長編の章あらすじ生成に使う。安いモデルで十分。 -->
            <div class="pt-3 border-t border-ash/60 space-y-2">
              <h4 class="text-parchment font-bold text-sm">{{ t("settings.model.summaryHeading") }}</h4>
              <select
                v-model="summaryProfileId"
                @change="applySummaryProfile"
                class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
              >
                <option value="">{{ t("settings.model.summarySameAsGm") }}</option>
                <option v-for="p in profiles" :key="p.id" :value="p.id">
                  {{ p.name }}（{{ p.model || t("settings.model.modelUnset") }}）
                </option>
              </select>
              <HelpNote>{{ t("settings.model.summaryNote") }}</HelpNote>
              <label class="block text-parchment/70 text-xs pt-1">{{ t("settings.model.summaryTimeout") }}</label>
              <select
                v-model.number="summaryTimeout"
                @change="applySummaryTimeout"
                class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
              >
                <option :value="0">{{ t("settings.model.summaryTimeoutDefault") }}</option>
                <option v-for="sec in [90, 120, 180, 240, 300, 600]" :key="sec" :value="sec">
                  {{ t("settings.model.summaryTimeoutSecs", { secs: sec }) }}
                </option>
              </select>
              <HelpNote>{{ t("settings.model.summaryTimeoutNote") }}</HelpNote>
              <label class="block text-parchment/70 text-xs pt-1">{{ t("settings.model.recentTurns") }}</label>
              <select
                v-model.number="recentTurns"
                @change="applyRecentTurns"
                class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
              >
                <option :value="0">{{ t("settings.model.recentTurnsDefault") }}</option>
                <option v-for="n in [1, 2, 3, 5, 8, 12]" :key="n" :value="n">
                  {{ t("settings.model.recentTurnsN", { turns: n }) }}
                </option>
              </select>
              <HelpNote>{{ t("settings.model.recentTurnsNote") }}</HelpNote>
              <span v-if="summaryStatus" class="text-xs text-parchment/60">{{ summaryStatus }}</span>
            </div>

            <!-- 利用量 (spec 30 Phase C)。このセッションの役割別累計・画像・合計。会話ログには出さない。 -->
            <div class="pt-3 border-t border-ash/60 space-y-2">
              <div class="flex items-center gap-3">
                <h4 class="text-parchment font-bold text-sm">{{ t("settings.usage.heading") }}</h4>
                <button class="text-xs text-parchment/60 hover:text-parchment underline" @click="loadUsage">
                  {{ t("settings.usage.reload") }}
                </button>
              </div>
              <p v-if="!usage || (usage.total.requests === 0 && usage.image.requests === 0)" class="text-parchment/50 text-xs">
                {{ t("settings.usage.none") }}
              </p>
              <div v-else class="overflow-x-auto">
                <table class="text-xs text-parchment/80 w-full whitespace-nowrap">
                  <thead>
                    <tr class="text-parchment/50">
                      <th class="text-left font-normal pr-2">{{ t("settings.usage.role") }}</th>
                      <th class="text-left font-normal pr-2">{{ t("settings.usage.model") }}</th>
                      <th class="text-right font-normal pr-2">{{ t("settings.usage.requests") }}</th>
                      <th class="text-right font-normal pr-2">{{ t("settings.usage.prompt") }}</th>
                      <th class="text-right font-normal pr-2">{{ t("settings.usage.cacheRead") }}</th>
                      <th class="text-right font-normal pr-2">{{ t("settings.usage.completion") }}</th>
                      <th class="text-right font-normal">{{ t("settings.usage.cost") }}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="r in usage.llm" :key="r.role">
                      <td class="pr-2">{{ roleLabel(r.role) }}</td>
                      <td class="pr-2 max-w-[12rem] truncate" :title="r.model_id">
                        {{ r.model_id }}<span v-if="contextFor(r.model_id)" class="text-parchment/50"> ({{ t("settings.usage.context", { tokens: formatTokens(contextFor(r.model_id)!) }) }})</span>
                      </td>
                      <td class="text-right pr-2">{{ r.ledger.requests }}</td>
                      <td class="text-right pr-2">{{ formatTokens(r.ledger.prompt_tokens) }}</td>
                      <td class="text-right pr-2">{{ formatTokens(r.ledger.cache_read_tokens) }}</td>
                      <td class="text-right pr-2">{{ formatTokens(r.ledger.completion_tokens) }}</td>
                      <td class="text-right">{{ costLabel(r) }}</td>
                    </tr>
                    <tr v-if="usage.image.requests > 0">
                      <td class="pr-2">{{ roleLabel("illustration") }}</td>
                      <td class="pr-2"></td>
                      <td class="text-right pr-2">{{ t("settings.usage.imageCount", { count: usage.image.count }) }}</td>
                      <td class="text-right pr-2" colspan="2">{{ imageTokensLabel(usage.image) }}</td>
                      <td class="text-right pr-2">{{ usage.image.elapsed_sec.toFixed(1) }}s</td>
                      <td class="text-right">-</td>
                    </tr>
                    <tr class="text-parchment font-bold border-t border-ash/60">
                      <td class="pr-2">{{ t("settings.usage.total") }}</td>
                      <td></td>
                      <td class="text-right pr-2">{{ usage.total.requests }}</td>
                      <td class="text-right pr-2">{{ formatTokens(usage.total.prompt_tokens) }}</td>
                      <td class="text-right pr-2">{{ formatTokens(usage.total.cache_read_tokens) }}</td>
                      <td class="text-right pr-2">{{ formatTokens(usage.total.completion_tokens) }}</td>
                      <td class="text-right">{{ totalCostLabel() }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <HelpNote>{{ t("settings.usage.note") }}</HelpNote>
            </div>

            <!-- AI 編集用モデル (spec 29)。編集モードの ✨ と `play edit` が使う。ツール呼び出しが要る。 -->
            <div class="pt-3 border-t border-ash/60 space-y-2">
              <h4 class="text-parchment font-bold text-sm">{{ t("settings.model.editorHeading") }}</h4>
              <select
                v-model="editorProfileId"
                @change="applyEditorProfile"
                class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
              >
                <option value="">{{ t("settings.model.editorSameAsGm") }}</option>
                <option v-for="p in profiles" :key="p.id" :value="p.id">
                  {{ p.name }}（{{ p.model || t("settings.model.modelUnset") }}）
                </option>
              </select>
              <p v-if="editorEnvModel" class="text-warn/90 text-xs">
                {{ t("settings.model.editorEnvHint", { model: editorEnvModel }) }}
              </p>
              <HelpNote>{{ t("settings.model.editorNote") }}</HelpNote>
              <span v-if="editorStatus" class="text-xs text-parchment/60">{{ editorStatus }}</span>
            </div>
          </section>

          <!-- 開発者 -->
          <section v-else-if="tab === 'dev'" class="space-y-3">
            <h3 class="text-parchment font-bold">{{ t("settings.dev.heading") }}</h3>
            <label class="flex items-center gap-2 text-sm text-parchment/70">
              <input
                type="checkbox"
                class="accent-ember"
                :checked="game.devMode"
                @change="toggleDevMode(($event.target as HTMLInputElement).checked)"
              />
              {{ t("settings.dev.enable") }}
            </label>
            <span class="block text-xs text-ember/80 h-4">{{ devStatus }}</span>
            <p class="text-parchment/50 text-xs leading-relaxed">
              {{ t("settings.dev.descPre") }}
              <code class="text-glow">{{ t("settings.dev.descMeta") }}</code>
              {{ t("settings.dev.descPost") }}
            </p>
            <div class="rounded border border-ash/60 bg-ash/20 p-3 text-xs text-parchment/60 leading-relaxed">
              <p class="text-parchment/80 font-bold mb-1">{{ t("settings.dev.examplesTitle") }}</p>
              <p><code class="text-glow">{{ t("settings.dev.example1") }}</code></p>
              <p><code class="text-glow">{{ t("settings.dev.example2") }}</code></p>
              <p><code class="text-glow">{{ t("settings.dev.example3") }}</code></p>
              <p class="mt-1 text-parchment/40">
                {{ t("settings.dev.examplesNote") }}
              </p>
            </div>

            <!-- Jev による一貫性チェック (spec 32)。開発者モードの下位の道具 = ここに置く。 -->
            <div class="pt-3 border-t border-ash/60 space-y-2" data-testid="jev-section">
              <h4 class="text-parchment font-bold text-sm">{{ t("settings.dev.jevHeading") }}</h4>
              <p class="text-parchment/50 text-xs leading-relaxed">{{ t("settings.dev.jevDesc") }}</p>
              <HelpNote>{{ t("settings.dev.jevHelp1") }}<br />{{ t("settings.dev.jevHelp2") }}</HelpNote>
              <label class="block text-xs text-parchment/60">
                {{ t("settings.dev.jevAccount") }}
                <input
                  v-model="jevAccount"
                  type="text"
                  autocomplete="off"
                  spellcheck="false"
                  class="mt-1 block w-full rounded bg-ink border border-ash px-2 py-1 text-sm text-parchment focus:outline-none focus:border-ember"
                />
              </label>
              <label class="block text-xs text-parchment/60">
                {{ t("settings.dev.jevToken") }}
                <input
                  v-model="jevToken"
                  type="password"
                  autocomplete="off"
                  spellcheck="false"
                  class="mt-1 block w-full rounded bg-ink border border-ash px-2 py-1 text-sm text-parchment focus:outline-none focus:border-ember"
                />
              </label>
              <div class="flex items-center gap-3">
                <button
                  type="button"
                  class="px-3 py-1 rounded bg-ember/80 text-ink text-xs font-bold hover:bg-ember"
                  @click="saveJev"
                >
                  {{ t("settings.dev.jevSave") }}
                </button>
                <span class="text-xs text-ember/80">{{ jevStatus }}</span>
              </div>
              <p
                class="text-xs"
                :class="jevState === 'on' ? 'text-glow' : 'text-parchment/50'"
                data-testid="jev-state"
              >
                {{ t(`settings.dev.jevState_${jevState}`) }}
              </p>
            </div>
          </section>

          <!-- ヘルプ -->
          <section v-else class="space-y-2 text-sm text-parchment/70 leading-relaxed">
            <h3 class="text-parchment font-bold">{{ t("settings.help.heading") }}</h3>
            <p>{{ t("settings.help.line1") }}</p>
            <p>{{ t("settings.help.line2Pre") }} <span class="text-glow">⚙</span> {{ t("settings.help.line2Mid") }} <span class="text-glow">☰</span> {{ t("settings.help.line2Post") }}</p>
            <p>{{ t("settings.help.line3Pre") }} <code>packages/houkago</code>{{ t("settings.help.line3Post") }}</p>
            <p>{{ t("settings.help.line4") }}</p>
            <p>{{ t("settings.help.line5") }}</p>
            <p class="text-parchment/40">{{ t("settings.help.tagline") }}</p>
            <!-- 初回のナビゲーションをもう一度 (初回に飛ばした人・手順を忘れた人の戻り道) -->
            <button
              class="mt-2 rounded border border-ember/60 bg-ember/15 px-3 py-1.5 text-sm text-glow hover:bg-ember/25"
              @click="emit('open-tour')"
            >
              {{ t("settings.help.replayTour") }}
            </button>
          </section>
        </div>
      </div>
    </div>
  </div>
</template>
