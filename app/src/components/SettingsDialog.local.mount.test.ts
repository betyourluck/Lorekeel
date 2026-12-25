/**
 * 設定 > AIモデル > ローカルモデル (spec 43 D7)。
 *
 * 固定すること: 開くまで一覧を読まない・開いただけでは取得しない / 登録を作るとフォームに出て、保存で
 * `local://…?ctx=` が .env へ行く (鍵は空・コンテキスト長の欄が接続先へ写る) / 割り当て中は消せない / 報告の文。
 *
 * Red の確かめ方: saveLlm の `applyLocalContext()` を外すと、欄を 16384 にしても ctx=32768 のまま保存されて落ちる。
 */
import { flushPromises, type VueWrapper } from "@vue/test-utils";
import { describe, expect, it } from "vitest";

import { t } from "../i18n";
import type { LocalLlmView } from "../localModels";
import { ipcCalls, mountWith, type IpcTable } from "../test/mount";
import SettingsDialog from "./SettingsDialog.vue";

const model = { repo: "unsloth/Qwen3.5-4B-GGUF", file: "Qwen3.5-4B-IQ4_XS.gguf" };

function viewOf(over: Partial<LocalLlmView> = {}): LocalLlmView {
  return {
    runtime: { version: "b13604", bytes: 31_132_407, installed: true },
    models: [],
    useGpu: true,
    settingsError: null,
    catalogError: null,
    gpuName: null,
    lastFailure: null,
    download: null,
    appVersion: "0.7.12",
    os: "windows x86_64",
    ...over,
  };
}
const installed = (inUse: boolean) => ({
  ...model, sha256: "aa", bytes: 2_477_053_088, present: true, running: false, placement: null, contextLength: null, inUse,
});

async function open(view: () => LocalLlmView, extra: IpcTable = {}): Promise<VueWrapper> {
  let env = { base_url: "https://api.x.ai/v1", model: "grok", api_key: "sk", use_tools: true, effort: "", max_tokens: "", lenient_speakers: false };
  const w = mountWith(SettingsDialog, {}, {
    get_llm_config: () => ({ ...env }),
    get_default_log_dir: () => "C:\\logs",
    get_default_image_dir: () => "C:\\images",
    get_image_api_keys: () => ({ openai: "", gemini: "" }),
    get_summary_llm_config: () => ({ timeout_secs: 0 }),
    get_recent_turns: () => 0,
    usage_snapshot: () => null,
    get_editor_llm_config: () => ({ base_url: "", model: "", enabled: false }),
    get_dev_mode: () => false,
    get_jev_config: () => ({ account_id: "", api_token: "" }),
    get_profile_secrets: () => ({}),
    set_profile_secrets: () => null,
    secret_store_status: () => ({ fallback_keys: [] }),
    set_llm_config: (a) => {
      env = { ...env, base_url: String(a?.baseUrl), model: String(a?.model), api_key: String(a?.apiKey) };
      return [];
    },
    "plugin:window|set_title": () => null,
    local_llm_view: view,
    local_llm_download: () => "started",
    ...extra,
  });
  await flushPromises();
  const tab = w.findAll("button").find((b) => b.text() === t("settings.tabs.model"));
  if (!tab) throw new Error("AIモデル のタブが見つからない");
  await tab.trigger("click");
  await flushPromises();
  expect(ipcCalls.some((c) => c.cmd === "local_llm_view"), "開くまで読まない").toBe(false);
  await w.get('[data-testid="local-toggle"]').trigger("click");
  await flushPromises();
  return w;
}
const calls = (cmd: string) => ipcCalls.filter((c) => c.cmd === cmd);
const button = (w: VueWrapper, text: string) => {
  const b = w.get('[data-testid="local-models"]').findAll("button").find((x) => x.text() === text);
  if (!b) throw new Error(`ボタンが無い: ${text}`);
  return b;
};

describe("ローカルモデル", () => {
  it("試験的と書き、開いただけでは取得しない。URL を貼ると 2 つの欄へ割れて、押したら取りに行く", async () => {
    const w = await open(() => viewOf());
    expect(w.get('[data-testid="local-experimental"]').text()).toBe(t("localModels.experimental"));
    expect(calls("local_llm_download")).toHaveLength(0);
    await w.get('[data-testid="local-repo"]').setValue(`https://huggingface.co/${model.repo}/blob/main/${model.file}`);
    await w.get('[data-testid="local-typed"]').trigger("click");
    await flushPromises();
    expect(calls("local_llm_download").map((c) => c.args)).toEqual([{ model }]);
  });

  it("登録を作って保存すると、コンテキスト長の欄が接続先に写り、鍵は空で書かれる", async () => {
    const w = await open(() => viewOf({ models: [installed(false)] }));
    await button(w, t("localModels.register")).trigger("click");
    await flushPromises();
    expect(w.find('[data-testid="local-profile-note"]').exists()).toBe(true);
    expect(w.find(`input[placeholder="${t("settings.model.apiKeyPlaceholder")}"]`).exists(), "鍵の欄は出さない").toBe(false);
    const context = w.get('input[placeholder="200000"]');
    expect((context.element as HTMLInputElement).value).toBe("32768");
    await context.setValue("16384");
    const save = w.findAll("button").find((b) => b.text() === t("settings.model.saveWithProfile"));
    await save?.trigger("click");
    await flushPromises();
    const url = `local://${model.repo}/${model.file}?ctx=16384`;
    expect(calls("set_llm_config").slice(-1)[0]?.args).toMatchObject({ baseUrl: url, apiKey: "", model: "Qwen3.5-4B-IQ4_XS" });
    const saved = JSON.parse(localStorage.getItem("kataribe.aiModelProfiles") ?? "[]");
    expect(saved).toHaveLength(1);
    expect(saved[0]).toMatchObject({ baseUrl: url, contextTokens: 16384 });
    // もう一度押しても増えない。
    await button(w, t("localModels.register")).trigger("click");
    await flushPromises();
    expect(JSON.parse(localStorage.getItem("kataribe.aiModelProfiles") ?? "[]")).toHaveLength(1);
  });

  it("割り当て中のモデルは消せず、直近の失敗と報告の文が画面に出る", async () => {
    const lastFailure = { model, reason: "start_failed", detail: "Device memory allocation failed", contextLength: 32768 };
    const w = await open(() => viewOf({ models: [installed(true)], lastFailure }));
    expect(button(w, t("localModels.trash")).attributes("disabled")).toBeDefined();
    expect(w.get('[data-testid="local-models"]').text()).toContain(lastFailure.detail);
    await w.get('[data-testid="local-report"]').trigger("click");
    await flushPromises();
    expect(w.get('[data-testid="local-models"] pre').text()).toContain("start_failed");
  });
});
