/** 設定ダイアログの状態: AI モデル タブの利用量の表 (spec 30 Phase C)。単価は登録モデルから引く。 */
import { ref, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { t } from "../../i18n";
import type { AiModelProfile } from "../../stores/game";
import {
  costOf,
  formatUsd,
  pricingFor,
  type CostView,
  type RoleUsage,
  type UsageSnapshot,
} from "../../usage";

export function useUsagePanel(profiles: Ref<AiModelProfile[]>) {
  // spec 30 Phase C: このセッションの利用量 (役割別・画像・合計)。開いたときと「更新」で取り直す。
  const usage = ref<UsageSnapshot | null>(null);
  async function loadUsage() {
    try {
      usage.value = await invoke<UsageSnapshot>("usage_snapshot");
    } catch {
      usage.value = null;
    }
  }
  const USAGE_ROLES = ["gm", "summary", "epilogue", "editor", "image_prompt", "extract", "illustration"];
  function roleLabel(role: string): string {
    return USAGE_ROLES.includes(role) ? t(`settings.usage.roles.${role}`) : role;
  }
  function costText(c: CostView): string {
    switch (c.kind) {
      case "reported":
        return formatUsd(c.usd);
      case "partial":
        return `${formatUsd(c.usd)} (${t("settings.usage.partial", { reported: c.reported, requests: c.requests })})`;
      case "estimated":
        return `≈ ${formatUsd(c.usd)}`;
      default:
        return "-";
    }
  }
  // spec 30 追補: その model_id を持つ登録モデルのコンテキスト長 (無ければ undefined = 表示なし)。
  function contextFor(modelId: string): number | undefined {
    const id = modelId.trim();
    return profiles.value.find((p) => p.contextTokens && p.model.trim() === id)?.contextTokens;
  }
  function costLabel(r: RoleUsage): string {
    return costText(costOf(r.ledger, pricingFor(r.model_id, profiles.value)));
  }
  // 合計の金額: 出せる役割だけ足す。出せない役割が 1 つでもあれば「≥」で下限であることを示す
  // (見積もれない分を 0 と見せると、合計が本当の額より小さいのに確定値に見える)。
  function totalCostLabel(): string {
    if (!usage.value) return "-";
    let sum = 0;
    let any = false;
    let missing = false;
    for (const r of usage.value.llm) {
      const c = costOf(r.ledger, pricingFor(r.model_id, profiles.value));
      if (c.kind === "none") {
        missing = true;
        continue;
      }
      sum += c.usd;
      any = true;
    }
    if (!any) return "-";
    return `${missing ? "≥ " : "≈ "}${formatUsd(sum)}`;
  }

  return {
    usage,
    loadUsage,
    roleLabel,
    contextFor,
    costLabel,
    totalCostLabel,
  };
}

export type UsagePanel = ReturnType<typeof useUsagePanel>;
