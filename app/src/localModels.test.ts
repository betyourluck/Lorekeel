import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import {
  DOWNLOAD_FAILURES,
  failureText,
  formatSize,
  localBaseUrl,
  localContext,
  localProfile,
  parseModelUrl,
  placementText,
  profileUses,
  reportText,
  withLocalContext,
  type LocalLlmView,
} from "./localModels";
import { messages } from "./messages";

const model = { repo: "unsloth/Qwen3.5-4B-GGUF", file: "Qwen3.5-4B-IQ4_XS.gguf" };

describe("接続先の文字列", () => {
  it("コンテキスト長だけを差し替え、外の接続先には触らない", () => {
    const url = localBaseUrl(model, 32768);
    expect(url).toBe("local://unsloth/Qwen3.5-4B-GGUF/Qwen3.5-4B-IQ4_XS.gguf?ctx=32768");
    expect(localContext(withLocalContext(url, 8192))).toBe(8192);
    expect(withLocalContext(url, undefined)).toBe(url);
    expect(withLocalContext("https://api.x.ai/v1", 8192)).toBe("https://api.x.ai/v1");
    expect(localContext("https://api.x.ai/v1")).toBeUndefined();
  });
  it("登録に鍵は無く、コンテキスト長を変えても同じモデルの登録と分かる", () => {
    const p = localProfile(model);
    expect(p).toMatchObject({ apiKey: "", useTools: true, model: "Qwen3.5-4B-IQ4_XS", contextTokens: 32768 });
    expect(profileUses({ ...p, baseUrl: withLocalContext(p.baseUrl, 4096) }, model)).toBe(true);
    expect(profileUses(p, { ...model, file: "other.gguf" })).toBe(false);
  });
});

describe("parseModelUrl", () => {
  it("ファイルのページとダウンロードの URL だけを受ける (ほかの枝・ホストは黙って取らない)", () => {
    for (const kind of ["blob", "resolve"]) {
      expect(parseModelUrl(` https://huggingface.co/${model.repo}/${kind}/main/${model.file}?download=true `)).toEqual(model);
    }
    expect(parseModelUrl(`https://huggingface.co/${model.repo}/blob/v2/${model.file}`)).toBeNull();
    expect(parseModelUrl(`https://example.com/${model.repo}/blob/main/${model.file}`)).toBeNull();
    expect(parseModelUrl(model.repo)).toBeNull();
  });
});

describe("理由と置き場所の文", () => {
  it("backend の理由と辞書 (日英) が過不足なく揃う", () => {
    const rust = readFileSync("../crates/local_llm/src/manage.rs", "utf8");
    const body = rust.slice(rust.indexOf("pub fn as_str"), rust.indexOf("impl Serialize for FailureReason"));
    expect([...body.matchAll(/=> "(\w+)"/g)].map((m) => m[1]).sort()).toEqual([...DOWNLOAD_FAILURES].sort());
    for (const lang of [messages.ja, messages.en]) {
      expect(Object.keys(lang.localModels.failure).sort()).toEqual([...DOWNLOAD_FAILURES, "http_denied"].sort());
    }
  });
  it("401 は次の手の分かる文、空き容量は読める単位", () => {
    const base = { status: null, need: null, available: null, detail: null };
    expect(failureText({ ...base, reason: "http", status: 401 }).key).toBe("localModels.failure.http_denied");
    expect(failureText({ ...base, reason: "http", status: 500 }).key).toBe("localModels.failure.http");
    expect(failureText({ ...base, reason: "no_space", need: 2_270_751_840, available: 9e8 }).params).toEqual({ need: "2.27 GB", available: "900 MB" });
    expect(formatSize(10)).toBe("1 MB");
  });
  it("困る 2 つだけ注意色で、読めなかったときは何も言わない", () => {
    expect(placementText({ device: "gpu", layers: 37, total: 37 })?.warn).toBe(false);
    expect(placementText({ device: "gpu", layers: 28, total: 37 })?.warn).toBe(true);
    expect(placementText({ device: "cpu", fellBack: false })?.warn).toBe(false);
    expect(placementText({ device: "cpu", fellBack: true })?.warn).toBe(true);
    expect(placementText({ device: "unknown" })).toBeNull();
  });
});

describe("報告の文", () => {
  it("モデル・GPU・失敗が 1 つの文に揃う", () => {
    const view: LocalLlmView = {
      runtime: { version: "b13604", bytes: 1, installed: true },
      models: [{ ...model, sha256: "aa", bytes: 1, present: true, running: true, placement: { device: "gpu", layers: 28, total: 33 }, contextLength: 32768, inUse: true }],
      useGpu: true,
      settingsError: null,
      catalogError: null,
      gpuName: "RTX 2080 SUPER",
      lastFailure: { model, reason: "start_failed", detail: "failed to load", contextLength: 65536 },
      download: null,
      appVersion: "0.7.12",
      os: "windows x86_64",
    };
    expect(reportText(view)).toBe(
      [
        "Lorekeel 0.7.12 / windows x86_64",
        "llama.cpp: b13604",
        "gpu: RTX 2080 SUPER / use gpu: on",
        `model: ${model.repo}/${model.file} (running, ctx 32768, gpu 28/33 layers, assigned)`,
        `last start failure: ${model.repo}/${model.file} ctx 65536: start_failed — failed to load`,
      ].join("\n"),
    );
  });
});
