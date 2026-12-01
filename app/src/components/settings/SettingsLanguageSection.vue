<script setup lang="ts">
/** 設定 > 言語設定: UI と却下理由の表示言語。 */
import { t, setLocale, locale, type Locale } from "../../i18n";

// --- 言語設定 ---
// UI ロケールは i18n の共有 ref に一元化 (localStorage kataribe.lang と同期)。select は
// locale を直接 v-model し、変更で setLocale → UI が即時に切り替わる。engine 由来メッセージ
// (却下理由) は従来どおり次の new_game で反映される (lang を new_game 時に backend へ渡す経路)。
const lang = locale;
function applyLang() {
  setLocale(lang.value as Locale);
}
</script>

<template>
  <section class="space-y-3">
    <h3 class="text-parchment font-bold">{{ t("settings.language") }}</h3>
    <label class="block text-sm text-parchment/70">
      {{ t("settings.displayLanguage") }}
      <select
        v-model="lang"
        class="mt-1 block w-40 rounded bg-ash/40 px-2 py-1 text-parchment focus:outline-none"
        @change="applyLang"
      >
        <option value="ja">日本語</option>
        <option value="en">English</option>
      </select>
    </label>
    <p class="text-parchment/40 text-xs">
      {{ t("settings.languageNote") }}
    </p>
  </section>
</template>
