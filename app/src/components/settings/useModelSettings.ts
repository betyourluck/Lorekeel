/**
 * 設定ダイアログの状態: AI モデル タブ (.env の LLM 設定・登録モデル・単価と価格表・あらすじ要約用
 * と AI 編集用のモデル)。利用量の表は useUsagePanel。
 */
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { t } from "../../i18n";
import {
  DEFAULT_PRICE_TABLE_URL,
  PRICE_TABLE_URL_KEY,
  describeCandidate,
  matchPrice,
  parseContextTokens,
  pricingFormFromEntry,
  type PriceTable,
} from "../../prices";
import { localContext, localProfile, profileUses, withLocalContext, type LocalModelRef } from "../../localModels";
import { deleteProfileSecret } from "../../profileSecrets";
import {
  newProfileId,
  selectionAfterSave,
  useGameStore,
  type AiModelProfile,
} from "../../stores/game";
import { parsePricing, type Pricing } from "../../usage";
import type { SecretStatus } from "./useSecretStatus";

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
  /** LLM_LENIENT_SPEAKERS (spec 35 の逃げ道、既定 false)。 */
  lenient_speakers: boolean;
}

export function useModelSettings(secrets: SecretStatus) {
  const game = useGameStore();
  const { loadSecretStatus, saveProfiles } = secrets;

  const llm = ref<LlmConfigView>({
    base_url: "",
    model: "",
    api_key: "",
    use_tools: true,
    effort: "",
    max_tokens: "",
    lenient_speakers: false,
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
      lenient_speakers: p.lenientSpeakers,
    };
    llmWarnings.value = []; // 表示を替えただけ = まだ書いていないので前の警告は当たらない
    pricingForm.value = pricingToForm(p.pricing);
    contextForm.value = contextToForm(localContext(p.baseUrl) ?? p.contextTokens);
    llmStatus.value = t("settings.status.profileShowing", { name: p.name });
  }

  // spec 43: 入れたローカルのモデルを登録し、下のフォームへ出す。同じモデルの登録があればそれを選ぶだけ。
  // .env には書かない (他の登録と同じく「保存」が決める)。
  async function addLocalProfile(model: LocalModelRef) {
    let p = profiles.value.find((x) => profileUses(x, model));
    if (!p) {
      p = localProfile(model);
      profiles.value = [...profiles.value, p];
      await saveProfiles(profiles.value);
    }
    selectedProfileId.value = p.id;
    onSelectProfile();
    llmStatus.value = t("localModels.registered", { name: p.name });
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
    applyLocalContext();
    const profile: AiModelProfile = {
      id: newProfileId(),
      name,
      model: llm.value.model.trim(),
      baseUrl: llm.value.base_url.trim(),
      apiKey: llm.value.api_key.trim(),
      useTools: llm.value.use_tools,
      effort: llm.value.effort.trim(),
      maxTokens: llm.value.max_tokens.trim(),
      lenientSpeakers: llm.value.lenient_speakers,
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

  // spec 43: ローカルのモデルのコンテキスト長は接続先に書く (サーバーの起動時にしか決められない)。人が触る欄は
  // 「コンテキスト長」の 1 つで、書く直前にここで写す。空なら接続先の値のまま。
  function applyLocalContext() {
    llm.value.base_url = withLocalContext(llm.value.base_url, parseContextTokens(contextForm.value));
  }

  // `sync` = 書いた .env と一致する登録を選択状態にする。「保存 + 登録モデルを更新」は
  // 自分で選択を決めるので false で呼ぶ (書き換える前の登録簿で同期すると、偶然一致した
  // **別の**登録へ選択とフォームが飛ぶ)。
  async function saveLlm(sync = true): Promise<boolean> {
    applyLocalContext();
    llmStatus.value = t("settings.status.saving");
    try {
      llmWarnings.value = await invoke<string[]>("set_llm_config", {
        baseUrl: llm.value.base_url.trim(),
        model: llm.value.model.trim(),
        apiKey: llm.value.api_key.trim(),
        useTools: llm.value.use_tools,
        effort: llm.value.effort.trim(),
        maxTokens: llm.value.max_tokens.trim(),
        lenientSpeakers: llm.value.lenient_speakers,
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
      lenientSpeakers: llm.value.lenient_speakers,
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

  return {
    llm,
    llmStatus,
    llmWarnings,
    pricingForm,
    contextForm,
    priceTableUrl,
    importingPrices,
    savePriceTableUrl,
    importPricing,
    loadLlm,
    profiles,
    selectedProfileId,
    showAddForm,
    draftName,
    syncSelectionToConfig,
    onSelectProfile,
    openAddForm,
    cancelAddForm,
    saveDraft,
    deleteProfile,
    addLocalProfile,
    summaryProfileId,
    summaryStatus,
    applySummaryProfile,
    recentTurns,
    loadRecentTurns,
    applyRecentTurns,
    summaryTimeout,
    loadSummaryTimeout,
    applySummaryTimeout,
    editorProfileId,
    editorStatus,
    editorEnvModel,
    loadEditorProfile,
    applyEditorProfile,
    canUpdateProfile,
    saveLlm,
    saveLlmAndProfile,
  };
}

export type ModelSettings = ReturnType<typeof useModelSettings>;
