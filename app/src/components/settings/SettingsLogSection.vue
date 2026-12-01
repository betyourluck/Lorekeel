<script setup lang="ts">
/** 設定 > ログ: 会話ログのテキスト保存先。状態は useLogSettings (SettingsDialog が持つ)。 */
import type { PropType } from "vue";

import { t } from "../../i18n";
import { useGameStore } from "../../stores/game";
import type { LogSettings } from "./useLogSettings";

const props = defineProps({ state: { type: Object as PropType<LogSettings>, required: true } });
const game = useGameStore();
const {
  logDirInput,
  defaultLogDir,
  applyLogDir,
} = props.state;
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.log.heading") }}</h3>
    <p class="text-parchment/60 text-sm">
      {{ t("settings.log.introPre") }}
      <span class="text-glow">{{ t("settings.log.recordIcon") }}</span>
      {{ t("settings.log.introPost") }}
    </p>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.log.folder") }}
      <input
        v-model="logDirInput"
        :placeholder="defaultLogDir || t('settings.log.folderPlaceholder')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @keyup.enter="applyLogDir"
      />
    </label>
    <div class="flex items-center gap-2">
      <button
        class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold"
        @click="applyLogDir"
      >
        {{ t("settings.log.apply") }}
      </button>
      <button
        class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
        :disabled="!game.logDir"
        :class="{ 'opacity-40': !game.logDir }"
        @click="((logDirInput = ''), applyLogDir())"
      >
        {{ t("settings.log.resetDefault") }}
      </button>
      <button
        class="ml-auto rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
        @click="game.openLogFolder()"
      >
        {{ t("settings.log.openFolder") }}
      </button>
    </div>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.log.note", { dir: defaultLogDir || t("settings.log.defaultDir") }) }}
    </p>
  </section>
</template>
