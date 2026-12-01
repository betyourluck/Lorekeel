<script setup lang="ts">
/** 設定 > ヘルプ: 操作の手引きと、初回のナビゲーションの戻り道。 */
import { t } from "../../i18n";

const emit = defineEmits<{ (e: "open-tour"): void }>();
</script>

<template>
  <section class="space-y-2 text-sm text-parchment/70 leading-relaxed">
    <h3 class="text-parchment font-bold">{{ t("settings.help.heading") }}</h3>
    <p>{{ t("settings.help.line1") }}</p>
    <p>{{ t("settings.help.line2Pre") }} <span class="text-glow">⚙</span> {{ t("settings.help.line2Mid") }} <span class="text-glow">☰</span> {{ t("settings.help.line2Post") }}</p>
    <p>{{ t("settings.help.line3Pre") }} <code>packages/houkago</code>{{ t("settings.help.line3Post") }}</p>
    <p>{{ t("settings.help.line4") }}</p>
    <p>{{ t("settings.help.line5") }}</p>
    <p class="text-parchment/40">{{ t("settings.help.tagline") }}</p>
    <!-- 初回のナビゲーションをもう一度 (初回に飛ばした人・手順を忘れた人の戻り道) -->
    <button
      class="mt-2 rounded border border-ember/60 bg-ember/15 px-3 py-1.5 text-sm text-glow hover:bg-ember/25"
      @click="emit('open-tour')"
    >
      {{ t("settings.help.replayTour") }}
    </button>
  </section>
</template>
