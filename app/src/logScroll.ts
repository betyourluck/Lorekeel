/**
 * 会話ログの「末尾が見えているか」(2026-11-17、ユーザー要望「最新までスクロールする FAB。
 * 一番下までいくと消える」)。写経元は Fuseforks の `lib/chatScroll.ts`。
 *
 * 読むのは**同じ要素のスクロール量だけ** (`scrollHeight` / `scrollTop` / `clientHeight`)。要素の
 * 画面上の座標は測らない — 3 つは同じ要素の同じ座標系で閉じているので、文字サイズの設定や
 * 表示倍率が変わっても差の意味が変わらない。
 *
 * 実寸を読むのは部品の側 (`ConversationLog.vue`) で、ここは読んだ数値から先だけを持つ
 * (spec 31 の規律 = 実寸を読む部品は、実寸から先を純関数へ出して unit で固定する)。
 */

/**
 * 末尾からこの距離 (CSS px) 未満なら「末尾を見ている」とする。
 *
 * Fuseforks は 80 だが、あちらは新しい行への追従と同じ判定を共有するための幅。Lorekeel の会話ログは
 * 追従しない (語りはターンごとに丸ごと届くので、末尾へ送ると書き出しが画面の外へ出る) ので、
 * 吸収したいのは 2 つだけ — 表示倍率で `scrollTop` が端数になり厳密な 0 に届かないことと、
 * ログの下の余白 (`py-5` = 20px)。広く取ると、まだ読んでいない行が下に残っているのにボタンが消える。
 */
export const NEAR_BOTTOM_PX = 24;

/** スクロールの量だけを持つ形。テストで要素を作らずに渡せるよう、要素の型に縛らない。 */
export interface ScrollMetrics {
  scrollHeight: number;
  scrollTop: number;
  clientHeight: number;
}

export function isNearBottom(m: ScrollMetrics): boolean {
  return m.scrollHeight - m.scrollTop - m.clientHeight < NEAR_BOTTOM_PX;
}

/**
 * 部品が外れる直前の読み位置 (2026-12-16、ユーザー報告「編集モードや画像モードから戻るたびに
 * メッセージが先頭に戻って、どこを読んでいたか見失う」)。
 *
 * 会話ログ (`ConversationLog.vue`) は App.vue の `v-if` / `v-else` で編集モード (spec 28) と
 * 挿絵の履歴ページ (spec 37) に差し替えられる。差し替えは部品の破棄で、戻ると流れる要素が新しく
 * 作られて `scrollTop` は 0 から始まる。ゆえに位置は部品の外に覚える。
 *
 * **末尾を見ていた人は位置でなく「末尾」を覚える**。離れている間に中身の高さが変わっても
 * (本文の文字サイズ・右ペインの幅)、戻ったら最新が見えているのが自然で、最新へ飛ぶボタンが
 * 不意に出ることもない。
 */
export interface SavedLogScroll {
  top: number;
  atBottom: boolean;
}

/** 戻ったときに当てる `scrollTop`。末尾を見ていたなら今の中身の末尾。 */
export function restoredScrollTop(
  saved: SavedLogScroll,
  m: Pick<ScrollMetrics, "scrollHeight" | "clientHeight">,
): number {
  return saved.atBottom ? Math.max(0, m.scrollHeight - m.clientHeight) : saved.top;
}

/**
 * 覚えた位置の置き場。**鍵はログの配列そのもの** — 新規・ロードは store がログを新しい配列に
 * 差し替える (`this.log = [...]`) ので、別の盤面の位置を持ち越さない (古い鍵は WeakMap ごと消える)。
 * 行の追加は同じ配列への push なので、同じ盤面の間は鍵が変わらない。
 * 呼ぶ側は reactive の proxy でなく `toRaw` した配列を渡す。
 */
const saved = new WeakMap<object, SavedLogScroll>();

export function rememberLogScroll(log: object, position: SavedLogScroll): void {
  saved.set(log, position);
}

export function recallLogScroll(log: object): SavedLogScroll | undefined {
  return saved.get(log);
}
