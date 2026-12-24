// Kode permission mode picker. Used by the composer and Settings → General /
// Snapshots, so both show the same control.

import { Check, ChevronDown, ClipboardList, FileEdit, Lock, Gauge, Zap } from "lucide-react";
import type React from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { HoverInfo, HoverInfoProvider } from "@/components/ui/hover-info";
import { KODE_AGENT_MODES, type KodeAgentMode } from "@/lib/kode-tools";
import { cn } from "@/lib/utils";
import { keyText } from "@/lib/kode-keybindings";

export const MODE_ICON_MAP: Record<string, React.ComponentType<{ className?: string }>> = {
  supervised: Lock,
  auto_edits: FileEdit,
  auto: Gauge,
  full_access: Zap,
  ask: Lock,
  plan: ClipboardList,
};

export function KodeModeMenu({
  mode,
  onModeChange,
  side = "top",
  align = "start",
  hint = keyText("⇧Tab to switch modes"),
}: {
  mode: KodeAgentMode | undefined;
  onModeChange?: (mode: KodeAgentMode) => void;
  side?: "top" | "bottom";
  align?: "start" | "end";
  hint?: string | null;
}) {
  const activeMode = KODE_AGENT_MODES.find((m) => m.id === mode) ?? KODE_AGENT_MODES.find((m) => m.id === "supervised");
  const ModeIcon = (mode && MODE_ICON_MAP[mode]) || Lock;

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          aria-label={`Permissions: ${activeMode?.label}`}
          className="flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground transition-colors select-none row-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground"
        >
          <ModeIcon className={cn("size-3.5", mode === "full_access" && "text-caution")} />
          <span className="@max-[34rem]/composer:hidden">{activeMode?.label}</span>
          <ChevronDown size={11} className="@max-[34rem]/composer:hidden" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align={align} side={side} sideOffset={8} className="w-72 select-none">
        <HoverInfoProvider>
          <p className="px-2.5 pt-1 pb-1.5 text-label text-faint">Permissions</p>
          {KODE_AGENT_MODES.map((modeOption) => {
            const IconComponent = MODE_ICON_MAP[modeOption.id] || Lock;
            const isSelected = modeOption.id === mode;
            const risky = modeOption.id === "full_access";
            return (
              <HoverInfo
                key={modeOption.id}
                title={modeOption.label}
                description={modeOption.description}
                icon={<IconComponent className={cn("size-3.5 shrink-0", risky ? "text-caution" : "text-foreground")} />}
              >
                <DropdownMenuItem
                  onSelect={() => onModeChange?.(modeOption.id)}
                  className="flex w-full items-center gap-2.5 px-2 py-1.5"
                >
                  <IconComponent className={cn("size-4 shrink-0", risky ? "text-caution" : "text-muted-foreground")} />
                  <span className="min-w-0 flex-1">
                    <span className="block text-body font-medium">{modeOption.label}</span>
                    <span className="block truncate text-label text-muted-foreground">{modeOption.description}</span>
                  </span>
                  {isSelected ? (
                    <Check size={13} className="shrink-0 text-foreground" />
                  ) : null}
                </DropdownMenuItem>
              </HoverInfo>
            );
          })}
        </HoverInfoProvider>
        {hint ? <p className="px-2.5 pt-1.5 pb-1 text-label text-faint">{hint}</p> : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
