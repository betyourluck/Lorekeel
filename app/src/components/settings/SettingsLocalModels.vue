<script setup lang="ts">
/**
 * 設定 > AIモデル > ローカルモデル (試験的。spec 43 D7)。
 *
 * **外へ出るのは「ダウンロード」と「推論サーバーを取得」を押したときだけ。** 開いただけでは手元のファイルしか
 * 見ない。取得はこの画面を閉じても backend で続き、開き直せば今の進みが出る。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { t } from "../../i18n";
import {
  downloadPercent,
  failureText,
  formatSize,
  parseModelUrl,
  placementText,
  RECOMMENDED,
  reportText,
  sameModel,
  type LocalLlmView,
  type LocalModelRef,
  type LocalModelTrash,
  type LocalModelView,
} from "../../localModels";
import { useGameStore } from "../../stores/game";
import HelpNote from "../HelpNote.vue";

const emit = defineEmits<{ (e: "register", model: LocalModelRef): void }>();
const game = useGameStore();

const view = ref<LocalLlmView | null>(null);
const error = ref("");
const status = ref("");
const repo = ref("");
const file = ref("");

const ref_ = (m: LocalModelRef): LocalModelRef => ({ repo: m.repo, file: m.file });

/** command を呼び、失敗はこの区画に出す。 */
async function guard(run: () => Promise<void>): Promise<void> {
  error.value = "";
  status.value = "";
  try {
    await run();
  } catch (e) {
    error.value = String(e);
  }
}

async function refresh(): Promise<void> {
  view.value = await invoke<LocalLlmView>("local_llm_view");
}

// 進みは読み直しで追う。取得中は 1 秒、それ以外はサーバーの起動と停止を拾うだけなので 5 秒。
let timer: ReturnType<typeof setTimeout> | undefined;
let alive = true;
async function poll(): Promise<void> {
  try {
    await refresh();
  } catch (e) {
    error.value = String(e);
  }
  clearTimeout(timer); // 押した直後の poll と重なっても、待ちは 1 本
  if (alive) timer = setTimeout(poll, downloading.value ? 1000 : 5000);
}
onMounted(poll);
onBeforeUnmount(() => {
  alive = false;
  clearTimeout(timer);
});

/** URL を貼ったら 2 つの欄へ割る。 */
watch([repo, file], ([r, f]) => {
  const parsed = parseModelUrl(r) ?? parseModelUrl(f);
  if (!parsed) return;
  repo.value = parsed.repo;
  file.value = parsed.file;
});

const runtime = computed(() => view.value?.runtime ?? null);
const download = computed(() => view.value?.download ?? null);
const downloading = computed(() => download.value?.state === "running");
const canStart = computed(() => runtime.value !== null && !downloading.value);
const percent = computed(() => (download.value ? downloadPercent(download.value) : null));
const failure = computed(() => (download.value?.failure ? failureText(download.value.failure) : null));
const target = computed(() =>
  download.value?.step === "model" && download.value.model ? download.value.model.file : t("localModels.runtimeName"),
);
/** 別々のローカルモデルが割り当たっている = 呼ぶたびに読み込み直す。 */
const swapping = computed(() => (view.value?.models ?? []).filter((m) => m.inUse).length > 1);
const installed = (m: LocalModelRef) => (view.value?.models ?? []).some((x) => x.present && sameModel(x, m));

/** 取得を始める。**呼び出し元は押したときのボタンだけ。** */
async function start(model: LocalModelRef | null): Promise<void> {
  await guard(async () => {
    const outcome = await invoke<string>("local_llm_download", { model });
    if (outcome !== "started") error.value = t(`localModels.start.${outcome}`);
    clearTimeout(timer);
    await poll(); // 5 秒の待ちに入っていても、すぐ進みを追い始める
  });
}

async function act(cmd: string, args: Record<string, unknown> = {}): Promise<void> {
  await guard(async () => {
    try {
      await invoke(cmd, args);
    } finally {
      await refresh();
    }
  });
}

/** 書けなければ、読み直した値 (元のまま) へチェックを戻す。 */
async function setGpu(box: HTMLInputElement): Promise<void> {
  await act("local_llm_set_gpu", { useGpu: box.checked });
  box.checked = view.value?.useGpu ?? box.checked;
}

async function trash(m: LocalModelView): Promise<void> {
  const message = t("localModels.trashConfirm", { file: m.file, size: formatSize(m.bytes) });
  if (!(await game.askConfirm(message, t("localModels.trash")))) return;
  await guard(async () => {
    const r = await invoke<LocalModelTrash>("local_llm_trash", { model: ref_(m) });
    await refresh();
    if (r.outcome === "in_use") error.value = t("localModels.inUseHint");
    if (r.outcome === "failed") error.value = t("localModels.trashFailed", { detail: r.detail });
  });
}

/** 報告用の文。写せない環境でも読めるよう、画面にも出す。 */
const report = ref("");
async function copyReport(): Promise<void> {
  await guard(async () => {
    await refresh();
    if (!view.value) return;
    report.value = reportText(view.value);
    try {
      await navigator.clipboard.writeText(report.value);
      status.value = t("localModels.reportCopied");
    } catch {
      status.value = t("localModels.reportManual");
    }
  });
}
</script>

<template>
  <div class="space-y-3 text-xs text-parchment/70" data-testid="local-models">
    <p>{{ t("localModels.intro") }}</p>
    <p class="text-warn/90" data-testid="local-experimental">{{ t("localModels.experimental") }}</p>
    <HelpNote>{{ t("localModels.speed") }}</HelpNote>

    <!-- 進みと結末 -->
    <div v-if="download" class="space-y-1 rounded border border-ash/60 p-2" data-testid="local-download">
      <template v-if="download.state === 'running'">
        <div class="flex items-center gap-2">
          <span class="min-w-0 flex-1 truncate">{{ t("localModels.downloading", { name: target }) }}</span>
          <span>{{ formatSize(download.done) }}{{ download.total ? ` / ${formatSize(download.total)}` : "" }}</span>
          <button class="rounded bg-ash/60 hover:bg-ash px-2 py-0.5 text-parchment" @click="act('local_llm_cancel')">
            {{ t("localModels.cancel") }}
          </button>
        </div>
        <div class="h-1.5 w-full overflow-hidden rounded bg-ash" role="progressbar" aria-valuemin="0" aria-valuemax="100"
          :aria-valuenow="percent ?? undefined">
          <div class="h-full bg-ember" :style="{ width: `${percent ?? 0}%` }"></div>
        </div>
        <p class="text-parchment/50">{{ t("localModels.keepsGoing") }}</p>
      </template>
      <div v-else class="flex items-start gap-2">
        <p class="min-w-0 flex-1 break-words" :class="download.state === 'failed' ? 'text-warn' : ''">
          <template v-if="failure">
            {{ t(failure.key, failure.params) }}
            <span v-if="download.failure?.detail" class="text-parchment/50">{{ download.failure.detail }}</span>
          </template>
          <template v-else>{{ t("localModels.done", { name: target }) }}</template>
        </p>
        <button class="rounded px-2 py-0.5 text-parchment/60 hover:text-parchment" @click="act('local_llm_dismiss')">
          {{ t("localModels.dismiss") }}
        </button>
      </div>
    </div>

    <p v-if="error" class="break-words text-warn" data-testid="local-error">{{ error }}</p>

    <template v-if="view">
      <!-- 入れたモデル -->
      <h5 class="font-bold text-parchment">{{ t("localModels.installedTitle") }}</h5>
      <p v-if="view.catalogError" class="text-warn">{{ t("localModels.catalogError", { detail: view.catalogError }) }}</p>
      <p v-else-if="view.models.length === 0" class="text-parchment/50">{{ t("localModels.none") }}</p>
      <p v-if="swapping" class="text-warn/90" data-testid="local-swapping">{{ t("localModels.swapping") }}</p>
      <div v-for="m in view.models" :key="`${m.repo}/${m.file}`" class="space-y-1 rounded bg-ash/30 p-2" data-testid="local-model">
        <div class="flex items-baseline gap-2">
          <span class="min-w-0 flex-1 truncate text-parchment" :title="`${m.repo}/${m.file}`">{{ m.file }}</span>
          <span class="shrink-0">{{ formatSize(m.bytes) }}</span>
        </div>
        <p v-if="!m.present" class="text-warn">{{ t("localModels.fileMissing") }}</p>
        <p v-if="m.running && placementText(m.placement)" :class="placementText(m.placement)!.warn ? 'text-warn' : ''">
          {{ t(placementText(m.placement)!.key, placementText(m.placement)!.params) }}
        </p>
        <p v-else-if="m.running">{{ t("localModels.serverRunning") }}</p>
        <div class="flex flex-wrap gap-2">
          <button v-if="m.present" class="rounded bg-ember/80 hover:bg-ember px-2 py-0.5 font-bold text-ink"
            @click="emit('register', ref_(m))">{{ t("localModels.register") }}</button>
          <button v-if="m.running" class="rounded bg-ash/60 hover:bg-ash px-2 py-0.5 text-parchment"
            :title="t('localModels.stopTitle')" @click="act('local_llm_stop', { model: ref_(m) })">
            {{ t("localModels.stop") }}
          </button>
          <button class="rounded px-2 py-0.5 text-parchment/60 hover:text-warn disabled:opacity-40" :disabled="m.inUse"
            :title="m.inUse ? t('localModels.inUseHint') : ''" @click="trash(m)">{{ t("localModels.trash") }}</button>
          <span v-if="m.inUse" class="text-parchment/50">{{ t("localModels.inUse") }}</span>
        </div>
      </div>

      <!-- 推論サーバーと GPU -->
      <p v-if="!runtime" class="text-warn">{{ t("localModels.failure.unsupported") }}</p>
      <div v-else-if="!runtime.installed" class="flex flex-wrap items-center gap-2">
        <span>{{ t("localModels.runtimeMissing", { version: runtime.version }) }}</span>
        <button class="rounded bg-ash/60 hover:bg-ash px-2 py-0.5 text-parchment disabled:opacity-40" :disabled="!canStart"
          data-testid="local-get-runtime" @click="start(null)">
          {{ t("localModels.getRuntime", { size: formatSize(runtime.bytes) }) }}
        </button>
      </div>
      <label class="flex items-center gap-2">
        <input type="checkbox" class="accent-ember" :checked="view.useGpu" :disabled="view.settingsError !== null"
          data-testid="local-gpu" @change="setGpu($event.target as HTMLInputElement)" />
        {{ t("localModels.useGpu") }}
      </label>
      <p v-if="view.settingsError" class="text-warn">{{ t("localModels.settingsError", { detail: view.settingsError }) }}</p>
      <HelpNote>{{ t("localModels.useGpuHint") }}</HelpNote>

      <!-- ダウンロード -->
      <template v-if="runtime">
        <h5 class="font-bold text-parchment">{{ t("localModels.addTitle") }}</h5>
        <p>
          {{ t("localModels.sources") }}
          <span v-if="!runtime.installed">{{ t("localModels.runtimeAlso", { size: formatSize(runtime.bytes) }) }}</span>
        </p>
        <div v-for="r in RECOMMENDED" :key="r.file" class="flex items-center gap-2" data-testid="local-recommended">
          <span class="min-w-0 flex-1 truncate" :title="`${r.repo}/${r.file}`">{{ r.label }}（{{ formatSize(r.bytes) }}）</span>
          <span v-if="installed(r)" class="text-parchment/50">{{ t("localModels.alreadyInstalled") }}</span>
          <button v-else class="rounded bg-ash/60 hover:bg-ash px-2 py-0.5 text-parchment disabled:opacity-40"
            :disabled="!canStart" @click="start(ref_(r))">{{ t("localModels.download") }}</button>
        </div>
        <div class="flex flex-wrap items-end gap-2">
          <label class="min-w-0 flex-1">
            {{ t("localModels.repo") }}
            <input v-model="repo" placeholder="owner/name" data-testid="local-repo"
              class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
          </label>
          <label class="min-w-0 flex-1">
            {{ t("localModels.file") }}
            <input v-model="file" placeholder="model.gguf" data-testid="local-file"
              class="mt-1 block w-full rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none" />
          </label>
          <button class="rounded bg-ash/60 hover:bg-ash px-3 py-1 text-parchment disabled:opacity-40"
            :disabled="!canStart || !repo.trim() || !file.trim()" data-testid="local-typed"
            @click="start({ repo: repo.trim(), file: file.trim() })">{{ t("localModels.download") }}</button>
        </div>
        <p class="text-parchment/50">{{ t("localModels.typedHint") }}</p>
      </template>

      <!-- 報告 -->
      <p v-if="view.lastFailure" class="break-words text-warn">
        {{ t("localModels.lastFailure", { file: view.lastFailure.model.file, detail: view.lastFailure.detail }) }}
      </p>
      <div class="flex flex-wrap items-center gap-2">
        <button class="rounded bg-ash/60 hover:bg-ash px-2 py-0.5 text-parchment" data-testid="local-report" @click="copyReport">
          {{ t("localModels.report") }}
        </button>
        <span>{{ status || t("localModels.reportHint") }}</span>
      </div>
      <pre v-if="report" class="select-text whitespace-pre-wrap break-words rounded bg-ash/30 p-2">{{ report }}</pre>
    </template>
  </div>
</template>
