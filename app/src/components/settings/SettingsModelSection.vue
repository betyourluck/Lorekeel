<script setup lang="ts">
/**
 * 設定 > AIモデル (.env 連動)。状態は useModelSettings / useSecretStatus / useUsagePanel
 * (SettingsDialog が持つ)。鍵の一括削除は 3 タブにまたがるので親へ上げる。
 */
import { computed, ref, type PropType } from "vue";

import { t } from "../../i18n";
import { isLocalUrl } from "../../localModels";
import { DEFAULT_PRICE_TABLE_URL } from "../../prices";
import HelpNote from "../HelpNote.vue";
import Icon from "../Icon.vue";
import SettingsLocalModels from "./SettingsLocalModels.vue";
import SettingsUsagePanel from "./SettingsUsagePanel.vue";
import type { ModelSettings } from "./useModelSettings";
import type { SecretStatus } from "./useSecretStatus";
import type { UsagePanel } from "./useUsagePanel";

const props = defineProps({
  state: { type: Object as PropType<ModelSettings>, required: true },
  secrets: { type: Object as PropType<SecretStatus>, required: true },
  usage: { type: Object as PropType<UsagePanel>, required: true },
});
const emit = defineEmits<{ (e: "delete-all-keys"): void }>();
const {
  llm,
  llmStatus,
  llmWarnings,
  pricingForm,
  contextForm,
  priceTableUrl,
  importingPrices,
  savePriceTableUrl,
  importPricing,
  profiles,
  selectedProfileId,
  showAddForm,
  draftName,
  onSelectProfile,
  openAddForm,
  cancelAddForm,
  saveDraft,
  deleteProfile,
  addLocalProfile,
  summaryProfileId,
  summaryStatus,
  applySummaryProfile,
  recentTurns,
  applyRecentTurns,
  summaryTimeout,
  applySummaryTimeout,
  editorProfileId,
  editorStatus,
  editorEnvModel,
  applyEditorProfile,
  canUpdateProfile,
  saveLlm,
  saveLlmAndProfile,
} = props.state;
const {
  secretFallbackKeys,
  profileKeyFallback,
  deleteKeysStatus,
} = props.secrets;

// spec 43: ローカルのモデルを指している登録には API キーが無い。接続先の欄は残す (外の接続先へ書き換える道を塞がない)。
const isLocal = computed(() => isLocalUrl(llm.value.base_url));
// 開いたときだけ中身を組む (組むと手元の一覧を読みに行く)。
const showLocal = ref(false);
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.model.heading") }}</h3>

    <!-- 登録モデル (localStorage)。選ぶと下のフォームに即反映 → 「保存」で .env へ書込。 -->
    <div class="space-y-2">
      <div class="flex items-center gap-1">
        <!-- min-w-0 + truncate: flex アイテムは既定 min-width:auto = **最長 option より
             細くなれない**ので、長いモデル名 (「Claude-sonnet-5（claude-sonnet-5）」等) が
             select を押し広げ、右ペインごと横スクロールしていた。 -->
        <select v-model="selectedProfileId" @change="onSelectProfile"
          class="min-w-0 flex-1 truncate rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none">
          <option value="" disabled>{{ t("settings.model.selectPlaceholder") }}</option>
          <option v-for="p in profiles" :key="p.id" :value="p.id">
            {{ p.name }}（{{ p.model || t("settings.model.modelUnset") }}）
          </option>
        </select>
        <button
          class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment"
          :title="t('settings.model.addTitle')" :aria-label="t('settings.model.addAria')" @click="openAddForm">
          <Icon name="plus" :size="16" />
        </button>
        <button
          class="grid h-8 w-8 place-items-center rounded text-parchment/60 hover:bg-ash/60 hover:text-parchment disabled:opacity-40"
          :disabled="!selectedProfileId" :title="t('settings.model.deleteTitle')" :aria-label="t('settings.model.deleteAria')"
          @click="deleteProfile">
          <Icon name="trash" :size="16" />
        </button>
      </div>

      <!-- 追加: 表示名だけ入力 (設定は下のフォームの現在値を使う)。 -->
      <div v-if="showAddForm" class="flex items-center gap-1">
        <input v-model="draftName" :placeholder="t('settings.model.draftPlaceholder')"
          class="min-w-0 flex-1 rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
          @keydown.enter="saveDraft" />
        <button class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold"
          @click="saveDraft">{{ t("settings.model.register") }}</button>
        <button class="rounded px-2 py-1 text-sm text-parchment/60 hover:text-parchment"
          @click="cancelAddForm">{{ t("settings.model.cancel") }}</button>
      </div>
    </div>

    <p class="text-parchment/50 text-xs">
      {{ t("settings.model.intro") }}
    </p>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.model.modelName") }}
      <input v-model="llm.model" :placeholder="t('settings.model.modelPlaceholder')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
    </label>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.model.endpoint") }}
      <input v-model="llm.base_url" :placeholder="t('settings.model.endpointPlaceholder')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
    </label>
    <p v-if="isLocal" class="text-xs text-parchment/60" data-testid="local-profile-note">{{ t("localModels.profileNote") }}</p>
    <label v-else class="block text-sm text-parchment/70">
      {{ t("settings.model.apiKey") }}
      <input v-model="llm.api_key" type="password" :placeholder="t('settings.model.apiKeyPlaceholder')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
    </label>
    <!-- spec 34: 鍵の保存先。退避中 (資格情報ストアが使えない) なら何が平文かを言う。 -->
    <div class="flex flex-wrap items-center gap-2 text-xs" data-testid="key-store-status">
      <span v-if="secretFallbackKeys.length === 0 && !profileKeyFallback" class="text-parchment/60">
        {{ t("settings.model.keysInStore") }}
      </span>
      <span v-else class="text-warn">
        {{ t("settings.model.keysFallback", { keys: [...secretFallbackKeys, ...(profileKeyFallback ? [t("settings.model.keysFallbackProfiles")] : [])].join(", ") }) }}
      </span>
      <button type="button" class="ml-auto rounded px-2 py-0.5 text-parchment/70 hover:text-warn hover:bg-warn/10"
        data-testid="delete-all-keys" @click="emit('delete-all-keys')">
        {{ t("settings.model.deleteKeys") }}
      </button>
    </div>
    <p v-if="deleteKeysStatus" class="text-xs text-parchment/60">{{ deleteKeysStatus }}</p>
    <label class="flex items-center gap-2 text-sm text-parchment/70">
      <input v-model="llm.use_tools" type="checkbox" class="accent-ember" />
      {{ t("settings.model.useTools") }}
    </label>
    <HelpNote>{{ t("settings.model.useToolsNote") }}</HelpNote>
    <!-- spec 35 の逃げ道 (登録モデルごと・既定 OFF)。引けない話者名の台詞を書き直させずに地の文で出す。 -->
    <label class="flex items-center gap-2 text-sm text-parchment/70">
      <input v-model="llm.lenient_speakers" type="checkbox" class="accent-ember" />
      {{ t("settings.model.lenientSpeakers") }}
    </label>
    <HelpNote>{{ t("settings.model.lenientSpeakersNote") }}</HelpNote>
    <!-- 思考の深さと出力上限 (2026-09-10 ユーザー要望「他のモデルでは効かせて Opus では
         効かせない」)。**登録モデルごとの値**で、保存でこのモデルの .env に書かれる。
         対にしてあるのは、思考が出力上限を食うため — 深さだけ選べると上限 4096 の
         まま本文が空になる経路を UI から作れてしまう。 -->
    <div class="grid grid-cols-2 gap-2">
      <label class="block text-sm text-parchment/70">
        {{ t("settings.model.effort") }}
        <select v-model="llm.effort"
          class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none">
          <option value="">{{ t("settings.model.effortOff") }}</option>
          <option value="low">low</option>
          <option value="medium">medium</option>
          <option value="high">high</option>
          <option value="xhigh">xhigh</option>
          <option value="max">max</option>
        </select>
      </label>
      <label class="block text-sm text-parchment/70">
        {{ t("settings.model.maxTokens") }}
        <input v-model="llm.max_tokens" inputmode="numeric"
          :placeholder="t('settings.model.maxTokensPlaceholder')"
          class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
      </label>
    </div>
    <HelpNote>{{ t("settings.model.effortNote") }}</HelpNote>
    <!-- 単価 (spec 30 Phase C)。**登録モデルの欄** (.env には書かない)。3 欄揃ったときだけ
         利用量の見積もりに使う。既定値は無い (間違った金額は無いより悪い)。 -->
    <p class="text-parchment/70 text-sm pt-1">{{ t("settings.model.pricingHeading") }}</p>
    <div class="grid grid-cols-3 gap-2">
      <label class="block text-xs text-parchment/60">
        {{ t("settings.model.pricingInput") }}
        <input v-model="pricingForm.input" inputmode="decimal" placeholder="3.00"
          class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
      </label>
      <label class="block text-xs text-parchment/60">
        {{ t("settings.model.pricingCacheRead") }}
        <input v-model="pricingForm.cacheRead" inputmode="decimal" placeholder="0.30"
          class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
      </label>
      <label class="block text-xs text-parchment/60">
        {{ t("settings.model.pricingOutput") }}
        <input v-model="pricingForm.output" inputmode="decimal" placeholder="15.00"
          class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
      </label>
    </div>
    <!-- spec 30 追補: コンテキスト長 + 価格表からの取り込み (opt-in・フォームに埋めるだけ)。 -->
    <div class="grid grid-cols-3 gap-2 items-end">
      <label class="block text-xs text-parchment/60">
        {{ t("settings.model.contextTokens") }}
        <input v-model="contextForm" inputmode="numeric" placeholder="200000"
          class="mt-1 block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
      </label>
      <label class="block text-xs text-parchment/60 col-span-2">
        {{ t("settings.model.priceTableUrl") }}
        <div class="mt-1 flex gap-2">
          <input v-model="priceTableUrl" @change="savePriceTableUrl" :placeholder="DEFAULT_PRICE_TABLE_URL"
            class="block w-full min-w-0 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
          <button
            class="shrink-0 rounded bg-ash/60 hover:bg-ash px-3 py-1 text-xs text-parchment disabled:opacity-40"
            :disabled="importingPrices"
            :title="t('settings.model.pricingImportTitle')"
            @click="importPricing"
          >
            {{ importingPrices ? t("settings.model.pricingImporting") : t("settings.model.pricingImport") }}
          </button>
        </div>
      </label>
    </div>
    <HelpNote>{{ t("settings.model.pricingNote") }}</HelpNote>
    <p v-for="(w, i) in llmWarnings" :key="i" class="text-warn/90 text-xs">⚠ {{ w }}</p>
    <!-- 保存は 2 種類 (2026-08-26): .env だけ / .env と登録モデルの両方。
         後者は選択中の登録が無ければ押せない (書き換える先が無い)。 -->
    <div class="flex flex-wrap items-center gap-2 pt-1">
      <button class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold" @click="saveLlm()">
        {{ t("settings.model.save") }}
      </button>
      <button
        class="rounded bg-ash/60 hover:bg-ash px-3 py-1 text-sm text-parchment disabled:opacity-40"
        :disabled="!canUpdateProfile"
        :title="t('settings.model.saveWithProfileTitle')"
        @click="saveLlmAndProfile"
      >
        {{ t("settings.model.saveWithProfile") }}
      </button>
      <span class="w-full text-xs text-parchment/60">{{ llmStatus }}</span>
    </div>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.model.saveNote") }}
    </p>

    <!-- ローカルモデル (spec 43)。登録を作ると上の欄に出る。 -->
    <div class="pt-3 border-t border-ash/60 space-y-2">
      <button type="button" class="flex w-full items-center gap-2 text-left text-sm font-bold text-parchment"
        :aria-expanded="showLocal" data-testid="local-toggle" @click="showLocal = !showLocal">
        <span class="text-parchment/60">{{ showLocal ? "▾" : "▸" }}</span>{{ t("localModels.title") }}
      </button>
      <SettingsLocalModels v-if="showLocal" @register="addLocalProfile" />
    </div>

    <!-- あらすじ要約用モデル (spec 10)。長編の章あらすじ生成に使う。安いモデルで十分。 -->
    <div class="pt-3 border-t border-ash/60 space-y-2">
      <h4 class="text-parchment font-bold text-sm">{{ t("settings.model.summaryHeading") }}</h4>
      <select
        v-model="summaryProfileId"
        @change="applySummaryProfile"
        class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
      >
        <option value="">{{ t("settings.model.summarySameAsGm") }}</option>
        <option v-for="p in profiles" :key="p.id" :value="p.id">
          {{ p.name }}（{{ p.model || t("settings.model.modelUnset") }}）
        </option>
      </select>
      <HelpNote>{{ t("settings.model.summaryNote") }}</HelpNote>
      <label class="block text-parchment/70 text-xs pt-1">{{ t("settings.model.summaryTimeout") }}</label>
      <select
        v-model.number="summaryTimeout"
        @change="applySummaryTimeout"
        class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
      >
        <option :value="0">{{ t("settings.model.summaryTimeoutDefault") }}</option>
        <option v-for="sec in [90, 120, 180, 240, 300, 600]" :key="sec" :value="sec">
          {{ t("settings.model.summaryTimeoutSecs", { secs: sec }) }}
        </option>
      </select>
      <HelpNote>{{ t("settings.model.summaryTimeoutNote") }}</HelpNote>
      <label class="block text-parchment/70 text-xs pt-1">{{ t("settings.model.recentTurns") }}</label>
      <select
        v-model.number="recentTurns"
        @change="applyRecentTurns"
        class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
      >
        <option :value="0">{{ t("settings.model.recentTurnsDefault") }}</option>
        <option v-for="n in [1, 2, 3, 5, 8, 12]" :key="n" :value="n">
          {{ t("settings.model.recentTurnsN", { turns: n }) }}
        </option>
      </select>
      <HelpNote>{{ t("settings.model.recentTurnsNote") }}</HelpNote>
      <span v-if="summaryStatus" class="text-xs text-parchment/60">{{ summaryStatus }}</span>
    </div>

    <!-- 利用量 (spec 30 Phase C)。このセッションの役割別累計・画像・合計。会話ログには出さない。 -->
    <SettingsUsagePanel :state="usage" />

    <!-- AI 編集用モデル (spec 29)。編集モードの ✨ と `play edit` が使う。ツール呼び出しが要る。 -->
    <div class="pt-3 border-t border-ash/60 space-y-2">
      <h4 class="text-parchment font-bold text-sm">{{ t("settings.model.editorHeading") }}</h4>
      <select
        v-model="editorProfileId"
        @change="applyEditorProfile"
        class="block w-full rounded bg-ash/40 px-2 py-1 text-sm text-parchment focus:outline-none"
      >
        <option value="">{{ t("settings.model.editorSameAsGm") }}</option>
        <option v-for="p in profiles" :key="p.id" :value="p.id">
          {{ p.name }}（{{ p.model || t("settings.model.modelUnset") }}）
        </option>
      </select>
      <p v-if="editorEnvModel" class="text-warn/90 text-xs">
        {{ t("settings.model.editorEnvHint", { model: editorEnvModel }) }}
      </p>
      <HelpNote>{{ t("settings.model.editorNote") }}</HelpNote>
      <span v-if="editorStatus" class="text-xs text-parchment/60">{{ editorStatus }}</span>
    </div>
  </section>
</template>
