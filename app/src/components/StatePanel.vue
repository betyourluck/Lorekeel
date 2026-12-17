<script setup lang="ts">
import { ref, computed, watch, onMounted, onBeforeUnmount, defineAsyncComponent, nextTick } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useGameStore } from "../stores/game";
import { t } from "../i18n";
import Icon from "./Icon.vue";
import MapPanel from "./MapPanel.vue";
import FactsPanel from "./FactsPanel.vue";
import ClaimsPanel from "./ClaimsPanel.vue";

const game = useGameStore();

// 右ペインは縦タブ 4 枚 (progress=進行: ターン/現在地/目標/所持品/フラグ/この場 ・ map=マップ: 現在地と、
// そこから行ける場所のリスト、spec 15 rev2 ・ synopsis=あらすじ: 圧縮済み章 + 最近の出来事、spec 10 ・
// facts=既成事実、spec 20)。既成事実は末尾 (ユーザーFB 2026-07-21)。
// **2026-09-23 に「進行」と「状態」を 1 枚へ戻した** (ユーザーFB「プレイ中に進行と状態をガチャガチャ
// 切り替える必要があり煩わしい」)。2026-07-02 に全体スクロールを避けて 2 枚に割ったが、見たい情報が
// 両方にまたがっていた。スクロールの問題は、目標をページ送りに・フラグを畳めるように・この場にいるを
// 下に固定、で 1 枚の中で解く。
// claims=即興の設定の台帳 (spec 42、開発者モードだけ)。
const TABS = ["progress", "map", "synopsis", "facts", "claims", "files"] as const;
type Tab = (typeof TABS)[number];
const activeTab = ref<Tab>("progress");

// 目標は 3 件ずつのページ送り (● がページ数ぶん並ぶ)。件数が減ったら範囲に収め、
// 到達した目標があればそのページへ寄せる (到達の ✓ を見逃させない)。
const GOALS_PER_PAGE = 3;
const goalPage = ref(0);
const goalPageCount = computed(() =>
  Math.max(1, Math.ceil((game.state?.goals.length ?? 0) / GOALS_PER_PAGE)),
);
const pagedGoals = computed(() =>
  (game.state?.goals ?? []).slice(goalPage.value * GOALS_PER_PAGE, (goalPage.value + 1) * GOALS_PER_PAGE),
);
watch(goalPageCount, (n) => {
  if (goalPage.value >= n) goalPage.value = n - 1;
});
watch(
  () => game.state?.reached_goal,
  (id) => {
    const i = id ? (game.state?.goals ?? []).findIndex((g) => g.id === id) : -1;
    if (i >= 0) goalPage.value = Math.floor(i / GOALS_PER_PAGE);
  },
);

// フラグは畳める。開閉は**ビューアごとの好み**なので localStorage (設定ミラーの kataribe.* の射程)。
// 読み書きできない環境でも既定 (開いている) で動くよう try で包む。
const FLAGS_COLLAPSED_KEY = "kataribe.flagsCollapsed";
function readFlagsCollapsed(): boolean {
  try {
    return localStorage.getItem(FLAGS_COLLAPSED_KEY) === "1";
  } catch {
    return false;
  }
}
const flagsCollapsed = ref(readFlagsCollapsed());
function toggleFlags() {
  flagsCollapsed.value = !flagsCollapsed.value;
  try {
    localStorage.setItem(FLAGS_COLLAPSED_KEY, flagsCollapsed.value ? "1" : "0");
  } catch {
    /* 保存できなくても開閉はこのセッションで効く */
  }
}

// facts_policy=locked の盤面では既成事実は GM 専用の内部記憶 — タブごと出さない (spec 20 Phase E)。
// 表示中に locked へ変わる (campaign 遷移) 場合に備え、選択中なら進行タブへ逃がす。
const factsVisible = computed(() => game.factsPolicy !== "locked");
watch(factsVisible, (v) => {
  if (!v && activeTab.value === "facts") activeTab.value = "progress";
});

// 台帳 (spec 42 Phase A) は開発者モードの観測なので、開発者モードのときだけ出す。
const claimsVisible = computed(() => game.devMode);
watch(claimsVisible, (v) => {
  if (!v && activeTab.value === "claims") activeTab.value = "progress";
});

// 編集モード (spec 28): ファイルタブは編集モード中だけ。ON で自動的に開き、OFF で
// **入る直前にいたタブへ戻す** (progress 固定に飛ばさない — 査読反映)。
const filesVisible = computed(() => game.editor.on);
let tabBeforeEdit: Tab = "progress";
watch(filesVisible, (v) => {
  if (v) {
    tabBeforeEdit = activeTab.value;
    activeTab.value = "files";
  } else if (activeTab.value === "files") {
    activeTab.value = tabBeforeEdit === "facts" && !factsVisible.value ? "progress" : tabBeforeEdit;
  }
});

// ファイル一覧は**固定カテゴリ順** (2026-08-27 ユーザーFB: + は各カテゴリのグループ内へ)。
// ファイルが 0 でも作成できるカテゴリはグループごと出す (フォルダ不在でも始められる)。
const CATEGORY_ORDER = ["package", "campaign", "scenario", "character", "memoria"] as const;
const editorGroups = computed(() =>
  CATEGORY_ORDER.map((category) => ({
    category: category as string,
    files: game.editor.files.filter((f) => f.category === category),
    // package は作成不可 (常に在る土台)。campaign は固定名 1 枚なので不在時だけ。
    creatable: category !== "package" && (category !== "campaign" || !game.editor.files.some((f) => f.category === "campaign")),
  })).filter((g) => g.files.length > 0 || g.creatable),
);

// --- メディア (spec 28 追補、2026-08-28) ---
// 参照専用の一覧 + ドラッグ投入 + 画像のクロップ。アセット ID = ファイル名そのもの。
const CropDialog = defineAsyncComponent(() => import("./CropDialog.vue"));
const cropping = ref<{ src: string; relPath: string } | null>(null);
const dropping = ref(false);

const mediaGroups = computed(() =>
  (["image", "audio"] as const)
    .map((category) => ({
      category: category as string,
      files: game.editor.media.filter((f) => f.category === category),
    }))
    .filter((g) => g.files.length > 0),
);

/** サムネイル/クロップ用の URL。**mediaRev を付ける** — クロップは名前を保ったまま
 *  中身を替えるので、付けないと WebView のキャッシュが古い絵を出す (failures #86 と同型)。 */
function mediaUrl(relPath: string): string {
  const sep = game.editor.absRoot.includes("\\") ? "\\" : "/";
  const abs = `${game.editor.absRoot}${sep}${relPath.split("/").join(sep)}`;
  return `${convertFileSrc(abs)}?v=${game.editor.mediaRev}`;
}

// クリックは**プレビュー** (2026-08-28 ユーザーFB「コピーは意味がない・プレビューが嬉しい」)。
// ID をコピーする経路は撤去した — 補完 (Phase C) が YAML を書く手元で ID を出すので、
// 一覧からコピーして貼る手順は二重だった。一覧の仕事は「どんな絵か・どんな音か」を見せること。
const preview = ref<string | null>(null); // 拡大表示中の画像 (asset:// URL)
const playingAudio = ref<string | null>(null); // 再生中の音声 (relPath)
let audio: HTMLAudioElement | null = null;

/** 音声のプレビュー: クリックで再生、もう一度で停止。別の行を押したら前を止める。
 *  **サウンド設定 (音量/ミュート) は通さない** — 作者が中身を確かめる操作で、
 *  ミュート中に無反応だと「壊れている」と読める (プレイの SE とは役割が違う)。 */
function toggleAudio(relPath: string) {
  if (audio) {
    audio.pause();
    audio = null;
  }
  if (playingAudio.value === relPath) {
    playingAudio.value = null;
    return;
  }
  audio = new Audio(mediaUrl(relPath));
  audio.onended = () => {
    playingAudio.value = null;
    audio = null;
  };
  playingAudio.value = relPath;
  void audio.play().catch((e) => {
    game.logToast = String(e);
    playingAudio.value = null;
    audio = null;
  });
}

// 名前のクリックは**少し待ってから**プレビューする (2026-09-14 ユーザー報告「ダブルクリックで
// 名前を変えたい」)。すぐ開くと、画像は 1 回目のクリックで全画面のプレビューが被さり 2 回目が
// その幕に当たって dblclick が名前に届かない (音声は 2 回鳴って止まる)。ダブルクリックが来たら取り消す。
const MEDIA_CLICK_DELAY_MS = 300;
let mediaClickTimer: ReturnType<typeof setTimeout> | null = null;
function cancelMediaClick() {
  if (mediaClickTimer) clearTimeout(mediaClickTimer);
  mediaClickTimer = null;
}
function onMediaClick(e: MouseEvent, category: string, relPath: string) {
  cancelMediaClick();
  if (e.detail > 1) return; // ダブルクリックの 2 回目 = 開かない (dblclick が改名を始める)
  mediaClickTimer = setTimeout(() => {
    mediaClickTimer = null;
    if (category === "image") preview.value = mediaUrl(relPath);
    else toggleAudio(relPath);
  }, MEDIA_CLICK_DELAY_MS);
}
function onMediaDblClick(relPath: string) {
  cancelMediaClick();
  startRename(relPath);
}

// 編集モードを出る / 別のパッケージへ移るときに鳴りっぱなしにしない。
watch(
  () => game.editor.on,
  (on) => {
    if (!on) {
      audio?.pause();
      audio = null;
      playingAudio.value = null;
      preview.value = null;
    }
  },
);
onBeforeUnmount(() => {
  cancelMediaClick();
  audio?.pause();
  audio = null;
});

/** 切り抜きを**同じアセット ID へ**書き戻す (名前が変わると参照している YAML を
 *  全部書き直す羽目になるため)。保存に失敗したらダイアログは閉じない。 */
async function applyCrop(bytes: Uint8Array) {
  if (!cropping.value) return;
  if (await game.replaceEditorMedia(cropping.value.relPath, bytes)) cropping.value = null;
}

function onDrop(e: DragEvent) {
  dropping.value = false;
  const files = Array.from(e.dataTransfer?.files ?? []);
  if (files.length) void game.putEditorMedia(files);
}

// カテゴリの折り畳み (2026-08-28 ユーザーFB)。見出しクリックで開閉。**揮発** —
// 編集モードは出入りする面なので、閉じたまま次のセッションに持ち越さない。
const collapsed = ref<Record<string, boolean>>({});
function toggleGroup(category: string) {
  collapsed.value = { ...collapsed.value, [category]: !collapsed.value[category] };
}

// --- 行内編集 (2026-08-28 ユーザーFB: VS Code の流儀へ) ---
// 「+ ボタン → 別の入力欄」ではなく、**一覧の中にその場で行が生まれて入力する**。
// Enter で確定 / Esc で取り消し / blur も確定 (VS Code と同じ — 打った名前を捨てない)。
// 作成 (creating) と改名 (renaming) が同じ器を使う。
const creating = ref<string | null>(null); // 作成中のカテゴリ
const renaming = ref<string | null>(null); // 改名中の relPath
const draft = ref("");
// **関数 ref にする**: 入力欄は v-for の内側に置くので、文字列の ref だと Vue が
// **配列**として集める。配列に .focus() は無いので例外になり、`void focusDraft(...)` が
// それを握り潰して**フォーカスが一度も当たらない** → blur が発火せず入力欄が開きっぱなしに
// なっていた (実機で発覚)。同時に開く入力欄は高々 1 つなので素の変数で受ければ足りる。
let draftEl: HTMLInputElement | null = null;
function bindDraft(el: unknown) {
  // アンマウント時は null が来る。今ある要素だけを覚える (消えた行で上書きしない)。
  if (el) draftEl = el as HTMLInputElement;
}
// blur の確定と Enter/Esc の二重発火を防ぐ (Enter は blur も呼ぶ)。
let settled = false;

async function focusDraft(selectStem: boolean) {
  await nextTick();
  const el = draftEl;
  if (!el) return;
  el.focus();
  // VS Code はリネームで**拡張子を除いた部分だけ**を選択する (拡張子は変えないことが多い)。
  const dot = draft.value.lastIndexOf(".");
  if (selectStem && dot > 0) el.setSelectionRange(0, dot);
  else el.select();
}

function startCreate(category: string) {
  if (category === "campaign") {
    void game.createEditorFile("campaign", ""); // 固定名なので入力しない
    return;
  }
  renaming.value = null;
  // 畳んだカテゴリで新規を押したら開く (入力欄が見えないまま開くことになる)。
  if (collapsed.value[category]) toggleGroup(category);
  creating.value = category;
  draft.value = "";
  settled = false;
  void focusDraft(false);
}

function startRename(relPath: string) {
  creating.value = null;
  renaming.value = relPath;
  draft.value = relPath.split("/").pop() ?? "";
  settled = false;
  void focusDraft(true);
}

// エディタヘッダの F2 / ダブルクリックからの要求を拾う (入力欄は一覧の行だけ)。
watch(
  () => game.editorRenameRequest,
  (rel) => {
    if (!rel) return;
    game.editorRenameRequest = null;
    activeTab.value = "files";
    game.editor.view = "text";
    startRename(rel);
  },
);

function cancelDraft() {
  settled = true;
  creating.value = null;
  renaming.value = null;
  draftEl = null;
}

async function commitDraft() {
  if (settled) return;
  settled = true;
  const name = draft.value.trim();
  const cat = creating.value;
  const rel = renaming.value;
  creating.value = null;
  renaming.value = null;
  draftEl = null;
  if (!name) return; // 空のまま抜けた = 取り消し
  if (cat) await game.createEditorFile(cat, name);
  else if (rel && name !== rel.split("/").pop()) await game.renameEditorFile(rel, name);
}

// 顔アイコンをクリックして詳細を見るキャラ (presence → クリックでプロフィール)。
const selectedId = ref<string | null>(null);
// 多人数 (spec 23): この entity を操作するプレイヤー (卓開始後のみ)。席色リングと
// 「プレイヤー: ○○」表示の素材。単騎では常に undefined = 何も出ない。
const assignmentOf = (id: string) => game.multi.assignments.find((a) => a.entityId === id);
// 席色リングは発話レベルで脈動する (spec 23 Phase D)。Discord の緑リングと同じ機構を
// ユーザーリストでなく**キャラ側**に載せる = プレイヤーの声で自分の手駒が脈打つ。
// 基底 2px + 音量で最大 +4px。レベルは ~12Hz 更新なので滑らかさは CSS の transition に任せる。
// マイク完全解放中は自分のレベルが来ないのでリングは静止する (OS 表示と一致)。
const seatRing = (id: string) => {
  const a = assignmentOf(id);
  if (!a) return {};
  const level = game.multi.voiceLevels[id] ?? 0;
  const spread = 2 + Math.round(level * 4);
  return {
    borderColor: a.color,
    boxShadow: `0 0 0 ${spread}px ${a.color}`,
    transition: "box-shadow 80ms linear",
  };
};
const selectedEntity = computed(
  () => game.state?.entities.find((e) => e.id === selectedId.value) ?? null,
);
const selectedName = computed(
  () => game.presentCharacters.find((c) => c.id === selectedId.value)?.name ?? selectedId.value ?? "",
);
// ダイアログヘッダの顔アイコン (presence 行と同じ解決済み URL を使い回す)。
const selectedIcon = computed(
  () => game.presentCharacters.find((c) => c.id === selectedId.value)?.icon ?? null,
);
const selectedIsEmpty = computed(() => {
  const e = selectedEntity.value;
  return (
    !!e &&
    !e.stats.length &&
    !e.attributes.length &&
    !e.skills.length &&
    !e.items.length &&
    !e.profile
  );
});
// profile 本文はもう 1 ステップ奥 (ダイアログ内のアイコンクリックで開く)。キャラ切替でリセット。
const showProfile = ref(false);
watch(selectedId, () => {
  showProfile.value = false;
});
function initials(name: string): string {
  return name.trim().slice(0, 2);
}
function onKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") selectedId.value = null;
  // IME 変換中はショートカットを発火させない (変換候補操作のキーを奪わない)。
  if (e.isComposing) return;
  if (!e.ctrlKey || e.altKey || e.metaKey) return;
  // locked 盤面では既成事実タブは、編集モード外ではファイルタブは、存在しない扱い
  // (巡回にも直接選択にも出さない)。
  const tabs = TABS.filter(
    (x) =>
      (x !== "facts" || factsVisible.value) &&
      (x !== "claims" || claimsVisible.value) &&
      (x !== "files" || filesVisible.value),
  );
  if (e.key === "Tab") {
    // Ctrl+Tab: タブ巡回 (Shift 併用で逆順)。
    e.preventDefault();
    const i = tabs.indexOf(activeTab.value);
    const step = e.shiftKey ? tabs.length - 1 : 1;
    activeTab.value = tabs[(i + step) % tabs.length];
  } else if (["1", "2", "3", "4", "5", "6"].includes(e.key)) {
    // Ctrl+1..: 直接選択 (巡回は遠いので直接選択が主導線)。
    e.preventDefault();
    const target = tabs[Number(e.key) - 1];
    if (target) activeTab.value = target;
  }
}
onMounted(() => window.addEventListener("keydown", onKeydown));
onBeforeUnmount(() => window.removeEventListener("keydown", onKeydown));
// 顔アイコンを参照ストックの枠へドラッグできる (spec 27 追補、2026-08-26 ユーザー要望)。
// **spec 25 が捨てた「誰の参照か」を、機械でなく人が置く形で取り戻す経路** — 運ぶのは
// アセット ID だけで、bytes は backend が読む。ID を持たない (アイコン未設定の) キャラは
// draggable にしない = 掴めない見た目が「置けない」を先に伝える。
function onIconDragStart(c: { iconId?: string | null }, e: DragEvent) {
  if (!c.iconId || !e.dataTransfer) return;
  e.dataTransfer.setData("application/x-kataribe-asset", c.iconId);
  e.dataTransfer.effectAllowed = "copy";
}

</script>

<template>
  <aside
    class="shrink-0 border-l border-ash bg-ink/60 text-sm flex"
    :style="{ width: game.panelWidth + 'px' }"
  >
    <!-- 縦タブ rail: 全体スクロールを避けるため 2 枚に分ける (進行 / 状態)。 -->
    <!-- rail は背景・罫線なし (透明)、タブは普段半透明で控えめに。 -->
    <nav class="w-7 shrink-0 flex flex-col items-stretch pt-2 gap-0.5">
      <button
        class="flex flex-col items-center gap-1 py-2 border-l-2 transition-opacity focus:outline-none"
        :class="
          activeTab === 'progress'
            ? 'border-ember text-glow'
            : 'border-transparent text-parchment opacity-40 hover:opacity-90'
        "
        :title="t('state.tabProgressTitle')"
        @click="activeTab = 'progress'"
      >
        <Icon name="target" :size="12" />
        <span class="text-[9px] tracking-widest" style="writing-mode: vertical-rl">{{ t("state.tabProgress") }}</span>
      </button>
      <button
        class="flex flex-col items-center gap-1 py-2 border-l-2 transition-opacity focus:outline-none"
        :class="
          activeTab === 'map'
            ? 'border-ember text-glow'
            : 'border-transparent text-parchment opacity-40 hover:opacity-90'
        "
        :title="t('state.tabMapTitle')"
        @click="activeTab = 'map'"
      >
        <Icon name="map" :size="12" />
        <span class="text-[9px] tracking-widest" style="writing-mode: vertical-rl">{{ t("state.tabMap") }}</span>
      </button>
      <button
        class="flex flex-col items-center gap-1 py-2 border-l-2 transition-opacity focus:outline-none"
        :class="
          activeTab === 'synopsis'
            ? 'border-ember text-glow'
            : 'border-transparent text-parchment opacity-40 hover:opacity-90'
        "
        :title="t('state.tabSynopsisTitle')"
        @click="activeTab = 'synopsis'"
      >
        <Icon name="book" :size="12" />
        <span class="text-[9px] tracking-widest" style="writing-mode: vertical-rl">{{ t("state.tabSynopsis") }}</span>
      </button>
      <!-- 既成事実 (spec 20)。locked 盤面では GM 専用の内部記憶 = タブごと出さない。 -->
      <button
        v-if="factsVisible"
        class="flex flex-col items-center gap-1 py-2 border-l-2 transition-opacity focus:outline-none"
        :class="
          activeTab === 'facts'
            ? 'border-ember text-glow'
            : 'border-transparent text-parchment opacity-40 hover:opacity-90'
        "
        :title="t('state.tabFactsTitle')"
        @click="activeTab = 'facts'"
      >
        <Icon name="pencil" :size="12" />
        <span class="text-[9px] tracking-widest" style="writing-mode: vertical-rl">{{ t("state.tabFacts") }}</span>
      </button>
      <!-- 台帳 (spec 42 Phase A): 開発者モードのときだけ。即興の設定の観測。 -->
      <button
        v-if="claimsVisible"
        class="flex flex-col items-center gap-1 py-2 border-l-2 transition-opacity focus:outline-none"
        :class="
          activeTab === 'claims'
            ? 'border-ember text-glow'
            : 'border-transparent text-parchment opacity-40 hover:opacity-90'
        "
        :title="t('state.tabClaimsTitle')"
        data-test="tab-claims"
        @click="activeTab = 'claims'"
      >
        <Icon name="book" :size="12" />
        <span class="text-[9px] tracking-widest" style="writing-mode: vertical-rl">{{ t("state.tabClaims") }}</span>
      </button>
      <!-- ファイル (spec 28): 編集モード中のみ。パッケージ内の YAML 一覧。 -->
      <button
        v-if="filesVisible"
        class="flex flex-col items-center gap-1 py-2 border-l-2 transition-opacity focus:outline-none"
        :class="
          activeTab === 'files'
            ? 'border-ember text-glow'
            : 'border-transparent text-parchment opacity-40 hover:opacity-90'
        "
        :title="t('state.tabFilesTitle')"
        @click="activeTab = 'files'"
      >
        <Icon name="folder" :size="12" />
        <span class="text-[9px] tracking-widest" style="writing-mode: vertical-rl">{{ t("state.tabFiles") }}</span>
      </button>
    </nav>

    <!-- 進行タブだけは外側をスクロールさせない — 「この場にいる」を下に固定し、その上の領域だけが
         スクロールする。他のタブは従来どおり右ペイン全体がスクロールする。 -->
    <div
      class="flex-1 min-w-0 flex flex-col"
      :class="activeTab === 'progress' && game.state ? 'overflow-hidden py-4 pl-4' : 'p-4 overflow-y-auto scroll-hairline'"
    >
      <!-- ファイル一覧 (spec 28)。**game.state に依存しない** — 編集はプレイしていなくてもできる。 -->
      <template v-if="activeTab === 'files'">
        <!-- テキスト / メディアの切替 (2026-08-28 ユーザーFB)。編集できるのはテキストだけで、
             メディアは参照 (アセット ID を見る) と管理 (追加・クロップ・削除) の面。 -->
        <div class="mb-3 flex rounded border border-ash text-xs">
          <button
            v-for="v in (['text', 'media'] as const)"
            :key="v"
            class="flex-1 py-1 transition-colors first:rounded-l last:rounded-r"
            :class="game.editor.view === v ? 'bg-ember/20 text-glow' : 'text-parchment/50 hover:text-parchment'"
            @click="game.editor.view = v"
          >
            {{ t(`editor.view_${v}`) }}
          </button>
        </div>

        <!-- メディア: 参照専用の一覧。クリックでアセット ID をコピー (YAML へ貼る)。 -->
        <template v-if="game.editor.view === 'media'">
          <div
            class="mb-3 rounded border border-dashed px-3 py-4 text-center text-xs transition-colors"
            :class="dropping ? 'border-ember bg-ember/10 text-glow' : 'border-ash text-parchment/40'"
            @dragover.prevent="dropping = true"
            @dragleave="dropping = false"
            @drop.prevent="onDrop"
          >
            {{ t("editor.mediaDropHint") }}
          </div>
          <div v-for="g in mediaGroups" :key="g.category" class="mb-3">
            <button
              class="text-parchment/40 mb-1.5 flex w-full items-center gap-1.5 text-xs hover:text-parchment transition-colors"
              :title="t('editor.toggleGroup')"
              @click="toggleGroup(g.category)"
            >
              <Icon
                name="chevron"
                :size="11"
                class="transition-transform"
                :class="collapsed[g.category] ? '' : 'rotate-90'"
              />
              <Icon name="folder" :size="12" />
              <span class="truncate">{{ t(`editor.cat_${g.category}`) }}</span>
            </button>
            <ul v-show="!collapsed[g.category]" class="space-y-0.5">
              <li v-for="f in g.files" :key="f.relPath" class="group/media flex items-center gap-1">
                <img
                  v-if="g.category === 'image'"
                  :src="mediaUrl(f.relPath)"
                  alt=""
                  class="h-6 w-6 shrink-0 cursor-zoom-in rounded object-cover bg-ash/40"
                  @click="preview = mediaUrl(f.relPath)"
                />
                <!-- 改名はテキスト側と同じ流儀 (ダブルクリック → その行が入力欄になる)。
                     名前を変えると、パッケージ内の YAML の image/icon (画像) / bgm/sound (音声) 欄で
                     その名前を指す値が新しい名前へ書き換わる (2026-09-14。アセットは lint の射程外なので
                     追随しないと参照が黙って切れる)。 -->
                <input
                  v-if="renaming === f.relPath"
                  :ref="bindDraft"
                  v-model="draft"
                  class="min-w-0 flex-1 rounded border border-ember/60 bg-ash/40 px-1.5 py-1 text-xs font-mono outline-none"
                  :title="t('editor.assetRenameTitle')"
                  @keydown.enter.prevent="commitDraft"
                  @keydown.esc.prevent="cancelDraft"
                  @blur="commitDraft"
                />
                <template v-else>
                  <button
                    class="min-w-0 flex-1 text-left px-1.5 py-1 rounded text-xs font-mono truncate transition-colors"
                    :class="
                      playingAudio === f.relPath
                        ? 'bg-ember/15 text-glow'
                        : 'text-parchment/70 hover:bg-ash/40 hover:text-parchment'
                    "
                    :title="t('editor.assetRowTitle')"
                    @click="onMediaClick($event, g.category, f.relPath)"
                    @dblclick.prevent="onMediaDblClick(f.relPath)"
                  >
                    <span v-if="g.category === 'audio'" class="mr-1 text-[10px]">{{ playingAudio === f.relPath ? "■" : "▶" }}</span>{{ f.relPath.split("/").pop() }}
                  </button>
                  <!-- クロップ (画像のみ)。同じ ID へ上書きするので YAML は書き直さなくてよい。 -->
                  <button
                    v-if="g.category === 'image'"
                    class="shrink-0 px-1 py-1 text-parchment/25 opacity-0 group-hover/media:opacity-100 hover:text-ember transition-opacity"
                    :title="t('editor.cropTitle')"
                    @click="cropping = { src: mediaUrl(f.relPath), relPath: f.relPath }"
                  >
                    <Icon name="scissors" :size="12" />
                  </button>
                  <button
                    class="shrink-0 px-1.5 py-1 text-xs text-parchment/25 opacity-0 group-hover/media:opacity-100 hover:text-warn transition-opacity"
                    :title="t('editor.deleteTitle', { file: f.relPath })"
                    @click="game.deleteEditorFile(f.relPath)"
                  >
                    ✕
                  </button>
                </template>
              </li>
            </ul>
          </div>
          <p v-if="!mediaGroups.length" class="text-parchment/30 text-xs">{{ t("editor.mediaEmpty") }}</p>
          <p class="mt-auto pt-3 text-parchment/30 text-[10px] leading-relaxed">{{ t("editor.mediaNote") }}</p>
        </template>

        <template v-else>
        <div v-for="g in editorGroups" :key="g.category" class="group/cat mb-3">
          <!-- カテゴリ見出し (VS Code のエクスプローラ節と同じ形): hover で新規アイコン。 -->
          <div class="text-parchment/40 mb-1.5 flex items-center gap-1.5 text-xs">
            <button
              class="flex min-w-0 flex-1 items-center gap-1.5 text-left hover:text-parchment transition-colors"
              :title="t('editor.toggleGroup')"
              @click="toggleGroup(g.category)"
            >
              <Icon
                name="chevron"
                :size="11"
                class="transition-transform"
                :class="collapsed[g.category] ? '' : 'rotate-90'"
              />
              <Icon name="folder" :size="12" />
              <span class="truncate">{{ t(`editor.cat_${g.category}`) }}</span>
            </button>
            <button
              v-if="g.creatable"
              class="px-1 text-parchment/30 opacity-0 group-hover/cat:opacity-100 hover:text-ember transition-opacity"
              :title="t(`editor.new_${g.category}`)"
              @click.stop="startCreate(g.category)"
            >
              <Icon name="plus" :size="12" />
            </button>
          </div>
          <ul v-show="!collapsed[g.category]" class="space-y-0.5">
            <li v-for="f in g.files" :key="f.relPath" class="group/file flex items-center">
              <!-- 改名中はその行が入力欄に化ける (VS Code と同じ — 別の場所へ飛ばない)。 -->
              <input
                v-if="renaming === f.relPath"
                :ref="bindDraft"
                v-model="draft"
                class="min-w-0 flex-1 rounded border border-ember/60 bg-ash/40 px-2 py-1 text-xs font-mono outline-none"
                @keydown.enter.prevent="commitDraft"
                @keydown.esc.prevent="cancelDraft"
                @blur="commitDraft"
              />
              <template v-else>
                <button
                  class="min-w-0 flex-1 text-left px-2 py-1 rounded text-xs font-mono truncate transition-colors"
                  :class="
                    game.editor.current === f.relPath
                      ? 'bg-ember/15 text-glow'
                      : 'text-parchment/70 hover:bg-ash/40 hover:text-parchment'
                  "
                  :title="t('editor.rowTitle')"
                  @click="game.openEditorFile(f.relPath)"
                  @dblclick.prevent="f.relPath !== 'package.yaml' && startRename(f.relPath)"
                >
                  {{ f.relPath.split("/").pop()
                  }}<span
                    v-if="game.editor.current === f.relPath && game.editorDirty"
                    class="text-ember ml-1"
                    >●</span
                  >
                </button>
                <!-- 削除 (2026-08-27 に v1 昇格)。package.yaml は土台なので出さない
                     (backend も拒否する = 二層)。hover で現れる小さな ×。 -->
                <button
                  v-if="f.relPath !== 'package.yaml'"
                  class="shrink-0 px-1.5 py-1 text-xs text-parchment/25 opacity-0 group-hover/file:opacity-100 hover:text-warn transition-opacity"
                  :title="t('editor.deleteTitle', { file: f.relPath })"
                  @click="game.deleteEditorFile(f.relPath)"
                >
                  ✕
                </button>
              </template>
            </li>
            <!-- 作成中の行 (VS Code と同じく**一覧の末尾にその場で生まれる**)。 -->
            <li v-if="creating === g.category" class="flex items-center">
              <input
                :ref="bindDraft"
                v-model="draft"
                class="min-w-0 flex-1 rounded border border-ember/60 bg-ash/40 px-2 py-1 text-xs font-mono outline-none"
                :placeholder="t('editor.newFilePlaceholder')"
                :title="t(`editor.newTitle_${g.category}`)"
                @keydown.enter.prevent="commitDraft"
                @keydown.esc.prevent="cancelDraft"
                @blur="commitDraft"
              />
            </li>
          </ul>
        </div>
        <!-- 層 2 診断 (spec 28 Phase B): パッケージ全体の inspect。ファイル横断の破れは
             ここにしか出ない。file が引けた行はクリックでそのファイルへ。 -->
        <div v-if="game.editor.issues.length" class="mt-3 border-t border-ash pt-2">
          <div class="mb-1.5 flex items-center gap-2 text-xs">
            <span class="text-parchment/40">{{ t("editor.issuesTitle", { n: String(game.editor.issues.length) }) }}</span>
            <span class="flex-1" />
            <!-- 指摘を AI 編集の指示へ (spec 29 追補、ユーザー要望)。対象は開いているファイル宛て
                 (+ パッケージ全体宛て) だけ = AI 編集が 1 ファイルを対象にする線に揃える。 -->
            <button
              class="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-ember/90 hover:bg-ash/60 disabled:opacity-30 disabled:hover:bg-transparent"
              :disabled="!game.editor.current || game.editorIssuesForCurrent === 0 || game.editor.assist.running"
              :title="
                game.editorIssuesForCurrent
                  ? t('editAssist.sendIssuesTitle', { n: String(game.editorIssuesForCurrent) })
                  : t('editAssist.sendIssuesNone')
              "
              @click="game.sendIssuesToEditAssist()"
            >
              <Icon name="sparkle" :size="12" />
              {{ t("editAssist.sendIssues") }}
            </button>
          </div>
          <ul class="space-y-1">
            <li v-for="(iss, i) in game.editor.issues" :key="i">
              <button
                class="w-full text-left px-2 py-1 rounded text-[11px] leading-snug transition-colors"
                :class="iss.file ? 'hover:bg-ash/40' : 'cursor-default'"
                @click="iss.file && game.openEditorFile(iss.file)"
              >
                <span
                  class="font-mono"
                  :class="iss.severity === 'error' ? 'text-warn/90' : 'text-ember/90'"
                >
                  {{ iss.severity === "error" ? "✗" : "⚠" }}
                  {{ iss.file ?? t("editor.issueWholePkg") }}
                </span>
                <span class="block text-parchment/70 whitespace-pre-wrap break-words">{{ iss.message }}</span>
              </button>
            </li>
          </ul>
        </div>
        <!-- 境界の常設 (spec 28 C.3): 緑は「読める」であって「遊べる」ではない。 -->
        <p class="mt-auto pt-3 text-parchment/30 text-[10px] leading-relaxed">
          {{ t("editor.reflectNote") }}
        </p>
        </template>
      </template>
      <template v-else-if="game.state">
        <!-- 「進行」(2026-09-23 に旧「状態」を統合): ターン / 現在地 / 目標 / 所持品 / フラグ を
             スクロール領域に、この場にいる をその下に固定する。 -->
        <template v-if="activeTab === 'progress'">
          <!-- 外側の右余白を外し、ここが右端まで伸びて pr-4 を持つ = スクロールバーが他のタブと同じく
               右ペインの右端に付く (2026-09-23 ユーザーFB: 内側に浮いて見えた)。 -->
          <div class="flex-1 min-h-0 overflow-y-auto scroll-hairline pr-4">
            <!-- 1. ターン -->
            <div class="mb-3 flex items-center">
              <span class="text-parchment/40 flex items-center gap-1.5"><Icon name="turn" />{{ t("state.turn") }}</span>
              <span class="ml-2 text-parchment">{{ game.state.turn }}</span>
            </div>

            <!-- 2. 現在地 + マップへのリンク (クリックでマップのタブへ) -->
            <div class="mb-3">
              <div class="text-parchment/40 flex items-center gap-1.5"><Icon name="location" />{{ t("state.location") }}</div>
              <div class="flex items-baseline gap-2">
                <!-- 表示は authored title を優先、無ければ id (機械用セレクタ) へフォールバック。hover で id。 -->
                <span class="text-parchment min-w-0 truncate" :title="game.state.location">
                  {{ game.state.location_title || game.state.location }}
                </span>
                <button
                  type="button"
                  class="ml-auto shrink-0 flex items-center gap-1 text-[11px] text-ember/80 hover:text-glow hover:underline focus:outline-none"
                  @click="activeTab = 'map'"
                >
                  <Icon name="map" :size="11" />{{ t("state.viewMap") }}
                </button>
              </div>
            </div>

            <!-- 3. 目標 (named goal): 3 件ずつのページ送り。when/narration はネタバレゆえ出さず、
                 hint (作者が意図的に開示する道しるべ) を添える。 -->
            <div v-if="game.state.goals.length" class="mb-3">
              <div class="text-parchment/40 mb-2 flex items-center gap-1.5"><Icon name="target" />{{ t("state.goals") }}</div>
              <ul class="space-y-1.5">
                <li
                  v-for="g in pagedGoals"
                  :key="g.id"
                  class="rounded border px-2 py-1 text-xs"
                  :class="
                    g.id === game.state.reached_goal
                      ? 'border-ember/60 bg-ember/15 text-glow'
                      : 'border-ash/60 bg-ash/20 text-parchment/70'
                  "
                >
                  <div class="flex items-center gap-2">
                    <span
                      class="w-1.5 h-1.5 rounded-full shrink-0"
                      :class="g.id === game.state.reached_goal ? 'bg-glow' : 'bg-parchment/30'"
                    ></span>
                    <span class="truncate">{{ g.title || g.id }}</span>
                    <span v-if="g.id === game.state.reached_goal" class="ml-auto shrink-0">{{ t("state.reached") }}</span>
                  </div>
                  <p v-if="g.hint" class="mt-0.5 pl-3.5 text-[11px] leading-snug text-parchment/50">
                    {{ g.hint }}
                  </p>
                </li>
              </ul>
              <!-- ページの ● (1 ページに収まるなら出さない) -->
              <div v-if="goalPageCount > 1" class="mt-2 flex justify-center gap-2" data-testid="goal-pages">
                <button
                  v-for="n in goalPageCount"
                  :key="n"
                  type="button"
                  class="w-2 h-2 rounded-full transition-colors focus:outline-none"
                  :class="goalPage === n - 1 ? 'bg-ember' : 'bg-parchment/25 hover:bg-parchment/50'"
                  :title="t('state.goalsPage', { n })"
                  :aria-label="t('state.goalsPage', { n })"
                  :aria-current="goalPage === n - 1 ? 'page' : undefined"
                  @click="goalPage = n - 1"
                ></button>
              </div>
            </div>

            <div
              v-if="game.state.goal_reached"
              class="mb-3 rounded bg-ember/20 border border-ember/50 px-3 py-2 text-center text-glow"
            >
              {{ t("state.goalReached") }}
            </div>

            <!-- 4. 所持品 -->
            <div class="mb-3">
              <div class="text-parchment/40 flex items-center gap-1.5"><Icon name="bag" />{{ t("state.inventory") }}</div>
              <div v-if="game.state.inventory.length" class="text-parchment">
                {{ game.state.inventory.join(t("state.listSep")) }}
              </div>
              <div v-else class="text-parchment/50">{{ t("state.none") }}</div>
            </div>

            <!-- 5. フラグ (畳める)。表示名 (title || key) のチップ。hover で「いつ・何をして立ったか」
                 (chronicle join) を出す。 -->
            <div class="mb-3">
              <button
                type="button"
                class="text-parchment/40 flex w-full items-center gap-1.5 hover:text-parchment transition-colors focus:outline-none"
                :title="flagsCollapsed ? t('state.expand') : t('state.collapse')"
                :aria-expanded="!flagsCollapsed"
                data-testid="flags-toggle"
                @click="toggleFlags"
              >
                <Icon name="flag" />{{ t("state.flags") }}
                <span v-if="game.state.flags.length" class="text-[10px] text-parchment/35 tabular-nums">{{ game.state.flags.length }}</span>
                <Icon
                  name="chevron"
                  :size="11"
                  class="ml-auto transition-transform"
                  :class="flagsCollapsed ? '' : 'rotate-90'"
                />
              </button>
              <template v-if="!flagsCollapsed">
                <div v-if="game.state.flags.length" class="flex flex-wrap gap-1.5 mt-1" data-testid="flags-body">
                  <span
                    v-for="f in game.state.flags"
                    :key="f.key"
                    class="px-2 py-0.5 rounded bg-ash/40 border border-ash text-xs text-parchment/80"
                    :title="f.cause ? `T${f.turn}: ${f.cause}` : f.turn ? t('state.flagSetAt', { turn: f.turn }) : ''"
                  >
                    {{ f.title || f.key }}
                  </span>
                </div>
                <div v-else class="text-parchment/50" data-testid="flags-body">{{ t("state.none") }}</div>
              </template>
            </div>

            <!-- シードリセット (プレイヤーの meta 操作)。セーブ地点からやり直しても出目が
                 同じ = 決定論の裏返しへの逃げ道。誤爆すると「この先の運命」が黙って変わる
                 のに見た目は何も動かないので、確認ダイアログを挟む。 -->
            <div class="pt-1 flex justify-end">
              <button
                type="button"
                class="px-2 py-1 rounded text-[11px] text-parchment/40 hover:text-ember hover:bg-ash/40 transition-colors"
                :title="t('state.resetSeedHint')"
                @click="game.resetSeed()"
              >
                {{ t("state.resetSeed") }}
              </button>
            </div>
          </div>

          <!-- 6. この場にいる人物 (主人公 + NPC) の顔アイコン行 — 下に固定。クリックでプロフィール。
               居ない人物のパラメータは出さない (presence のみ可視)。 -->
          <footer v-if="game.presentCharacters.length" class="shrink-0 mt-3 mr-4 pt-3 border-t border-ash/60" data-testid="present-footer">
            <div class="text-parchment/40 mb-2">{{ t("state.present") }}</div>
            <!-- 下に固定したので、折り返すとその分スクロール領域が削られる。既定幅 (256px) で 3 人が
                 1 段に収まるよう横の余白を詰める (gap-3 では 3 人目が 2 段目に落ちた = 実測)。 -->
            <div class="flex flex-wrap gap-x-2 gap-y-3">
              <button
                v-for="c in game.presentCharacters"
                :key="c.id"
                class="flex flex-col items-center gap-1 group focus:outline-none"
                :title="assignmentOf(c.id) ? `${c.name} — ${t('state.playedBy', { name: assignmentOf(c.id)!.displayName })}` : c.name"
                :draggable="!!c.iconId"
                @click="selectedId = c.id"
                @dragstart="onIconDragStart(c, $event)"
              >
                <!-- アイコンは CSS background で描画 (asset protocol の MIME に寛容)。無ければ initials。 -->
                <!-- 多人数: 操作プレイヤーの席色リング (青=1人目/赤=2人目/黄=3人目…) で誰の手駒かを可視化。 -->
                <span
                  class="w-12 h-12 rounded-full overflow-hidden border border-ash bg-ash/40 bg-cover bg-center flex items-center justify-center text-parchment/70 group-hover:border-ember transition-colors"
                  :style="[c.icon ? { backgroundImage: `url(${c.icon})` } : {}, seatRing(c.id)]"
                >
                  <span v-if="!c.icon" class="text-xs">{{ initials(c.name) }}</span>
                </span>
                <span class="text-[10px] text-parchment/60 max-w-[3.5rem] truncate">{{ c.name }}</span>
              </button>
            </div>
          </footer>
        </template>

        <!-- 3枚め「マップ」(spec 15 rev2): 現在地と、そこから行ける場所のリスト -->
        <template v-else-if="activeTab === 'map'">
          <MapPanel />
        </template>

        <!-- 5枚め「既成事実」(spec 20): 既成事実 (GM とユーザーの覚え書き)。 -->
        <template v-else-if="activeTab === 'claims'">
          <ClaimsPanel />
        </template>
        <template v-else-if="activeTab === 'facts'">
          <FactsPanel />
        </template>

        <!-- 4枚め「あらすじ」(spec 10): 圧縮済み章 (append-only) + 最近の出来事 (未圧縮 chronicle)。
             GM が prompt で見ている長期記憶と同じもの = 要約ドリフトの観測装置でもある。 -->
        <template v-else>
          <!-- 圧縮済みの章 (古い順)。key は upto_turn (title は表示専用で衝突し得る)。 -->
          <section v-if="game.synopsis.length" class="space-y-3 mb-4">
            <article
              v-for="s in game.synopsis"
              :key="s.upto_turn"
              class="rounded border border-ash/60 bg-ash/15 px-3 py-2"
            >
              <h4 class="flex items-baseline gap-2 mb-1">
                <span class="text-glow text-xs font-bold truncate">{{ s.title }}</span>
                <span class="ml-auto shrink-0 text-[10px] text-parchment/35">{{ t("state.uptoTurn", { turn: s.upto_turn }) }}</span>
              </h4>
              <p class="text-[12px] leading-relaxed text-parchment/75 whitespace-pre-line">{{ s.text }}</p>
            </article>
          </section>

          <!-- 最近の出来事 = 未圧縮 chronicle のターン別 1 行 (章が確定すると呑まれて消える)。 -->
          <section>
            <div class="text-parchment/40 mb-2 flex items-center gap-1.5">
              <Icon name="turn" />{{ t("state.recentEvents") }}
            </div>
            <ul v-if="game.recentLog.length" class="space-y-1">
              <li
                v-for="l in game.recentLog"
                :key="l.turn"
                class="text-[12px] leading-snug text-parchment/70"
              >
                <span class="text-parchment/35 tabular-nums mr-1.5">T{{ l.turn }}</span>{{ l.summary }}
              </li>
            </ul>
            <p v-else-if="!game.synopsis.length" class="text-parchment/30 text-xs">
              {{ t("state.synopsisEmpty") }}
            </p>
            <p v-else class="text-parchment/30 text-xs">{{ t("state.synopsisInChapter") }}</p>
          </section>
        </template>
      </template>

      <p v-else class="text-parchment/50">{{ t("state.notStarted") }}</p>
    </div>

    <!-- 顔アイコンクリックで開くプロフィールカード -->
    <Transition name="profile">
      <div
        v-if="selectedEntity"
        class="fixed inset-0 z-40 flex items-center justify-center bg-black/60 backdrop-blur-[2px]"
        @click.self="selectedId = null"
      >
        <!-- `bg-ink` は不透明な下地。gradient だけだと上端の ash/50 が暗幕越しに本文を透かし、
             ライトテーマ (薄いクリームの下に暗い文字) で読めなくなる (2026-09-07 ユーザーFB)。 -->
        <div
          class="profile-card w-[30rem] max-w-[92vw] max-h-[80vh] overflow-y-auto rounded-xl border border-ash bg-ink bg-gradient-to-b from-ash/50 via-ink to-ink shadow-2xl"
        >
          <!-- ヘッダ: 顔アイコン (クリックで profile 本文を開閉) + 名前 + 属性チップ -->
          <header class="relative flex items-center gap-3 p-4 pb-3 border-b border-ash/60">
            <button
              class="relative w-16 h-16 rounded-full shrink-0 focus:outline-none transition-shadow"
              :class="
                selectedEntity.profile
                  ? 'cursor-pointer ring-2 ring-ember/50 ring-offset-2 ring-offset-ink hover:ring-glow'
                  : 'cursor-default ring-2 ring-ash ring-offset-2 ring-offset-ink'
              "
              :title="selectedEntity.profile ? t('state.viewProfile') : ''"
              :aria-expanded="showProfile"
              @click="selectedEntity.profile && (showProfile = !showProfile)"
            >
              <span
                class="w-full h-full rounded-full bg-ash/40 bg-cover bg-center flex items-center justify-center text-parchment/70"
                :style="selectedIcon ? { backgroundImage: `url(${selectedIcon})` } : {}"
              >
                <span v-if="!selectedIcon" class="text-lg">{{ initials(selectedName) }}</span>
              </span>
              <!-- profile がある印: 右下の小さなバッジ -->
              <span
                v-if="selectedEntity.profile"
                class="absolute -bottom-1 -right-1 w-5 h-5 rounded-full bg-ink border border-ember/60 flex items-center justify-center text-ember text-[10px] leading-none"
                aria-hidden="true"
              >
                {{ showProfile ? "−" : "…" }}
              </span>
            </button>
            <div class="min-w-0">
              <h3 class="text-glow font-bold text-lg leading-tight truncate">{{ selectedName }}</h3>
              <div v-if="selectedEntity.attributes.length || assignmentOf(selectedEntity.id)" class="mt-1.5 flex flex-wrap gap-1">
                <!-- 多人数: 操作プレイヤーの chip (席色ドット + 名前)。属性と同列 = 「この場の事実」として見せる。 -->
                <span
                  v-if="assignmentOf(selectedEntity.id)"
                  class="px-2 py-0.5 rounded-full border text-[11px] leading-4 flex items-center gap-1"
                  :style="{ borderColor: assignmentOf(selectedEntity.id)!.color, backgroundColor: `${assignmentOf(selectedEntity.id)!.color}22` }"
                >
                  <span class="inline-block w-2 h-2 rounded-full" :style="{ backgroundColor: assignmentOf(selectedEntity.id)!.color }" />
                  <span class="text-glow">{{ t("state.playedBy", { name: assignmentOf(selectedEntity.id)!.displayName }) }}</span>
                </span>
                <span
                  v-for="a in selectedEntity.attributes"
                  :key="a.key"
                  class="px-2 py-0.5 rounded-full bg-ember/15 border border-ember/40 text-[11px] leading-4"
                  :title="a.key"
                >
                  <span class="text-parchment/50">{{ a.key }}</span>
                  <span class="text-glow ml-1">{{ a.value }}</span>
                </span>
              </div>
            </div>
            <button
              class="absolute top-2 right-2 w-7 h-7 rounded-full flex items-center justify-center text-parchment/50 hover:text-parchment hover:bg-ash/60 transition-colors"
              :aria-label="t('state.close')"
              @click="selectedId = null"
            >
              ✕
            </button>
          </header>

          <!-- プロフィール本文 (authored の語り素材)。初期は畳み、顔アイコンクリックで開く。 -->
          <Transition name="reveal">
            <p
              v-if="showProfile && selectedEntity.profile"
              class="mx-4 mt-3 pl-3 border-l-2 border-ember/40 text-[13px] leading-relaxed text-parchment/75 whitespace-pre-line"
            >
              {{ selectedEntity.profile }}
            </p>
          </Transition>

          <div class="p-4 pt-3 space-y-4">
            <!-- ステータス: 3列グリッド -->
            <section v-if="selectedEntity.stats.length">
              <h4 class="flex items-center gap-1.5 text-parchment/40 text-xs tracking-wider mb-2">
                <Icon name="gauge" />{{ t("state.stats") }}
              </h4>
              <div class="grid grid-cols-3 gap-x-5 gap-y-1.5">
                <div
                  v-for="s in selectedEntity.stats"
                  :key="s.key"
                  class="flex items-baseline justify-between border-b border-ash/40 pb-0.5"
                >
                  <span class="text-parchment/60 text-xs truncate mr-2">{{ s.key }}</span>
                  <span class="text-glow font-semibold tabular-nums">{{ s.value }}</span>
                </div>
              </div>
            </section>

            <!-- 能力: チップ -->
            <section v-if="selectedEntity.skills.length">
              <h4 class="flex items-center gap-1.5 text-parchment/40 text-xs tracking-wider mb-2">
                <Icon name="sparkle" />{{ t("state.skills") }}
              </h4>
              <div class="flex flex-wrap gap-1.5">
                <span
                  v-for="sk in selectedEntity.skills"
                  :key="sk"
                  class="px-2 py-0.5 rounded bg-glow/10 border border-glow/30 text-xs text-glow"
                >
                  {{ sk }}
                </span>
              </div>
            </section>

            <!-- 所持: チップ -->
            <section v-if="selectedEntity.items.length">
              <h4 class="flex items-center gap-1.5 text-parchment/40 text-xs tracking-wider mb-2">
                <Icon name="bag" />{{ t("state.items") }}
              </h4>
              <div class="flex flex-wrap gap-1.5">
                <span
                  v-for="it in selectedEntity.items"
                  :key="it"
                  class="px-2 py-0.5 rounded bg-ash/40 border border-ash text-xs text-parchment/80"
                >
                  {{ it }}
                </span>
              </div>
            </section>

            <p v-if="selectedIsEmpty" class="text-parchment/40 text-sm">
              {{ t("state.entityEmpty") }}
            </p>
          </div>
        </div>
      </div>
    </Transition>

    <!-- 画像のプレビュー (2026-08-28)。どこを押しても閉じる — 見るだけの層に操作を置かない。 -->
    <div
      v-if="preview"
      class="fixed inset-0 z-50 flex cursor-zoom-out items-center justify-center bg-black/80 p-8"
      @click="preview = null"
    >
      <img :src="preview" alt="" class="max-h-full max-w-full object-contain" />
    </div>

    <!-- クロップ (spec 28 追補)。動的 import — 触らないセッションで読み込まない。 -->
    <CropDialog
      v-if="cropping"
      :src="cropping.src"
      :label="cropping.relPath"
      :mime="cropping.relPath.toLowerCase().endsWith('.png') ? 'image/png' : 'image/webp'"
      :note="t('editor.cropNote')"
      @apply="applyCrop"
      @close="cropping = null"
    />
  </aside>
</template>

<style scoped>
/* プロフィールカードの入退場: 幕はフェード、カードは軽く浮き上がる */
.profile-enter-active,
.profile-leave-active {
  transition: opacity 0.18s ease;
}
.profile-enter-from,
.profile-leave-to {
  opacity: 0;
}
.profile-enter-active .profile-card,
.profile-leave-active .profile-card {
  transition: transform 0.18s ease;
}
.profile-enter-from .profile-card,
.profile-leave-to .profile-card {
  transform: scale(0.96) translateY(8px);
}

/* profile 本文の開閉: ふわっと開く */
.reveal-enter-active,
.reveal-leave-active {
  transition:
    opacity 0.16s ease,
    transform 0.16s ease;
}
.reveal-enter-from,
.reveal-leave-to {
  opacity: 0;
  transform: translateY(-4px);
}
</style>
