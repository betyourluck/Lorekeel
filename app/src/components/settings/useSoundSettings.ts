/** 設定ダイアログの状態: サウンド タブ (卓のマイク選択・読み上げ)。 */
import { computed, ref } from "vue";

import { t } from "../../i18n";
import * as tts from "../../tts";
// 卓の音声 (mesh)。この file の `voice` は TTS 設定の ref なので別名で取る。
import { listMicDevices, micDeviceId, voice as voiceMesh } from "../../voice";

export function useSoundSettings() {
  // --- 卓のマイク選択 (spec 23 Phase D)。複数マイクを挿した端末でどれを使うか ---
  // ラベルは**マイク権限が降りるまで空**なので、名前が出ないときはその旨を案内する
  // (ブラウザ共通の仕様であって、こちらの不具合ではない)。
  const micDevices = ref<MediaDeviceInfo[]>([]);
  const micDevice = ref(micDeviceId());
  const micLabelsHidden = computed(
    () => micDevices.value.length > 0 && micDevices.value.every((d) => !d.label),
  );
  async function refreshMicDevices() {
    micDevices.value = await listMicDevices();
  }
  async function applyMicDevice() {
    await voiceMesh.setDevice(micDevice.value);
  }

  // --- 読み上げ (TTS) --------------------------------------------------------
  // 設定は localStorage に閉じる (backend も正本も関与しない = 提示層の設定)。
  const voice = ref<tts.TtsSettings>(tts.loadSettings());
  // 一覧はキャッシュから復元する。話者 ID だけ保存しても選択肢が無ければ select は
  // 空白に見える (開き直すと選択が消えたように見えた症状の正体)。
  const voiceList = ref<tts.VoiceOption[]>(tts.loadVoiceList(voice.value));
  const voiceStatus = ref("");
  const voiceBusy = ref(false);
  const voiceNeedsServer = computed(() => tts.needsServer(voice.value.engine));
  const voiceHasList = computed(() => tts.supportsVoiceList(voice.value.engine));
  const voiceHasPitch = computed(() => tts.supportsPitchAndVolume(voice.value.engine));

  function persistVoice() {
    tts.saveSettings(voice.value);
  }

  /** エンジンを変えたら話者と一覧を捨てる (別エンジンの ID は通用しない)。 */
  function onVoiceEngineChange() {
    voice.value.speaker = "";
    voice.value.serverUrl = "";
    voiceList.value = [];
    tts.clearVoiceList();
    voiceStatus.value = "";
    persistVoice();
  }

  /** サーバー URL を変えたら一覧は別サーバーのものになる → 捨てる。 */
  function onVoiceUrlChange() {
    voiceList.value = [];
    tts.clearVoiceList();
    persistVoice();
  }

  /**
   * 保存済みの話者が一覧に無いとき用のフォールバック選択肢。一覧を取り直す前でも
   * 「何が選ばれているか」が見える (空白の select を作らない)。
   */
  const orphanSpeaker = computed(() =>
    voice.value.speaker && !voiceList.value.some((v) => v.id === voice.value.speaker)
      ? voice.value.speaker
      : "",
  );

  /** 話者一覧の取得。ローカルエンジンはサーバーへ問い合わせるので失敗を表に出す。 */
  async function loadVoiceList() {
    voiceBusy.value = true;
    voiceStatus.value = "";
    try {
      voiceList.value = await tts.listVoices(voice.value);
      tts.saveVoiceList(voice.value, voiceList.value);
      voiceStatus.value = t("settings.voice.ok");
    } catch (e) {
      voiceStatus.value = t("settings.voice.failed", { msg: tts.describeError(e, t) });
    } finally {
      voiceBusy.value = false;
    }
  }

  /** 試聴。**失敗をそのまま見せる** (サーバー未起動を無音で誤魔化さない)。 */
  async function testVoice() {
    voiceBusy.value = true;
    voiceStatus.value = "";
    try {
      persistVoice();
      await tts.test(t("settings.voice.testSample"));
      voiceStatus.value = t("settings.voice.ok");
    } catch (e) {
      voiceStatus.value = t("settings.voice.failed", { msg: tts.describeError(e, t) });
    } finally {
      voiceBusy.value = false;
    }
  }

  function resetVoice() {
    voice.value = { ...tts.DEFAULT_SETTINGS };
    voiceList.value = [];
    tts.clearVoiceList();
    voiceStatus.value = "";
    persistVoice();
  }

  return {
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
  };
}

export type SoundSettings = ReturnType<typeof useSoundSettings>;
