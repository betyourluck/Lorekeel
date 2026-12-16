"""spec 42 Phase 0 — 決定論の部品のテスト (LLM を呼ばない)。

実行: python -I -m unittest discover -s measure/spec42_phase0 -p "test_*.py"
"""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ledger  # noqa: E402
from ledger import Vocab  # noqa: E402


def vocab():
    return Vocab(
        characters={"shizuku": "雫", "genzo": "源蔵"},
        player_name="坂上",
        locations={"inn": "宿屋", "beach": "砂浜"},
        attr_keys={"職業", "年齢"},
    )


def claim(turn, subject, predicate, value, qualifier="", kind="person", change=False):
    status, c, _ = ledger.entrance(
        {"subject": subject, "subject_kind": kind, "predicate": predicate,
         "qualifier": qualifier, "value": value, "change": change},
        turn, vocab())
    assert status == "ok", (status, subject, predicate)
    return c


class Normalize(unittest.TestCase):
    def test_nfkc_whitespace_and_period(self):
        self.assertEqual(ledger.normalize(" 大阪 。"), ledger.normalize("大阪"))
        self.assertEqual(ledger.normalize("ＡＢＣ"), "abc")
        self.assertEqual(ledger.normalize("東 京"), "東京")


class ResolveSubject(unittest.TestCase):
    def test_declared_by_id_and_name(self):
        v = vocab()
        self.assertEqual(ledger.resolve_subject("shizuku", "person", v), "shizuku")
        self.assertEqual(ledger.resolve_subject("雫", "person", v), "shizuku")

    def test_honorific_is_stripped(self):
        self.assertEqual(ledger.resolve_subject("雫ちゃん", "person", vocab()), "shizuku")

    def test_player_aliases(self):
        v = vocab()
        for raw in ("player", "主人公", "坂上", "坂上さん"):
            self.assertEqual(ledger.resolve_subject(raw, "person", v), "player", raw)

    def test_declared_location(self):
        v = vocab()
        self.assertEqual(ledger.resolve_subject("宿屋", "place", v), "@inn")
        self.assertEqual(ledger.resolve_subject("beach", "place", v), "@beach")

    def test_improvised_person_gets_tilde_namespace(self):
        self.assertEqual(ledger.resolve_subject("宿屋の主人", "person", vocab()), "~宿屋の主人")
        self.assertEqual(ledger.resolve_subject("ミナさん", "person", vocab()), "~ミナ")

    def test_unresolvable_non_person_is_none(self):
        v = vocab()
        self.assertIsNone(ledger.resolve_subject("灯台", "place", v))
        self.assertIsNone(ledger.resolve_subject("剣", "other", v))
        self.assertIsNone(ledger.resolve_subject("  ", "person", v))


class Entrance(unittest.TestCase):
    def test_accepts_vocab_predicate(self):
        c = claim(3, "雫", "住まい", "大阪")
        self.assertEqual((c.subject, c.predicate, c.qualifier, c.value_norm), ("shizuku", "住まい", "", "大阪"))
        self.assertEqual(c.grade, "improvised")
        self.assertTrue(c.comparable)

    def test_attribute_key_is_a_predicate(self):
        self.assertEqual(claim(1, "源蔵", "職業", "宿屋の主人").predicate, "職業")

    def test_out_of_vocab_predicate_is_quarantined(self):
        status, _, reason = ledger.entrance(
            {"subject": "雫", "subject_kind": "person", "predicate": "口癖", "value": "だよね"}, 1, vocab())
        self.assertEqual((status, reason), ("quarantine", "predicate_out_of_vocab"))

    def test_qualified_predicate_needs_qualifier(self):
        status, _, reason = ledger.entrance(
            {"subject": "player", "subject_kind": "person", "predicate": "家族", "value": "雫"}, 1, vocab())
        self.assertEqual((status, reason), ("quarantine", "qualifier_missing"))

    def test_unresolvable_subject_is_quarantined(self):
        status, _, reason = ledger.entrance(
            {"subject": "灯台", "subject_kind": "place", "predicate": "外見", "qualifier": "色", "value": "白"}, 1, vocab())
        self.assertEqual((status, reason), ("quarantine", "subject_unresolved"))

    def test_shape_errors_are_rejected(self):
        v = vocab()
        for raw in ("文字列", {"subject": "雫", "predicate": "住まい"},
                    {"subject": 5, "predicate": "住まい", "value": "大阪"},
                    {"subject": "雫", "predicate": "住まい", "value": ""}):
            status, _, _ = ledger.entrance(raw, 1, v)
            self.assertEqual(status, "reject", raw)

    def test_numeric_value_is_stringified(self):
        status, c, _ = ledger.entrance(
            {"subject": "雫", "subject_kind": "person", "predicate": "年齢", "value": 17}, 1, vocab())
        self.assertEqual((status, c.value_norm), ("ok", "17"))


class PersonQualifier(unittest.TestCase):
    def test_person_qualifier_is_resolved_like_a_subject(self):
        # 呼び方・関係・約束の相手は人物。書き方が違っても同じ鍵になる。
        a = claim(1, "雫", "呼び方", "お兄ちゃん", qualifier="坂上さん")
        b = claim(2, "雫", "呼び方", "兄さん", qualifier="player")
        self.assertEqual((a.qualifier, b.qualifier), ("player", "player"))
        self.assertEqual(len(ledger.transitions([a, b])), 1)
        self.assertEqual(claim(1, "player", "関係", "恋人", qualifier="雫ちゃん").qualifier, "shizuku")
        self.assertEqual(claim(1, "player", "約束", "秘密", qualifier="宿屋の主人").qualifier, "~宿屋の主人")

    def test_family_value_is_a_person(self):
        # 家族は修飾が続柄・値が人物。値の書き方 (雫ちゃん / shizuku) で同じ事実が別の値にならない。
        a = claim(1, "~星華", "家族", "雫ちゃん", qualifier="母")
        b = claim(2, "~星華", "家族", "shizuku", qualifier="母")
        self.assertEqual((a.value_norm, b.value_norm), ("shizuku", "shizuku"))
        self.assertEqual(ledger.transitions([a, b]), [])
        self.assertEqual(claim(1, "雫", "家族", "宿屋の主人", qualifier="父").value_norm, "~宿屋の主人")

    def test_non_person_qualifier_is_only_normalized(self):
        self.assertEqual(claim(1, "雫", "外見", "黒", qualifier=" 髪 ").qualifier, "髪")


class Hint(unittest.TestCase):
    def test_containment_is_a_spelling_hint(self):
        # 外見のような自由に書ける値は「透き通った碧眼 → 碧眼」の言い換えで遷移になる。分類の手がかりだけ付ける。
        self.assertEqual(ledger.hint("透き通った碧眼", "碧眼"), "包含")
        self.assertEqual(ledger.hint("碧眼", "透き通った碧眼"), "包含")
        self.assertEqual(ledger.hint("大阪", "京都"), "")

    def test_dropped_modifier_in_the_middle_is_a_hint(self):
        # 「編み込まれた黄金の髪」→「編み込まれた髪」: 間の修飾が落ちただけ (2026-12-16、oauth_of_chalk_2)。
        # 短いほうの字が長いほうに順に全部現れるなら「省略」の印。
        self.assertEqual(ledger.hint("編み込まれた黄金の髪", "編み込まれた髪"), "省略")
        self.assertEqual(ledger.hint("アラン様", "アランさん"), "")
        self.assertEqual(ledger.hint("公爵様", "レオン様"), "")


class Inversions(unittest.TestCase):
    def test_authored_person_value_is_resolved_before_comparing(self):
        # ui_and_ruka の `姉妹: うい` (作者) と、抽出の `姉妹 = ui` (id) は同じ人物。食い違いではない。
        v = Vocab(characters={"ui": "うい", "ruka": "るか"}, attr_keys={"姉妹"})
        st, c, _ = ledger.entrance({"subject": "るか", "subject_kind": "person", "predicate": "姉妹", "value": "ui"}, 3, v)
        self.assertEqual(st, "ok")
        self.assertEqual(ledger.grade_inversions([c], {("ruka", "姉妹", ""): "うい"}, v), [])
        self.assertEqual(len(ledger.grade_inversions([c], {("ruka", "姉妹", ""): "るか"}, v)), 1)

    def test_numeral_spelling_is_a_hint(self):
        # 「一九歳」と「19歳（成人）」は数の書き方の違い。判定はせず、分類の手がかりだけ付ける。
        self.assertEqual(ledger.hint("一九歳", "19歳(成人)"), "包含")
        self.assertEqual(ledger.hint("二十歳", "20歳"), "包含")
        self.assertEqual(ledger.hint("十九", "19"), "包含")
        self.assertEqual(ledger.hint("一九歳", "21歳"), "")


class Transitions(unittest.TestCase):
    def test_different_value_on_same_key_is_one_transition(self):
        ts = ledger.transitions([claim(3, "雫", "住まい", "大阪"), claim(10, "雫", "住まい", "京都")])
        self.assertEqual(len(ts), 1)
        self.assertEqual((ts[0].prev.turn, ts[0].next.turn), (3, 10))

    def test_same_value_repeated_is_none(self):
        self.assertEqual(ledger.transitions([claim(3, "雫", "住まい", "大阪"), claim(9, "雫", "住まい", "大阪 。")]), [])

    def test_back_and_forth_is_two(self):
        cs = [claim(1, "雫", "住まい", "大阪"), claim(2, "雫", "住まい", "京都"), claim(3, "雫", "住まい", "大阪")]
        self.assertEqual(len(ledger.transitions(cs)), 2)

    def test_record_only_predicate_never_transitions(self):
        cs = [claim(1, "雫", "過去の出来事", "犬に噛まれた", qualifier="幼少期"),
              claim(2, "雫", "過去の出来事", "猫を拾った", qualifier="幼少期")]
        self.assertEqual(ledger.transitions(cs), [])

    def test_keys_are_separated_by_subject_and_qualifier(self):
        cs = [claim(1, "雫", "外見", "黒", qualifier="髪"), claim(2, "雫", "外見", "青", qualifier="目"),
              claim(3, "源蔵", "外見", "白", qualifier="髪")]
        self.assertEqual(ledger.transitions(cs), [])

    def test_turn_order_not_input_order(self):
        ts = ledger.transitions([claim(10, "雫", "住まい", "京都"), claim(3, "雫", "住まい", "大阪")])
        self.assertEqual((ts[0].prev.value, ts[0].next.value), ("大阪", "京都"))


class GradeInversions(unittest.TestCase):
    def test_improvised_differs_from_authored_attribute(self):
        authored = ledger.authored_from_attributes({"genzo": {"職業": "漁師", "年齢": "60"}})
        cs = [claim(4, "源蔵", "職業", "宿屋の主人"), claim(5, "源蔵", "年齢", "60")]
        inv = ledger.grade_inversions(cs, authored)
        self.assertEqual([(i.claim.turn, i.authored_value) for i in inv], [(4, "漁師")])


class Retention(unittest.TestCase):
    def test_matched_over_full(self):
        full = [claim(1, "雫", "住まい", "大阪"), claim(1, "雫", "年齢", "17")]
        summ = [claim(1, "雫", "住まい", "大阪 ")]
        self.assertEqual(ledger.retention(full, summ), (1, 2))


class Decide(unittest.TestCase):
    def test_summary_two_or_more_advances(self):
        self.assertEqual(ledger.decide(2, []), "advance")

    def test_summary_low_without_fulltext_is_undecided(self):
        self.assertEqual(ledger.decide(1, []), "need_fulltext")
        self.assertEqual(ledger.decide(0, []), "need_fulltext")

    def test_fulltext_two_or_more_advances(self):
        self.assertEqual(ledger.decide(0, [(120, 1), (40, 1)]), "advance")

    def test_fulltext_enough_and_low_closes(self):
        self.assertEqual(ledger.decide(0, [(120, 1), (100, 0)]), "close")

    def test_fulltext_too_short_is_undecided(self):
        self.assertEqual(ledger.decide(0, [(120, 0), (99, 0)]), "fulltext_short")
        self.assertEqual(ledger.decide(0, [(300, 0)]), "fulltext_short")


class Tally(unittest.TestCase):
    def test_dangerous_change_is_contradiction_judged_as_change(self):
        rows = [
            {"label": "矛盾", "next_change": "true"},
            {"label": "矛盾", "next_change": "false"},
            {"label": "変化", "next_change": "false"},
            {"label": "変化", "next_change": "true"},
            {"label": "抽出誤り", "next_change": "false"},
            {"label": "", "next_change": "false"},
        ]
        t = ledger.tally_transitions(rows)
        self.assertEqual(t["矛盾"], 2)
        self.assertEqual(t["contradiction_judged_change"], 1)
        self.assertEqual(t["change_missed"], 1)
        self.assertEqual(t["unlabeled"], 1)

    def test_unknown_label_is_an_error(self):
        with self.assertRaises(ValueError):
            ledger.tally_transitions([{"label": "たぶん矛盾", "next_change": "false"}])


if __name__ == "__main__":
    unittest.main()
