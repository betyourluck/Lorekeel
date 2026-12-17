/**
 * 即興の設定の台帳の表示 (spec 42 Phase A)。
 *
 * 1. 受理ターンの 1 行 (store の ingestTurn): 見るべきこと (揺れ・候補・食い違い・失敗) があるときだけ
 *    出す。畳んだ言い換えは件数だけで、中身を行に出さない。
 *    Red の確かめ方: claimsLine.ts の `return parts.length ? … : null` を常に文字列を返す形にすると
 *    「何も無いターンは黙る」で落ちる。`.filter((x) => !x.folded)` を外すと「畳んだ値を出さない」で落ちる。
 * 2. 台帳タブ (ClaimsPanel): 件数を必ず並べ、取り下げは claims_retract に id を渡して表示を差し替える。
 *    Red の確かめ方: `retract(r.id)` を `retract(0)` にすると「取り下げた id」で落ちる。
 * 3. 右ペインの台帳タブは開発者モードのときだけ出る。
 *    Red の確かめ方: StatePanel.vue の `claimsVisible` を `computed(() => true)` にすると落ちる。
 */
import { flushPromises } from "@vue/test-utils";
import { describe, expect, it } from "vitest";

import { ipcCalls, mountWith, prepare } from "../test/mount";
import type { ClaimsLedgerView, ClaimsTurnView, TurnView } from "../types/api";
import { useGameStore } from "../stores/game";
import ClaimsPanel from "./ClaimsPanel.vue";
import StatePanel from "./StatePanel.vue";

const totals = { valid_rows: 3, extracted_turns: 24, failed_turns: 1, quarantined: 0, quarantine_alert_turn: null };

function turnWith(claims: ClaimsTurnView | null): TurnView {
  return {
    accepted: true,
    narration: "マルタは笑った。",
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
    claims,
    facts: null,
    facts_policy: "locked",
  } as TurnView;
}

const quiet: ClaimsTurnView = {
  failed: null,
  accepted: 2,
  quarantined: 0,
  rejected: 0,
  alert: false,
  calling: [],
  candidates: [],
  authored: [],
  totals,
};

const systemLines = (store: ReturnType<typeof useGameStore>) =>
  store.log.filter((e) => e.kind === "system").map((e) => ("text" in e ? e.text : ""));

describe("受理ターンの台帳の 1 行", () => {
  it("呼び方の揺れを出し、畳んだ言い換えは件数だけにする", async () => {
    const store = useGameStore(prepare());
    await store.ingestTurn(
      turnWith({
        ...quiet,
        calling: [
          {
            speaker: "マルタ",
            target: "アラン",
            value: "アラン",
            prior: [{ value: "アランさん", count: 3, first_turn: 5, last_turn: 18 }],
          },
        ],
        candidates: [
          {
            subject: "セシリア",
            predicate: "外見",
            qualifier: "髪",
            prev_value: "金髪を編み込んだ",
            prev_turn: 3,
            value: "編み込んだ金髪",
            reappeared: false,
            hint: "語順",
            folded: true,
          },
        ],
      }),
    );
    const lines = systemLines(store);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toContain("呼び方の揺れ マルタ→アラン「アラン」(これまで アランさん×3)");
    expect(lines[0]).toContain("畳んだ言い換え 1 件");
    expect(lines[0]).not.toContain("編み込んだ金髪");
    expect(store.claimsSeq).toBe(1);
  });

  it("印の無い候補と作者の設定との食い違いは開いて出す", async () => {
    const store = useGameStore(prepare());
    await store.ingestTurn(
      turnWith({
        ...quiet,
        candidates: [
          {
            subject: "セシリア",
            predicate: "外見",
            qualifier: "目",
            prev_value: "碧眼",
            prev_turn: 1,
            value: "黒い瞳",
            reappeared: false,
            hint: null,
            folded: false,
          },
        ],
        authored: [{ subject: "オットー", predicate: "性別", authored_value: "男性", value: "女", hint: null }],
      }),
    );
    const [line] = systemLines(store);
    expect(line).toContain("矛盾の候補 セシリア・外見(目)「碧眼」(T1)→「黒い瞳」");
    expect(line).toContain("作者の設定と違う オットー・性別 作者「男性」/ 語り「女」");
  });

  it("何も無いターンは黙る (台帳タブの取り直しの合図だけ進める)", async () => {
    const store = useGameStore(prepare());
    await store.ingestTurn(turnWith(quiet));
    expect(systemLines(store)).toHaveLength(0);
    expect(store.claimsSeq).toBe(1);
  });

  it("開発者モードでないターン (claims なし) は何もしない", async () => {
    const store = useGameStore(prepare());
    await store.ingestTurn(turnWith(null));
    expect(systemLines(store)).toHaveLength(0);
    expect(store.claimsSeq).toBe(0);
  });

  it("抽出の失敗は未抽出として 1 行出す", async () => {
    const store = useGameStore(prepare());
    await store.ingestTurn(turnWith({ ...quiet, failed: "タイムアウト (60 秒)" }));
    expect(systemLines(store)[0]).toContain("抽出に失敗 (未抽出に数える): タイムアウト (60 秒)");
  });
});

const ledger: ClaimsLedgerView = {
  totals,
  calling: [
    {
      speaker: "マルタ",
      target: "アラン",
      values: [
        { value: "アラン様", count: 12, first_turn: 29, last_turn: 52 },
        { value: "アランさん", count: 3, first_turn: 5, last_turn: 57 },
      ],
    },
  ],
  rows: [
    { id: 7, turn: 24, subject: "マルタ", predicate: "呼び方", qualifier: "アラン", value: "アラン", change: false },
    { id: 2, turn: 5, subject: "マルタ", predicate: "出身", qualifier: "", value: "港町", change: false },
  ],
};

describe("台帳タブ", () => {
  it("件数と呼び方の表を出し、取り下げで表示を差し替える", async () => {
    const after: ClaimsLedgerView = { ...ledger, totals: { ...totals, valid_rows: 1 }, rows: [ledger.rows[1]] };
    const wrapper = mountWith(ClaimsPanel, {}, { claims_view: () => ledger, claims_retract: () => after });
    await flushPromises();

    expect(wrapper.get('[data-test="claims-totals"]').text()).toContain("24");
    expect(wrapper.get('[data-test="claims-calling"]').text()).toContain("アラン様 ×12");
    expect(wrapper.findAll('[data-test="claims-row"]')).toHaveLength(2);

    await wrapper.findAll('[data-test="claims-retract"]')[0].trigger("click");
    await flushPromises();
    const call = ipcCalls.find((c) => c.cmd === "claims_retract");
    expect(call?.args).toEqual({ id: 7 });
    expect(wrapper.findAll('[data-test="claims-row"]')).toHaveLength(1);
  });

  it("隔離 2 割超を知らせる", async () => {
    const alerted = { ...ledger, totals: { ...totals, quarantined: 12, quarantine_alert_turn: 40 } };
    const wrapper = mountWith(ClaimsPanel, {}, { claims_view: () => alerted });
    await flushPromises();
    expect(wrapper.get('[data-test="claims-alert"]').text()).toContain("40");
  });

  it("右ペインの台帳タブは開発者モードのときだけ出る", async () => {
    const wrapper = mountWith(StatePanel, {});
    const game = useGameStore();
    await flushPromises();
    expect(wrapper.find('[data-test="tab-claims"]').exists()).toBe(false);
    game.devMode = true;
    await flushPromises();
    expect(wrapper.find('[data-test="tab-claims"]').exists()).toBe(true);
  });
});
