// The strip under the model list: how hard the chosen model thinks, Ultra, Fast
// mode, and how much it can keep in mind.

import { canUseFastMode, kodeContextBudget, type KodeEffort, type KodeModelOption, type KodePlan } from "@repo/ai/lib/kode";
import { ChevronsUp, type LucideIcon, Zap } from "lucide-react";
import { Segmented } from "@/components/settings/settings-ui";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { effortFor, getModelControls, type ModelControls } from "@/lib/model-controls";
import { cn } from "@/lib/utils";
import { EffortSlider } from "./EffortSlider";

/** What a thread chose for its model. Left out, the defaults for new threads are shown and changed. */
export type ModelTuning = {
  reasoning: KodeEffort | "off";
  contextWindow: number | null;
  onReasoningChange: (next: KodeEffort | "off") => void;
  onContextWindowChange: (next: number) => void;
  /** Threads only (see kode-ultra.ts). */
  ultra?: boolean;
  onUltraChange?: (next: boolean) => void;
};

export const EFFORT_LABEL: Record<KodeEffort | "off", string> = { off: "Off", low: "Low", medium: "Medium", high: "High", xhigh: "Extra high", max: "Max" };

const formatTokens = (tokens: number) => (tokens >= 1_000_000 ? `${Math.round(tokens / 100_000) / 10}M` : `${Math.round(tokens / 1000)}k`);

/** The level the model runs at for what the thread asked for, or null when it decides itself. */
export function useTunedEffort(modelId: string, modelName: string | undefined, tuning: ModelTuning | undefined): { controls: ModelControls; effort: KodeEffort | "off" | null } {
  const settings = useAppSettings();
  const controls = getModelControls(modelId, settings, modelName);
  const wanted = tuning?.reasoning ?? settings.kodeReasoning;
  const effort = wanted === "off" && controls.canDisable ? "off" : effortFor(controls.efforts, wanted === "off" ? "high" : wanted);
  return { controls, effort };
}

function Toggle({ icon: Icon, label, title, on, onChange }: { icon: LucideIcon; label: string; title: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      aria-pressed={on}
      title={title}
      onClick={() => onChange(!on)}
      className={cn("flex h-7 shrink-0 items-center gap-1.5 rounded-lg border px-2 text-label transition-colors", on ? "border-edge-strong bg-selected text-foreground" : "border-edge text-muted-foreground row-hover hover:text-foreground")}
    >
      <Icon size={12} strokeWidth={1.8} className={on ? "text-foreground" : undefined} />
      {label}
    </button>
  );
}

export function PickerFooter({ modelId, modelName, kodePlan, tuning }: { modelId: string; modelName?: string; kodePlan: KodePlan; tuning: ModelTuning }) {
  const { kodeFastMode } = useAppSettings();
  const { controls, effort } = useTunedEffort(modelId, modelName, tuning);
  const { efforts, canDisable, contextOptions, note } = controls;
  const kodeModel: KodeModelOption | null = controls.kodeModel;
  const stops = [...(canDisable ? (["off"] as const) : []), ...efforts].map((value) => ({ value, label: EFFORT_LABEL[value] }));
  const { onUltraChange } = tuning;
  return (
    <div className="shrink-0 space-y-2 border-t border-edge px-3 py-2">
      <div className="flex min-h-7 items-center gap-2">
        {stops.length > 1 ? (
          <>
            <span className="w-[68px] shrink-0 text-label font-medium">{tuning.ultra ? "Highest" : effort ? EFFORT_LABEL[effort] : "Default"}</span>
            <EffortSlider stops={stops} value={tuning.ultra ? (stops.at(-1)?.value ?? null) : effort} onChange={tuning.onReasoningChange} className={cn("min-w-0 flex-1", tuning.ultra && "pointer-events-none opacity-50")} />
          </>
        ) : (
          <span title={note ?? undefined} className="line-clamp-2 min-w-0 flex-1 text-label leading-snug text-muted-foreground">
            {note ?? "This model decides how much to think."}
          </span>
        )}
        <span className="w-1 shrink-0" />
        {onUltraChange ? <Toggle icon={ChevronsUp} label="Ultra" title="Plans, splits the work across agents, checks it, and keeps going until it is done. Uses more of your plan." on={!!tuning.ultra} onChange={onUltraChange} /> : null}
        {kodeModel && canUseFastMode(kodeModel, kodePlan) ? <Toggle icon={Zap} label="Fast" title="About twice as fast, for about twice the usage" on={kodeFastMode} onChange={(on) => updateSettings({ kodeFastMode: on })} /> : null}
      </div>
      {kodeModel && contextOptions.length > 1 ? (
        <div className="flex h-7 items-center justify-between gap-3" title="Bigger windows keep more history in each request and use more of your plan">
          <span className="text-label text-muted-foreground">Remembers up to</span>
          <Segmented value={String(kodeContextBudget(kodeModel, tuning.contextWindow))} options={contextOptions.map((size) => ({ value: String(size), label: formatTokens(size) }))} onChange={(size) => tuning.onContextWindowChange(Number(size))} />
        </div>
      ) : null}
    </div>
  );
}
