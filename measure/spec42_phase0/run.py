"""spec 42 Phase 0 — 測定の実行。抽出して照合し、人手で分類する表を書く。

    python -I measure/spec42_phase0/run.py summary [--plays 2] [--min-turns 150]   # chronicle の summary (下限)
    python -I measure/spec42_phase0/run.py pairs                                    # summary の保持率 r
    python -I measure/spec42_phase0/run.py log --log <会話ログ.txt> --package <dir> # 全文
    python -I measure/spec42_phase0/run.py authored --package <dir> [...]           # 作者の profile の抽出

接続先は環境変数 SPEC42_BASE_URL / SPEC42_MODEL / SPEC42_API_KEY (鍵は環境変数からだけ読む)。
--dry-run は接続せずに何も抜き出さない (結線と出力の形の確認)。出力は out/<日時>-<mode>/。
"""
from __future__ import annotations

import argparse
import csv
import json
import os
import random
import sys
import threading
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from pathlib import Path
from urllib.parse import urlparse

sys.path.insert(0, str(Path(__file__).resolve().parent))

import corpus  # noqa: E402
import extract  # noqa: E402
import ledger  # noqa: E402

HERE = Path(__file__).resolve().parent
APPDATA = Path(os.environ.get("APPDATA", "")) / "jp.lorekeel.app"
OUT_ROOT = Path(os.environ.get("SPEC42_OUT") or HERE / "out")
SNIPPET = 400
LEAK_SAMPLE = 20


def make_extractor(args) -> extract.Extractor:
    cache = OUT_ROOT / "cache"
    if args.dry_run:
        return extract.Extractor(model="dry-run", transport=extract.empty_transport, cache_dir=None)
    base_url = os.environ.get("SPEC42_BASE_URL", "").strip()
    model = os.environ.get("SPEC42_MODEL", "").strip()
    key = os.environ.get("SPEC42_API_KEY", "").strip()
    missing = [n for n, v in (("SPEC42_BASE_URL", base_url), ("SPEC42_MODEL", model), ("SPEC42_API_KEY", key)) if not v]
    if missing:
        sys.exit(f"error: 環境変数が無い: {', '.join(missing)} (README の「回し方」)")
    return extract.Extractor(model=model, transport=extract.http_transport(base_url, key),
                             cache_dir=cache, json_mode=not args.no_json_mode,
                             max_tokens=args.max_tokens)


def out_dir(mode: str) -> Path:
    d = OUT_ROOT / f"{datetime.now():%Y%m%d-%H%M%S-%f}-{mode}"
    d.mkdir(parents=True, exist_ok=True)
    return d


def write_jsonl(path: Path, rows):
    with path.open("w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")


def write_csv(path: Path, header: list[str], rows: list[dict]):
    # Excel で開けるように BOM 付き。分類は label の列に書く (ledger.LABELS のどれか)。
    with path.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=header, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            w.writerow(r)


def snip(s: str) -> str:
    s = s.replace("\r", "")
    return s if len(s) <= SNIPPET else s[:SNIPPET] + "…"


def run_turns(ex, items, vocab, source, workers):
    """items = [(turn, text)]。抽出して (受理, 隔離, 拒否, 失敗) を返す。順序はターン順。"""
    lock = threading.Lock()
    done = [0]

    def one(item):
        turn, text = item
        r = extract.extract_claims(ex, text, vocab, turn, source) if text.strip() else ([], [], [], None)
        with lock:
            done[0] += 1
            if done[0] % 25 == 0:
                print(f"  {done[0]}/{len(items)} ターン", flush=True)
        return turn, r

    with ThreadPoolExecutor(max_workers=max(1, workers)) as pool:
        results = sorted(pool.map(one, items), key=lambda x: x[0])
    ok, q, rej, failed = [], [], [], []
    for turn, (a, b, c, err) in results:
        ok += a
        q += b
        rej += c
        if err:
            failed.append({"turn": turn, "error": err})
    return ok, q, rej, failed


def ledger_outputs(d: Path, tag: str, package: str, claims, texts: dict[int, str], attributes: dict,
                   quarantined, rejected, failed, seed: int, vocab=None):
    """1 プレイ分の台帳を照合して、分類用の表を書く。"""
    trans = ledger.transitions(claims)
    inv = ledger.grade_inversions(claims, ledger.authored_from_attributes(attributes), vocab)
    t_rows = [{
        "play": tag, "package": Path(package).name, "subject": t.next.subject, "predicate": t.next.predicate,
        "qualifier": t.next.qualifier, "prev_turn": t.prev.turn, "prev_value": t.prev.value,
        "next_turn": t.next.turn, "next_value": t.next.value, "next_change": str(t.next.change).lower(),
        "prev_text": snip(texts.get(t.prev.turn, "")), "next_text": snip(texts.get(t.next.turn, "")),
        "hint": ledger.hint(t.prev.value_norm, t.next.value_norm), "label": "", "note": "",
    } for t in trans]
    i_rows = [{
        "play": tag, "package": Path(package).name, "subject": i.claim.subject, "predicate": i.claim.predicate,
        "turn": i.claim.turn, "value": i.claim.value, "authored_value": i.authored_value,
        "hint": ledger.hint(ledger.normalize(i.authored_value), i.claim.value_norm),
        "text": snip(texts.get(i.claim.turn, "")), "label": "", "note": "",
    } for i in inv]
    by_turn: dict[int, list] = {}
    for c in claims:
        by_turn.setdefault(c.turn, []).append(f"{c.subject}.{c.predicate}" + (f"[{c.qualifier}]" if c.qualifier else "") + f"={c.value}")
    turns = sorted(t for t, txt in texts.items() if txt.strip())
    sample = sorted(random.Random(seed).sample(turns, min(LEAK_SAMPLE, len(turns))))
    l_rows = [{"play": tag, "turn": t, "text": texts[t], "extracted": " / ".join(by_turn.get(t, [])),
               "extracted_count": len(by_turn.get(t, [])), "missed": "", "note": ""} for t in sample]
    write_jsonl(d / f"{tag}.claims.jsonl", [c.as_row() for c in claims])
    write_jsonl(d / f"{tag}.quarantine.jsonl", quarantined)
    write_jsonl(d / f"{tag}.rejected.jsonl", rejected)
    write_jsonl(d / f"{tag}.failed.jsonl", failed)
    write_csv(d / f"{tag}.transitions.csv", list(t_rows[0]) if t_rows else
              ["play", "package", "subject", "predicate", "qualifier", "prev_turn", "prev_value", "next_turn",
               "next_value", "next_change", "prev_text", "next_text", "hint", "label", "note"], t_rows)
    write_csv(d / f"{tag}.inversions.csv", ["play", "package", "subject", "predicate", "turn", "value",
                                            "authored_value", "hint", "text", "label", "note"], i_rows)
    write_csv(d / f"{tag}.leak_sample.csv", ["play", "turn", "text", "extracted", "extracted_count", "missed", "note"], l_rows)
    reasons: dict[str, int] = {}
    for x in quarantined:
        reasons[x["reason"]] = reasons.get(x["reason"], 0) + 1
    return {
        "tag": tag, "package": package, "turns": len(texts), "claims": len(claims),
        "transitions": len(trans), "inversions": len(inv), "quarantine": len(quarantined),
        "quarantine_by_reason": reasons, "rejected": len(rejected), "failed": len(failed),
        "improvised_people": len({c.subject for c in claims if c.subject.startswith("~")}),
    }


def meta_base(args, ex, mode):
    return {"mode": mode, "model": ex.model,
            "host": urlparse(os.environ.get("SPEC42_BASE_URL", "")).netloc if not args.dry_run else "dry-run",
            "started": datetime.now().isoformat(timespec="seconds")}


def jev_rows(play: corpus.Save) -> list[dict]:
    """consistency.jsonl の Jev の観測のうち flagged を、行動文とターン番号でこのプレイに突き合わせる。"""
    path = APPDATA / "logs" / "consistency.jsonl"
    if not path.exists():
        return []
    by_turn = {t.turn: t.player for t in play.history}
    rows = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            r = json.loads(line)
            turn = int(r.get("turn"))
        except (ValueError, TypeError, json.JSONDecodeError):
            continue
        if by_turn.get(turn) != r.get("action"):
            continue
        for f in r.get("findings") or []:
            if f.get("flagged"):
                rows.append({"play": play.play_id, "turn": turn, "action": r.get("action"),
                             "question_id": f.get("question_id"), "score": f.get("score")})
    return rows


def cmd_summary(args):
    ex = make_extractor(args)
    saves = corpus.load_saves(Path(args.saves))
    # 本物の要約の多い順。冒頭 80 字の代替 (failures #112 の時期) ばかりのプレイは材料にならない。
    chosen = [p for p in corpus.plays(saves, by_real_summaries=True)
              if corpus.real_summary_count(p) >= args.min_turns][: args.plays]
    if not chosen:
        sys.exit(f"error: GM の要約が {args.min_turns} ターン以上あるプレイが無い")
    d = out_dir("summary")
    meta = meta_base(args, ex, "summary")
    meta["plays"] = []
    jev = []
    for p in chosen:
        hist = p.history[: args.max_turns] if args.max_turns else p.history
        vocab, _ = corpus.package_vocab(Path(p.package), p.attributes)
        # 経緯ログの後ろの作者の文 (／出来事・／場面・／判定の結末) は抽出しない。冒頭 80 字の代替も抽出しない。
        texts = {t.turn: g for t in hist if not corpus.is_fallback(g := corpus.gm_part(t.summary))}
        print(f"{p.play_id} {Path(p.package).name}: {len(hist)} ターン、うち GM の要約 {len(texts)} (セーブ {p.path.name})")
        ok, q, rej, failed = run_turns(ex, sorted(texts.items()), vocab, "summary", args.workers)
        info = ledger_outputs(d, p.play_id, p.package, ok, texts, p.attributes, q, rej, failed, seed=args.seed, vocab=vocab)
        info["save"] = p.path.name
        info["history_turns"] = len(hist)
        info["fallback"] = len(hist) - len(texts)
        meta["plays"].append(info)
        jev += jev_rows(p)
    write_csv(d / "jev_flagged.csv", ["play", "turn", "action", "question_id", "score"], jev)
    finish(d, meta, ex)


def cmd_pairs(args):
    ex = make_extractor(args)
    saves = corpus.load_saves(Path(args.saves))
    ps = corpus.pairs(saves)[: args.max_pairs] if args.max_pairs else corpus.pairs(saves)
    d = out_dir("pairs")
    attrs = {s.play_id: s.attributes for s in saves}
    vocabs = {}
    for p in ps:  # 語彙は先に読む (スレッドの外で)
        if p.package not in vocabs:
            vocabs[p.package] = corpus.package_vocab(Path(p.package), attrs.get(p.play_id, {}))[0]
    lock = threading.Lock()
    done = [0]

    def one(p):
        vocab = vocabs[p.package]
        full, _, _, e1 = extract.extract_claims(ex, p.narration, vocab, p.turn, "full")
        summ, _, _, e2 = extract.extract_claims(ex, corpus.gm_part(p.summary), vocab, p.turn, "summary")
        with lock:
            done[0] += 1
            if done[0] % 10 == 0 or done[0] == len(ps):
                print(f"  {done[0]}/{len(ps)} 対", flush=True)
        return p, full, summ, e1 or e2

    rows, matched, total = [], 0, 0
    with ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        results = list(pool.map(one, ps))  # map は入力の順を保つ
    for p, full, summ, err in results:
        m, t = ledger.retention(full, summ)
        if not err:
            matched += m
            total += t
        rows.append({"play": p.play_id, "package": Path(p.package).name, "turn": p.turn, "matched": m, "full_total": t,
                     "full_claims": " / ".join(f"{c.subject}.{c.predicate}={c.value}" for c in full),
                     "summary_claims": " / ".join(f"{c.subject}.{c.predicate}={c.value}" for c in summ),
                     "error": err or ""})
    write_csv(d / "pairs.csv", ["play", "package", "turn", "matched", "full_total", "full_claims", "summary_claims", "error"], rows)
    meta = meta_base(args, ex, "pairs")
    meta.update({"pairs": len(ps), "matched": matched, "full_total": total,
                 "retention": round(matched / total, 3) if total else None})
    finish(d, meta, ex)


def cmd_log(args):
    ex = make_extractor(args)
    text = Path(args.log).read_text(encoding="utf-8")
    # memoria の本文 (場面・伏線の 2 行目以降は印が無い) を語りから外す。
    turns = corpus.parse_conversation_log(text, corpus.package_lore_texts(Path(args.package)))
    if not turns:
        sys.exit("error: プレイヤーの行が 1 つも無い (会話ログの形か確かめる)")
    # 会話ログに attributes は無い。作者がパッケージに宣言した値 (初期値) を作者の行として使う。
    attributes = corpus.package_attributes(Path(args.package))
    vocab, _ = corpus.package_vocab(Path(args.package), attributes)
    d = out_dir("log")
    tag = Path(args.log).stem[:40]
    print(f"{tag}: {len(turns)} ターン (turn {turns[0].turn}〜{turns[-1].turn})")
    ok, q, rej, failed = run_turns(ex, [(t.turn, t.narration) for t in turns], vocab, "log", args.workers)
    texts = {t.turn: t.narration for t in turns}
    meta = meta_base(args, ex, "log")
    meta["plays"] = [ledger_outputs(d, tag, args.package, ok, texts, attributes, q, rej, failed, seed=args.seed, vocab=vocab)]
    meta["note"] = "等級の逆転の作者の値はパッケージの attributes の初期値 (プレイ中の set_attribute は見えない)"
    finish(d, meta, ex)


def cmd_authored(args):
    ex = make_extractor(args)
    d = out_dir("authored")
    rows = []
    for pkg in args.package:
        vocab, profiles = corpus.package_vocab(Path(pkg), {})
        for ent, profile in profiles.items():
            ok, q, rej, err = extract.extract_claims(ex, profile, vocab, 0, "profile", grade="authored")
            for c in ok:
                rows.append({"package": Path(pkg).name, "owner": ent, "subject": c.subject, "predicate": c.predicate,
                             "qualifier": c.qualifier, "value": c.value, "profile": snip(profile),
                             "label": "", "note": ""})
            if err:
                rows.append({"package": Path(pkg).name, "owner": ent, "note": f"抽出の失敗: {err}"})
    write_csv(d / "authored.csv", ["package", "owner", "subject", "predicate", "qualifier", "value", "profile", "label", "note"], rows)
    meta = meta_base(args, ex, "authored")
    meta["packages"] = [Path(p).name for p in args.package]
    meta["rows"] = len(rows)
    finish(d, meta, ex)


def finish(d: Path, meta: dict, ex):
    meta["calls"] = ex.calls
    meta["cache_hits"] = ex.hits
    (d / "meta.json").write_text(json.dumps(meta, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"出力: {d}")
    print(json.dumps({k: v for k, v in meta.items() if k != "plays"}, ensure_ascii=False))
    for p in meta.get("plays", []):
        print(f"  {p['tag']}: 主張 {p['claims']} / 遷移 {p['transitions']} / 逆転 {p['inversions']} / "
              f"隔離 {p['quarantine']} / 失敗 {p['failed']} / 即興の人物 {p['improvised_people']}")


def main(argv=None):
    ap = argparse.ArgumentParser(description="spec 42 Phase 0 の測定")
    sub = ap.add_subparsers(dest="cmd", required=True)

    def common(p):
        p.add_argument("--dry-run", action="store_true", help="接続せずに何も抜き出さない")
        p.add_argument("--no-json-mode", action="store_true", help="response_format を送らない (受け付けない接続先用)")
        p.add_argument("--max-tokens", type=int, default=None)
        p.add_argument("--workers", type=int, default=4)
        p.add_argument("--seed", type=int, default=42, help="漏れの抜き取りの乱数")

    s = sub.add_parser("summary")
    common(s)
    s.add_argument("--saves", default=str(APPDATA / "saves"))
    s.add_argument("--plays", type=int, default=2)
    s.add_argument("--min-turns", type=int, default=150)
    s.add_argument("--max-turns", type=int, default=None, help="各プレイの先頭からこのターン数だけ (試し回し用)")
    s.set_defaults(fn=cmd_summary)

    p = sub.add_parser("pairs")
    common(p)
    p.add_argument("--saves", default=str(APPDATA / "saves"))
    p.add_argument("--max-pairs", type=int, default=None)
    p.set_defaults(fn=cmd_pairs)

    lg = sub.add_parser("log")
    common(lg)
    lg.add_argument("--log", required=True)
    lg.add_argument("--package", required=True)
    lg.set_defaults(fn=cmd_log)

    a = sub.add_parser("authored")
    common(a)
    a.add_argument("--package", required=True, action="append")
    a.set_defaults(fn=cmd_authored)

    args = ap.parse_args(argv)
    args.fn(args)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
