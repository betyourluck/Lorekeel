/**
 * spec 41: 想起された伏線のうち、プレイヤーに読ませる場面 (memoria の `mode: scene`) は会話ログで
 * ビートと同じく**展開して**出し、GM にだけ渡す背景 (`mode: hint`) は従来どおり ◈ に畳む。
 *
 * 旧形は伏線をすべて `recalled` に入れて ◈ に畳んでいたので、作者が読ませたい「裏側のエピソード」も
 * クリックしないと読めず、GM には同じ本文を「織り込め」と渡していた (E-2 の語り直しの機序)。
 *
 * Red の確かめ方: ConversationLog.vue の `entry.scenes` の `<p v-for>` を消すと、
 * 「場面はクリックせずに読める」で落ちる。
 */
import { flushPromises } from "@vue/test-utils";
import { describe, expect, it } from "vitest";

import { beatLogEntry, useGameStore } from "../stores/game";
import { mountWith } from "../test/mount";
import type { BeatView } from "../types/api";
import ConversationLog from "./ConversationLog.vue";

function beat(over: Partial<BeatView>): BeatView {
  return {
    narration: "",
    scenes: [],
    recalled: [],
    image: null,
    image_mode: null,
    image_hold: null,
    sound: null,
    ...over,
  };
}

describe("想起された場面と背景 (spec 41)", () => {
  it("場面はクリックせずに読め、背景は ◈ を押すまで畳まれている", async () => {
    const wrapper = mountWith(ConversationLog, {});
    const game = useGameStore();
    const entry = beatLogEntry(
      beat({ narration: "るか「…」", scenes: ["——昔から、そうだった。\n今日、ありがと"], recalled: ["駅長は環状線だと言った。"] }),
    );
    expect(entry).not.toBeNull();
    game.log = [entry!];
    await flushPromises();

    expect(wrapper.text()).toContain("✦ るか「…」");
    const scene = wrapper.get("p.beat-scene");
    expect(scene.text()).toContain("——昔から、そうだった。");
    expect(scene.text()).toContain("今日、ありがと");
    expect(wrapper.text()).not.toContain("駅長は環状線だと言った。");

    await wrapper.get("button[aria-expanded]").trigger("click");
    expect(wrapper.text()).toContain("駅長は環状線だと言った。");
  });

  it("spec 41 より前のログ (scenes の欄が無い) もそのまま描ける", async () => {
    const wrapper = mountWith(ConversationLog, {});
    const game = useGameStore();
    game.log = [{ kind: "beat", narration: "石壁が崩れた。", recalled: [], expanded: false }];
    await flushPromises();
    expect(wrapper.text()).toContain("✦ 石壁が崩れた。");
    expect(wrapper.find("p.beat-scene").exists()).toBe(false);
  });

  it("本文も場面も背景も無い発火はログに出さない (裸の ✦ を防ぐ)", () => {
    expect(beatLogEntry(beat({}))).toBeNull();
    expect(beatLogEntry(beat({ scenes: ["場面だけ"] }))).toMatchObject({ kind: "beat", scenes: ["場面だけ"] });
    // 古いホストの view (scenes 欄が無い) でも落ちない。
    const legacy = { ...beat({ recalled: ["背景"] }) } as Partial<BeatView>;
    delete legacy.scenes;
    expect(beatLogEntry(legacy as BeatView)).toMatchObject({ scenes: [], recalled: ["背景"] });
  });
});
