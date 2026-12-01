<script setup lang="ts">
/** 設定 > 表示: UI の文字サイズ・本文テキスト (フォント/色/影)・ビートの背景。どれも即時適用。 */
import { computed, ref } from "vue";

import { t } from "../../i18n";
import { DEFAULT_AUTHORED_COLOR, DEFAULT_MSG_COLOR, MESSAGE_FONTS, useGameStore } from "../../stores/game";

const game = useGameStore();

// --- 表示 (フォント) ---
const FONT_KEY = "kataribe.fontScale";
const fontScale = ref<number>(Number(localStorage.getItem(FONT_KEY)) || 18);
function applyFont() {
  document.documentElement.style.fontSize = `${fontScale.value}px`;
  localStorage.setItem(FONT_KEY, String(fontScale.value));
}

// --- 本文テキスト (フォント/色/影 — store が localStorage 永続を担う) ---
const messageFonts = MESSAGE_FONTS;
// カラーピッカーは常に具体値が要る (空 = テーマ既定 parchment を表示)。
const msgColorValue = computed(() => game.msgColor || DEFAULT_MSG_COLOR);
const authoredColorValue = computed(() => game.authoredColor || DEFAULT_AUTHORED_COLOR);
// プレビュー: 本文フォント + サイズ + 色/影を実際の見た目で確認する。
const previewStyle = computed(() => ({
  ...game.messageAreaStyle,
  ...game.narrationStyle,
}));
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.display.heading") }}</h3>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.display.fontSize") }}
      <select
        v-model.number="fontScale"
        class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="applyFont"
      >
        <option :value="16">{{ t("settings.display.fontSmall") }}</option>
        <option :value="18">{{ t("settings.display.fontNormal") }}</option>
        <option :value="20">{{ t("settings.display.fontLarge") }}</option>
        <option :value="24">{{ t("settings.display.fontXlarge") }}</option>
      </select>
    </label>
    <p class="text-parchment/40 text-xs">{{ t("settings.display.fontNote") }}</p>

    <hr class="border-ash/60" />
    <h3 class="text-parchment font-bold">{{ t("settings.display.bodyHeading") }}</h3>
    <!-- 本文サイズ。0 = UI に合わせる (従来挙動)。UI の基準フォントと独立に選べる。 -->
    <label class="block text-sm text-parchment/70">
      {{ t("settings.display.msgSize") }}
      <select
        :value="game.msgSize"
        class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="game.setMsgSize(Number(($event.target as HTMLSelectElement).value))"
      >
        <option :value="0">{{ t("settings.display.msgSizeFollow") }}</option>
        <option :value="14">14px</option>
        <option :value="16">{{ t("settings.display.fontSmall") }}</option>
        <option :value="18">{{ t("settings.display.fontNormal") }}</option>
        <option :value="20">{{ t("settings.display.fontLarge") }}</option>
        <option :value="22">22px</option>
        <option :value="24">{{ t("settings.display.fontXlarge") }}</option>
        <option :value="28">28px</option>
      </select>
    </label>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.display.font") }}
      <select
        :value="game.msgFont"
        class="mt-1 block w-56 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="game.setMsgFont(($event.target as HTMLSelectElement).value)"
      >
        <option v-for="f in messageFonts" :key="f.id" :value="f.id">{{ t(`settings.display.fonts.${f.id}`) }}</option>
      </select>
    </label>
    <div class="flex items-end gap-3">
      <label class="block text-sm text-parchment/70">
        {{ t("settings.display.color") }}
        <input
          type="color"
          :value="msgColorValue"
          class="mt-1 block h-8 w-16 cursor-pointer rounded bg-ash/40 p-0.5"
          @input="game.setMsgColor(($event.target as HTMLInputElement).value)"
        />
      </label>
      <button
        class="rounded bg-ash/40 hover:bg-ash/70 px-2 py-1 text-xs text-parchment/70"
        :disabled="!game.msgColor"
        :class="{ 'opacity-40': !game.msgColor }"
        @click="game.setMsgColor('')"
      >
        {{ t("settings.display.resetDefault") }}
      </button>
    </div>
    <div class="flex items-end gap-3">
      <label class="block text-sm text-parchment/70">
        {{ t("settings.display.authoredColor") }}
        <input
          type="color"
          :value="authoredColorValue"
          class="mt-1 block h-8 w-16 cursor-pointer rounded bg-ash/40 p-0.5"
          @input="game.setAuthoredColor(($event.target as HTMLInputElement).value)"
        />
      </label>
      <button
        class="rounded bg-ash/40 hover:bg-ash/70 px-2 py-1 text-xs text-parchment/70"
        :disabled="!game.authoredColor"
        :class="{ 'opacity-40': !game.authoredColor }"
        @click="game.setAuthoredColor('')"
      >
        {{ t("settings.display.resetDefault") }}
      </button>
    </div>
    <p class="text-parchment/40 text-xs">{{ t("settings.display.authoredNote") }}</p>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.display.shadow", { value: game.msgShadow }) }}
      <input
        type="range"
        min="0"
        max="100"
        step="5"
        :value="game.msgShadow"
        class="mt-2 block w-64 accent-ember"
        @input="game.setMsgShadow(+($event.target as HTMLInputElement).value)"
      />
    </label>
    <!-- プレビュー: 現在の背景 (あれば) の上に本文サンプルを敷いて実際の見え方を確認 -->
    <div class="mt-1 w-full max-w-md rounded border border-ash px-4 py-3" :style="game.backgroundStyle">
      <p class="whitespace-pre-wrap leading-relaxed text-parchment" :style="previewStyle">
        {{ t("settings.display.preview") }}
      </p>
    </div>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.display.bodyNote") }}
    </p>

    <hr class="border-ash/60" />
    <h3 class="text-parchment font-bold">{{ t("settings.display.beatHeading") }}</h3>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.display.beatOpacity", { value: game.beatBgOpacity }) }}
      <input
        type="range"
        min="0"
        max="100"
        step="5"
        :value="game.beatBgOpacity"
        class="mt-2 block w-64 accent-ember"
        @input="game.setBeatBgOpacity(+($event.target as HTMLInputElement).value)"
      />
    </label>
    <!-- プレビュー: 現在の背景の上にビート/想起ブロックを敷いて実際の見え方を確認 -->
    <div class="mt-1 w-full max-w-md rounded border border-ash px-4 py-3" :style="game.backgroundStyle">
      <div class="border-l-2 border-ember/60 pl-3 space-y-1 rounded-r py-1.5 pr-3" :style="game.beatBgStyle">
        <p class="text-ember">{{ t("settings.display.previewBeat") }}</p>
        <p class="text-glow/70 text-sm pl-3 border-l border-ash">{{ t("settings.display.previewRecall") }}</p>
      </div>
    </div>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.display.beatNote") }}
    </p>
  </section>
</template>
