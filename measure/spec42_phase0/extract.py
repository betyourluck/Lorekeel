"""spec 42 Phase 0 — 抽出器 (別の呼び出し・別の役割で、語りから設定を抜き出す)。

OpenAI 互換の chat/completions を 1 ターン 1 回呼ぶ (spec 42 Q1 の (A))。応答は JSON だけを読む。
同じ入力の応答はキャッシュして、測り直しで課金を重ねない。
"""
from __future__ import annotations

import hashlib
import json
import re
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Callable

import ledger
from ledger import Vocab

SOURCE_LABEL = {"summary": "要約", "full": "語り", "log": "語り", "profile": "作者の設定"}


class ParseError(Exception):
    pass


def build_prompt(text: str, v: Vocab, turn: int, source: str) -> tuple[str, str]:
    people = "\n".join(
        f"- {cid}（{name or '名前の記載なし'}）" + (f" — {v.notes[cid]}" if v.notes.get(cid) else "")
        for cid, name in v.characters.items()) or "- （なし）"
    player_note = f" — {v.notes['player']}" if v.notes.get("player") else ""
    places = "\n".join(f"- {lid}（{name or lid}）" for lid, name in v.locations.items()) or "- （なし）"
    preds = []
    for p, (qualified, comparable) in ledger.PREDICATES.items():
        note = f" — 修飾: {ledger.QUALIFIER_HINTS.get(p, '必須')}" if qualified else ""
        preds.append(f"- {p}{note}")
    # パッケージが宣言した属性のキーは作者の設定 (attributes) と同じ鍵になるので、意味が重なる語彙
    # (職業 と 職業・所属 など) より優先させる。分かれると矛盾も等級の逆転も見えなくなる。
    attrs = sorted(k for k in v.attr_keys if k not in ledger.PREDICATES)
    attr_section = ("\n\nこの物語で宣言された属性（意味が重なるときは上の語彙より優先してこのキーを使う）:\n"
                    + "\n".join(f"- {k}" for k in attrs)) if attrs else ""
    system = f"""あなたは TRPG のプレイ記録から「設定」を抜き出す記録係です。物語の続きは書きません。

抜き出すのは、人物や場所について、渡された文章が事実として述べている設定だけです。
抜き出さないもの: その場の行動・その場の感情・会話の流れ・推測・仮定・嘘だと分かる発言・比喩・文章に無いことの補い。

出力は JSON のオブジェクト 1 つだけです。説明の文は書きません。
{{"claims": [{{"subject": "...", "subject_kind": "person", "predicate": "...", "qualifier": "", "value": "...", "change": false}}]}}
設定が無ければ {{"claims": []}}。

- subject: 下の人物か場所の id。主人公は "player"。一覧に無い人物は文章中の名前をそのまま書く
  文章は一覧の人物を別の呼び方（姓・下の名前・愛称）で呼ぶことがある。説明から同じ人物と分かるなら id を書く
- subject_kind: 人物なら "person"、場所なら "place"、それ以外は "other"
- predicate: 下の語彙のどれかを一字一句そのまま。語彙に無い種類の設定は書かない
- qualifier: 語彙に「修飾」とあるものだけ書く。それ以外は ""。修飾が人物（相手）のときも subject と同じく id で書く
- value: 値を短く、文章の言葉で
- change: この文章の中で値が変わった（引っ越した・改名した・関係が変わった など）と書かれているときだけ true

人物（主人公は player = {v.player_name or '名前の記載なし'}{player_note}）:
{people}

場所:
{places}

語彙:
{chr(10).join(preds)}{attr_section}"""
    user = f"ターン {turn} の{SOURCE_LABEL.get(source, '文章')}:\n\n{text}"
    return system, user


FENCE = re.compile(r"```(?:json)?\s*(.*?)```", re.S)


def parse_response(content: str) -> list:
    content = (content or "").strip()
    candidates = [content]
    candidates += [m.group(1).strip() for m in FENCE.finditer(content)]
    for start, end in (("{", "}"), ("[", "]")):
        i, j = content.find(start), content.rfind(end)
        if i != -1 and j > i:
            candidates.append(content[i:j + 1])
    for c in candidates:
        try:
            d = json.loads(c)
        except (json.JSONDecodeError, ValueError):
            continue
        if isinstance(d, dict):
            # 形の違うオブジェクトの中の配列を拾って「設定なし」と読まない。
            if isinstance(d.get("claims"), list):
                return d["claims"]
            raise ParseError(f"claims の配列が無い: {c[:120]!r}")
        if isinstance(d, list):
            return d
    raise ParseError(f"JSON の claims を読めない: {content[:120]!r}")


Transport = Callable[[dict], str]


def http_transport(base_url: str, api_key: str, timeout: float = 120.0) -> Transport:
    url = base_url.rstrip("/") + "/chat/completions"

    def send(body: dict) -> str:
        data = json.dumps(body).encode("utf-8")
        for attempt in range(4):
            req = urllib.request.Request(url, data=data, method="POST", headers={
                "Content-Type": "application/json", "Authorization": f"Bearer {api_key}"})
            try:
                with urllib.request.urlopen(req, timeout=timeout) as r:
                    d = json.loads(r.read().decode("utf-8"))
                return d["choices"][0]["message"].get("content") or ""
            except urllib.error.HTTPError as e:
                if e.code in (429, 500, 502, 503, 504) and attempt < 3:
                    time.sleep(2 ** attempt * 2)
                    continue
                detail = e.read().decode("utf-8", "replace")[:300]
                raise RuntimeError(f"HTTP {e.code}: {detail}") from None
        raise RuntimeError("再試行が尽きた")

    return send


def empty_transport(body: dict) -> str:
    """--dry-run 用。課金せずに結線だけ確かめる (何も抜き出さない)。"""
    return '{"claims": []}'


class Extractor:
    def __init__(self, model: str, transport: Transport, cache_dir: Path | None = None,
                 json_mode: bool = True, max_tokens: int | None = None):
        self.model = model
        self.transport = transport
        self.cache_dir = Path(cache_dir) if cache_dir else None
        self.json_mode = json_mode
        self.max_tokens = max_tokens
        self.calls = 0
        self.hits = 0

    def complete(self, system: str, user: str) -> str:
        key = hashlib.sha256(json.dumps([self.model, system, user], ensure_ascii=False).encode("utf-8")).hexdigest()
        path = self.cache_dir / f"{key}.json" if self.cache_dir else None
        if path and path.exists():
            self.hits += 1
            return json.loads(path.read_text(encoding="utf-8"))["content"]
        body = {"model": self.model, "temperature": 0,
                "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]}
        if self.json_mode:
            body["response_format"] = {"type": "json_object"}
        if self.max_tokens:
            body["max_tokens"] = self.max_tokens
        content = self.transport(body)
        self.calls += 1
        if path:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"content": content}, ensure_ascii=False), encoding="utf-8")
        return content


def extract_claims(ex: Extractor, text: str, v: Vocab, turn: int, source: str, grade: str = "improvised"):
    """1 つの文章から抜き出し、入口で分ける。戻り値: (受理, 隔離, 拒否, 失敗の文 or None)。"""
    system, user = build_prompt(text, v, turn, source)
    try:
        raw = parse_response(ex.complete(system, user))
    except (ParseError, RuntimeError, OSError) as e:
        return [], [], [], str(e)
    ok, quarantined, rejected = [], [], []
    for r in raw:
        status, c, reason = ledger.entrance(r, turn, v, grade=grade, source=source)
        if status == "ok":
            ok.append(c)
        elif status == "quarantine":
            quarantined.append({"turn": turn, "source": source, "reason": reason, "raw": r})
        else:
            rejected.append({"turn": turn, "source": source, "reason": reason, "raw": r})
    return ok, quarantined, rejected, None
