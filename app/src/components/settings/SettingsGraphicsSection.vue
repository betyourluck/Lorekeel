<script setup lang="ts">
/** 設定 > グラフィック: 会話ペインの配色・背景の明るさ・ダイスの開帳演出。どれも store が即時適用。 */
import { t } from "../../i18n";
import { useGameStore, type PaneTheme } from "../../stores/game";
import HelpNote from "../HelpNote.vue";

const game = useGameStore();
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.graphics.heading") }}</h3>
    <!-- 会話ペインの配色。舞台 (語りが読まれる場所) を UI テーマから切り離す。 -->
    <label class="block text-sm text-parchment/70">
      {{ t("settings.graphics.paneTheme") }}
      <select
        :value="game.paneTheme"
        class="mt-1 block w-64 rounded border border-ash bg-ash/30 px-2 py-1 text-sm"
        @change="game.setPaneTheme(($event.target as HTMLSelectElement).value as PaneTheme)"
      >
        <option value="dark">{{ t("settings.graphics.paneDark") }}</option>
        <option value="light">{{ t("settings.graphics.paneLight") }}</option>
        <option value="auto">{{ t("settings.graphics.paneAuto") }}</option>
      </select>
    </label>
    <HelpNote>{{ t("settings.graphics.paneNote") }}</HelpNote>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.graphics.brightness", { value: game.bgBrightness }) }}
      <input
        type="range"
        min="0"
        max="100"
        step="5"
        :value="game.bgBrightness"
        class="mt-2 block w-64 accent-ember"
        @input="game.setBgBrightness(+($event.target as HTMLInputElement).value)"
      />
    </label>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.graphics.note") }}
    </p>
    <!-- プレビュー: 現在の背景に暗幕を重ねたサンプル -->
    <div
      v-if="game.background"
      class="mt-2 h-24 w-64 rounded border border-ash"
      :style="game.backgroundStyle"
    />
    <p v-else class="text-parchment/40 text-xs">{{ t("settings.graphics.noPreview") }}</p>

    <!-- ダイスの開帳演出 (spec 18 Phase A) -->
    <label class="flex items-center gap-2 text-sm text-parchment/70 pt-2">
      <input
        type="checkbox"
        :checked="game.diceReveal"
        class="accent-ember"
        @change="game.setDiceReveal(($event.target as HTMLInputElement).checked)"
      />
      {{ t("settings.graphics.diceReveal") }}
    </label>
    <p class="text-parchment/40 text-xs">{{ t("settings.graphics.diceRevealNote") }}</p>
  </section>
</template>
