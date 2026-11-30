<script setup lang="ts">
/**
 * App.vue — Kataribe GM プレイ画面のルート。
 *
 * レイアウト:
 * - カスタム TitleBar (decorations:false。Cog=設定 / List=パッケージ一覧 / ウィンドウ操作)
 * - ヘッダー: 再生するパッケージ選択 + 「新しいゲーム」
 * - 本体: 左=会話ログ / 右=正本の状態パネル / フッター=行動入力
 *
 * 状態の真実は backend (GameState) が握る。ここは command が返す view を描画するだけ。
 * パッケージパスの追加/削除は PackageDialog、その他設定は SettingsDialog に分離。
 */
import { computed, defineAsyncComponent, ref, watch, onMounted, onUnmounted } from "vue";
import { transport } from "./transport";
import { loadAiProfiles, useGameStore } from "./stores/game";
import { t } from "./i18n";
import { shouldShowTour, TOUR_DONE_KEY } from "./tour";
import TitleBar from "./components/TitleBar.vue";
import PackageDialog from "./components/PackageDialog.vue";
import SettingsDialog from "./components/SettingsDialog.vue";
import SaveSlotDialog from "./components/SaveSlotDialog.vue";
import TableDialog from "./components/TableDialog.vue";
import ConfirmDialog from "./components/ConfirmDialog.vue";
import ConversationLog from "./components/ConversationLog.vue";
import StatePanel from "./components/StatePanel.vue";
import ActionInput from "./components/ActionInput.vue";
import TableBar from "./components/TableBar.vue";
import TtsControls from "./components/TtsControls.vue";
import ImageControls from "./components/ImageControls.vue";
import Icon from "./components/Icon.vue";
import { migrateLegacyProfileKeys } from "./profileSecrets";
import type { BudgetReached } from "./types/api";
// 編集モード (spec 28)。CodeEditor (CodeMirror) を静的に握らないため動的 import —
// chunk 境界は EditorPane (設定を開かない・編集しないセッションで CodeMirror を起動時に
// 解析させない、spec 27 Phase C と同じ判断)。
const EditorPane = defineAsyncComponent(() => import("./components/EditorPane.vue"));
// 初回起動のナビゲーション (2026-09-07)。初回にしか読まれないので動的 import (chunk 境界)。
const FirstRunTour = defineAsyncComponent(() => import("./components/FirstRunTour.vue"));
// 挿絵の履歴 (spec 37)。開いたときだけ読む。
const ImageHistoryPage = defineAsyncComponent(() => import("./components/ImageHistoryPage.vue"));

const game = useGameStore();
const showSettings = ref(false);
const showPackages = ref(false);
const showTable = ref(false);
// 初回起動のナビゲーション。判定は tour.ts の shouldShowTour (純関数)。
const showTour = ref(false);
function decideTour() {
  let done = false;
  try {
    done = !!localStorage.getItem(TOUR_DONE_KEY);
  } catch {
    return;
  }
  if (done) return;
  const show = shouldShowTour({
    done,
    profileCount: loadAiProfiles().length,
    packageCount: game.packagePaths.length,
  });
  if (show) {
    // レイアウトが落ち着いてから (対象要素の位置を測るので、フォントサイズ適用後)。
    setTimeout(() => (showTour.value = true), 450);
  } else {
    // 既に使っている人 (更新で初めてこの機構が入った) には出さず、印だけ立てる。
    try {
      localStorage.setItem(TOUR_DONE_KEY, "1");
    } catch {
      /* noop */
    }
  }
}
// transport.onEvent の購読解除 (onMounted で購読・onUnmounted で解除 = 多重購読を防ぐ)。
let unlistenGameEvents: (() => void) | null = null;
// 手動セーブスロットのダイアログ (spec 07 Phase D)。null = 非表示。
const slotDialog = ref<"save" | "load" | null>(null);

// ログ保存/フォルダ操作の一時トースト。store.logToast をこの ref が数秒だけ映して消す。
const toast = ref("");
let toastTimer: ReturnType<typeof setTimeout> | undefined;
watch(
  () => game.logToast,
  (msg) => {
    if (!msg) return;
    toast.value = msg;
    game.logToast = ""; // 消費 (同じメッセージの再表示も拾えるように即クリア)
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast.value = ""), 4000);
  },
);

// 右ペインの幅ドラッグ。パネルは画面右端に接するので 幅 = 画面幅 − ポインタ X。
// pointermove/up を window に張り、capture で外れても追従させる (ドラッグ中の即時反映)。
function startPanelResize(e: PointerEvent) {
  e.preventDefault();
  const onMove = (ev: PointerEvent) => game.setPanelWidth(window.innerWidth - ev.clientX);
  const onUp = () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
  };
  document.body.style.userSelect = "none"; // ドラッグ中のテキスト選択を抑止
  document.body.style.cursor = "col-resize";
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

// 選択中パッケージのオートセーブ (spec 07 Phase C)。在れば「続きから (turn N)」を提示する。
const selectedAutosaveTurn = computed(
  () => game.packages.find((p) => p.path === game.packagePath)?.autosave_turn ?? null,
);

// コンボリストの選択がプレイ中のゲームと食い違うとき、セーブは無効化する。
// (セーブは「今プレイ中のゲーム」に対する操作。選択だけ別へ変えた状態で押すと、
//  保存先=プレイ中のゲーム / ロード一覧=選択中のゲーム で食い違い混乱する。)
const saveMismatch = computed(
  () => game.started && game.packagePath !== game.activePackagePath,
);

// ゲストとして卓に居る間、盤面はホストの正本が唯一の真実 (spec 23 決定 1)。
// ローカルの開始/再開/ロード/パッケージ切替はその真実を黙って踏み潰すので、
// 卓に居る間は締める。セーブも同様 — ゲストの backend は GameSession を持たない。
// 抜ける導線は卓バーの「卓を出る」なので、ここを塞いでも詰まらない。
const guestLocked = computed(() => game.multi.role === "guest");

// コンボリストは「最後に追加(ダウンロード)したものを上」に並べる (ダウンロードしたばかりを
// すぐ選べる方が使いやすい、ユーザーFB)。packagePaths は追加順ゆえ逆順が新しい順。
// reverse は元配列を壊すのでコピーに対して行う。
const packagesNewestFirst = computed(() => [...game.packages].reverse());

// ループ BGM の <audio> 要素。store.bgm (場所の BGM) を src に流し、音量はミュート/音量設定に追従。
// 状態の真実は store が握り、ここは再生デバイスとして従う (CG/SE と分業: SE は one-shot で store が鳴らす)。
const bgmEl = ref<HTMLAudioElement | null>(null);

// BGM を (再)生成する。停止中で src が設定済みなら play() を試みる。
// **autoplay 制約対策**: 起動直後 (new_game の await 跨ぎ) の初回 play は弾かれることがあるので、
// この関数をユーザー操作 (pointerdown/keydown) でも呼び、実 gesture context で確実に解錠する。
function ensureBgmPlaying() {
  const el = bgmEl.value;
  if (!el || !game.bgm || !el.paused) return;
  el.volume = game.audioGain;
  el.play().catch(() => {
    /* まだ gesture が足りない等は次の操作でリトライ */
  });
}

// store.bgm が変わったら src を差し替える (場所変化)。null なら停止。
watch(
  () => game.bgm,
  (url) => {
    const el = bgmEl.value;
    if (!el) return;
    if (url) {
      if (el.src !== url) el.src = url;
      ensureBgmPlaying();
    } else {
      el.pause();
      el.removeAttribute("src");
    }
  },
);
// 音量/ミュート変更を再生中の BGM へ即時反映 (src は触らずループを切らさない)。
watch(
  () => game.audioGain,
  (g) => {
    if (bgmEl.value) bgmEl.value.volume = g;
  },
);

// 起動時: パッケージ一覧の取得 + 保存済みフォントサイズ (表示設定) の適用。
// + ユーザー操作のたびに BGM 再生を試みる (初回 play が autoplay で弾かれても次の操作で復帰する)。
// --- 編集モード (spec 28) の守り 2 つ ---
// ①パッケージ切替: 編集中に選択が替わったら確認して強制 OFF (spec 28 A.7 契機 (c))。
//   キャンセルなら選択を戻す (revert 中の再入は reverting で塞ぐ)。
let revertingPkg = false;
watch(
  () => game.packagePath,
  async (nv, ov) => {
    if (!game.editor.on || nv === game.editor.root || revertingPkg) return;
    const ok = await game.askConfirm(t("editor.switchPkgConfirm"), t("editor.switchPkgOk"));
    if (ok) {
      await game.exitEditor(true); // 確認はいま取った (二重確認にしない)
    } else {
      revertingPkg = true;
      game.packagePath = ov;
      revertingPkg = false;
    }
  },
);
// ②アプリ終了 (spec 28 A.7 契機 (d)): 未保存があれば確認してから閉じる。
onMounted(async () => {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().onCloseRequested(async (event) => {
    if (!game.editorDirty) return;
    event.preventDefault();
    if (await game.askConfirm(t("editor.closeAppConfirm"), t("editor.discardOk"))) {
      await getCurrentWindow().destroy();
    }
  });
});

onMounted(() => {
  game.refreshPackages();
  game.announceRename(); // 改名の一度きりの告知 (旧インストールが在るときだけ)
  game.refreshLlmModel(); // TitleBar のモデル名バッジ + OS ウィンドウタイトル
  game.initTtsBridge(); // spec 36: 読み上げの「合成中」と失敗トースト
  game.checkAppUpdate(); // 配布サイトに新しいアプリがあれば TitleBar に「最新版があります」
  // spec 34: localStorage に残っている登録モデルの鍵を資格情報ストアへ移す (設定を開くまで待たない —
  // 開かないユーザーの settings.json に平文が残り続けるため)。
  void migrateLegacyProfileKeys();
  const px = Number(localStorage.getItem("kataribe.fontScale")) || 18; // 既定 = 標準 18px
  document.documentElement.style.fontSize = `${px}px`;
  decideTour();
  window.addEventListener("pointerdown", ensureBgmPlaying);
  window.addEventListener("keydown", ensureBgmPlaying);
  // backend の push イベント (spec 23 Phase A: transport seam の onEvent 面。
  // ゲスト参加時はホスト frontend が同じ名前で DataChannel から中継してくる)。
  // - synopsis-compacting (spec 10): 圧縮中はローディング文言を切り替え (解除は playTurn の finally)。
  // - epilogue-writing (spec 11): 同じ仕組みで文言切り替え。
  // - synopsis-failed (spec 10): リリースビルドはコンソールが無いのでトーストで可視化。
  // - epilogue-failed (spec 11, failures #98): 同じ理由。結末文だけで幕が下りたとき「生成されて
  //   いない」でなく「失敗した (理由)」が見える。
  unlistenGameEvents = transport.onEvent((name, payload) => {
    if (name === "synopsis-compacting") game.compacting = true;
    else if (name === "epilogue-writing") game.writingEpilogue = true;
    else if (name === "synopsis-failed") {
      game.logToast = t("store.synopsisFailed", { error: String(payload) });
    } else if (name === "epilogue-failed") {
      game.logToast = t("store.epilogueFailed", { error: String(payload) });
    } else if (name === "edit-assist-progress") {
      game.editor.assist.log.push(String(payload)); // spec 29: 1 呼び出し 1 行
    } else if (name === "edit-build-progress") {
      game.editor.build.log.push(String(payload)); // spec 38: ▶ ファイルの切り替わり + 呼び出し 1 行ずつ
    } else if (name === "edit-build-budget") {
      void game.onBuildBudget(payload as BudgetReached); // spec 38「費用の上限」: 答えるまで組み立ては待つ
    } else if (name === "autosave-failed") {
      // failures #98 の棚卸し: オートセーブの失敗は eprintln だけだった。黙ると「進めたつもりの
      // 進行が次回起動で消える」= spec 07 が守るはずのものを静かに失う。
      game.logToast = t("store.autosaveFailed", { error: String(payload) });
    }
  });
});

// 卓が始まったらダイアログを閉じる (ホスト・ゲスト共通)。開いたままだと「始まった」ことが
// 語りに隠れて分からない — 始まった瞬間に見たいのは盤面であって設定画面ではない。
// 以後の運用は入力欄の上の卓バーで足りる。
watch(
  () => game.multi.started,
  (started) => {
    if (started) showTable.value = false;
  },
);

onUnmounted(() => {
  // HMR/破棄で多重購読を残さない (transport.onEvent は購読解除関数を返す)。
  unlistenGameEvents?.();
  unlistenGameEvents = null;
});
</script>

<template>
  <div class="flex flex-col h-screen w-screen overflow-hidden">
    <!-- カスタムタイトルバー (ネイティブ装飾の代替) -->
    <TitleBar
      :title="game.title"
      :model="game.llmModel"
      :update-available="game.updateAvailable"
      :latest-version="game.latestVersion"
      @open-settings="showSettings = true"
      @open-packages="showPackages = true"
      @open-table="showTable = true"
      @open-update="game.openUpdateSite()"
      @save-log="game.saveLog()"
    />

    <!-- ヘッダー: 再生パッケージの選択 + 開始 -->
    <header class="flex items-center gap-3 px-6 py-2.5 border-b border-ash bg-ink">
      <span class="text-parchment/60 text-sm truncate">
        {{ game.title || t("app.selectToStart") }}
      </span>
      <!-- 右端は定位置レイアウト: select は固定幅、ボタンはアイコンの固定スロット
           (続きからが無い時は invisible = 場所を保ったまま消す。隣がズレない)。 -->
      <div class="ml-auto flex items-center gap-2">
        <select
          v-model="game.packagePath"
          :disabled="game.loading || guestLocked"
          :title="guestLocked ? t('app.guestLocked') : ''"
          class="w-[28rem] max-w-[50vw] truncate rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
        >
          <option
            v-for="p in packagesNewestFirst"
            :key="p.path"
            :value="p.path"
            :disabled="!p.playable || !!p.error"
          >
            {{ p.error ? `⚠ ${p.path}` : p.title }}
          </option>
        </select>
        <button
          :disabled="game.loading || guestLocked || selectedAutosaveTurn == null"
          :class="[
            'grid h-8 w-8 place-items-center rounded bg-ember/80 hover:bg-ember text-ink disabled:opacity-40',
            selectedAutosaveTurn == null ? 'invisible' : '',
          ]"
          :title="t('app.resumeTitle', { turn: selectedAutosaveTurn ?? 0 })"
          :aria-label="t('app.resumeAria')"
          @click="game.resumeGame()"
        >
          <Icon name="play" :size="18" />
        </button>
        <!-- セーブ: プレイ中の状態を手動スロットへ (spec 07 Phase D)。プレイ前 or 一覧の選択が
             プレイ中のゲームと食い違うときは無効 (保存先の取り違え防止)。 -->
        <button
          :disabled="game.loading || guestLocked || !game.started || saveMismatch"
          class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment disabled:opacity-40"
          :title="guestLocked ? t('app.guestLocked') : saveMismatch ? t('app.saveSlotsMismatch') : t('app.saveSlots')"
          :aria-label="t('app.saveSlots')"
          @click="slotDialog = 'save'"
        >
          <Icon name="save" :size="18" />
        </button>
        <!-- ロード: 選択中パッケージのスロットから再開 (プレイ中でも前のプレイを置き換える)。 -->
        <button
          :disabled="game.loading || guestLocked"
          class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment disabled:opacity-40"
          :title="guestLocked ? t('app.guestLocked') : t('app.loadSlots')"
          :aria-label="t('app.loadSlots')"
          @click="slotDialog = 'load'"
        >
          <Icon name="load" :size="18" />
        </button>
        <!-- 新しいゲーム: 通常は枠なし (アイコンのみ)、hover で従来の箱が浮かぶ。 -->
        <button
          :disabled="game.loading || guestLocked"
          class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment disabled:opacity-40"
          data-tour="start"
          :title="guestLocked ? t('app.guestLocked') : t('app.newGame')"
          :aria-label="t('app.newGame')"
          @click="game.newGame()"
        >
          <Icon name="new" :size="18" />
        </button>
        <!-- 編集モード (spec 28)。**ゲームの操作列に置く** (2026-08-28 ユーザーFB:
             タイトルバーはアプリ全体の操作の場で、編集はパッケージに対する操作)。
             ON は ember で灯る。卓中・パッケージ未選択は disable + 理由 (backend の
             卓ガードと二層)。 -->
        <button
          :disabled="!game.packagePath || game.multi.role !== 'solo' || game.editorBuildBusy"
          class="grid h-8 w-8 place-items-center rounded hover:bg-ash/60 disabled:opacity-40"
          :class="game.editor.on ? 'text-ember bg-ember/12' : 'text-parchment/60 hover:text-parchment'"
          :title="
            game.multi.role !== 'solo'
              ? t('editor.toggleBlockedTable')
              : game.editorBuildBusy
                ? t('build.busyExit')
              : !game.packagePath
                ? t('editor.toggleBlockedNoPkg')
                : game.editor.on
                  ? t('editor.toggleOff')
                  : t('editor.toggleOn')
          "
          :aria-label="t('editor.toggleAria')"
          @click="game.toggleEditor()"
        >
          <Icon name="code" :size="17" />
        </button>
      </div>
    </header>

    <!-- 挿絵の履歴 (spec 37): タイトルバーの下の本体全体を 1 ページに差し替える。
         表示の差し替えだけで、プレイ状態は捨てない (戻るで元の画面へ)。 -->
    <div v-if="game.imageHistory.open" class="flex flex-1 overflow-hidden">
      <ImageHistoryPage />
    </div>
    <!-- 本体 -->
    <div v-else class="flex flex-1 overflow-hidden">
      <main
        class="flex-1 flex flex-col min-w-0 bg-cover bg-center transition-[background-image] duration-700"
        :style="game.backgroundStyle"
      >
        <!-- 編集モード (spec 28): 会話ペイン + 入力欄の代わりにエディタ。表示の差し替えのみ —
             プレイ状態は破棄せず、OFF で元に戻る (タブ切替と同じ揮発性)。 -->
        <EditorPane v-if="game.editor.on" />
        <template v-else>
        <div
          v-if="!game.started"
          class="flex-1 flex items-center justify-center text-parchment/55 px-6 text-center"
        >
          {{ t("app.emptyHint") }}
        </div>
        <!-- メッセージは背景画像 (暗幕) の上の物語コンテンツ = 背景がある時はテーマに関わらず
             dark 配色で描く (濃色文字が暗幕に埋もれない)。入力欄 (ActionInput) は UI クロームゆえ
             グローバルテーマに従う (ライトでは明るい入力欄)。 -->
        <!-- 会話ペイン。`group` + `relative` は読み上げ操作 (TtsControls) をホバーで
             右下に浮き出させるための土台 — 常設せず、寄せれば届く位置に置く。 -->
        <!-- 会話ペイン = 物語の舞台。**アプリのテーマから独立**した配色を持つ
             (設定 → グラフィック)。背景画像が無いときだけ自前の地色を敷く —
             敷くと画像が隠れるので、画像のある盤面では暗幕つきの main が地になる。 -->
        <div
          v-else
          class="relative flex-1 flex flex-col min-h-0 group"
          :class="game.background ? '' : 'bg-ink'"
          :data-theme="game.paneThemeAttr"
        >
          <!-- 第三の画像層 (spec 24): 背景/CG (main の暗幕つき背景) の上・文字の下。
               contain で全体を見せ、層自体に暗幕を掛けて白文字とのコントラストを保つ
               (main の暗幕は背景にしか掛からない)。pointer-events は持たない。 -->
          <div
            v-if="game.generatedImage && game.showGeneratedImage"
            class="absolute inset-0 z-0 pointer-events-none flex items-center justify-center"
            style="background-color: rgba(0, 0, 0, 0.35)"
          >
            <img
              :src="game.generatedImage.dataUrl"
              :title="game.generatedImage.prompt"
              alt=""
              class="max-w-full max-h-full object-contain"
              :style="{ opacity: game.imageGen.opacity }"
            />
          </div>
          <!-- 文字トグル (spec 24): invisible はレイアウトを保つが pointer-events は残すので、
               透明なログがクリックを奪わないよう pointer-events-none を添える。
               `relative z-10` は第三層より上に描くため — absolute な層は DOM 順が先でも
               非 positioned な兄弟の**上**に描かれる (実機で文字が挿絵の下に沈んだ)。 -->
          <ConversationLog :class="['relative z-10', game.showText ? '' : 'invisible pointer-events-none']" />
          <!-- 設定サウンドタブで読み上げ機能を有効にしたときだけ出す (imageGen と同型)。 -->
          <TtsControls v-if="game.ttsFeature" />
          <!-- 挿絵の操作 (spec 24): 設定で画像生成を有効にした人にだけ出す。 -->
          <ImageControls v-if="game.imageGen.enabled" />
        </div>
        <!-- 卓の入力窓の現況 (提出数・待ち・締切)。卓ダイアログはモーダルなので、
             ここに常設しないと「提出する」と「締める」が同時に見えない。 -->
        <TableBar />
        <ActionInput />
        </template>
      </main>

      <!-- 右ペインの幅可変ツマミ。ドラッグで StatePanel の幅を変える (localStorage 永続)。
           パネルは常に画面右端に接するので 幅 = 画面幅 − ポインタ X。 -->
      <div
        class="panel-resizer shrink-0"
        role="separator"
        aria-orientation="vertical"
        :aria-label="t('app.resizePanel')"
        :title="t('app.resizePanel')"
        @pointerdown="startPanelResize"
        @dblclick="game.setPanelWidth(256)"
      ></div>

      <StatePanel />
    </div>

    <!-- ループ BGM (不可視の再生デバイス。src は store.bgm に追従)。 -->
    <audio ref="bgmEl" loop class="hidden" />

    <!-- ダイアログ (TitleBar のボタンから開く) -->
    <PackageDialog v-if="showPackages" @close="showPackages = false" />
    <TableDialog v-if="showTable" @close="showTable = false" />
    <SettingsDialog
      v-if="showSettings"
      @close="showSettings = false"
      @open-tour="
        showSettings = false;
        showTour = true;
      "
    />
    <!-- 初回起動のナビゲーション (設定 → ヘルプ からもう一度見られる) -->
    <FirstRunTour v-if="showTour" @close="showTour = false" />
    <!-- 手動セーブスロット (ヘッダーのセーブ/ロードボタンから開く。spec 07 Phase D) -->
    <SaveSlotDialog v-if="slotDialog" :mode="slotDialog" @close="slotDialog = null" />
    <!-- 自前の確認ダイアログ (window.confirm 置き換え。store.askConfirm が開く) -->
    <ConfirmDialog />

    <!-- ログ保存などの一時トースト (右下に数秒) -->
    <transition name="toast">
      <div
        v-if="toast"
        class="fixed bottom-4 right-4 z-[60] max-w-[32rem] rounded-lg border border-ash bg-ink/95 px-4 py-2 text-sm text-parchment shadow-2xl"
      >
        {{ toast }}
      </div>
    </transition>
  </div>
</template>

<style scoped>
.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.25s ease, transform 0.25s ease;
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(8px);
}

/* 右ペインの幅可変ツマミ。細い当たり判定 + hover/ドラッグでハイライト。ダブルクリックで既定幅に戻る。 */
.panel-resizer {
  width: 6px;
  cursor: col-resize;
  background: transparent;
  transition: background-color 0.15s ease;
  touch-action: none; /* pointer ドラッグを妨げない (スクロールに奪われない) */
}
.panel-resizer:hover,
.panel-resizer:active {
  background: rgb(var(--ember) / 0.7);
}
</style>
