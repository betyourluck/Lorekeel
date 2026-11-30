/**
 * パッケージ一覧の配布サイトタブ「ブラウザで開く」(2026-11-01)。入力欄に今ある URL を
 * `open_external_url` へ渡す (「接続」しなくても開ける)。空なら既定の書庫へ倒す。
 *
 * Red の確かめ方: ボタンを外すと 1 本目が落ちる / `openSiteHome` が引数を見ず `siteUrl` を
 * 開くと 1 本目 (未接続の URL) が落ちる。
 *
 * ローカルタブの削除 (2026-12-01 ユーザー報告「確認ダイアログでキャンセルを押してもリストが
 * 消える」)。セーブのあるパッケージの確認は「セーブも削除 / 一覧から外すだけ / キャンセル」の
 * 三択で、キャンセルは何もしない。旧形は二択で、キャンセルが「セーブは残して一覧から外す」の
 * 意味を担っていたので中止の経路が無かった。
 *
 * Red の確かめ方: 修正前のコード (キャンセル後も一覧から外す) で 1 本目が落ちる。
 */
import { flushPromises } from "@vue/test-utils";
import { describe, expect, it } from "vitest";

import { DEFAULT_SITE_URL, useGameStore, type PackageEntry } from "../stores/game";
import { ipcCalls, mountWith } from "../test/mount";
import ConfirmDialog from "./ConfirmDialog.vue";
import PackageDialog from "./PackageDialog.vue";

const EMPTY_LIST = { items: [], total: 0, page: 1, per_page: 20 };

async function openSiteTab() {
  const w = mountWith(PackageDialog, {}, {
    list_packages: () => [],
    fetch_site_packages: () => EMPTY_LIST,
    open_external_url: () => null,
    check_package_updates: () => [],
  });
  await flushPromises();
  const tabBtn = w.findAll("button").find((b) => b.attributes("class")?.includes("rounded") && b.text().match(/配布サイト|Site|Archive/));
  expect(tabBtn, "配布サイトのタブボタン").toBeTruthy();
  await tabBtn!.trigger("click");
  await flushPromises();
  return w;
}

describe("パッケージ一覧 — 配布サイトをブラウザで開く", () => {
  it("入力欄の URL を (接続していなくても) 既定ブラウザで開く", async () => {
    const w = await openSiteTab();
    const input = w.find('input[placeholder="https://lorekeel.outcasts.jp"]');
    await input.setValue("  https://example.test/archive  ");
    await w.find('[data-testid="site-open-browser"]').trigger("click");
    await flushPromises();
    const call = ipcCalls.find((c) => c.cmd === "open_external_url");
    expect(call?.args).toEqual({ url: "https://example.test/archive" });
  });

  it("入力欄が空なら既定の書庫を開く", async () => {
    const w = await openSiteTab();
    await w.find('input[placeholder="https://lorekeel.outcasts.jp"]').setValue("");
    await w.find('[data-testid="site-open-browser"]').trigger("click");
    await flushPromises();
    const call = ipcCalls.find((c) => c.cmd === "open_external_url");
    expect(call?.args).toEqual({ url: DEFAULT_SITE_URL });
  });
});

function entry(path: string, saves: { turn?: number; slots?: boolean } = {}): PackageEntry {
  return {
    path,
    title: path.split("/").pop() ?? path,
    description: "",
    playable: true,
    error: null,
    autosave_turn: saves.turn ?? null,
    has_slots: saves.slots ?? false,
    source_site: null,
    source_id: null,
  };
}

/** a = オートセーブあり / b = セーブなし の 2 本を一覧に出す。 */
async function openLocalWithSaves() {
  localStorage.setItem("kataribe.packagePaths", JSON.stringify(["D:/pkgs/a", "D:/pkgs/b"]));
  const known: Record<string, PackageEntry> = {
    "D:/pkgs/a": entry("D:/pkgs/a", { turn: 12, slots: true }),
    "D:/pkgs/b": entry("D:/pkgs/b"),
  };
  const deleted: string[] = [];
  const w = mountWith(PackageDialog, {}, {
    list_packages: (args) => ((args?.paths as string[]) ?? []).map((p) => known[p]),
    check_package_updates: () => [],
    delete_autosave: (args) => {
      deleted.push(String(args?.packagePath));
      return null;
    },
  });
  const game = useGameStore();
  await game.refreshPackages();
  await flushPromises();
  return { w, game, deleted };
}

const rows = (w: Awaited<ReturnType<typeof openLocalWithSaves>>["w"]) =>
  w.findAll('[data-testid="package-remove"]');

describe("パッケージ一覧 — 削除の確認", () => {
  it("キャンセルなら一覧から外さず、セーブも消さない", async () => {
    const { w, game, deleted } = await openLocalWithSaves();
    expect(rows(w)).toHaveLength(2);
    const p = rows(w)[0].trigger("click");
    await flushPromises();
    expect(game.confirmDialog).not.toBeNull();
    game.resolveConfirm(false);
    await p;
    await flushPromises();
    expect(rows(w)).toHaveLength(2);
    expect(game.packagePaths).toEqual(["D:/pkgs/a", "D:/pkgs/b"]);
    expect(JSON.parse(localStorage.getItem("kataribe.packagePaths")!)).toEqual(["D:/pkgs/a", "D:/pkgs/b"]);
    expect(deleted).toEqual([]);
  });

  it("「一覧から外すだけ」ならセーブは残して外す", async () => {
    const { w, game, deleted } = await openLocalWithSaves();
    const p = rows(w)[0].trigger("click");
    await flushPromises();
    game.resolveConfirm("alt");
    await p;
    await flushPromises();
    expect(game.packagePaths).toEqual(["D:/pkgs/b"]);
    expect(rows(w)).toHaveLength(1);
    expect(deleted).toEqual([]);
  });

  it("「セーブも削除」ならセーブを消して外す", async () => {
    const { w, game, deleted } = await openLocalWithSaves();
    const p = rows(w)[0].trigger("click");
    await flushPromises();
    game.resolveConfirm(true);
    await p;
    await flushPromises();
    expect(game.packagePaths).toEqual(["D:/pkgs/b"]);
    expect(rows(w)).toHaveLength(1);
    expect(deleted).toEqual(["D:/pkgs/a"]);
  });

  it("確認ダイアログの 3 つ目のボタンが \"alt\" を返し、二択の確認には出ない", async () => {
    const w = mountWith(ConfirmDialog, {}, {});
    const game = useGameStore();
    const two = game.askConfirm("二択");
    await flushPromises();
    expect(w.find('[data-testid="confirm-alt"]').exists()).toBe(false);
    game.resolveConfirm(false);
    expect(await two).toBe(false);

    const three = game.askChoice("三択", "セーブも削除", "一覧から外すだけ");
    await flushPromises();
    const alt = w.find('[data-testid="confirm-alt"]');
    expect(alt.text()).toBe("一覧から外すだけ");
    await alt.trigger("click");
    expect(await three).toBe("alt");
    expect(game.confirmDialog).toBeNull();
  });

  it("断ることに意味がある確認はキャンセルの文言を書ける (費用の上限の「止める」、spec 38)", async () => {
    const w = mountWith(ConfirmDialog, {}, {});
    const game = useGameStore();
    game.confirmDialog = { message: "上限です", confirmLabel: "続ける", cancelLabel: "止める" };
    await flushPromises();
    expect(w.findAll("button").map((b) => b.text())).toEqual(["止める", "続ける"]);
    game.confirmDialog = { message: "既定", confirmLabel: "OK" };
    await flushPromises();
    expect(w.findAll("button").map((b) => b.text())).toEqual(["キャンセル", "OK"]);
  });

  it("セーブの無いパッケージは確認なしで外す (従来どおり)", async () => {
    const { w, game, deleted } = await openLocalWithSaves();
    await rows(w)[1].trigger("click");
    await flushPromises();
    expect(game.confirmDialog).toBeNull();
    expect(game.packagePaths).toEqual(["D:/pkgs/a"]);
    expect(deleted).toEqual([]);
  });
});
