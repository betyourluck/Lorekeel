<script setup lang="ts">
/** 設定 > 画像生成 / 挿絵 (spec 24)。状態は useImageSettings (SettingsDialog が持つ)。 */
import { defineAsyncComponent, type PropType } from "vue";

import { t } from "../../i18n";
import {
  DEFAULT_BASE_URL,
  DEFAULT_MODEL,
  supportsDetail,
  supportsHighestDetail,
  supportsNegative,
  withWorkflowIndex,
  withWorkflowName,
  withWorkflowText,
  type ImageGenSettings,
  type ImageProvider,
  type ProviderSlot,
} from "../../imageGen";
import { useGameStore } from "../../stores/game";
import type { ImageSettings } from "./useImageSettings";

// CodeMirror は重い (+400KB raw)。**値の import は動的だけ**にして、設定を開かない
// セッションでは一切ロードしない (TTS の `@aituber-onair/voice` と同じ規律)。
const CodeEditor = defineAsyncComponent(() => import("../CodeEditor.vue"));

const props = defineProps({ state: { type: Object as PropType<ImageSettings>, required: true } });
const game = useGameStore();
const {
  img,
  setImg,
  slot,
  setSlot,
  onImageProviderChange,
  imageKeys,
  imageKeyStatus,
  saveImageKey,
  imageProbeStatus,
  imageProbing,
  probeImageGen,
  defaultImageDir,
  insertGenericWorkflow,
  workflowSlotIndexes,
  workflowSlotLabel,
  workflowIgnoresSheets,
  workflowIgnoresSeed,
  workflowIgnoresNegative,
  sheets,
  sheetsError,
  refreshSheets,
  sheetSkipLabel,
  openSheetsFolder,
} = props.state;
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.image.heading") }}</h3>
    <p class="text-parchment/60 text-sm">{{ t("settings.image.intro") }}</p>
    <label class="flex items-center gap-2 text-sm text-parchment/70">
      <input
        type="checkbox"
        class="accent-ember"
        :checked="img.enabled"
        @change="setImg({ enabled: ($event.target as HTMLInputElement).checked })"
      />
      {{ t("settings.image.enabled") }}
    </label>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.image.provider") }}
      <select
        :value="img.provider"
        class="mt-1 block w-56 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="onImageProviderChange(($event.target as HTMLSelectElement).value as ImageProvider)"
      >
        <option value="openai">{{ t("settings.image.providerOpenai") }}</option>
        <option value="gemini">{{ t("settings.image.providerGemini") }}</option>
        <option value="comfy">{{ t("settings.image.providerComfy") }}</option>
        <option value="meta">{{ t("settings.image.providerMeta") }}</option>
        <option value="xai">{{ t("settings.image.providerXai") }}</option>
      </select>
    </label>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.image.baseUrl") }}
      <input
        :value="slot.baseUrl"
        :placeholder="DEFAULT_BASE_URL[img.provider]"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="setSlot({ baseUrl: ($event.target as HTMLInputElement).value })"
      />
    </label>
    <label v-if="img.provider !== 'comfy'" class="block text-sm text-parchment/70">
      {{ t("settings.image.model") }}
      <input
        :value="slot.model"
        :placeholder="DEFAULT_MODEL[img.provider]"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="setSlot({ model: ($event.target as HTMLInputElement).value })"
      />
    </label>
    <div v-if="img.provider !== 'comfy'" class="space-y-1">
      <label class="block text-sm text-parchment/70">
        {{ t("settings.image.apiKey") }}
        <input
          v-model="imageKeys[img.provider]"
          type="password"
          :placeholder="t('settings.model.apiKeyPlaceholder')"
          class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
          @change="saveImageKey"
        />
      </label>
      <p class="text-parchment/40 text-xs">{{ imageKeyStatus || t("settings.image.keyNote") }}</p>
    </div>
    <div class="flex flex-wrap gap-3">
      <label class="block text-sm text-parchment/70">
        {{ t("settings.image.shape") }}
        <select
          :value="img.shape"
          class="mt-1 block w-36 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
          @change="setImg({ shape: ($event.target as HTMLSelectElement).value as ImageGenSettings['shape'] })"
        >
          <option value="square">{{ t("settings.image.shapeSquare") }}</option>
          <option value="landscape">{{ t("settings.image.shapeLandscape") }}</option>
          <option value="portrait">{{ t("settings.image.shapePortrait") }}</option>
        </select>
      </label>
      <label
        class="block text-sm text-parchment/70"
        :class="{ 'opacity-40': !supportsDetail(img.provider) }"
        :title="supportsDetail(img.provider) ? undefined : t('settings.image.detailNotSupported')"
      >
        {{ t("settings.image.detail") }}
        <select
          :value="img.detail"
          :disabled="!supportsDetail(img.provider)"
          class="mt-1 block w-44 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
          @change="setImg({ detail: ($event.target as HTMLSelectElement).value as ImageGenSettings['detail'] })"
        >
          <option value="standard">{{ t("settings.image.detailStandard") }}</option>
          <option value="high">{{ t("settings.image.detailHigh") }}</option>
          <option v-if="supportsHighestDetail(img.provider)" value="highest">{{ t("settings.image.detailHighest") }}</option>
        </select>
      </label>
      <label class="block text-sm text-parchment/70">
        {{ t("settings.image.style") }}
        <select
          :value="slot.style"
          class="mt-1 block w-44 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
          @change="setSlot({ style: ($event.target as HTMLSelectElement).value as ProviderSlot['style'] })"
        >
          <option value="">{{ t("settings.image.styleAuto", { style: img.provider === 'comfy' ? t('settings.image.styleTags') : t('settings.image.styleProse') }) }}</option>
          <option value="prose">{{ t("settings.image.styleProse") }}</option>
          <option value="tags">{{ t("settings.image.styleTags") }}</option>
        </select>
      </label>
    </div>
    <!-- seed 固定 (spec 27 B-4): 参照やプロンプトを差し替えて比べるための道具。
         seed を持つのは ComfyUI だけなので、他プロバイダでは無効表示にする
         (押せるのに効かない状態を作らない = ネガティブ欄と同じ流儀)。 -->
    <div class="flex items-end gap-3" :class="{ 'opacity-40': img.provider !== 'comfy' }">
      <label class="flex items-center gap-2 text-sm text-parchment/70">
        <input
          type="checkbox"
          :checked="img.lockSeed"
          :disabled="img.provider !== 'comfy'"
          class="accent-ember"
          @change="setImg({ lockSeed: ($event.target as HTMLInputElement).checked })"
        />
        {{ t("settings.image.lockSeed") }}
      </label>
      <label class="text-sm text-parchment/70">
        {{ t("settings.image.seed") }}
        <input
          type="number"
          min="0"
          :value="img.seed"
          :disabled="img.provider !== 'comfy' || !img.lockSeed"
          class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none disabled:opacity-50"
          @change="setImg({ seed: Math.max(0, Math.floor(Number(($event.target as HTMLInputElement).value) || 0)) })"
        />
      </label>
    </div>
    <p class="text-xs text-parchment/40 -mt-1">{{ t("settings.image.lockSeedHint") }}</p>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.image.userPrefix") }}
      <input
        :value="img.userPrefix"
        :placeholder="t('settings.image.userPrefixPlaceholder')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="setImg({ userPrefix: ($event.target as HTMLInputElement).value })"
      />
    </label>
    <label class="block text-sm text-parchment/70" :class="{ 'opacity-40': !supportsNegative(img.provider) }">
      {{ t("settings.image.negative") }}
      <input
        :value="slot.negative"
        :disabled="!supportsNegative(img.provider)"
        :placeholder="supportsNegative(img.provider) ? 'lowres, bad anatomy' : t('settings.image.negativeUnsupported')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none disabled:cursor-not-allowed"
        @change="setSlot({ negative: ($event.target as HTMLInputElement).value })"
      />
    </label>
    <div v-if="img.provider === 'comfy'" class="space-y-1">
      <div class="block text-sm text-parchment/70">
        {{ t("settings.image.workflow") }}
        <!-- 保管枠 (3 つまで)。選んだ枠が下のエディタに出て、生成にもそれが使われる。 -->
        <div class="mt-1 flex flex-wrap items-center gap-1" role="radiogroup" data-testid="workflow-slots">
          <button
            v-for="i in workflowSlotIndexes"
            :key="i"
            type="button"
            role="radio"
            :aria-checked="slot.workflowIndex === i"
            class="max-w-[10rem] truncate rounded px-2 py-0.5 text-xs transition-colors"
            :class="
              slot.workflowIndex === i
                ? 'bg-ember/80 text-ink'
                : 'bg-ash/40 text-parchment/70 hover:bg-ash/70'
            "
            :title="t('settings.image.workflowSlot', { n: i + 1 })"
            data-testid="workflow-slot"
            @click="setSlot(withWorkflowIndex(slot, i))"
          >
            {{ workflowSlotLabel(i) }}
          </button>
          <input
            :value="slot.workflowNames?.[slot.workflowIndex] ?? ''"
            :placeholder="t('settings.image.workflowName')"
            class="ml-1 min-w-0 flex-1 rounded bg-ash/40 px-2 py-0.5 text-xs text-parchment focus:outline-none"
            data-testid="workflow-name"
            @change="setSlot(withWorkflowName(slot, ($event.target as HTMLInputElement).value))"
          />
        </div>
        <span class="block text-parchment/40 text-xs mt-0.5">{{ t("settings.image.workflowSlotsNote") }}</span>
        <!-- spec 27 Phase C: 数百行の JSON を貼る欄なので、行番号・検索・構文エラーの
             lint が効く CodeMirror にする (%ref_1% を目で探す欄でもある)。 -->
        <CodeEditor
          class="mt-1"
          language="json"
          height="14rem"
          :model-value="slot.workflowJson"
          :placeholder="t('settings.image.workflowPlaceholder')"
          @update:model-value="setSlot(withWorkflowText(slot, $event))"
        />
      </div>
      <div class="flex items-center gap-2">
        <button
          class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
          @click="insertGenericWorkflow"
        >
          {{ t("settings.image.insertGeneric") }}
        </button>
        <span class="text-parchment/40 text-xs">{{ t("settings.image.workflowNote") }}</span>
      </div>
      <p v-if="workflowIgnoresSheets" class="text-xs text-ember">{{ t("settings.image.workflowNoRefs") }}</p>
      <p v-if="workflowIgnoresSeed" class="text-xs text-ember">{{ t("settings.image.workflowNoSeed") }}</p>
      <p v-if="workflowIgnoresNegative" class="text-xs text-ember">
        {{ t("settings.image.workflowNoNegative") }}
      </p>
    </div>
    <div class="flex flex-wrap gap-3 items-end">
      <label class="block text-sm text-parchment/70">
        {{ t("settings.image.timeout") }}
        <input
          type="number"
          min="0"
          :value="slot.timeoutSecs || ''"
          :placeholder="img.provider === 'comfy' ? '600' : img.provider === 'gemini' ? '90' : '120'"
          class="mt-1 block w-28 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
          @change="setSlot({ timeoutSecs: Number(($event.target as HTMLInputElement).value) || 0 })"
        />
      </label>
      <label class="block text-sm text-parchment/70 flex-1 min-w-[12rem]">
        {{ t("settings.image.opacity", { value: Math.round(img.opacity * 100) }) }}
        <input
          type="range"
          min="30"
          max="100"
          :value="Math.round(img.opacity * 100)"
          class="mt-1 block w-full accent-ember"
          @input="setImg({ opacity: Number(($event.target as HTMLInputElement).value) / 100 })"
        />
      </label>
    </div>
    <div class="flex items-center gap-2">
      <button
        class="rounded bg-ember/80 hover:bg-ember px-3 py-1 text-sm text-ink font-bold disabled:opacity-50"
        :disabled="imageProbing"
        @click="probeImageGen"
      >
        {{ imageProbing ? t("settings.image.probing") : t("settings.image.probe") }}
      </button>
      <span class="text-parchment/60 text-xs">{{ imageProbeStatus }}</span>
    </div>
    <h4 class="text-parchment/80 font-bold text-sm pt-2">{{ t("settings.image.sheetsHeading") }}</h4>
    <p class="text-parchment/60 text-xs">{{ t("settings.image.sheetsIntro") }}</p>
    <div v-if="!game.started" class="text-parchment/40 text-xs">{{ t("settings.image.sheetsNoGame") }}</div>
    <template v-else>
      <div class="flex items-center gap-2">
        <button class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80" @click="refreshSheets">
          {{ t("settings.image.sheetsRefresh") }}
        </button>
        <button
          class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
          :disabled="!sheets"
          :class="{ 'opacity-40': !sheets }"
          @click="openSheetsFolder"
        >
          {{ t("settings.log.openFolder") }}
        </button>
        <span v-if="sheetsError" class="text-ember text-xs">{{ sheetsError }}</span>
      </div>
      <ul v-if="sheets" class="text-xs text-parchment/70 space-y-0.5">
        <li v-for="[name, size] in sheets.picked" :key="'p' + name">
          <span class="text-glow">✓</span> {{ name }} <span class="text-parchment/40">({{ Math.round(size / 1024) }} KB)</span>
        </li>
        <li v-for="[name, reason] in sheets.skipped" :key="'s' + name" class="text-parchment/40">
          ✗ {{ name }} — {{ sheetSkipLabel(reason) }}
        </li>
        <li v-if="!sheets.picked.length && !sheets.skipped.length" class="text-parchment/40">
          {{ t("settings.image.sheetsNone", { dir: sheets.dir }) }}
        </li>
      </ul>
    </template>
    <h4 class="text-parchment/80 font-bold text-sm pt-2">{{ t("settings.image.folderHeading") }}</h4>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.image.folder") }}
      <input
        :value="img.folder"
        :placeholder="defaultImageDir || t('settings.log.folderPlaceholder')"
        class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="setImg({ folder: ($event.target as HTMLInputElement).value.trim() })"
      />
    </label>
    <div class="flex items-center gap-2">
      <button
        class="rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
        :disabled="!img.folder"
        :class="{ 'opacity-40': !img.folder }"
        @click="setImg({ folder: '' })"
      >
        {{ t("settings.log.resetDefault") }}
      </button>
      <button
        class="ml-auto rounded bg-ash/40 hover:bg-ash/70 px-3 py-1 text-sm text-parchment/80"
        @click="game.openImageFolder()"
      >
        {{ t("settings.log.openFolder") }}
      </button>
    </div>
    <p class="text-parchment/40 text-xs">{{ t("settings.image.note") }}</p>
  </section>
</template>
