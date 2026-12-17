/**
 * 即興の設定の台帳 (spec 42 Phase A) の 1 行表示。開発者モードの受理ターンで backend が返す
 * `ClaimsTurnView` を、会話ログの system 行 1 行にする (純関数)。
 *
 * **出すのは見るべきことがあるときだけ** (揺れ・候補・作者の設定との食い違い・抽出の失敗・隔離 2 割超)。
 * 何も無いターンは黙る — 一貫性検査と同じく、毎ターン鳴ると真の警告の信頼を削る。
 * 畳んだ言い換え (外見の印つき) は件数だけ出し、中身は台帳タブで見る (消さない)。
 */
import type { ClaimsTurnView } from "../types/api";

export function claimsLine(c: ClaimsTurnView): string | null {
  const parts: string[] = [];
  if (c.failed) parts.push(`抽出に失敗 (未抽出に数える): ${c.failed}`);
  for (const d of c.calling) {
    const prior = d.prior.map((p) => `${p.value}×${p.count}`).join("・");
    parts.push(`呼び方の揺れ ${d.speaker}→${d.target}「${d.value}」(これまで ${prior})`);
  }
  const open = c.candidates.filter((x) => !x.folded);
  for (const x of open) {
    const q = x.qualifier ? `(${x.qualifier})` : "";
    const mark = x.hint ? ` [${x.hint}]` : "";
    const head = x.reappeared ? "取り下げた値の再出現" : "矛盾の候補";
    parts.push(`${head} ${x.subject}・${x.predicate}${q}「${x.prev_value}」(T${x.prev_turn})→「${x.value}」${mark}`);
  }
  const folded = c.candidates.length - open.length;
  if (folded > 0) parts.push(`畳んだ言い換え ${folded} 件`);
  for (const a of c.authored) {
    const mark = a.hint ? ` [${a.hint}]` : "";
    parts.push(`作者の設定と違う ${a.subject}・${a.predicate} 作者「${a.authored_value}」/ 語り「${a.value}」${mark}`);
  }
  if (c.alert) parts.push(`隔離 2 割超 — 裁定待ち (隔離 ${c.totals.quarantined})`);
  return parts.length ? `📒 台帳: ${parts.join(" / ")}` : null;
}
