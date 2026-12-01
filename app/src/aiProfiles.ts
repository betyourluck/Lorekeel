/**
 * 登録モデル (AiModelProfile) の保存と突き合わせ — **純関数だけ**。
 *
 * ストア本体から出してあるのは、ここが提示層で唯一テストできる部分だから
 * (`tour.ts` / `editorPath.ts` / `map.ts` と同じ枠)。`stores/game.ts` に置いたままだと、
 * テストが i18n と transport ごと引き込んで localStorage / window に触れて落ちる。
 */

// プロファイルから選んで「決定」で .env へ反映する形にする。**.env の書き込みは決定時のみ**
// (選択変更だけでは書かない)。
// **API キーは localStorage に置かない (spec 34)** — 鍵は OS の資格情報ストア (`profile:<id>`) に居て、
// 設定ダイアログを開いたときにメモリへ取り寄せる (`profileSecrets.ts`)。localStorage は
// 設定ミラー (settings.json) へ写されるので、ここに書くと平文の置き場が 2 つ増える。
import { readContextTokens } from "./prices";
import { readPricing, type Pricing } from "./usage";

const AI_PROFILES_KEY = "kataribe.aiModelProfiles";
export interface AiModelProfile {
  id: string; // アプリ生成の主キー (name 重複を許すため)
  name: string; // 表示名 (重複可)
  model: string; // LLM_MODEL
  baseUrl: string; // LLM_BASE_URL
  apiKey: string; // LLM_API_KEY。**メモリ上だけ** — localStorage には空で書く (spec 34・表示時マスク)
  useTools: boolean; // LLM_USE_TOOLS (ツール呼び出し)
  // 以下 2 つは **モデルごとに変えたい調整** (2026-09-10 ユーザー要望「他のモデルでは
  // LLM_EFFORT を効かせて Opus では効かせない」)。どちらも **空文字 = 未設定**で、
  // backend が空を書くと env_opt が None に落とすので「送らない」を表せる。
  effort: string; // LLM_EFFORT ("" | low | medium | high | xhigh | max)。**GM だけに効く**
  maxTokens: string; // LLM_MAX_TOKENS ("" = llm_client の既定 4096)。思考は**この上限を食う**
  /** spec 35 の逃げ道: 台詞の話者を緩く扱う (LLM_LENIENT_SPEAKERS、既定 false)。引けない話者名の台詞を
   *  書き直させずに地の文として出す (弱いモデル向け)。その場にいない人物の台詞は ON でも書き直させる。 */
  lenientSpeakers: boolean;
  /** spec 30: 単価 (USD / 100 万トークン)。**任意・3 欄揃ったときだけ** — 無ければ金額を出さない。
   *  .env には書かない (計器の表示にだけ使う)。既定価格は持たない (間違った金額は無いより悪い)。 */
  pricing?: Pricing;
  /** spec 30 追補: コンテキスト長 (入力トークンの上限)。任意・正の整数。価格表の取り込みで埋まるか手で書く。
   *  .env には書かない (計器の表示にだけ使う — engine も llm_client も読まない)。 */
  contextTokens?: number;
}
// localStorage から読む (壊れていれば空)。全項目を型で検査し、欠けは既定で補う (前方互換)。
export function loadAiProfiles(): AiModelProfile[] {
  try {
    const raw = localStorage.getItem(AI_PROFILES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((p) => p && typeof p.id === "string" && typeof p.name === "string")
      .map((p) => ({
        id: p.id,
        name: p.name,
        model: typeof p.model === "string" ? p.model : "",
        baseUrl: typeof p.baseUrl === "string" ? p.baseUrl : "",
        apiKey: typeof p.apiKey === "string" ? p.apiKey : "",
        useTools: p.useTools !== false, // 既定 true
        // 前方互換: 2026-09-10 より前の登録には欄が無い = 未設定 (従来の挙動そのもの)。
        effort: typeof p.effort === "string" ? p.effort : "",
        maxTokens: typeof p.maxTokens === "string" ? p.maxTokens : "",
        lenientSpeakers: p.lenientSpeakers === true, // 欄の無い登録 (2026-12-01 より前) は OFF
        pricing: readPricing(p.pricing),
        contextTokens: readContextTokens(p.contextTokens),
      }));
  } catch {
    return [];
  }
}
/** localStorage へ書く。**既定では `apiKey` を空にして書く** (spec 34)。`keepKeys` は資格情報ストアが
 *  使えない環境の退避だけに使う (`persistProfiles` の失敗経路) — 鍵を黙って捨てないため。 */
export function saveAiProfiles(list: AiModelProfile[], opts: { keepKeys?: boolean } = {}) {
  const rows = opts.keepKeys ? list : list.map((p) => ({ ...p, apiKey: "" }));
  localStorage.setItem(AI_PROFILES_KEY, JSON.stringify(rows));
}
/** localStorage に鍵が残っている登録 (spec 34 より前の形式・または退避中)。起動時の移行が拾う。 */
export function profilesWithStoredKeys(list: AiModelProfile[]): AiModelProfile[] {
  return list.filter((p) => p.apiKey.trim() !== "");
}
/** 資格情報ストアから取り寄せた鍵をメモリ上の登録へ重ねる。ストアに無い登録は手元の値のまま
 *  (退避中の鍵・旧形式の鍵を消さない)。 */
export function mergeProfileSecrets(list: AiModelProfile[], secrets: Record<string, string>): AiModelProfile[] {
  return list.map((p) => (secrets[p.id] !== undefined ? { ...p, apiKey: secrets[p.id] } : p));
}
// アプリ側の主キー生成 (name 重複を許すため)。WebView2 は crypto.randomUUID 対応。
export function newProfileId(): string {
  try {
    return crypto.randomUUID();
  } catch {
    return `p_${Date.now()}_${Math.floor(Math.random() * 1e9)}`;
  }
}
/** 保存後に選択と単価フォームをどうするか。`fill` は「フォームをその登録の値に差し替える」、
 *  `null` は「フォームに触らない」。 */
export interface SelectionAfterSave {
  selectedId: string;
  fill: AiModelProfile | null;
}
/** .env を書いた後の選択の同期規則 (`syncSelectionToConfig` の判定部)。
 *
 *  単価とコンテキスト長のフォームを差し替えるのは**別の登録に一致したときだけ**。
 *  「どの登録にも一致しない」は差し替えの理由にならない — 思考の深さや出力上限を書き換えて
 *  保存すると、登録はまだ古い値を持つので .env と一致しなくなる。旧規則はこれを「選択が
 *  変わった」とみなしてフォームを空にし、「保存 + 登録モデルを更新」で価格とコンテキスト長が
 *  消えて見えた (2026-09-14 ユーザー報告。09-13 の #103 は同じ登録に一致したままの経路だけを
 *  塞いでおり、一致が外れる経路が残っていた)。空のフォームのまま次に更新すると本当に消える。 */
export function selectionAfterSave(
  profiles: AiModelProfile[],
  cfg: Parameters<typeof profileMatchesConfig>[1],
  selectedId: string,
): SelectionAfterSave {
  const hit = profiles.find((p) => profileMatchesConfig(p, cfg));
  return { selectedId: hit ? hit.id : "", fill: hit && hit.id !== selectedId ? hit : null };
}
// プロファイルが現在の .env 設定と一致するか (初期表示で選択状態を復元する判定)。
// name/id は .env に無いので、**その登録が書く欄すべて**を突き合わせる。
// effort / maxTokens も含めるのは、含めないと「Opus を選択中」と見せながら思考の深さだけ
// 別の値が生きている、という嘘を作れるため (2026-09-07 に EDITOR_LLM で直したのと同型 —
// .env の手書きが有効なのに『GM と同じ』に見せない、の一族)。
export function profileMatchesConfig(
  p: AiModelProfile,
  cfg: {
    base_url: string;
    model: string;
    api_key: string;
    use_tools: boolean;
    effort?: string;
    max_tokens?: string;
    lenient_speakers?: boolean;
  },
): boolean {
  return (
    p.baseUrl.trim() === cfg.base_url.trim() &&
    p.model.trim() === cfg.model.trim() &&
    p.apiKey.trim() === cfg.api_key.trim() &&
    p.useTools === cfg.use_tools &&
    p.effort.trim() === (cfg.effort ?? "").trim() &&
    p.maxTokens.trim() === (cfg.max_tokens ?? "").trim() &&
    p.lenientSpeakers === (cfg.lenient_speakers ?? false)
  );
}
