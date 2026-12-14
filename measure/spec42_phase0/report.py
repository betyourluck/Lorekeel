"""spec 42 Phase 0 — 人手で分類した表を数え、撤退条件の表で判定する。

    python -I measure/spec42_phase0/report.py measure/spec42_phase0/out/<dir> [...]

各 out ディレクトリの *.transitions.csv / *.inversions.csv の label 列 (矛盾 / 変化 / 抽出誤り / 表記揺れ) と、
*.leak_sample.csv の missed 列 (人が拾った設定のうち extracted に無い数) を読む。
summary の材料は「進む」の根拠にだけ使い、「やめる」は会話ログ (log) の全文でだけ決める (spec 42 の撤退条件)。
"""
from __future__ import annotations

import csv
import json
import sys
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ledger  # noqa: E402

DECISION_TEXT = {
    "advance": "Phase A へ進む",
    "need_fulltext": "結論を出さない (summary は下限。会話ログの全文で測る)",
    "fulltext_short": "結論を出さない (全文がまだ足りない: 2 プレイ × 100 ターン以上)",
    "close": "作らないで閉じる",
}


def read_csv(path: Path) -> list[dict]:
    with path.open(encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def leak(rows: list[dict]) -> tuple[int, int, int]:
    """(抽出できた数, 人が拾って抽出に無かった数, missed が未記入の行)。"""
    got = missed = blank = 0
    for r in rows:
        got += int(r.get("extracted_count") or 0)
        m = (r.get("missed") or "").strip()
        if m == "":
            blank += 1
        else:
            missed += int(m)
    return got, missed, blank


def summarize(dirs: list[Path]) -> tuple[str, dict]:
    lines = []
    summary_real = 0
    fulltext: list[tuple[int, int]] = []
    unlabeled = 0
    danger = 0
    for d in dirs:
        meta = json.loads((d / "meta.json").read_text(encoding="utf-8"))
        mode = meta["mode"]
        lines.append(f"## {d.name}（{mode}・{meta.get('model')}）")
        if mode == "pairs":
            r = meta.get("retention")
            lines.append(f"- summary の保持率 r = {r}（全文の主張 {meta.get('full_total')} のうち summary からも取れた {meta.get('matched')}、対 {meta.get('pairs')}）")
            continue
        if mode == "authored":
            rows = read_csv(d / "authored.csv")
            wrong = sum(1 for r in rows if (r.get("label") or "").strip() == "誤り")
            judged = sum(1 for r in rows if (r.get("label") or "").strip() in ("正しい", "誤り"))
            lines.append(f"- 作者の profile の抽出: {len(rows)} 行、分類済み {judged}、誤り {wrong}"
                         + (f"（誤り率 {wrong / judged:.1%}）" if judged else ""))
            continue
        for p in meta.get("plays", []):
            tag = p["tag"]
            t = ledger.tally_transitions(read_csv(d / f"{tag}.transitions.csv"))
            inv = ledger.tally_transitions([{**r, "next_change": "false"} for r in read_csv(d / f"{tag}.inversions.csv")])
            got, missed, blank = leak(read_csv(d / f"{tag}.leak_sample.csv"))
            unlabeled += t["unlabeled"] + inv["unlabeled"]
            danger += t["contradiction_judged_change"]
            fb = f"・冒頭 80 字の代替 {p['fallback']} を除く" if p.get("fallback") else ""
            lines.append(f"- {tag}（{Path(p['package']).name}・{p['turns']} ターン{fb}）: 主張 {p['claims']}"
                         f"（1 ターン {p['claims'] / max(p['turns'], 1):.2f}）・即興の人物 {p['improvised_people']}・"
                         f"隔離 {p['quarantine']} {p.get('quarantine_by_reason', {})}・失敗 {p['failed']}")
            lines.append(f"  - 遷移 {p['transitions']}: 矛盾 {t['矛盾']} / 変化 {t['変化']} / 抽出誤り {t['抽出誤り']} / "
                         f"表記揺れ {t['表記揺れ']} / 未分類 {t['unlabeled']}")
            lines.append(f"  - 変化の判定: 本物の矛盾を変化と判定 {t['contradiction_judged_change']}（危ない向き）/ "
                         f"変化を見落とし {t['change_missed']}")
            lines.append(f"  - 等級の逆転（attributes）{p['inversions']}: 矛盾 {inv['矛盾']} / 抽出誤り {inv['抽出誤り']} / "
                         f"表記揺れ {inv['表記揺れ']} / 変化 {inv['変化']} / 未分類 {inv['unlabeled']}")
            lines.append(f"  - 漏れ（抜き取り）: 抽出 {got}・人が拾って抽出に無い {missed}"
                         + (f"（漏れ率 {missed / (got + missed):.1%}）" if got + missed else "")
                         + (f"・missed 未記入 {blank} 行" if blank else ""))
            if mode == "summary":
                summary_real += t["矛盾"]
            elif mode == "log":
                fulltext.append((p["turns"], t["矛盾"]))
    decision = ledger.decide(summary_real, fulltext)
    head = [f"# spec 42 Phase 0 の集計（{datetime.now():%Y-%m-%d %H:%M}）", "",
            f"**判定: {DECISION_TEXT[decision]}**（`{decision}`）", "",
            f"- summary の本物の矛盾 {summary_real}（下限）",
            f"- 全文: {', '.join(f'{t} ターンで {r}' for t, r in fulltext) or 'まだ無い'}",
            f"- 本物の矛盾を変化と判定した数 {danger}（spec 42 Q5: 0 なら上書きへの利用を検討、1 以上なら上書きはユーザーの確認を挟む）"]
    if unlabeled:
        head.append(f"- **未分類が {unlabeled} 行残っている** — 判定は分類を終えるまで仮")
    return "\n".join(head + [""] + lines) + "\n", {"decision": decision, "unlabeled": unlabeled}


def main(argv: list[str]):
    if not argv:
        sys.exit(__doc__)
    dirs = [Path(a) for a in argv]
    text, _ = summarize(dirs)
    out = dirs[0].parent / f"report-{datetime.now():%Y%m%d-%H%M%S}.md"
    out.write_text(text, encoding="utf-8")
    print(text)
    print(f"書いた: {out}")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main(sys.argv[1:])
