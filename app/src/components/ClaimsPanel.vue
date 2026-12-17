<script setup lang="ts">
// 即興の設定の台帳 (spec 42 Phase A)。開発者モードのときだけ右ペインに出る観測のタブ。
// 件数 (有効な行・抽出したターン・未抽出・隔離) を必ず並べる =「緑を単独で出さない」。
// 呼び方は話し手 × 相手の表 (揺れの記録、Q6)。行は新しい順で、取り下げは墓標 (消さない、Q3)。
// 開いている間だけ取り直す: store の claimsSeq (受理ターン・盤面の切り替えで進む) を見る。
import { ref, watch, onMounted } from "vue";
import { useGameStore } from "../stores/game";
import { t } from "../i18n";
import type { ClaimsLedgerView } from "../types/api";
import Icon from "./Icon.vue";

const game = useGameStore();
const ledger = ref<ClaimsLedgerView | null>(null);

async function reload() {
  const v = await game.claimsLoad();
  if (v) ledger.value = v;
}

async function retract(id: number) {
  const v = await game.claimsRetract(id);
  if (v) ledger.value = v;
}

onMounted(reload);
watch(() => game.claimsSeq, reload);
</script>

<template>
  <div class="flex flex-col h-full min-h-0 text-xs">
    <div class="text-parchment/40 mb-2 flex items-center gap-1.5">
      <Icon name="book" />{{ t("state.tabClaims") }}
      <button class="ml-auto text-[10px] text-parchment/40 hover:text-glow" @click="reload">
        {{ t("state.claimsReload") }}
      </button>
    </div>

    <template v-if="ledger">
      <p class="text-[10px] text-parchment/50 mb-1" data-test="claims-totals">
        {{
          t("state.claimsTotals", {
            rows: ledger.totals.valid_rows,
            extracted: ledger.totals.extracted_turns,
            failed: ledger.totals.failed_turns,
            quarantined: ledger.totals.quarantined,
          })
        }}
      </p>
      <p
        v-if="ledger.totals.quarantine_alert_turn != null"
        class="text-[10px] text-ember mb-1"
        data-test="claims-alert"
      >
        {{ t("state.claimsAlert", { turn: ledger.totals.quarantine_alert_turn }) }}
      </p>

      <p v-if="!ledger.rows.length" class="text-parchment/40 leading-relaxed">{{ t("state.claimsEmpty") }}</p>

      <div class="flex-1 min-h-0 overflow-y-auto pr-1 space-y-3">
        <section v-if="ledger.calling.length" data-test="claims-calling">
          <h4 class="text-parchment/40 mb-1">{{ t("state.claimsCalling") }}</h4>
          <ul class="space-y-1">
            <li v-for="c in ledger.calling" :key="c.speaker + '→' + c.target" class="text-parchment/80">
              <span class="text-parchment/50">{{ c.speaker }} → {{ c.target }}:</span>
              <span v-for="(v, i) in c.values" :key="v.value">
                {{ i ? "、" : " " }}{{ v.value }} ×{{ v.count }}
                <span class="text-[10px] text-parchment/35">(T{{ v.first_turn }}〜T{{ v.last_turn }})</span>
              </span>
            </li>
          </ul>
        </section>

        <section v-if="ledger.rows.length">
          <h4 class="text-parchment/40 mb-1">{{ t("state.claimsRows") }}</h4>
          <ul class="space-y-1">
            <li
              v-for="r in ledger.rows"
              :key="r.id"
              class="group rounded border border-ash/60 bg-ash/20 px-2 py-1 flex items-start gap-2"
              data-test="claims-row"
            >
              <span class="shrink-0 text-[10px] text-parchment/35">T{{ r.turn }}</span>
              <span class="flex-1 min-w-0 break-words text-parchment/85">
                {{ r.subject }}・{{ r.predicate }}<template v-if="r.qualifier">({{ r.qualifier }})</template>
                = {{ r.value }}
                <span v-if="r.change" class="text-[10px] text-parchment/40">[{{ t("state.claimsChange") }}]</span>
              </span>
              <button
                class="shrink-0 opacity-0 group-hover:opacity-70 hover:text-glow transition-opacity"
                :title="t('state.claimsRetractTitle')"
                data-test="claims-retract"
                @click="retract(r.id)"
              >
                {{ t("state.claimsRetract") }}
              </button>
            </li>
          </ul>
        </section>
      </div>
    </template>
  </div>
</template>
