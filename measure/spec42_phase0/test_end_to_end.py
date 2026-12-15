"""spec 42 Phase 0 — 抽出 → 照合 → 分類の表 → 集計と判定を、偽の抽出器で通すテスト。"""
import csv
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import extract  # noqa: E402
import report  # noqa: E402
import run  # noqa: E402

# 要約の文に応じて抜き出す偽の抽出器 (dry-run の transport を差し替える)。
RULES = {
    "大阪": {"subject": "雫", "subject_kind": "person", "predicate": "住まい", "value": "大阪"},
    "京都": {"subject": "雫", "subject_kind": "person", "predicate": "住まい", "value": "京都", "change": True},
    "会社員": {"subject": "源蔵", "subject_kind": "person", "predicate": "職業", "value": "会社員"},
    "口癖": {"subject": "雫", "subject_kind": "person", "predicate": "口癖", "value": "だよね"},
}


def fake_transport(body):
    text = body["messages"][1]["content"]
    return json.dumps({"claims": [c for k, c in RULES.items() if k in text]}, ensure_ascii=False)


def write(p: Path, text: str):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


class EndToEnd(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.pkg = root / "pkg"
        write(self.pkg / "package.yaml", "title: t\nplayer:\n  name: 坂上\n")
        write(self.pkg / "characters" / "shizuku.yaml", "name: 雫\n")
        write(self.pkg / "characters" / "genzo.yaml", "name: 源蔵\nattributes:\n  職業: 漁師\n")
        summaries = ["雫は大阪に住む", "雨／出来事: 源蔵は会社員だった", "雫は京都に住む" + "あ" * 73 + "…", "源蔵は会社員だと言う", "雫は京都に住む", "雫の口癖", "雫はまた大阪にいた"]
        hist = "\n".join(f"- turn: {i}\n  player: p{i}\n  summary: {json.dumps(s, ensure_ascii=False)}" for i, s in enumerate(summaries, 1))
        write(root / "saves" / "a.yaml",
              f"content:\n  kind: package\n  path: {json.dumps(str(self.pkg))}\n"
              f"state:\n  attributes: {{genzo: {{職業: 漁師}}}}\nhistory:\n{hist}\nrecent_narrations: []\n")
        self.saves = root / "saves"
        self.out = root / "out"
        self._orig = (run.OUT_ROOT, extract.empty_transport, run.APPDATA)
        run.OUT_ROOT = self.out
        run.APPDATA = root / "appdata"  # consistency.jsonl は無い
        extract.empty_transport = fake_transport

    def tearDown(self):
        run.OUT_ROOT, extract.empty_transport, run.APPDATA = self._orig
        self.tmp.cleanup()

    def test_pairs_run_in_parallel_keeps_turn_order_and_retention(self):
        # 直前 3 ターンの全文 (T5〜T7) と同じターンの summary。T5 の全文の「会社員」は summary に無い = 漏れ。
        save = (self.saves / "a.yaml").read_text(encoding="utf-8").replace(
            "recent_narrations: []",
            'recent_narrations: ["雫は京都に住み源蔵は会社員", "雫の口癖", "雫は大阪にいた"]')
        write(self.saves / "a.yaml", save)
        run.main(["pairs", "--dry-run", "--saves", str(self.saves), "--workers", "3"])
        (d,) = [p for p in self.out.iterdir() if p.name.endswith("-pairs")]
        with open(d / "pairs.csv", encoding="utf-8-sig") as f:
            rows = list(csv.DictReader(f))
        self.assertEqual([(r["turn"], r["matched"], r["full_total"]) for r in rows],
                         [("5", "1", "2"), ("6", "0", "0"), ("7", "1", "1")])
        meta = json.loads((d / "meta.json").read_text(encoding="utf-8"))
        self.assertEqual((meta["matched"], meta["full_total"], meta["retention"]), (2, 3, 0.667))

    def test_log_run_uses_package_attributes_and_hints_rewording(self):
        RULES_LOG = {
            "透明": {"subject": "雫", "subject_kind": "person", "predicate": "外見", "qualifier": "目", "value": "透き通った碧眼"},
            "碧色": {"subject": "雫", "subject_kind": "person", "predicate": "外見", "qualifier": "目", "value": "碧眼"},
            "会社員": {"subject": "源蔵", "subject_kind": "person", "predicate": "職業", "value": "会社員"},
        }
        extract.empty_transport = lambda body: json.dumps(
            {"claims": [c for k, c in RULES_LOG.items() if k in body["messages"][1]["content"]]}, ensure_ascii=False)
        log = self.saves.parent / "log.txt"
        write(log, "> あなた: 見る\n\n雫の目は透明だった。\n\n> あなた: 話す\n\n碧色の目の雫。源蔵は会社員だと言う。\n")
        run.main(["log", "--dry-run", "--log", str(log), "--package", str(self.pkg), "--workers", "1"])
        (d,) = [p for p in self.out.iterdir() if p.name.endswith("-log")]
        with open(d / "log.transitions.csv", encoding="utf-8-sig") as f:
            (t,) = list(csv.DictReader(f))
        self.assertEqual((t["prev_value"], t["next_value"], t["hint"]), ("透き通った碧眼", "碧眼", "包含"))
        with open(d / "log.inversions.csv", encoding="utf-8-sig") as f:
            (i,) = list(csv.DictReader(f))
        self.assertEqual((i["subject"], i["value"], i["authored_value"]), ("genzo", "会社員", "漁師"))

    def test_summary_run_then_labeled_report(self):
        run.main(["summary", "--dry-run", "--saves", str(self.saves), "--min-turns", "1", "--workers", "1"])
        (d,) = [p for p in self.out.iterdir() if p.name.endswith("-summary")]
        meta = json.loads((d / "meta.json").read_text(encoding="utf-8"))
        (play,) = meta["plays"]
        self.assertEqual((play["claims"], play["transitions"], play["inversions"], play["quarantine"]), (4, 2, 1, 1))
        self.assertEqual(play["quarantine_by_reason"], {"predicate_out_of_vocab": 1})
        self.assertEqual((play["turns"], play["fallback"]), (6, 1))  # 冒頭 80 字の代替は抽出しない
        tag = play["tag"]

        # 未分類のままなら判定は仮で、summary だけでは「やめる」にならない。
        text, res = report.summarize([d])
        self.assertEqual(res["unlabeled"], 3)
        self.assertEqual(res["decision"], "need_fulltext")

        # 遷移を「矛盾」と分類する (抽出器は change=true = 危ない向き)。
        tpath = d / f"{tag}.transitions.csv"
        with tpath.open(encoding="utf-8-sig", newline="") as f:
            rows = list(csv.DictReader(f))
        self.assertEqual((rows[0]["prev_value"], rows[0]["next_value"], rows[0]["next_change"]), ("大阪", "京都", "true"))
        self.assertIn("雫は京都に住む", rows[0]["next_text"])
        rows[0]["label"] = "矛盾"
        with tpath.open("w", encoding="utf-8-sig", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0]))
            w.writeheader()
            w.writerows(rows)
        text, res = report.summarize([d])
        self.assertEqual(res["decision"], "need_fulltext")  # summary の 1 件は下限で、2 件に届かない
        self.assertIn("本物の矛盾を変化と判定 1", text)
        self.assertIn("等級の逆転（attributes）1", text)

        # summary で 2 件目の矛盾 → 下限で既に起きているので「進む」(全文を待たない)。
        rows[1]["label"] = "矛盾"
        with tpath.open("w", encoding="utf-8-sig", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0]))
            w.writeheader()
            w.writerows(rows)
        _, res = report.summarize([d])
        self.assertEqual(res["decision"], "advance")


if __name__ == "__main__":
    unittest.main()
