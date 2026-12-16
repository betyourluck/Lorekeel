/**
 * 失敗したターン (API エラー等で `play_turn` が例外を返した) を会話ログに残す。
 *
 * 2026-12-16 の実物の会話ログで、40 回の入力のうち 5 回が「プレイヤーの行の直後に次のプレイヤーの行」
 * の形だった。エラーは上部の帯にしか出ず、保存したログ (`formatLog`) からは何が起きたか追えない上、
 * 打ち直した同じ文が二重に並んで見えた。処方: 失敗したプレイヤーの行に「通らなかった」の印を付け、
 * 直後に `⚠` の system 行 (エラーの中身つき) を積む。保存では `── ⚠ … ──` の 1 行になる。
 *
 * 保存の書式は測定の道具 (`measure/spec42_phase0/corpus.py` の `parse_conversation_log`) が
 * 空行区切りのまとまりで読み、`──` で始まるまとまりを語りから外す。エラー文が空行を含むと
 * 後半が別のまとまり = GM の語りに化けるので、改行は畳んで 1 行にする。
 *
 * Red の確かめ方: stores/game.ts の playTurn の catch から `this.logTurnFailure(...)` を消すと
 * 全件が落ちる。logTurnFailure の空白の畳み込みを外すと 3 件目が落ちる。
 */
import { flushPromises } from "@vue/test-utils";
import { describe, expect, it } from "vitest";

import { useGameStore } from "../stores/game";
import { mountWith } from "../test/mount";
import type { TurnView } from "../types/api";
import ConversationLog from "./ConversationLog.vue";

/** 語りだけの最小の受理ターン (consistency.mount.test.ts と同じ形)。 */
function acceptedTurn(): TurnView {
  return {
    accepted: true,
    narration: "扉が軋んで開いた。",
    segments: [],
    rolls: [],
    checks: [],
    stat_rolls: [],
    beats: [],
    attempts: 1,
    retries: [],
    reasons: [],
    state: {} as TurnView["state"],
    background: null,
    bgm: null,
    present_characters: [],
    goal_reached: false,
    goal_id: null,
    goal_title: null,
    goal_narration: null,
    transition: null,
    cache: {} as TurnView["cache"],
    new_synopsis: [],
    new_log: [],
    epilogue: null,
    map: { nodes: [], edges: [] },
    decision: null,
    contest: null,
    consistency: null,
    facts: null,
    facts_policy: "locked",
  } as TurnView;
}

function failingTurn(message: string) {
  return {
    play_turn: () => {
      throw new Error(message);
    },
  };
}

describe("失敗したターンを会話ログに残す", () => {
  it("失敗したプレイヤーの行に印を付け、直後に ⚠ の行を積む (帯のエラーも従来どおり)", async () => {
    const wrapper = mountWith(ConversationLog, {}, failingTurn("API 429: rate limited"));
    const game = useGameStore();
    game.started = true;
    game.log = [{ kind: "opening", text: "霧の村。" }];

    await game.playTurn("扉を開ける");
    await flushPromises();

    expect(game.log).toHaveLength(3);
    expect(game.log[1]).toMatchObject({ kind: "player", text: "扉を開ける", failed: true });
    expect(game.log[2].kind).toBe("system");
    const line = (game.log[2] as { text: string }).text;
    expect(line.startsWith("⚠")).toBe(true);
    expect(line).toContain("API 429: rate limited");
    expect(game.error).toContain("API 429");

    // 画面: プレイヤーの吹き出しに印、⚠ の行も描かれる。
    const failed = wrapper.get("[data-testid='player-failed']");
    expect(failed.text()).toContain("通らなかった");
    expect(wrapper.text()).toContain("API 429: rate limited");
  });

  it("打ち直して通ったターンの行には印が付かない (同じ文が二度並んでも区別できる)", async () => {
    let calls = 0;
    const wrapper = mountWith(
      ConversationLog,
      {},
      {
        play_turn: () => {
          calls++;
          if (calls === 1) throw new Error("network down");
          return acceptedTurn();
        },
      },
    );
    const game = useGameStore();
    game.started = true;
    game.log = [];

    await game.playTurn("扉を開ける");
    await game.playTurn("扉を開ける");
    await flushPromises();

    expect(calls).toBe(2);
    expect(game.log.map((e) => e.kind)).toEqual(["player", "system", "player", "narration"]);
    expect(game.log[0]).toMatchObject({ failed: true });
    expect(game.log[2]).not.toHaveProperty("failed");
    expect(wrapper.findAll("[data-testid='player-failed']")).toHaveLength(1);
    expect(game.error).toBeNull();
  });

  it("保存の書式: 失敗は `── ⚠ … ──` の 1 行で、エラー文の改行と空行は畳まれる", async () => {
    mountWith(ConversationLog, {}, failingTurn("upstream error\n\n{\n  \"message\": \"overloaded\"\n}"));
    const game = useGameStore();
    game.started = true;
    game.log = [];

    await game.playTurn("扉を開ける");

    const text = game.formatLog();
    const blocks = text.split(/\n[ \t]*\n/).map((b) => b.trim()).filter(Boolean);
    expect(blocks).toHaveLength(2);
    expect(blocks[0]).toBe("> あなた: 扉を開ける");
    expect(blocks[1].split("\n")).toHaveLength(1);
    expect(blocks[1].startsWith("── ⚠")).toBe(true);
    expect(blocks[1]).toContain('upstream error { "message": "overloaded" }');
  });
});
