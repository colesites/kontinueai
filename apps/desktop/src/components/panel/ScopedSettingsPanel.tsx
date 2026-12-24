// "Kode settings for this folder" in the Edit environment dialog: override the
// global defaults for one project, either for this machine (environment) or
// in .kode/settings.json so the team gets them too (project).

import { ChevronRight } from "lucide-react";
import { useState } from "react";
import { KODE_MODELS } from "@repo/ai/lib/kode";
import { Segmented, Select } from "@/components/settings/settings-ui";
import { cn } from "@/lib/utils";
import { KODE_AGENT_MODES } from "@/lib/kode-tools";
import type { ScopedSettings } from "@/lib/kode-scoped-settings";
import { keyText } from "@/lib/kode-keybindings";

export type ScopeTarget = "environment" | "project";

const MODE_OPTIONS = KODE_AGENT_MODES.map((mode) => [mode.id, mode.label] as const);
const EFFORT_OPTIONS = ["off", "low", "medium", "high", "xhigh", "max"] as const;

export function ScopedSettingsPanel({
  value,
  onChange,
  target,
  onTargetChange,
}: {
  value: ScopedSettings;
  onChange: (value: ScopedSettings) => void;
  target: ScopeTarget;
  onTargetChange: (target: ScopeTarget) => void;
}) {
  const [open, setOpen] = useState(false);
  const count = Object.keys(value).length;
  const set = <K extends keyof ScopedSettings>(key: K, raw: string, parse: (raw: string) => ScopedSettings[K]) => {
    const next = { ...value };
    if (raw === "") delete next[key];
    else next[key] = parse(raw);
    onChange(next);
  };
  const rows: { label: string; key: keyof ScopedSettings; options: readonly (readonly [string, string])[]; parse: (raw: string) => unknown }[] = [
    { label: "Model", key: "defaultKodeModel", options: KODE_MODELS.map((m) => [m.id, m.name] as const), parse: (raw) => raw },
    { label: "Permissions", key: "defaultKodeMode", options: MODE_OPTIONS, parse: (raw) => raw },
    { label: "Reasoning", key: "kodeReasoning", options: EFFORT_OPTIONS.map((e) => [e, e === "xhigh" ? "Extra high" : e[0].toUpperCase() + e.slice(1)] as const), parse: (raw) => raw },
    { label: "Fast mode", key: "kodeFastMode", options: [["true", "On"], ["false", "Off"]], parse: (raw) => raw === "true" },
    { label: "Send with", key: "sendOnEnter", options: [["true", "Enter"], ["false", keyText("⌘ Enter")]], parse: (raw) => raw === "true" },
  ];
  return (
    <div className="rounded-xl border border-edge">
      <button type="button" aria-expanded={open} onClick={() => setOpen((v) => !v)} className="flex h-11 w-full items-center gap-2 px-3.5 text-left text-body">
        <ChevronRight size={13} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />
        <span className="flex-1">Kode in this folder</span>
        <span className="text-label text-muted-foreground">{count === 0 ? "Same as Settings" : `${count} changed`}</span>
      </button>
      {open ? (
        <div className="border-t border-edge px-3.5 py-1.5">
          {rows.map((row) => (
            <div key={row.key} className="flex items-center justify-between gap-3 py-1.5 text-body">
              <span>{row.label}</span>
              <Select
                value={value[row.key] === undefined ? "" : String(value[row.key])}
                options={[{ value: "", label: "Same as Settings" }, ...row.options.map(([id, label]) => ({ value: id, label }))]}
                onChange={(raw) => set(row.key, raw, (v) => row.parse(v) as never)}
              />
            </div>
          ))}
          <div className="flex items-center justify-between gap-3 py-1.5 text-body">
            <span title="A project file can be committed, so everyone gets it. What you set on this computer wins.">Keep it</span>
            <Segmented
              value={target}
              options={[
                { value: "environment", label: "On this computer" },
                { value: "project", label: "In the project" },
              ]}
              onChange={onTargetChange}
            />
          </div>
        </div>
      ) : null}
    </div>
  );
}
