/**
 * 編集モード・挿絵の履歴ページから戻ったときの読み位置 (2026-12-16、ユーザー報告「戻るたびに
 * メッセージが先頭に戻って、どこを読んでいたか見失う」)。
 *
 * 会話ログは App.vue の `v-if` / `v-else` で差し替えられる = 部品ごと破棄され、戻ると流れる要素が
 * 新しく作られて `scrollTop` が 0 から始まっていた。ここでは App.vue と同じ形 (編集モード・履歴
 * ページのどちらかが開いている間は会話ログを描かない) の小さな親を立て、行って戻る。
 *
 * happy-dom はレイアウトを持たないので、中身と窓の高さは `Element.prototype` の getter を差し替えて
 * 与える (`scrollHeight` は Element・`clientHeight` は HTMLElement に生えている。戻ったときの要素はテストの外で作られるので、要素ごとに与える `setMetrics` では間に合わない)。
 * **与えた数値は実機の数値ではない** — 戻した直後の中身の高さが外れる前と同じになっているか
 * (再生成した直後に描き終わっているか) は dev の実機で確かめる (spec 31 の届く範囲「半分」・failures #125)。
 *
 * Red の確かめ方 (2026-12-16 に確認):
 * - onBeforeUnmount の `rememberLogScroll(...)` を外す → 1 本目 (途中) と 2 本目 (末尾) が落ちる (先頭に戻る)。
 * - `restoredScrollTop` の末尾の扱いを `saved.top` だけにする → 2 本目 (戻る間に中身が伸びた) が落ちる。
 * - 鍵を `toRaw(game.log)` でなく store (盤面が替わっても同じもの) にする → 3 本目 (新規・ロードの後は先頭から) が落ちる。
 */
import { flushPromises, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h } from "vue";

import { useGameStore } from "../stores/game";
import { mountWith } from "../test/mount";
import ConversationLog from "./ConversationLog.vue";

const SCROLLER = '[data-testid="log-scroller"]';
const FAB = '[data-testid="jump-latest"]';

/** App.vue の本体と同じ差し替え: 履歴ページか編集モードの間は会話ログを描かない。 */
const Host = defineComponent({
  setup() {
    const game = useGameStore();
    return () =>
      game.imageHistory.open || game.editor.on ? h("div", { "data-testid": "other-mode" }) : h(ConversationLog);
  },
});

let contentHeight = 2000;
beforeEach(() => {
  contentHeight = 2000;
  // 会話ログの流れる要素にだけ高さを与える (他の要素は happy-dom の既定 0 のまま)。
  vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) {
    return this.getAttribute("data-testid") === "log-scroller" ? contentHeight : 0;
  });
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function (this: Element) {
    return this.getAttribute("data-testid") === "log-scroller" ? 600 : 0;
  });
});
afterEach(() => {
  vi.restoreAllMocks();
});

async function settle(): Promise<void> {
  await flushPromises();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await flushPromises();
}

async function mountHost(): Promise<VueWrapper> {
  const wrapper = mountWith(Host, {}, {});
  // store の開始と同じく配列ごと差し替える (mountWith が pinia を作り直すので mount の後に読む)。
  useGameStore().log = [{ kind: "narration", text: "霧が晴れる。" }];
  await settle();
  return wrapper;
}

async function scrollTo(wrapper: VueWrapper, top: number): Promise<void> {
  const scroller = wrapper.get(SCROLLER);
  (scroller.element as HTMLElement).scrollTop = top;
  await scroller.trigger("scroll");
}

const scrollTopOf = (wrapper: VueWrapper): number => (wrapper.get(SCROLLER).element as HTMLElement).scrollTop;

describe("別の画面から戻ったときの会話ログの読み位置", () => {
  it("途中を読んでいたら、編集モードから戻っても同じ位置にいる (先頭に戻らない)", async () => {
    const wrapper = await mountHost();
    const game = useGameStore();
    await scrollTo(wrapper, 500);

    game.editor.on = true;
    await settle();
    expect(wrapper.find(SCROLLER).exists()).toBe(false); // 部品ごと外れている (差し替えの前提)
    game.editor.on = false;
    await settle();

    expect(scrollTopOf(wrapper)).toBe(500);
    expect(wrapper.find(FAB).exists()).toBe(true); // 末尾ではないので、最新へ飛ぶボタンも元どおり出る
  });

  it("末尾を読んでいたら、挿絵の履歴から戻っても末尾にいる — 離れている間に中身が伸びても", async () => {
    const wrapper = await mountHost();
    const game = useGameStore();
    await scrollTo(wrapper, 1400); // 2000 - 600 = 末尾
    expect(wrapper.find(FAB).exists()).toBe(false);

    game.imageHistory.open = true;
    await settle();
    contentHeight = 2400; // 例: 離れている間に本文の文字サイズを上げた
    game.imageHistory.open = false;
    await settle();

    expect(scrollTopOf(wrapper)).toBe(1800); // 2400 - 600 = 今の中身の末尾
    expect(wrapper.find(FAB).exists()).toBe(false);
  });

  it("新規・ロードでログが差し替わった後は、前の盤面の位置を持ち越さず先頭から", async () => {
    const wrapper = await mountHost();
    const game = useGameStore();
    await scrollTo(wrapper, 500);

    game.editor.on = true;
    await settle();
    game.log = [{ kind: "opening", text: "別の物語の幕開け。" }]; // store の開始・ロードと同じ差し替え
    game.editor.on = false;
    await settle();

    expect(scrollTopOf(wrapper)).toBe(0);
  });
});
