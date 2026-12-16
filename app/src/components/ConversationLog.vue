<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, toRaw } from "vue";

import { useGameStore, degreeLabel, statRollLine } from "../stores/game";
import type { StatRollView } from "../types/api";
import { t } from "../i18n";
import { isNearBottom, recallLogScroll, rememberLogScroll, restoredScrollTop } from "../logScroll";
import { PLAYER_SPEAKER } from "../tts";
import DiceReveal from "./DiceReveal.vue";
import DecisionPanel from "./DecisionPanel.vue";
import ContestPanel from "./ContestPanel.vue";
import Icon from "./Icon.vue";

const game = useGameStore();

/**
 * 最新へ飛ぶボタン (2026-11-17、ユーザー要望)。末尾が見えていないときだけ出て、押すと末尾へ送る。
 *
 * 会話ログは新しい行に追従しない (語りはターンごとに丸ごと届くので、末尾へ送ると書き出しが
 * 画面の外へ出る)。ゆえに過去を読み返した後や、長い語りが届いた後に、末尾へ戻る手段がホイール
 * しか無かった。追従は足していない — 足すのはこのボタンだけ。
 *
 * **置き場は会話ペインの右下角** (同日のユーザー決定「もっと一番下に。音声や画像生成のバーの右で
 * 良い」)。当初は Fuseforks と同じ下端中央だったが、読み上げ・挿絵の操作列と重なるので帯の上へ
 * 持ち上げており、位置が高かった。右下角は操作列の定位置なので、ボタンが出ている間は操作列が
 * その左へ寄る — 「出ているか」は store の `jumpToLatestVisible` 1 本を両方が読む。
 *
 * 取り直す契機は 3 つ: ①スクロール ②中身の出入り (行の追加・開帳・畳みの開閉・決断や対決の
 * パネル = 子部品の描き直しも含むので、Vue の更新フックでなく DOM の変化を見る) ③窓の大きさ
 * (ウィンドウ・右ペインの幅)。②③はスクロールが起きないまま末尾との距離だけが変わる。
 */
const scroller = ref<HTMLElement | null>(null);

function syncAtBottom(): void {
  const el = scroller.value;
  if (el) game.logAtBottom = isNearBottom(el);
}
function jumpToLatest(): void {
  const el = scroller.value;
  if (el) el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
}

let mutations: MutationObserver | null = null;
let resizes: ResizeObserver | null = null;
onMounted(() => {
  const el = scroller.value;
  if (!el) return;
  mutations = new MutationObserver(syncAtBottom);
  // style / class は本文の文字サイズ (container の style) や畳みの開閉など、高さを変えうる属性。
  mutations.observe(el, {
    childList: true,
    subtree: true,
    characterData: true,
    attributes: true,
    attributeFilter: ["style", "class"],
  });
  if (typeof ResizeObserver !== "undefined") {
    resizes = new ResizeObserver(syncAtBottom);
    resizes.observe(el);
  }
  // 編集モード・挿絵の履歴ページから戻ったら、外れる前の読み位置へ戻す (logScroll.ts の
  // rememberLogScroll)。同じ盤面のログにだけ効く — 新規・ロードの後は従来どおり先頭から。
  const back = recallLogScroll(toRaw(game.log));
  if (back) el.scrollTop = restoredScrollTop(back, el);
  syncAtBottom();
});
onBeforeUnmount(() => {
  const el = scroller.value;
  if (el) rememberLogScroll(toRaw(game.log), { top: el.scrollTop, atBottom: isNearBottom(el) });
  mutations?.disconnect();
  resizes?.disconnect();
  // 部品が外れる (編集モード・挿絵の履歴ページ・ゲーム未開始) ときは、操作列を定位置へ戻す。
  game.logAtBottom = true;
});

/** 加算式判定のダイス表記: 既定 1d20(5)、複数/乗数なら 3d6(合計11)×5 (2026-07-20)。 */
function diceLabel(c: { count: number; sides: number; roll: number; times: number }): string {
  if (c.count > 1 || c.times > 1) {
    const mult = c.times > 1 ? `×${c.times}` : "";
    return `${c.count}d${c.sides}(合計${c.roll})${mult}`;
  }
  return `1d${c.sides}(${c.roll})`;
}

/** 可変量ダイスの開帳ラベル (結果を含めない): 「player SAN 1d6」。 */
function statRollLabel(sr: StatRollView): string {
  const bonus = sr.bonus !== 0 ? (sr.bonus > 0 ? `+${sr.bonus}` : `${sr.bonus}`) : "";
  return `${sr.entity} ${sr.key} ${sr.count}d${sr.sides}${bonus}`;
}

/** 可変量ダイスの着地値 (出目の合計。amount は clamp 後の適用量なので出目とは別)。 */
function statRollFinal(sr: StatRollView): number {
  return sr.rolls.reduce((a, b) => a + b, 0);
}
</script>

<template>
  <!-- 本文フォント + 本文サイズは container で inherit (未設定なら UI 既定のまま)。
       色+影は語り系要素にだけ当てる。 -->
  <!-- `selectable`: 語りは読んで写すためのテキストなので選択を許す (UI ラベルは main.css で
       一律 select-none)。 -->
  <!-- 外側は流れない枠。最新へ飛ぶボタンを右下角に固定するために要る (流れる側の中に absolute で
       置くと中身と一緒に流れる)。親 (App.vue) が渡す class はこの枠に付く。 -->
  <div class="relative flex-1 min-h-0 flex flex-col">
  <div
    ref="scroller"
    class="selectable flex-1 overflow-y-auto px-6 py-5 space-y-4"
    :style="game.messageAreaStyle"
    data-testid="log-scroller"
    @scroll.passive="syncAtBottom"
  >
    <template v-for="(entry, i) in game.log" :key="i">
      <!-- 開幕描写 -->
      <p
        v-if="entry.kind === 'opening'"
        class="italic whitespace-pre-wrap leading-relaxed"
        :style="game.authoredStyle"
      >
        {{ entry.text }}
      </p>

      <!-- プレイヤーの行動 -->
      <div v-else-if="entry.kind === 'player'" class="flex justify-end">
        <div
          class="max-w-[80%] rounded-lg bg-ash/60 px-4 py-2 text-parchment/90"
          :class="{ 'opacity-60': entry.failed }"
        >
          <span class="text-ember/70 text-xs mr-2">{{ t("log.you") }}</span>{{ entry.text }}
          <!-- 通らなかったターン (直後に ⚠ の行)。打ち直した同じ文と見分けるための印。 -->
          <span v-if="entry.failed" class="ml-2 text-xs text-glow/80" data-testid="player-failed">
            ⚠ {{ t("log.notSent") }}
          </span>
        </div>
      </div>

      <!-- GM の語り。段があれば地の文と吹き出しの台詞を順に描く (spec 35)。
           地の文は名前が空。モブ (登場人物にいない人物) の台詞は store が地の文へ畳んでから積む
           (foldMobLines)。アイコンの無い登場人物は頭文字で描く。 -->
      <div
        v-else-if="entry.kind === 'narration' && entry.segments?.length"
        class="space-y-3"
        data-testid="narration-segments"
      >
        <template v-for="(seg, j) in entry.segments" :key="j">
          <p
            v-if="!seg.name"
            class="whitespace-pre-wrap leading-relaxed text-parchment"
            :style="game.narrationStyle"
          >
            {{ seg.text }}
          </p>
          <div v-else class="group/line flex items-start gap-3" data-testid="dialogue-line">
            <!-- アイコンは CSS background で描画 (asset protocol の MIME に寛容 = 顔アイコン行と同じ)。 -->
            <span
              class="mt-5 w-10 h-10 shrink-0 rounded-full overflow-hidden border border-ash bg-ash/40 bg-cover bg-center flex items-center justify-center text-parchment/70"
              :style="seg.icon ? { backgroundImage: `url(${seg.icon})` } : {}"
              data-testid="dialogue-avatar"
            >
              <span v-if="!seg.icon" class="text-xs">{{ seg.name.trim().slice(0, 2) }}</span>
            </span>
            <div class="min-w-0 max-w-[85%]">
              <div class="text-xs text-ember/80 mb-1" data-testid="dialogue-name">{{ seg.name }}</div>
              <div
                class="rounded-lg rounded-tl-none bg-ash/50 px-4 py-2 whitespace-pre-wrap leading-relaxed text-parchment"
                :style="game.narrationStyle"
              >
                {{ seg.text }}
              </div>
            </div>
            <!-- このセリフだけを読み直す (読み上げ機能が ON のとき・吹き出しにホバーで浮き出る)。
                 主人公の台詞は読み上げないので付けない (2026-10-16)。 -->
            <button
              v-if="game.ttsFeature && seg.speaker !== PLAYER_SPEAKER"
              type="button"
              class="mt-6 shrink-0 p-1.5 rounded-full text-glow/60 hover:text-ember hover:bg-glow/10 transition-opacity
                     opacity-0 group-hover/line:opacity-100 focus:opacity-100"
              :title="t('tts.replay')"
              :aria-label="t('tts.replay')"
              data-testid="dialogue-replay"
              @click="game.replaySegment(seg)"
            >
              <Icon name="speaker" :size="14" />
            </button>
          </div>
        </template>
      </div>
      <p
        v-else-if="entry.kind === 'narration'"
        class="whitespace-pre-wrap leading-relaxed text-parchment"
        :style="game.narrationStyle"
      >
        {{ entry.text }}
      </p>

      <!-- 作者が YAML に書いた確定文 (結末文など)。GM の即興と色で分ける。 -->
      <p
        v-else-if="entry.kind === 'authored'"
        class="whitespace-pre-wrap leading-relaxed"
        :style="game.authoredStyle"
      >
        {{ entry.text }}
      </p>

      <!-- 反応ビート + 想起された伏線 (黒の透過背景 = 表示設定で濃さ調整、可読性の手当て) -->
      <div
        v-else-if="entry.kind === 'beat'"
        class="border-l-2 border-ember/60 pl-3 space-y-1 rounded-r py-1.5 pr-3"
        :style="game.beatBgStyle"
        :data-theme="game.beatBgOpacity > 0 ? 'dark' : null"
      >
        <p v-if="entry.narration.trim()" class="text-ember" :style="{ textShadow: game.narrationStyle.textShadow ?? '' }">✦ {{ entry.narration }}</p>
        <!-- 想起された場面 (memoria の mode: scene、spec 41) — プレイヤーに読ませる本文なので畳まない -->
        <p
          v-for="(scene, j) in entry.scenes ?? []"
          :key="`scene-${j}`"
          class="beat-scene whitespace-pre-wrap leading-relaxed text-parchment/90 pl-3 border-l border-ember/40"
          :style="{ textShadow: game.narrationStyle.textShadow ?? '' }"
        >
          {{ scene }}
        </p>
        <!-- 想起された伏線 (memoria) — 既定で畳む。次ターンに GM が語りへ織り込むので、生表示はメタ/ネタバレ気味 -->
        <template v-if="entry.recalled.length">
          <button
            type="button"
            class="inline-flex items-center leading-none text-glow/50 hover:text-glow/80 transition-colors text-sm"
            :title="entry.expanded ? t('log.recallHide') : t('log.recallShow')"
            :aria-expanded="entry.expanded ?? false"
            @click="entry.expanded = !entry.expanded"
          >
            ◈
          </button>
          <div v-if="entry.expanded" class="space-y-1 mt-1">
            <p
              v-for="(line, j) in entry.recalled"
              :key="j"
              class="text-glow/70 text-sm whitespace-pre-wrap pl-3 border-l border-ash"
            >
              {{ line }}
            </p>
          </div>
        </template>
      </div>

      <!-- ダイス (spec 18: 開帳済みの分だけ表示し、次の 1 個を伏せカードで出す) -->
      <div v-else-if="entry.kind === 'rolls'" class="space-y-0.5">
        <p v-for="(r, j) in entry.rolls.slice(0, entry.revealed)" :key="j" class="text-sm text-parchment/70">
          🎲 1d{{ r.sides }} = {{ r.result }} (DC {{ r.dc }}) →
          <span :class="r.success ? 'text-glow' : 'text-ember/60'">{{ r.success ? t("log.success") : t("log.fail") }}</span>
        </p>
        <DiceReveal
          v-if="entry.revealed < entry.rolls.length && i === game.revealTargetIndex"
          :key="`${i}-${entry.revealed}`"
          :label="`1d${entry.rolls[entry.revealed].sides} (DC ${entry.rolls[entry.revealed].dc})`"
          :final="entry.rolls[entry.revealed].result"
          :max="entry.rolls[entry.revealed].sides"
          @revealed="game.revealNext(i)"
        />
      </div>

      <!-- 技能判定 (加算式 = 出目+修正 vs DC / percentile = d100 ロールアンダー + 成功度, spec 16) -->
      <div v-else-if="entry.kind === 'checks'" class="space-y-1">
        <template v-for="(c, j) in entry.checks.slice(0, entry.revealed)" :key="j">
          <p v-if="c.degree" class="text-sm text-parchment/70">
            🎯 {{ t("log.checkLabel", { entity: c.entity, stat: c.stat }) }}: d100={{ c.roll }} {{ c.success ? "≤" : ">" }} {{ c.dc }} →
            <span :class="c.success ? 'text-glow' : 'text-ember/60'">{{ degreeLabel(c.degree) }}</span>
          </p>
          <p v-else class="text-sm text-parchment/70">
            🎯 {{ t("log.checkLabel", { entity: c.entity, stat: c.stat }) }}: {{ diceLabel(c) }}{{ c.modifier >= 0 ? "+" + c.modifier : c.modifier }} = {{ c.total }} (DC {{ c.dc }}) →
            <span :class="c.success ? 'text-glow' : 'text-ember/60'">{{ c.success ? t("log.success") : t("log.fail") }}</span>
          </p>
          <!-- authored 結末ナレーション (毎回・同ターン)。失敗を必ず描く。 -->
          <p v-if="c.narration" class="whitespace-pre-wrap" :style="game.authoredStyle">{{ c.narration }}</p>
        </template>
        <DiceReveal
          v-if="entry.revealed < entry.checks.length && i === game.revealTargetIndex"
          :key="`${i}-${entry.revealed}`"
          :label="t('log.checkLabel', { entity: entry.checks[entry.revealed].entity, stat: entry.checks[entry.revealed].stat })"
          :final="entry.checks[entry.revealed].roll"
          :max="entry.checks[entry.revealed].degree ? 100 : entry.checks[entry.revealed].sides * entry.checks[entry.revealed].count"
          @revealed="game.revealNext(i)"
        />
      </div>

      <!-- 可変量ダイス (roll_stat, spec 16): 「SAN -4 (1d6=4)」の監査行 -->
      <div v-else-if="entry.kind === 'statrolls'" class="space-y-0.5">
        <p v-for="(sr, j) in entry.stat_rolls.slice(0, entry.revealed)" :key="j" class="text-sm text-parchment/70">
          🎲 {{ statRollLine(sr) }}
        </p>
        <DiceReveal
          v-if="entry.revealed < entry.stat_rolls.length && i === game.revealTargetIndex"
          :key="`${i}-${entry.revealed}`"
          :label="statRollLabel(entry.stat_rolls[entry.revealed])"
          :final="statRollFinal(entry.stat_rolls[entry.revealed])"
          :max="entry.stat_rolls[entry.revealed].count * entry.stat_rolls[entry.revealed].sides"
          @revealed="game.revealNext(i)"
        />
      </div>

      <!-- 却下 (正本が嘘を弾いた) -->
      <div v-else-if="entry.kind === 'reject'" class="rounded-lg bg-ash/30 px-4 py-2 text-sm">
        <p class="text-ember/80">{{ t("log.rejectHeader", { attempts: entry.attempts }) }}</p>
        <ul class="list-disc list-inside text-parchment/60 mt-1">
          <li v-for="(reason, j) in entry.reasons" :key="j">{{ reason }}</li>
        </ul>
        <p class="text-parchment/40 mt-1">{{ t("log.rejectNote") }}</p>
      </div>

      <!-- 自己修復 (GM が筋を通すまでの試行) — 既定は ⚠ アイコンのみ。クリックで展開 (メタ情報の没入低下を避ける) -->
      <div v-else-if="entry.kind === 'selfrepair'" class="text-xs">
        <button
          type="button"
          class="inline-flex items-center leading-none text-warn/70 hover:text-warn transition-colors"
          :title="entry.expanded ? t('log.selfrepairHide') : t('log.selfrepairShow', { attempts: entry.attempts })"
          :aria-expanded="entry.expanded ?? false"
          @click="entry.expanded = !entry.expanded"
        >
          ⚠
        </button>
        <div v-if="entry.expanded" class="mt-1 rounded-lg bg-ash/20 px-4 py-2 text-parchment/55">
          <p class="text-parchment/45">{{ t("log.selfrepairBody", { attempts: entry.attempts }) }}</p>
          <ul class="list-disc list-inside mt-0.5">
            <li v-for="(reasons, j) in entry.reasons" :key="j">{{ t("log.selfrepairAttempt", { n: j + 1, reasons: reasons.join(" / ") }) }}</li>
          </ul>
        </div>
      </div>

      <!-- システム告知 -->
      <p v-else-if="entry.kind === 'system'" class="text-center text-glow/80 text-sm">
        {{ entry.text }}
      </p>
    </template>

    <!-- 決断パネル (spec 18 Phase B): 開帳がすべて済んだ失敗に「受け入れる/押す/買う」を出す -->
    <DecisionPanel />

    <!-- 対決パネル (spec 18 Phase C): 決着まで LLM を介さないラウンド制の交互振り -->
    <ContestPanel />

    <p v-if="game.loading" class="text-parchment/40 text-sm animate-pulse">
      {{
        game.writingEpilogue
          ? t("log.writingEpilogue")
          : game.compacting
            ? t("log.compacting")
            : t("log.thinking")
      }}
    </p>
  </div>

  <!-- 最新へ飛ぶボタン。会話ペインの右下角 = 読み上げ・挿絵の操作列の定位置で、出ている間は
       操作列が左へ寄る (TtsControls / ImageControls が同じ `jumpToLatestVisible` を読む)。
       高さは操作列の帯の中心に揃える (`bottom-[1.125rem]` = 帯の中心 2.125rem − 半径 1rem)。
       操作列と違いホバーを待たずに出す — 「下にまだ続きがある」の合図でもあるため。
       GM の応答を待っている間は ↓ の代わりに三点が波打つ (末尾の「GM が思案している……」が
       見えていない位置でも、動いていることが分かる)。 -->
  <button
    v-if="game.jumpToLatestVisible"
    type="button"
    class="absolute right-4 bottom-[1.125rem] flex h-8 w-8 items-center justify-center
           rounded-full border border-parchment/30 bg-ink/90 text-parchment/70 shadow-md backdrop-blur-sm
           transition-colors hover:border-ember hover:text-ember"
    :title="game.loading ? t('log.jumpToLatestBusy') : t('log.jumpToLatest')"
    :aria-label="game.loading ? t('log.jumpToLatestBusy') : t('log.jumpToLatest')"
    data-testid="jump-latest"
    @click="jumpToLatest"
  >
    <span v-if="game.loading" class="jump-dots" aria-hidden="true" data-testid="jump-latest-dots">
      <span class="jump-dot" /><span class="jump-dot" /><span class="jump-dot" />
    </span>
    <Icon v-else name="arrow-down" :size="16" />
  </button>
  </div>
</template>

<style scoped>
/* 最新へ飛ぶボタンの三点 (GM の応答待ち)。色は currentColor = ボタンの文字色に従う
   (文字色を utility で決めているので、ライトの減光カーブもそのまま通る)。 */
.jump-dots {
  display: inline-flex;
  align-items: center;
  gap: 3px;
}
.jump-dot {
  width: 4px;
  height: 4px;
  border-radius: 9999px;
  background-color: currentColor;
  animation: jump-wave 1.2s ease-in-out infinite;
}
.jump-dot:nth-child(2) {
  animation-delay: 0.15s;
}
.jump-dot:nth-child(3) {
  animation-delay: 0.3s;
}
@keyframes jump-wave {
  0%,
  60%,
  100% {
    opacity: 0.35;
    transform: translateY(0);
  }
  30% {
    opacity: 1;
    transform: translateY(-3px);
  }
}
@media (prefers-reduced-motion: reduce) {
  .jump-dot {
    animation: none;
    opacity: 0.8;
  }
}
</style>
