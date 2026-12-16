"""spec 42 Phase 0 — 決定論の部品 (LLM を呼ばない)。

抽出器が返した行を入口で受理・隔離・拒否に分け、鍵 (subject, predicate, qualifier) が同じで
値が違う組 (遷移) を数える。Phase 0 は上書きをしないので、遷移は全部「矛盾の候補」
(spec 42 Q5 の決定 (B))。抽出器の `change` は記録するだけ。
"""
from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass, field

# 述語の語彙 (spec 42 Q2 の固定の小さな語彙。Phase 0 の v1)。
# 値 = (修飾が要るか, 値の一致で比べられるか)。
# 修飾: 呼び方 = 相手 / 家族 = 続柄 / 関係 = 相手 / 体質 = 項目 / 外見 = 部位 / 好き嫌い = 対象 /
#       過去の出来事・約束 = 見出し。
# 過去の出来事と約束は自由文で、一致で比べると言い換えが全部ぶつかるので「記録だけ」にした。
PREDICATES: dict[str, tuple[bool, bool]] = {
    "本名": (False, True),
    "呼び方": (True, True),
    "年齢": (False, True),
    "性別": (False, True),
    "誕生日": (False, True),
    "出身": (False, True),
    "住まい": (False, True),
    "職業・所属": (False, True),
    "家族": (True, True),
    "関係": (True, True),
    "目標・志望": (False, True),
    "体質": (True, True),
    "外見": (True, True),
    "好き嫌い": (True, True),
    "過去の出来事": (True, False),
    "約束": (True, False),
}

QUALIFIER_HINTS: dict[str, str] = {
    "呼び方": "相手 (誰をそう呼ぶか)",
    "家族": "続柄 (妹・父 など)。値は名前",
    "関係": "相手。値は関係 (恋人・幼なじみ など)",
    "体質": "項目 (アレルギー・持病 など)",
    "外見": "部位 (髪・目・傷 など)",
    "好き嫌い": "対象。値は「好き」か「嫌い」",
    "過去の出来事": "見出し (いつ・何の話か)",
    "約束": "相手",
}

# 修飾が人物の述語。修飾も subject と同じく id / player / ~名前 に解決する (書き方の違いで鍵が割れないように)。
PERSON_QUALIFIED = {"呼び方", "関係", "約束"}
# 値が人物の述語 (修飾は続柄)。値も同じく解決する。
PERSON_VALUED = {"家族"}
PLAYER_ALIASES = {"player", "主人公", "あなた", "you"}
HONORIFICS = ("さん", "ちゃん", "くん", "君", "様", "さま", "先生", "殿")
SUBJECT_KINDS = {"person", "place", "other"}
LABELS = ("矛盾", "変化", "抽出誤り", "表記揺れ")


def normalize(s: str) -> str:
    """NFKC・空白の除去・末尾の句点の除去・ASCII の小文字化 (既成事実の dedup と同じ向き)。"""
    s = unicodedata.normalize("NFKC", str(s))
    s = re.sub(r"\s+", "", s)
    s = s.rstrip("。.")
    return s.casefold()


def strip_honorific(n: str) -> str:
    for h in HONORIFICS:
        if n.endswith(h) and len(n) > len(h):
            return n[: -len(h)]
    return n


@dataclass
class Vocab:
    characters: dict[str, str]              # id -> 表示名
    player_name: str = ""
    locations: dict[str, str] = field(default_factory=dict)  # id -> 表示名
    attr_keys: set[str] = field(default_factory=set)
    notes: dict[str, str] = field(default_factory=dict)  # id -> profile の冒頭 (別の呼び方を id へ寄せる手がかり)

    def predicates(self) -> dict[str, tuple[bool, bool]]:
        p = dict(PREDICATES)
        for k in self.attr_keys:
            p.setdefault(k, (False, True))
        return p


def resolve_subject(raw: str, kind: str, v: Vocab) -> str | None:
    """宣言済みのキャラ id / `player` / `@場所 id` / `~即興の人物` / None (隔離)。"""
    n = normalize(raw)
    if not n:
        return None
    candidates = {n, strip_honorific(n)}
    if candidates & {normalize(a) for a in PLAYER_ALIASES}:
        return "player"
    if v.player_name and normalize(v.player_name) in candidates:
        return "player"
    for cid, name in v.characters.items():
        if normalize(cid) in candidates or (name and normalize(name) in candidates):
            return cid
    for lid, name in v.locations.items():
        if normalize(lid) in candidates or (name and normalize(name) in candidates):
            return "@" + lid
    if kind == "person":
        return "~" + strip_honorific(n)
    return None


@dataclass
class Claim:
    turn: int
    subject: str
    predicate: str
    qualifier: str          # 正規化済み ("" = 修飾なし)
    value: str              # 抽出器が書いたまま
    value_norm: str
    grade: str              # authored | user | improvised
    change: bool
    comparable: bool
    source: str = ""        # どの材料から (summary / full / log / profile)

    def key(self) -> tuple[str, str, str]:
        return (self.subject, self.predicate, self.qualifier)

    def as_row(self) -> dict:
        return {
            "turn": self.turn, "subject": self.subject, "predicate": self.predicate,
            "qualifier": self.qualifier, "value": self.value, "grade": self.grade,
            "change": self.change, "source": self.source,
        }


def _str_field(raw: dict, name: str, required: bool) -> str | None:
    """文字列 (数値は文字列にする)。必須で空・欠落なら None、任意で欠落なら ""。"""
    val = raw.get(name)
    if val is None:
        return None if required else ""
    if isinstance(val, bool) or not isinstance(val, (str, int, float)):
        return None
    s = str(val).strip()
    if required and not s:
        return None
    return s


def entrance(raw, turn: int, v: Vocab, grade: str = "improvised", source: str = ""):
    """抽出器の 1 行を ("ok", Claim, "") / ("quarantine", None, 理由) / ("reject", None, 理由) に分ける。"""
    if not isinstance(raw, dict):
        return ("reject", None, "not_object")
    subject_raw = raw.get("subject")
    if not isinstance(subject_raw, str) or not subject_raw.strip():
        return ("reject", None, "subject_not_string")
    pred_raw = raw.get("predicate")
    if not isinstance(pred_raw, str) or not pred_raw.strip():
        return ("reject", None, "predicate_not_string")
    value = _str_field(raw, "value", required=True)
    if value is None:
        return ("reject", None, "value_missing")
    qualifier = _str_field(raw, "qualifier", required=False)
    if qualifier is None:
        return ("reject", None, "qualifier_not_string")
    kind = raw.get("subject_kind", "other")
    if kind not in SUBJECT_KINDS:
        kind = "other"
    change = raw.get("change") is True

    preds = v.predicates()
    pred = next((p for p in preds if normalize(p) == normalize(pred_raw)), None)
    if pred is None:
        return ("quarantine", None, "predicate_out_of_vocab")
    qualified, comparable = preds[pred]
    if qualified and not qualifier:
        return ("quarantine", None, "qualifier_missing")
    subject = resolve_subject(subject_raw, kind, v)
    if subject is None:
        return ("quarantine", None, "subject_unresolved")
    q = ""
    if qualified:
        q = (resolve_subject(qualifier, "person", v) if pred in PERSON_QUALIFIED else None) or normalize(qualifier)
    return ("ok", Claim(
        turn=turn, subject=subject, predicate=pred,
        qualifier=q,
        value=value,
        value_norm=(resolve_subject(value, "person", v) if pred in PERSON_VALUED else None) or normalize(value),
        grade=grade, change=change,
        comparable=comparable, source=source,
    ), "")


@dataclass
class Transition:
    prev: Claim
    next: Claim


KANJI_DIGITS = {c: str(i) for i, c in enumerate("〇一二三四五六七八九")}
KANJI_RUN = re.compile(r"[〇一二三四五六七八九十]+")


def kanji_to_digits(s: str) -> str:
    """漢数字の並びを算用数字にする (「一九」→ 19、「二十」→ 20、「十九」→ 19)。百以上は扱わない。"""
    def one(m):
        run = m.group(0)
        if "十" in run:
            a, _, b = run.partition("十")
            if len(a) > 1 or len(b) > 1 or "十" in b:
                return run
            return str(int(KANJI_DIGITS.get(a, "1")) * 10 + int(KANJI_DIGITS.get(b, "0")))
        return "".join(KANJI_DIGITS[c] for c in run)
    return KANJI_RUN.sub(one, s)


def hint(prev_norm: str, next_norm: str) -> str:
    """分類の手がかり。片方がもう片方を含むなら「包含」、間が抜けただけなら「省略」= 言い換え (表記揺れ) の候補。
    漢数字は算用数字に揃えて見る。判定はしない。"""
    p, n = kanji_to_digits(prev_norm), kanji_to_digits(next_norm)
    if p and n and (p in n or n in p):
        return "包含"
    # 間の修飾が落ちただけ (「編み込まれた黄金の髪」→「編み込まれた髪」)。短いほうの字が長いほうに順に全部
    # 現れ、先頭と末尾の字が一致する。短すぎる値は何にでも当たるので 4 字以上。
    short, long_ = sorted((p, n), key=len)
    if len(short) >= 4 and short[0] == long_[0] and short[-1] == long_[-1]:
        it = iter(long_)
        if all(ch in it for ch in short):
            return "省略"
    return ""


def transitions(claims: list[Claim]) -> list[Transition]:
    """同じ鍵で値が変わった箇所 (ターン順)。A→B→A は 2 件。記録だけの述語は数えない。"""
    groups: dict[tuple, list[Claim]] = {}
    for c in claims:
        if c.comparable:
            groups.setdefault(c.key(), []).append(c)
    out: list[Transition] = []
    for key in sorted(groups):
        cs = sorted(groups[key], key=lambda c: c.turn)  # 安定ソート: 同じターンは入力順
        last = cs[0]
        for c in cs[1:]:
            if c.value_norm != last.value_norm:
                out.append(Transition(prev=last, next=c))
            last = c
    return out


@dataclass
class Inversion:
    claim: Claim
    authored_value: str


def authored_from_attributes(attributes: dict) -> dict[tuple, str]:
    """GameState の attributes (entity -> {key: value}) を作者の行として読む (抽出しない)。"""
    out = {}
    for ent, kv in (attributes or {}).items():
        for k, val in (kv or {}).items():
            out[(str(ent), str(k), "")] = str(val)
    return out


def grade_inversions(claims: list[Claim], authored: dict[tuple, str], v: Vocab | None = None) -> list[Inversion]:
    """即興の値が作者の値と違う主張。値が宣言済みの人物を指すなら id に揃えて比べる (`うい` と `ui`)。"""
    def person(x: str) -> str | None:
        r = resolve_subject(x, "person", v) if v else None
        return r if r and not r.startswith("~") else None

    out = []
    for c in claims:
        if c.grade != "improvised" or not c.comparable:
            continue
        a = authored.get(c.key())
        if a is None or normalize(a) == c.value_norm:
            continue
        pa = person(a)
        if pa is not None and pa in (person(c.value), c.value_norm):
            continue
        out.append(Inversion(claim=c, authored_value=a))
    return out


def retention(full: list[Claim], summary: list[Claim]) -> tuple[int, int]:
    """全文から取れた (鍵, 値) のうち、要約からも取れた数と、全文の数。"""
    f = {(c.key(), c.value_norm) for c in full}
    s = {(c.key(), c.value_norm) for c in summary}
    return (len(f & s), len(f))


FULLTEXT_MIN_PLAYS = 2
FULLTEXT_MIN_TURNS = 100


def decide(summary_real: int, fulltext: list[tuple[int, int]]) -> str:
    """spec 42 の撤退条件の表。fulltext = [(ターン数, 本物の矛盾の数)] のプレイごと。

    summary の材料は下限なので「進む」の根拠にだけ使い、「やめる」は全文でだけ決める。
    """
    if summary_real >= 2:
        return "advance"
    if not fulltext:
        return "need_fulltext"
    if sum(r for _, r in fulltext) >= 2:
        return "advance"
    long_plays = [t for t, _ in fulltext if t >= FULLTEXT_MIN_TURNS]
    if len(long_plays) >= FULLTEXT_MIN_PLAYS:
        return "close"
    return "fulltext_short"


def tally_transitions(rows: list[dict]) -> dict:
    """人手で分類した遷移の行を数える。危ない向き = 本物の矛盾を抽出器が変化と判定した。"""
    t = {label: 0 for label in LABELS}
    t.update({"unlabeled": 0, "contradiction_judged_change": 0, "change_missed": 0})
    for r in rows:
        label = (r.get("label") or "").strip()
        changed = str(r.get("next_change", "")).strip().lower() == "true"
        if not label:
            t["unlabeled"] += 1
            continue
        if label not in LABELS:
            raise ValueError(f"分類の値が不明: {label!r} (使えるのは {', '.join(LABELS)})")
        t[label] += 1
        if label == "矛盾" and changed:
            t["contradiction_judged_change"] += 1
        if label == "変化" and not changed:
            t["change_missed"] += 1
    return t
