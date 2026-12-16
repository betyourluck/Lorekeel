/**
 * 会話ログの保存 (`formatLog`) で、ビートの本文・想起された場面 (spec 41 の `mode: scene`)・伏線の
 * **全行**に印を付ける。
 *
 * 2026-12-16 の実物のログ (ui_and_ruka、100 ターン) で、場面は 1 行目にだけ `  │ ` が付き、2 行目以降と
 * 空行の後ろは印の無い地の文として書き出されていた。保存したログを読む人にも、測定の道具
 * (`measure/spec42_phase0/corpus.py`、空行区切りのまとまりで読み `✦` / 字下げの行を外す) にも、
 * 作者の 1,200 字の場面が GM の語りと見分けられなかった (道具は T3 で作者の文から 4 件を即興として抽出した)。
 *
 * 処方: 場面と伏線は各行に `  │ ` / `  ┊ ` を付け、本文中の空行も印つきの行にする (= エントリの途中で
 * 空行にならず、1 エントリ 1 まとまりを保つ)。ビートの本文の 2 行目以降は字下げする。
 *
 * Red の確かめ方: stores/game.ts の formatLog の beat の分岐を、各本文を 1 行として push する旧形に戻すと落ちる。
 * store は `transport.ts` を import 時に読むので IPC の偽装が要る = mount project に置く。
 */
import { describe, expect, it } from "vitest";

import { prepare } from "../test/mount";
import { useGameStore } from "./game";

describe("会話ログの保存でビートの全行に印を付ける", () => {
  it("場面・伏線・ビートの本文が複数行でも、印の無い行も空行も出ない", () => {
    prepare();
    const game = useGameStore();
    game.log = [
      { kind: "player", text: "帰る" },
      { kind: "narration", text: "ゆうじはアパートへ戻った。" },
      {
        kind: "beat",
        narration: "昨日から、るかが居候していた。\nそしてるかは僕の秘密を知ってしまった。",
        scenes: ["昨日の昼下がりの出来事――\n\nういと同棲している僕は、リストラされた。\n朝、ういと家を出る。"],
        recalled: ["るかは星が好き。\n\n祖母に早見表をもらった。"],
      },
      { kind: "narration", text: "るか「おかえり」" },
    ];

    const blocks = game.formatLog().split(/\n[ \t]*\n/).map((b) => b.trim()).filter(Boolean);
    expect(blocks).toHaveLength(4);
    const beat = blocks[2].split("\n");
    expect(beat).toEqual([
      "✦ 昨日から、るかが居候していた。",
      "  そしてるかは僕の秘密を知ってしまった。",
      "  │ 昨日の昼下がりの出来事――",
      "  │",
      "  │ ういと同棲している僕は、リストラされた。",
      "  │ 朝、ういと家を出る。",
      "  ┊ るかは星が好き。",
      "  ┊",
      "  ┊ 祖母に早見表をもらった。",
    ]);
    expect(blocks[3]).toBe("るか「おかえり」");
  });
});
