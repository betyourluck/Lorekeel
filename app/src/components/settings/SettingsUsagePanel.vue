<script setup lang="ts">
/** 設定 > AIモデル の利用量 (spec 30 Phase C)。状態は useUsagePanel (SettingsDialog が持つ)。 */
import type { PropType } from "vue";

import { t } from "../../i18n";
import { formatTokens, imageTokensLabel } from "../../usage";
import HelpNote from "../HelpNote.vue";
import type { UsagePanel } from "./useUsagePanel";

const props = defineProps({ state: { type: Object as PropType<UsagePanel>, required: true } });
const {
  usage,
  loadUsage,
  roleLabel,
  contextFor,
  costLabel,
  totalCostLabel,
} = props.state;
</script>

<template>
  <div class="pt-3 border-t border-ash/60 space-y-2">
    <div class="flex items-center gap-3">
      <h4 class="text-parchment font-bold text-sm">{{ t("settings.usage.heading") }}</h4>
      <button class="text-xs text-parchment/60 hover:text-parchment underline" @click="loadUsage">
        {{ t("settings.usage.reload") }}
      </button>
    </div>
    <p v-if="!usage || (usage.total.requests === 0 && usage.image.requests === 0)" class="text-parchment/50 text-xs">
      {{ t("settings.usage.none") }}
    </p>
    <div v-else class="overflow-x-auto">
      <table class="text-xs text-parchment/80 w-full whitespace-nowrap">
        <thead>
          <tr class="text-parchment/50">
            <th class="text-left font-normal pr-2">{{ t("settings.usage.role") }}</th>
            <th class="text-left font-normal pr-2">{{ t("settings.usage.model") }}</th>
            <th class="text-right font-normal pr-2">{{ t("settings.usage.requests") }}</th>
            <th class="text-right font-normal pr-2">{{ t("settings.usage.prompt") }}</th>
            <th class="text-right font-normal pr-2">{{ t("settings.usage.cacheRead") }}</th>
            <th class="text-right font-normal pr-2">{{ t("settings.usage.completion") }}</th>
            <th class="text-right font-normal">{{ t("settings.usage.cost") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in usage.llm" :key="r.role">
            <td class="pr-2">{{ roleLabel(r.role) }}</td>
            <td class="pr-2 max-w-[12rem] truncate" :title="r.model_id">
              {{ r.model_id }}<span v-if="contextFor(r.model_id)" class="text-parchment/50"> ({{ t("settings.usage.context", { tokens: formatTokens(contextFor(r.model_id)!) }) }})</span>
            </td>
            <td class="text-right pr-2">{{ r.ledger.requests }}</td>
            <td class="text-right pr-2">{{ formatTokens(r.ledger.prompt_tokens) }}</td>
            <td class="text-right pr-2">{{ formatTokens(r.ledger.cache_read_tokens) }}</td>
            <td class="text-right pr-2">{{ formatTokens(r.ledger.completion_tokens) }}</td>
            <td class="text-right">{{ costLabel(r) }}</td>
          </tr>
          <tr v-if="usage.image.requests > 0">
            <td class="pr-2">{{ roleLabel("illustration") }}</td>
            <td class="pr-2"></td>
            <td class="text-right pr-2">{{ t("settings.usage.imageCount", { count: usage.image.count }) }}</td>
            <td class="text-right pr-2" colspan="2">{{ imageTokensLabel(usage.image) }}</td>
            <td class="text-right pr-2">{{ usage.image.elapsed_sec.toFixed(1) }}s</td>
            <td class="text-right">-</td>
          </tr>
          <tr class="text-parchment font-bold border-t border-ash/60">
            <td class="pr-2">{{ t("settings.usage.total") }}</td>
            <td></td>
            <td class="text-right pr-2">{{ usage.total.requests }}</td>
            <td class="text-right pr-2">{{ formatTokens(usage.total.prompt_tokens) }}</td>
            <td class="text-right pr-2">{{ formatTokens(usage.total.cache_read_tokens) }}</td>
            <td class="text-right pr-2">{{ formatTokens(usage.total.completion_tokens) }}</td>
            <td class="text-right">{{ totalCostLabel() }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <HelpNote>{{ t("settings.usage.note") }}</HelpNote>
  </div>
</template>
