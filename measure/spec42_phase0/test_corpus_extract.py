"""spec 42 Phase 0 — 材料の読み込みと抽出器の応答の読み取りのテスト (LLM を呼ばない)。"""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import corpus  # noqa: E402
import extract  # noqa: E402
from ledger import Vocab  # noqa: E402


def write(p: Path, text: str):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


def save_yaml(pkg: str, turns: list[tuple[str, str]], recent: list[str], attrs=None) -> str:
    hist = "\n".join(
        f"- turn: {i}\n  player: {json.dumps(p, ensure_ascii=False)}\n  summary: {json.dumps(s, ensure_ascii=False)}"
        for i, (p, s) in enumerate(turns, 1))
    rec = "\n".join(f"- {json.dumps(r, ensure_ascii=False)}" for r in recent)
    attrs = json.dumps(attrs or {}, ensure_ascii=False)
    return (f"version: 1\ncontent:\n  kind: package\n  path: {json.dumps(pkg, ensure_ascii=False)}\n"
            f"state:\n  attributes: {attrs}\nhistory:\n{hist}\n"
            + (f"recent_narrations:\n{rec}\n" if rec else "recent_narrations: []\n"))


class Plays(unittest.TestCase):
    def test_longest_save_per_play_and_distinct_plays(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            a = [("起きる", "坂上は砂浜で目覚めた"), ("歩く", "森へ"), ("休む", "泉で休んだ")]
            write(d / "x.yaml", save_yaml("C:\\p\\island", a, ["泉の語り"]))
            write(d / "x_slot1.yaml", save_yaml("\\\\?\\C:\\p\\island", a[:2], ["森の語り"]))
            write(d / "y.yaml", save_yaml("C:\\p\\island", [("泳ぐ", "坂上は海で目覚めた")], []))
            plays = corpus.plays(corpus.load_saves(d))
            self.assertEqual([len(p.history) for p in plays], [3, 1])

    def test_pairs_align_recent_with_history_tail_and_dedupe(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            a = [("起きる", "要約1"), ("歩く", "要約2"), ("休む", "要約3")]
            write(d / "x.yaml", save_yaml("C:\\p\\island", a, ["語り2", "語り3"]))
            write(d / "x_slot1.yaml", save_yaml("C:\\p\\island", a, ["語り2", "語り3"]))
            pairs = corpus.pairs(corpus.load_saves(d))
            self.assertEqual([(p.turn, p.summary, p.narration) for p in pairs],
                             [(2, "要約2", "語り2"), (3, "要約3", "語り3")])


class CleanPath(unittest.TestCase):
    def test_strips_extended_length_prefix(self):
        self.assertEqual(corpus.clean_path("\\\\?\\C:\\p\\island"), "C:\\p\\island")
        self.assertEqual(corpus.clean_path("D:\\x"), "D:\\x")


class GmPart(unittest.TestCase):
    def test_authored_tails_are_cut(self):
        # 経緯ログの summary の後ろに機械が連結する作者の文 (turn.rs) は GM の即興ではない。
        s = "雫は大阪の生まれだと言った。／出来事: あなたは孤島の生存者だ。／場面: 灯台の…／判定の結末: 槍を作った"
        self.assertEqual(corpus.gm_part(s), "雫は大阪の生まれだと言った。")
        self.assertEqual(corpus.gm_part("／判定の結末: 成功"), "")
        self.assertEqual(corpus.gm_part("ただの要約"), "ただの要約")


class Fallback(unittest.TestCase):
    def test_eighty_chars_and_ellipsis_is_the_narration_head(self):
        # GM が summary を書かなかったターンは「語りの冒頭 80 字 + …」(turn.rs、failures #112 の時期は全部これ)。
        self.assertTrue(corpus.is_fallback("あ" * 80 + "…"))
        self.assertFalse(corpus.is_fallback("あ" * 79 + "…"))
        self.assertFalse(corpus.is_fallback("雫は大阪の生まれだと言った。"))

    def test_plays_rank_by_real_summaries(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            head = "あ" * 80 + "…"
            write(d / "old.yaml", save_yaml("C:\\p\\a", [("a", head)] * 5, []))
            write(d / "new.yaml", save_yaml("C:\\p\\b", [("b", "本物の要約")] * 3, []))
            ps = corpus.plays(corpus.load_saves(d), by_real_summaries=True)
            self.assertEqual([(len(p.history), corpus.real_summary_count(p)) for p in ps], [(3, 3), (5, 0)])


class ConversationLog(unittest.TestCase):
    LOG = "\n".join([
        "# 島", "# 保存日時: 2026/12/15 10:00:00", "",
        "冒頭の作者の文。", "",
        "── ── 続きから (turn 10) ── ──", "",
        "> あなた: 泉へ行く", "",
        "泉は澄んでいた。", "", "「雫は大阪の生まれなの」", "",
        "✦ 作者のビート", "  ┊ 想起された伏線", "",
        "🎯 坂上 / 体力: 1d20(12)+0 = 12 (DC 10) → 成功", "",
        "> あなた: 眠る", "",
        "（GM は 3 回試みたが、筋の通る一手を出せなかった）", "  - 理由", "",
        "> You: wake", "", "Morning came.", "",
    ])

    def test_turns_follow_player_lines_and_exclude_authored_and_system(self):
        turns = corpus.parse_conversation_log(self.LOG)
        self.assertEqual([(t.turn, t.player) for t in turns], [(11, "泉へ行く"), (12, "眠る"), (13, "wake")])
        self.assertEqual(turns[0].narration, "泉は澄んでいた。\n\n「雫は大阪の生まれなの」")
        self.assertEqual(turns[1].narration, "")
        self.assertEqual(turns[2].narration, "Morning came.")

    def test_multiline_player_input_check_outcome_goal_and_epilogue_are_not_narration(self):
        # 2026-12-16 の実物 (01_claris、32 ターンで結末) の末尾と同じ並び。
        log = "\n".join([
            "> あなた: 帳簿を取る。", "それじゃ。僕は廊下に出る", "",
            "アランは帳簿を懐へ収めた。", "アイシャ「生きて出られると思っているの？」", "",
            "🎯 player のSTR判定: d100=75 > 70 → 失敗", "アイシャの素早い動きに、アランは深手を負った。", "",
            "アランは膝をつき、剣を取り落とした。", "",
            "── 🎉 結末「届かぬ手」に到達した。 ──", "",
            "── ―― エピローグ ―― ──", "",
            "数日の後、セシリアはアーベル伯に嫁いだ。", "",
        ])
        (t,) = corpus.parse_conversation_log(log)
        self.assertEqual(t.player, "帳簿を取る。\nそれじゃ。僕は廊下に出る")
        self.assertEqual(t.narration, "アランは帳簿を懐へ収めた。\nアイシャ「生きて出られると思っているの？」")

    def test_failed_turn_is_dropped_and_not_counted(self):
        # 2026-12-16 以降のアプリは通らなかったターンを `── ⚠ … ──` の 1 行で残す (game.ts の logTurnFailure)。
        # 失敗した入力はエンジンのターンを進めないので、数えずに捨てる (番号が backend とずれない)。
        log = "\n".join([
            "> あなた: 進む", "", "── ⚠ このターンは通りませんでした: Error: 500 ──", "",
            "> あなた: 進む", "", "扉が開いた。", "",
            "> You: look", "", "── ⚠ This turn did not go through: timeout ──", "",
            "> You: look", "", "A hall.", "",
        ])
        turns = corpus.parse_conversation_log(log)
        self.assertEqual([(t.turn, t.player, t.narration) for t in turns],
                         [(1, "進む", "扉が開いた。"), (2, "look", "A hall.")])

    def test_goal_line_without_authored_text_keeps_the_narration(self):
        log = "> あなた: 進む\n\n扉が開いた。\n\n── 🎉 クリア。goal に到達した。 ──\n\n> You: next\n\nAfter.\n"
        turns = corpus.parse_conversation_log(log)
        self.assertEqual([t.narration for t in turns], ["扉が開いた。", "After."])

    def test_multiline_memoria_text_is_not_narration(self):
        # アプリは場面の 1 行目にだけ「  │ 」を付ける (formatLog)。2 行目以降と空行の後ろは印が無いので、
        # パッケージの memoria の本文と一致するまとまりを外す (2026-12-16、ui_and_ruka の T3 で場面が語りに混ざった)。
        lore = ["昨日の昼下がりの出来事――\n\nういと同棲している僕は、リストラされた。\n朝、ういと家を出る。"]
        log = "\n".join([
            "> あなた: 帰る", "", "ゆうじはアパートへ戻った。", "",
            "✦ 昨日から、るかが居候していた。", "  │ 昨日の昼下がりの出来事――", "",
            "ういと同棲している僕は、リストラされた。", "朝、ういと家を出る。", "",
            "るか「おかえり」", "",
        ])
        (t,) = corpus.parse_conversation_log(log, lore)
        self.assertEqual(t.narration, "ゆうじはアパートへ戻った。\n\nるか「おかえり」")
        # 本文を渡さなければ従来どおり (語りに混ざる)。
        (t0,) = corpus.parse_conversation_log(log)
        self.assertIn("リストラされた", t0.narration)

    def test_marked_multiline_scene_from_new_app_is_excluded_without_lore(self):
        # 2026-12-16 以降のアプリは場面と伏線の全行に印を付ける (formatLog)。本文が無くても語りに混ざらない。
        log = "\n".join([
            "> あなた: 帰る", "", "ゆうじはアパートへ戻った。", "",
            "✦ 昨日から、るかが居候していた。", "  そしてるかは秘密を知った。",
            "  │ 昨日の昼下がりの出来事――", "  │", "  │ ういと同棲している僕は、リストラされた。", "",
            "るか「おかえり」", "",
        ])
        (t,) = corpus.parse_conversation_log(log)
        self.assertEqual(t.narration, "ゆうじはアパートへ戻った。\n\nるか「おかえり」")

    def test_package_lore_texts(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            write(d / "memoria" / "01.yaml", "tags: [a]\nmode: scene\ntext: |\n  場面の本文\n")
            write(d / "memoria" / "02.yaml", "- tags: [b]\n  text: 背景の本文\n- tags: [c]\n  text: もう一つ\n")
            self.assertEqual(sorted(corpus.package_lore_texts(d)), ["もう一つ", "場面の本文\n", "背景の本文"])

    def test_without_resume_marker_turns_start_at_one(self):
        turns = corpus.parse_conversation_log("> あなた: a\n\nb\n")
        self.assertEqual([(t.turn, t.narration) for t in turns], [(1, "b")])


class PackageVocab(unittest.TestCase):
    def test_reads_player_characters_and_nested_locations(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            write(d / "package.yaml", "title: 島\nplayer:\n  name: 坂上\n  profile: 44 歳の会社員\n")
            write(d / "characters" / "momoka.yaml", "name: モモカ\nprofile: 23 歳\nattributes:\n  職業: 会社員\n")
            write(d / "scenarios" / "ch1" / "main.yaml",
                  "start: beach\nlocations:\n  beach: {name: 砂浜}\n  forest: {}\n"
                  "characters:\n  genzo: {name: 源蔵, profile: 漁師}\n")
            v, profiles = corpus.package_vocab(d, {"player": {"年齢": "44"}})
            self.assertEqual(v.player_name, "坂上")
            self.assertEqual(v.characters, {"momoka": "モモカ", "genzo": "源蔵"})
            self.assertEqual(v.locations, {"beach": "砂浜", "forest": ""})
            self.assertEqual(v.attr_keys, {"職業", "年齢"})
            self.assertEqual(profiles, {"player": "44 歳の会社員", "momoka": "23 歳", "genzo": "漁師"})
            self.assertEqual(v.notes["momoka"], "23 歳")
            # 作者の attributes の値 (会話ログの測定で等級の逆転に使う)。
            write(d / "package.yaml", "title: 島\nplayer:\n  name: 坂上\n  attributes: {身分: 平民}\n")
            self.assertEqual(corpus.package_attributes(d),
                             {"player": {"身分": "平民"}, "momoka": {"職業": "会社員"}})

    def test_missing_package_falls_back_to_state(self):
        v, profiles = corpus.package_vocab(Path("Z:/no/such/package"), {"momoka": {"職業": "会社員"}})
        self.assertEqual((v.characters, v.attr_keys, profiles), ({"momoka": ""}, {"職業"}, {}))


class ParseResponse(unittest.TestCase):
    def test_plain_fenced_and_bare_list(self):
        body = '{"claims": [{"subject": "雫", "predicate": "住まい", "value": "大阪"}]}'
        self.assertEqual(len(extract.parse_response(body)), 1)
        self.assertEqual(len(extract.parse_response("説明\n```json\n" + body + "\n```")), 1)
        self.assertEqual(len(extract.parse_response('[{"subject": "a"}]')), 1)
        self.assertEqual(extract.parse_response('{"claims": []}'), [])

    def test_unreadable_raises(self):
        for bad in ("", "設定はありません", '{"facts": []}', '{"claims": "none"}'):
            with self.assertRaises(extract.ParseError, msg=bad):
                extract.parse_response(bad)


class Prompt(unittest.TestCase):
    def test_prompt_lists_vocab_and_attribute_keys(self):
        v = Vocab(characters={"shizuku": "雫"}, player_name="坂上", locations={"inn": "宿屋"}, attr_keys={"職業"})
        system, user = extract.build_prompt("雫は大阪に住んでいる。", v, turn=3, source="full")
        for needle in ("shizuku", "雫", "坂上", "inn", "宿屋", "住まい", "職業", "過去の出来事"):
            self.assertIn(needle, system)
        self.assertIn("雫は大阪に住んでいる。", user)
        # 宣言された属性のキーは、重なる語彙より優先するよう別の節に出る。
        self.assertIn("優先してこのキーを使う", system)
        self.assertLess(system.index("職業・所属"), system.rindex("- 職業"))
        self.assertIn("3", user)

    def test_prompt_carries_character_notes_for_aliases(self):
        # 表示名が「モモカ」でも語りが姓で呼ぶことがある。profile の冒頭を添えて id へ寄せさせる。
        v = Vocab(characters={"momoka": "モモカ"}, notes={"momoka": "山之内桃華。23 歳の部下"})
        system, _ = extract.build_prompt("x", v, turn=1, source="summary")
        self.assertIn("山之内桃華", system)
        self.assertIn("別の呼び方", system)


class Cache(unittest.TestCase):
    def test_second_call_hits_cache(self):
        calls = []

        def transport(body):
            calls.append(body)
            return '{"claims": []}'

        with tempfile.TemporaryDirectory() as d:
            ex = extract.Extractor(model="m", transport=transport, cache_dir=Path(d))
            self.assertEqual(ex.complete("sys", "user"), '{"claims": []}')
            self.assertEqual(ex.complete("sys", "user"), '{"claims": []}')
            ex.complete("sys", "other")
            self.assertEqual(len(calls), 2)


if __name__ == "__main__":
    unittest.main()
