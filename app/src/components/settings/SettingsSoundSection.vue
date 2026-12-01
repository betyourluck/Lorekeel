<script setup lang="ts">
/** 設定 > サウンド: 音量・卓のマイク選択・読み上げ (TTS)。状態は useSoundSettings (SettingsDialog が持つ)。 */
import type { PropType } from "vue";

import { t } from "../../i18n";
import { useGameStore } from "../../stores/game";
import * as tts from "../../tts";
import type { SoundSettings } from "./useSoundSettings";

const props = defineProps({ state: { type: Object as PropType<SoundSettings>, required: true } });
const game = useGameStore();
const {
  micDevices,
  micDevice,
  micLabelsHidden,
  refreshMicDevices,
  applyMicDevice,
  voice,
  voiceList,
  voiceStatus,
  voiceBusy,
  voiceNeedsServer,
  voiceHasList,
  voiceHasPitch,
  persistVoice,
  onVoiceEngineChange,
  onVoiceUrlChange,
  orphanSpeaker,
  loadVoiceList,
  testVoice,
  resetVoice,
} = props.state;
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.sound.heading") }}</h3>
    <label class="flex items-center gap-2 text-sm text-parchment/70">
      <input
        type="checkbox"
        class="accent-ember"
        :checked="game.audioMuted"
        @change="game.setAudioMuted(($event.target as HTMLInputElement).checked)"
      />
      {{ t("settings.sound.mute") }}
    </label>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.sound.volume", { value: game.audioVolume }) }}
      <input
        type="range"
        min="0"
        max="100"
        step="5"
        :value="game.audioVolume"
        :disabled="game.audioMuted"
        class="mt-2 block w-64 accent-ember disabled:opacity-40"
        @input="game.setAudioVolume(+($event.target as HTMLInputElement).value)"
      />
    </label>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.sound.note") }}
    </p>

    <!-- 卓の音声 (spec 23 Phase D)。複数マイクを挿した端末でどれを使うか。 -->
    <hr class="border-ash/40" />
    <h3 class="text-parchment font-bold pt-1">{{ t("settings.mic.heading") }}</h3>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.mic.device") }}
      <span class="mt-1 flex items-center gap-2">
        <select
          v-model="micDevice"
          class="w-64 rounded border border-ash bg-ash/30 px-2 py-1 text-sm"
          @change="applyMicDevice"
        >
          <option value="">{{ t("settings.mic.deviceDefault") }}</option>
          <option v-for="d in micDevices" :key="d.deviceId" :value="d.deviceId">
            {{ d.label || t("settings.mic.unnamed") }}
          </option>
        </select>
        <button
          class="rounded border border-ash px-2 py-1 text-xs hover:bg-ash/40"
          @click="refreshMicDevices"
        >
          {{ t("settings.voice.loadVoices") }}
        </button>
      </span>
    </label>
    <p class="text-parchment/40 text-xs">{{ t("settings.mic.note") }}</p>
    <p v-if="micLabelsHidden" class="text-ember text-xs">{{ t("settings.mic.needPermission") }}</p>

    <!-- 読み上げ (TTS)。プレイヤー側のチェックボックス一本で有効化 (imageGen と同型。
         旧 use_tts 作者ゲートは 2026-08-31 撤去)。 -->
    <hr class="border-ash/40" />
    <h3 class="text-parchment font-bold pt-1">{{ t("settings.voice.heading") }}</h3>
    <label class="flex items-center gap-2 text-sm text-parchment/70">
      <input
        type="checkbox"
        class="accent-ember"
        :checked="game.ttsFeature"
        @change="game.setTtsFeature(($event.target as HTMLInputElement).checked)"
      />
      {{ t("settings.voice.enabled") }}
    </label>
    <p class="text-parchment/50 text-xs leading-relaxed">{{ t("settings.voice.enabledNote") }}</p>

    <label class="block text-sm text-parchment/70">
      {{ t("settings.voice.engine") }}
      <select
        v-model="voice.engine"
        class="mt-1 block w-64 rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
        @change="onVoiceEngineChange"
      >
        <option value="webSpeech">{{ t("settings.voice.engineWebSpeech") }}</option>
        <option value="voicevox">{{ t("settings.voice.engineVoicevox") }}</option>
        <option value="aivisSpeech">{{ t("settings.voice.engineAivis") }}</option>
        <option value="openaiCompatible">{{ t("settings.voice.engineOpenai") }}</option>
      </select>
    </label>
    <p class="text-parchment/40 text-xs">
      {{ voiceNeedsServer ? t("settings.voice.serverNote") : t("settings.voice.webSpeechNote") }}
    </p>

    <label v-if="voiceNeedsServer" class="block text-sm text-parchment/70">
      {{ t("settings.voice.serverUrl") }}
      <input
        v-model="voice.serverUrl"
        type="text"
        :placeholder="tts.DEFAULT_SERVER_URL[voice.engine]"
        class="mt-1 block w-full rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
        @change="onVoiceUrlChange"
      />
    </label>
    <p v-if="voice.engine === 'openaiCompatible'" class="text-warn/70 text-xs leading-relaxed">
      {{ t("settings.voice.openaiNote") }}
    </p>
    <label v-if="voice.engine === 'openaiCompatible'" class="block text-sm text-parchment/70">
      {{ t("settings.voice.model") }}
      <input
        v-model="voice.model"
        type="text"
        placeholder="irodori-tts"
        class="mt-1 block w-full rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
        @change="persistVoice"
      />
      <span class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.modelNote") }}</span>
    </label>
    <!-- 1 文の待ち時間 (spec 36 D6)。0 = 既定 (backend の 120 秒)。初回のモデル読み込みは試聴が温める。 -->
    <label v-if="voice.engine === 'openaiCompatible'" class="block text-sm text-parchment/70">
      {{ t("settings.voice.timeout") }}
      <select
        v-model.number="voice.timeoutSecs"
        class="mt-1 block w-64 rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
        data-testid="voice-timeout"
        @change="persistVoice"
      >
        <option :value="0">{{ t("settings.voice.timeoutDefault") }}</option>
        <option v-for="sec in [60, 180, 300, 600]" :key="sec" :value="sec">
          {{ t("settings.voice.timeoutSecs", { secs: sec }) }}
        </option>
      </select>
      <span class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.timeoutNote") }}</span>
    </label>

    <!-- 話者は**インラインのリストボックス** (size 付き)。ネイティブの select は
         ポップアップを OS が描くので CSS で高さを縛れず、話者が多いと画面外へ
         はみ出して下まで届かない。size を付けると枠内描画になり、高さ固定 +
         スクロールが効く。 -->
    <!-- 話者一覧を持たないエンジン (OpenAI 互換) は自由入力。voice の語彙は
         サーバー実装ごとに違い、共通の列挙 API が無い。 -->
    <label v-if="!voiceHasList" class="block text-sm text-parchment/70">
      {{ t("settings.voice.speakerFree") }}
      <input
        v-model="voice.speaker"
        type="text"
        placeholder="none"
        class="mt-1 block w-full rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
        @change="persistVoice"
      />
      <span class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.speakerFreeNote") }}</span>
    </label>
    <label v-else class="block text-sm text-parchment/70">
      {{ t("settings.voice.speaker") }}
      <select
        v-model="voice.speaker"
        size="8"
        class="mt-1 block w-full h-44 overflow-y-auto rounded bg-ink border border-ash/60 px-1 py-1 text-parchment"
        @change="persistVoice"
      >
        <option value="">{{ t("settings.voice.speakerAuto") }}</option>
        <option v-if="orphanSpeaker" :value="orphanSpeaker" :title="orphanSpeaker">{{ orphanSpeaker }}</option>
        <!-- 話者名は長くなりうる (「れな(現実20代女子AIボイチェン@…」等)。option は
             折り返さず切れるので、全文は title (hover) で読めるようにする。 -->
        <option v-for="v in voiceList" :key="v.id" :value="v.id" :title="v.label">{{ v.label }}</option>
      </select>
    </label>
    <button
      v-if="voiceHasList"
      type="button"
      class="px-2 py-1 text-xs rounded bg-ash/40 text-parchment/80 hover:bg-ash/60 disabled:opacity-40"
      :disabled="voiceBusy"
      @click="loadVoiceList"
    >
      {{ t("settings.voice.loadVoices") }}
    </button>

    <!-- 読み上げる範囲 (spec 35)。台詞だけなら地の文を読まない。 -->
    <label class="block text-sm text-parchment/70">
      {{ t("settings.voice.scope") }}
      <select
        v-model="voice.scope"
        class="mt-1 block w-64 rounded bg-ink border border-ash/60 px-2 py-1 text-parchment"
        data-testid="voice-scope"
        @change="persistVoice"
      >
        <option value="all">{{ t("settings.voice.scopeAll") }}</option>
        <option value="dialogue">{{ t("settings.voice.scopeDialogue") }}</option>
      </select>
      <span v-if="voice.scope === 'dialogue'" class="block mt-1 text-parchment/40 text-xs">{{ t("settings.voice.scopeNote") }}</span>
    </label>

    <!-- キャラクターの声 (spec 35) は会話ペイン右下の読み上げの操作から開く (ユーザーFB 2026-10-15)。 -->
    <p class="text-parchment/50 text-xs" data-testid="character-voices-moved">{{ t("settings.voice.charactersMoved") }}</p>

    <label class="block text-sm text-parchment/70">
      {{ t("settings.voice.rate", { value: voice.rate.toFixed(1) }) }}
      <input
        v-model.number="voice.rate"
        type="range" min="0.5" max="2" step="0.1"
        class="mt-1 block w-64 accent-ember"
        @change="persistVoice"
      />
    </label>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.voice.pitch", { value: voice.pitch.toFixed(1) }) }}
      <input
        v-model.number="voice.pitch"
        type="range" min="-1" max="1" step="0.1"
        :disabled="!voiceHasPitch"
        class="mt-1 block w-64 accent-ember disabled:opacity-30"
        @change="persistVoice"
      />
    </label>
    <p
      v-if="voice.engine === 'aivisSpeech' && voice.pitch !== 0"
      class="text-warn/80 text-xs"
    >
      {{ t("settings.voice.pitchWarnAivis") }}
    </p>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.voice.volume", { value: Math.round(voice.volume * 100) }) }}
      <input
        v-model.number="voice.volume"
        type="range" min="0" max="1" step="0.05"
        :disabled="!voiceHasPitch"
        class="mt-1 block w-64 accent-ember disabled:opacity-30"
        @change="persistVoice"
      />
    </label>

    <div class="flex items-center gap-2">
      <button
        type="button"
        class="px-3 py-1 text-sm rounded bg-ember/80 text-ink font-bold hover:bg-ember disabled:opacity-40"
        :disabled="voiceBusy"
        @click="testVoice"
      >
        {{ t("settings.voice.test") }}
      </button>
      <button
        type="button"
        class="px-2 py-1 text-xs rounded bg-ash/40 text-parchment/80 hover:bg-ash/60"
        @click="resetVoice"
      >
        {{ t("settings.voice.reset") }}
      </button>
      <span v-if="voiceStatus" class="text-xs text-parchment/60 break-all">{{ voiceStatus }}</span>
    </div>
  </section>
</template>
