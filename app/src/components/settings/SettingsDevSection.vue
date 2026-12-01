<script setup lang="ts">
/** 設定 > 開発者: 開発者モードと Jev の一貫性チェック (spec 32)。状態は useDevSettings (SettingsDialog が持つ)。 */
import type { PropType } from "vue";

import { t } from "../../i18n";
import { useGameStore } from "../../stores/game";
import HelpNote from "../HelpNote.vue";
import type { DevSettings } from "./useDevSettings";

const props = defineProps({ state: { type: Object as PropType<DevSettings>, required: true } });
const game = useGameStore();
const {
  devStatus,
  toggleDevMode,
  jevAccount,
  jevToken,
  jevStatus,
  saveJev,
  jevState,
} = props.state;
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.dev.heading") }}</h3>
    <label class="flex items-center gap-2 text-sm text-parchment/70">
      <input
        type="checkbox"
        class="accent-ember"
        :checked="game.devMode"
        @change="toggleDevMode(($event.target as HTMLInputElement).checked)"
      />
      {{ t("settings.dev.enable") }}
    </label>
    <span class="block text-xs text-ember/80 h-4">{{ devStatus }}</span>
    <p class="text-parchment/50 text-xs leading-relaxed">
      {{ t("settings.dev.descPre") }}
      <code class="text-glow">{{ t("settings.dev.descMeta") }}</code>
      {{ t("settings.dev.descPost") }}
    </p>
    <div class="rounded border border-ash/60 bg-ash/20 p-3 text-xs text-parchment/60 leading-relaxed">
      <p class="text-parchment/80 font-bold mb-1">{{ t("settings.dev.examplesTitle") }}</p>
      <p><code class="text-glow">{{ t("settings.dev.example1") }}</code></p>
      <p><code class="text-glow">{{ t("settings.dev.example2") }}</code></p>
      <p><code class="text-glow">{{ t("settings.dev.example3") }}</code></p>
      <p class="mt-1 text-parchment/40">
        {{ t("settings.dev.examplesNote") }}
      </p>
    </div>

    <!-- Jev による一貫性チェック (spec 32)。開発者モードの下位の道具 = ここに置く。 -->
    <div class="pt-3 border-t border-ash/60 space-y-2" data-testid="jev-section">
      <h4 class="text-parchment font-bold text-sm">{{ t("settings.dev.jevHeading") }}</h4>
      <p class="text-parchment/50 text-xs leading-relaxed">{{ t("settings.dev.jevDesc") }}</p>
      <HelpNote>{{ t("settings.dev.jevHelp1") }}<br />{{ t("settings.dev.jevHelp2") }}</HelpNote>
      <label class="block text-xs text-parchment/60">
        {{ t("settings.dev.jevAccount") }}
        <input
          v-model="jevAccount"
          type="text"
          autocomplete="off"
          spellcheck="false"
          class="mt-1 block w-full rounded bg-ink border border-ash px-2 py-1 text-sm text-parchment focus:outline-none focus:border-ember"
        />
      </label>
      <label class="block text-xs text-parchment/60">
        {{ t("settings.dev.jevToken") }}
        <input
          v-model="jevToken"
          type="password"
          autocomplete="off"
          spellcheck="false"
          class="mt-1 block w-full rounded bg-ink border border-ash px-2 py-1 text-sm text-parchment focus:outline-none focus:border-ember"
        />
      </label>
      <div class="flex items-center gap-3">
        <button
          type="button"
          class="px-3 py-1 rounded bg-ember/80 text-ink text-xs font-bold hover:bg-ember"
          @click="saveJev"
        >
          {{ t("settings.dev.jevSave") }}
        </button>
        <span class="text-xs text-ember/80">{{ jevStatus }}</span>
      </div>
      <p
        class="text-xs"
        :class="jevState === 'on' ? 'text-glow' : 'text-parchment/50'"
        data-testid="jev-state"
      >
        {{ t(`settings.dev.jevState_${jevState}`) }}
      </p>
    </div>
  </section>
</template>
