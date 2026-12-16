"""spec 42 Phase 0 — 材料の読み込み (セーブ・会話ログ・パッケージ)。LLM は呼ばない。

- セーブ (`%APPDATA%\\jp.lorekeel.app\\saves\\*.yaml`): chronicle の summary (下限の材料) と、
  `recent_narrations` の全文 (summary と対にして保持率を測る)
- 会話ログ (アプリの「会話ログの保存」): 語りの全文。最後にロードしたところからしか含まない
- パッケージ: 述語と subject の語彙、作者の設定 (profile)
"""
from __future__ import annotations

import hashlib
import re
from dataclasses import dataclass, field
from pathlib import Path

import yaml

from ledger import Vocab


def clean_path(p: str) -> str:
    """セーブの content.path は `\\\\?\\` 付きのことがある (同じパッケージが 2 通りに書かれる)。"""
    p = str(p or "")
    if p.startswith("\\\\?\\"):
        p = p[4:]
    return p


# 経緯ログの summary の後ろに機械が連結する作者の文 (harness の turn.rs: ビート・見せた場面・判定の結末)。
AUTHORED_TAIL = re.compile(r"／(?:出来事|場面|判定の結末): ")


def gm_part(summary: str) -> str:
    """summary のうち GM が書いた部分。作者の文を即興として抽出しないために切る。"""
    return AUTHORED_TAIL.split(summary, maxsplit=1)[0].strip()


FALLBACK_CHARS = 80


def is_fallback(gm: str) -> bool:
    """GM が summary を書かなかったターンの代替 (語りの冒頭 80 字 + …、turn.rs)。

    failures #112 (2026-10 に修正) の前は、GM の summary が受け渡しの途中で捨てられ、経緯ログは全部これだった。
    語りの最初の 1〜2 文しか持たないので、要約の材料としては数えない。80 字未満の語りそのものは見分けられない。
    """
    return len(gm) == FALLBACK_CHARS + 1 and gm.endswith("…")


@dataclass
class Turn:
    turn: int
    player: str
    summary: str


@dataclass
class Save:
    path: Path
    package: str
    history: list[Turn]
    recent: list[str]
    attributes: dict
    play_id: str = ""


def _play_id(package: str, first: Turn | None) -> str:
    name = Path(clean_path(package)).name.casefold()
    head = f"{name}\n{first.player}\n{first.summary}" if first else name
    return hashlib.sha1(head.encode("utf-8")).hexdigest()[:12]


def load_save(path: Path) -> Save | None:
    d = yaml.safe_load(path.read_text(encoding="utf-8"))
    if not isinstance(d, dict):
        return None
    content = d.get("content") or {}
    package = clean_path(content.get("path", "")) if isinstance(content, dict) else ""
    history = [
        Turn(int(h.get("turn", i + 1)), str(h.get("player") or ""), str(h.get("summary") or ""))
        for i, h in enumerate(d.get("history") or []) if isinstance(h, dict)
    ]
    recent = [str(r) for r in (d.get("recent_narrations") or []) if r]
    state = d.get("state") or {}
    s = Save(path=path, package=package, history=history, recent=recent,
             attributes=state.get("attributes") or {})
    s.play_id = _play_id(package, history[0] if history else None)
    return s


def load_saves(folder: Path) -> list[Save]:
    out = []
    for p in sorted(Path(folder).glob("*.yaml")):
        try:
            s = load_save(p)
        except (yaml.YAMLError, OSError, ValueError) as e:
            print(f"warn: セーブを読めない {p.name}: {e}")
            continue
        if s and s.history:
            out.append(s)
    return out


def real_summary_count(s: Save) -> int:
    return sum(1 for t in s.history if not is_fallback(gm_part(t.summary)))


def plays(saves: list[Save], by_real_summaries: bool = False) -> list[Save]:
    """プレイ (最初のターンが同じセーブの束) ごとに最も長いセーブを 1 本。長い順
    (by_real_summaries なら GM の本物の要約が多い順)。

    スロット違いは同じプレイの途中の写しか、そこから分かれた枝。枝は最長の 1 本だけを使う
    (分かれた先どうしを混ぜると、別の筋の値どうしがぶつかって矛盾に見える)。
    """
    best: dict[str, Save] = {}
    for s in saves:
        cur = best.get(s.play_id)
        if cur is None or len(s.history) > len(cur.history):
            best[s.play_id] = s
    if by_real_summaries:
        return sorted(best.values(), key=lambda s: (-real_summary_count(s), -len(s.history), s.path.name))
    return sorted(best.values(), key=lambda s: (-len(s.history), s.path.name))


@dataclass
class Pair:
    play_id: str
    package: str
    turn: int
    summary: str
    narration: str


def pairs(saves: list[Save]) -> list[Pair]:
    """`recent_narrations` (全文) と、同じターンの summary の対。recent は history の末尾に揃う。"""
    seen = set()
    out = []
    for s in saves:
        n = len(s.recent)
        if not n or len(s.history) < n:
            continue
        for t, narr in zip(s.history[-n:], s.recent):
            key = (s.play_id, t.turn, t.summary, narr)
            if key in seen or not t.summary.strip() or not narr.strip():
                continue
            seen.add(key)
            out.append(Pair(s.play_id, s.package, t.turn, t.summary, narr))
    return sorted(out, key=lambda p: (p.play_id, p.turn))


@dataclass
class LogTurn:
    turn: int
    player: str
    narration: str


PLAYER_LINE = re.compile(r"^> (?:あなた|You): (.*)$")
RESUME = re.compile(r"\(turn (\d+)\)")
# 作者の文 (✦ ビート・│ 場面・┊ 伏線)・却下とやり直しの行は GM の即興ではない (行ごとに外す)。
EXCLUDE_PREFIXES = ("✦", "🎲", "🎯", "──", "  ", "（GM は", "(The GM tried", "GM は ",
                    "The GM found", "やり直した理由", "Why it retried")
# 判定のまとまり (🎯 / 🎲 の行と、その直後の作者の結末文) はまとまりごと外す。
CHECK_PREFIXES = ("🎯", "🎲")
# 結末と章替わりのシステムの行 (messages.ts の clearedNamed / clearedGeneric / transitionTo)。
GOAL_LINE = re.compile(r"🎉|次の章|next chapter", re.IGNORECASE)
# エピローグ (spec 11) は別の役割の文。見出しから次のプレイヤーの行まで外す。
EPILOGUE_LINE = re.compile(r"―― (?:エピローグ|Epilogue) ――")
# 通らなかったターン (messages.ts の log.turnFailed、2026-12-16〜)。そのターンは捨てて数えない。
FAILED_LINE = re.compile(r"⚠ (?:このターンは通りませんでした|This turn did not go through)")


LORE_MIN_CHARS = 12


def package_lore_texts(pkg_dir: Path) -> list[str]:
    """パッケージの memoria の本文 (mode を問わず)。会話ログでは場面 (│) と伏線 (┊) の 1 行目にしか印が無い。"""
    out: list[str] = []
    for f in sorted((Path(pkg_dir) / "memoria").glob("*.yaml")):
        data = _yaml(f)
        for frag in data if isinstance(data, list) else [data]:
            if isinstance(frag, dict) and isinstance(frag.get("text"), str) and frag["text"].strip():
                out.append(frag["text"])
    return out


def parse_conversation_log(text: str, lore: list[str] | None = None) -> list[LogTurn]:
    """会話ログを、プレイヤーの行で区切ったターンの列にする。

    会話ログ (app の `formatLog`) は 1 エントリを空行で区切る。まとまり (空行で区切られた行の束) を単位に読む:
    プレイヤーのまとまりは 2 行目以降も入力 / 判定のまとまりは帰結文ごと外す / 結末の行の直前のまとまりは
    作者の結末文 (goal_narration) — ただしそのターンの最初のまとまりなら GM の語りなので残す /
    エピローグの見出しの後は次のプレイヤーの行まで外す / 通らなかったターンの行を見たら、そのターンは捨てて数えない。
    ターン番号は「続きから (turn N)」の後の N+1 から数える (印が無ければ 1 から)。
    最初のプレイヤーの行より前 (作者の冒頭文) は捨てる。
    lore (パッケージの memoria の本文) を渡すと、その本文に含まれるまとまり (場面・伏線の 2 行目以降) を外す。
    接地の限界: 結末文の無い結末で、そのターンの語りが 2 まとまり以上あると、最後のまとまりを結末文と取り違える。
    """
    lore_norm = [re.sub(r"\s+", "", x) for x in (lore or [])]
    turns: list[LogTurn] = []
    base = 0
    count = 0
    cur: LogTurn | None = None
    kept: list[str] = []
    prev_kept = False
    skipping = False

    def flush():
        if cur is not None:
            cur.narration = "\n\n".join(kept).strip()
            turns.append(cur)

    text = text.replace("\r\n", "\n")
    for block in re.split(r"\n[ \t]*\n", text):
        lines = [ln for ln in block.split("\n") if ln.strip()]
        if not lines:
            continue
        first = lines[0]
        m = PLAYER_LINE.match(first)
        if m:
            flush()
            count += 1
            player = "\n".join([m.group(1).strip()] + [ln.strip() for ln in lines[1:]])
            cur = LogTurn(turn=base + count, player=player, narration="")
            kept, prev_kept, skipping = [], False, False
            continue
        if first.startswith("──"):
            r = RESUME.search(first)
            if r:
                base, count = int(r.group(1)), 0
            elif FAILED_LINE.search(first) and cur is not None:
                cur, kept, count = None, [], count - 1
            elif EPILOGUE_LINE.search(first):
                skipping = True
            elif GOAL_LINE.search(first) and prev_kept and len(kept) >= 2:
                kept.pop()
            prev_kept = False
            continue
        if cur is None or skipping or first.startswith(CHECK_PREFIXES):
            prev_kept = False
            continue
        body = [ln for ln in lines if not ln.startswith(EXCLUDE_PREFIXES)]
        flat = re.sub(r"\s+", "", "".join(body))
        if body and len(flat) >= LORE_MIN_CHARS and any(flat in x for x in lore_norm):
            body = []  # 作者の memoria の本文 (印の無い 2 行目以降)
        if body:
            kept.append("\n".join(body))
            prev_kept = True
        else:
            prev_kept = False
    flush()
    return turns


def _yaml(p: Path):
    try:
        return yaml.safe_load(p.read_text(encoding="utf-8"))
    except (yaml.YAMLError, OSError) as e:
        print(f"warn: 読めない {p}: {e}")
        return None


def package_vocab(pkg_dir: Path, state_attributes: dict) -> tuple[Vocab, dict[str, str]]:
    """パッケージから語彙と作者の profile を読む。無ければ state の attributes だけで組む。"""
    pkg_dir = Path(pkg_dir)
    characters: dict[str, str] = {}
    locations: dict[str, str] = {}
    profiles: dict[str, str] = {}
    attr_keys: set[str] = set()
    player_name = ""
    for ent, kv in (state_attributes or {}).items():
        attr_keys.update(str(k) for k in (kv or {}))
    if pkg_dir.is_dir():
        m = _yaml(pkg_dir / "package.yaml") or {}
        player = m.get("player") or {}
        if isinstance(player, dict):
            player_name = str(player.get("name") or "")
            if player.get("profile"):
                profiles["player"] = str(player["profile"])
            attr_keys.update(str(k) for k in (player.get("attributes") or {}))
        for cf in sorted((pkg_dir / "characters").glob("*.yaml")):
            c = _yaml(cf) or {}
            _add_character(cf.stem, c, characters, profiles, attr_keys)
        for sf in sorted((pkg_dir / "scenarios").rglob("*.yaml")):
            sc = _yaml(sf) or {}
            if not isinstance(sc, dict):
                continue
            for lid, loc in (sc.get("locations") or {}).items():
                name = loc.get("name", "") if isinstance(loc, dict) else ""
                locations.setdefault(str(lid), str(name or ""))
            for cid, c in (sc.get("characters") or {}).items():
                _add_character(str(cid), c or {}, characters, profiles, attr_keys)
    for ent in (state_attributes or {}):
        if ent != "player":
            characters.setdefault(str(ent), "")
    notes = {k: re.sub(r"\s+", " ", v).strip()[:NOTE_CHARS] for k, v in profiles.items()}
    return Vocab(characters=characters, player_name=player_name, locations=locations,
                 attr_keys=attr_keys, notes=notes), profiles


NOTE_CHARS = 80


def package_attributes(pkg_dir: Path) -> dict[str, dict[str, str]]:
    """作者が宣言した attributes の値 (entity -> {key: value})。プレイ中の set_attribute は見えない (初期値だけ)。"""
    pkg_dir = Path(pkg_dir)
    out: dict[str, dict[str, str]] = {}

    def add(ent, attrs):
        if isinstance(attrs, dict) and attrs:
            out.setdefault(ent, {}).update({str(k): str(v) for k, v in attrs.items()})

    if not pkg_dir.is_dir():
        return out
    player = (_yaml(pkg_dir / "package.yaml") or {}).get("player") or {}
    if isinstance(player, dict):
        add("player", player.get("attributes"))
    for cf in sorted((pkg_dir / "characters").glob("*.yaml")):
        c = _yaml(cf) or {}
        if isinstance(c, dict):
            add(cf.stem, c.get("attributes"))
    for sf in sorted((pkg_dir / "scenarios").rglob("*.yaml")):
        sc = _yaml(sf) or {}
        if isinstance(sc, dict):
            for cid, c in (sc.get("characters") or {}).items():
                if isinstance(c, dict):
                    add(str(cid), c.get("attributes"))
    return out


def _add_character(cid, c, characters, profiles, attr_keys):
    if not isinstance(c, dict):
        return
    characters[cid] = str(c.get("name") or characters.get(cid, ""))
    if c.get("profile"):
        profiles[cid] = str(c["profile"])
    attr_keys.update(str(k) for k in (c.get("attributes") or {}))
