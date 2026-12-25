/**
 * ローカルのモデル (spec 43・data_contract `LocalLlm`) の画面側の規則 — **純関数だけ**。
 * 訳語ではなく辞書の鍵を返す。backend (`crates/local_llm`) の値の写しの型もここに置く。
 */
import { newProfileId, type AiModelProfile } from "./aiProfiles";

/** Hugging Face の repo (`owner/name`) とファイル名。 */
export interface LocalModelRef {
  repo: string;
  file: string;
}

/** 取得が止まった理由。backend の `FailureReason::as_str` と同じ (テストが突き合わせる)。 */
export const DOWNLOAD_FAILURES = [
  "host_refused",
  "too_many_redirects",
  "http",
  "no_space",
  "sha_mismatch",
  "size_mismatch",
  "cancelled",
  "unexpected",
  "file_not_found",
  "network",
  "io",
  "unsupported",
  "bad_archive",
] as const;

export interface LocalDownloadFailure {
  reason: (typeof DOWNLOAD_FAILURES)[number];
  status: number | null;
  need: number | null;
  available: number | null;
  detail: string | null;
}

export interface LocalDownload {
  /** 推論サーバーだけを取るときは `null`。 */
  model: LocalModelRef | null;
  step: "runtime" | "model";
  state: "running" | "done" | "failed";
  done: number;
  total: number | null;
  failure: LocalDownloadFailure | null;
}

/** どこで動いているか。`layers < total` は GPU のメモリに載りきっていない形。 */
export type LocalPlacement =
  | { device: "gpu"; layers: number; total: number }
  | { device: "cpu"; fellBack: boolean }
  | { device: "unknown" };

export interface LocalModelView extends LocalModelRef {
  sha256: string;
  bytes: number;
  present: boolean;
  running: boolean;
  placement: LocalPlacement | null;
  contextLength: number | null;
  /** GM・要約・編集のどれかに割り当てられている (その間は消せない)。 */
  inUse: boolean;
}

export interface LocalLlmView {
  runtime: { version: string; bytes: number; installed: boolean } | null;
  models: LocalModelView[];
  useGpu: boolean;
  settingsError: string | null;
  catalogError: string | null;
  gpuName: string | null;
  lastFailure: { model: LocalModelRef; reason: string; detail: string; contextLength: number } | null;
  download: LocalDownload | null;
  appVersion: string;
  os: string;
}

export type LocalModelTrash = { outcome: "trashed" } | { outcome: "in_use" } | { outcome: "failed"; detail: string };

/** 推奨のモデル。**配線を確かめる候補であって、GM が務まると確かめたものではない** (spec 43)。
 *  大きさは 2026-12-24 に Hugging Face の tree API で確かめた。sha256 は取るたびに引く。 */
export const RECOMMENDED: readonly (LocalModelRef & { label: string; bytes: number })[] = [
  { label: "Qwen3.5 4B", repo: "unsloth/Qwen3.5-4B-GGUF", file: "Qwen3.5-4B-IQ4_XS.gguf", bytes: 2_477_053_088 },
  { label: "Qwen3.5 9B", repo: "unsloth/Qwen3.5-9B-GGUF", file: "Qwen3.5-9B-IQ4_XS.gguf", bytes: 5_168_653_536 },
];

export function sameModel(a: LocalModelRef, b: LocalModelRef): boolean {
  return a.repo === b.repo && a.file === b.file;
}

// --- 接続先の文字列 (data_contract LocalLlm.endpoint)。読むのは backend の LocalTarget::parse ---

const LOCAL_SCHEME = "local://";
/** GM の入力の実績は最大 約 30,500 トークン (spec 43)。backend の DEFAULT_CONTEXT_LENGTH と同じ。 */
export const DEFAULT_LOCAL_CONTEXT = 32_768;

export function isLocalUrl(baseUrl: string): boolean {
  return baseUrl.trim().startsWith(LOCAL_SCHEME);
}

export function localBaseUrl(model: LocalModelRef, contextLength: number): string {
  return `${LOCAL_SCHEME}${model.repo}/${model.file}?ctx=${contextLength}`;
}

/** ローカルの接続先に書いてあるコンテキスト長。ローカルでなければ `undefined`。 */
export function localContext(baseUrl: string): number | undefined {
  if (!isLocalUrl(baseUrl)) return undefined;
  const found = /[?&]ctx=(\d+)/.exec(baseUrl);
  return found ? Number(found[1]) : DEFAULT_LOCAL_CONTEXT;
}

/** ローカルの接続先のコンテキスト長を差し替える。**登録モデルの「コンテキスト長」の欄が唯一の入口**で、
 *  保存のときに接続先へ写す。ローカルでない・値が無いなら何も変えない。 */
export function withLocalContext(baseUrl: string, contextLength: number | undefined): string {
  if (!isLocalUrl(baseUrl) || !contextLength) return baseUrl;
  return `${baseUrl.trim().split("?")[0]}?ctx=${contextLength}`;
}

/** ローカルのモデルの登録。鍵は無い (起こすたびに backend が作る)。 */
export function localProfile(model: LocalModelRef): AiModelProfile {
  const stem = model.file.replace(/\.gguf$/i, "");
  return {
    id: newProfileId(),
    name: stem,
    model: stem,
    baseUrl: localBaseUrl(model, DEFAULT_LOCAL_CONTEXT),
    apiKey: "",
    useTools: true,
    effort: "",
    maxTokens: "",
    lenientSpeakers: false,
    contextTokens: DEFAULT_LOCAL_CONTEXT,
  };
}

/** その登録がこのモデルを指すか (コンテキスト長は問わない)。 */
export function profileUses(profile: AiModelProfile, model: LocalModelRef): boolean {
  return profile.baseUrl.trim().split("?")[0] === `${LOCAL_SCHEME}${model.repo}/${model.file}`;
}

/** Hugging Face のファイルのページ (`/blob/`) かダウンロード (`/resolve/`) の URL を割る。違う形なら `null`。
 *  取るのは常に `main` なので、ほかの枝の URL は受けない (黙って別の版を取らない)。 */
export function parseModelUrl(text: string): LocalModelRef | null {
  const found = /^https:\/\/huggingface\.co\/([^/?#]+\/[^/?#]+)\/(?:blob|resolve)\/main\/([^/?#]+\.gguf)(?:[?#].*)?$/i.exec(
    text.trim(),
  );
  return found ? { repo: found[1], file: found[2] } : null;
}

/** 大きさ (10 進。Hugging Face の表示と同じ数え方)。 */
export function formatSize(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)} GB`;
  return `${Math.max(1, Math.round(bytes / 1e6))} MB`;
}

export interface LocalText {
  key: string;
  params: Record<string, string | number>;
}

/** 進みの割合 (0〜100)。全体が分からなければ `null`。 */
export function downloadPercent(d: LocalDownload): number | null {
  return d.total ? Math.min(100, Math.floor((d.done / d.total) * 100)) : null;
}

/** 止まった理由の文。401 / 403 は別の文 — Hugging Face は**存在しない repo にも 401** を返すので、
 *  「HTTP 401」だけでは次の手が分からない。 */
export function failureText(f: LocalDownloadFailure): LocalText {
  if (f.reason === "http") {
    const denied = f.status === 401 || f.status === 403;
    return { key: `localModels.failure.${denied ? "http_denied" : "http"}`, params: { status: f.status ?? "-" } };
  }
  const params: LocalText["params"] =
    f.reason === "no_space" ? { need: formatSize(f.need ?? 0), available: formatSize(f.available ?? 0) } : {};
  return { key: `localModels.failure.${f.reason}`, params };
}

/** どこで動いているかの文。困る 2 つ (載りきっていない・GPU で起こせなかった) だけ `warn`。 */
export function placementText(p: LocalPlacement | null): (LocalText & { warn: boolean }) | null {
  if (!p || p.device === "unknown") return null;
  if (p.device === "cpu") {
    return { key: `localModels.placement.${p.fellBack ? "cpuFallback" : "cpu"}`, params: {}, warn: p.fellBack };
  }
  const partial = p.layers < p.total;
  return {
    key: `localModels.placement.${partial ? "gpuPartial" : "gpu"}`,
    params: { layers: p.layers, total: p.total },
    warn: partial,
  };
}

/**
 * 報告に貼る文 (data_contract LocalLlm.report)。**自動では送らない** — 写すだけ。会話の中身・鍵・パスは入れない
 * (`lastFailure.detail` のパスは backend が落としている)。読む側が言語に依らず比べられるよう、項目名は固定の英語。
 */
export function reportText(v: LocalLlmView): string {
  const place = (p: LocalPlacement | null) =>
    !p || p.device === "unknown"
      ? "unknown"
      : p.device === "gpu"
        ? `gpu ${p.layers}/${p.total} layers`
        : `cpu${p.fellBack ? " (gpu failed)" : ""}`;
  const lines = [
    `Lorekeel ${v.appVersion} / ${v.os}`,
    `llama.cpp: ${v.runtime ? `${v.runtime.version}${v.runtime.installed ? "" : " (not installed)"}` : "unsupported"}`,
    `gpu: ${v.gpuName ?? "unknown"} / use gpu: ${v.useGpu ? "on" : "off"}`,
  ];
  for (const m of v.models) {
    const state = m.running ? `running, ctx ${m.contextLength ?? "?"}, ${place(m.placement)}` : "stopped";
    lines.push(`model: ${m.repo}/${m.file} (${m.present ? state : "file missing"}${m.inUse ? ", assigned" : ""})`);
  }
  const f = v.lastFailure;
  if (f) lines.push(`last start failure: ${f.model.repo}/${f.model.file} ctx ${f.contextLength}: ${f.reason} — ${f.detail}`);
  const d = v.download?.failure;
  if (d) lines.push(`last download failure: ${d.reason}${d.status ? ` ${d.status}` : ""}${d.detail ? ` — ${d.detail}` : ""}`);
  return lines.join("\n");
}
