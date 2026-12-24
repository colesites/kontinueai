// The list above the composer after "/": commands, skills and connectors.

import type { SlashEntry } from "@/lib/kode-commands";
import { cn } from "@/lib/utils";

const GROUPS = [
  { kind: "command", label: "Commands" },
  { kind: "skill", label: "Skills" },
  { kind: "connector", label: "Connectors" },
] as const;

const tagOf = (entry: SlashEntry) =>
  entry.kind === "command" ? entry.plugin : entry.kind === "skill" ? entry.scope : entry.connected ? null : "Connect";

export function SlashPicker({
  entries,
  activeIndex,
  onHoverIndex,
  onSelect,
}: {
  entries: SlashEntry[];
  activeIndex: number;
  onHoverIndex: (index: number) => void;
  onSelect: (entry: SlashEntry) => void;
}) {
  return (
    <div className="surface-overlay absolute right-0 bottom-full left-0 z-50 mb-2 max-h-80 overflow-y-auto p-1.5">
      {GROUPS.map(({ kind, label }) => {
        const items = entries.filter((entry) => entry.kind === kind);
        if (items.length === 0) return null;
        return (
          <div key={kind} className="mb-1 last:mb-0">
            <p className="px-2.5 pt-1 pb-1.5 text-label text-faint">{label}</p>
            {items.map((entry) => {
              const index = entries.indexOf(entry);
              const tag = tagOf(entry);
              return (
                <button
                  key={entry.id}
                  ref={index === activeIndex ? (node) => void node?.scrollIntoView({ block: "nearest" }) : undefined}
                  type="button"
                  onMouseDown={(event) => {
                    event.preventDefault();
                    onSelect(entry);
                  }}
                  onMouseMove={() => index !== activeIndex && onHoverIndex(index)}
                  className={cn("flex h-8 w-full items-center gap-3 rounded-lg px-2.5 text-left text-body", index === activeIndex && "bg-selected")}
                >
                  <span className="shrink-0">/{entry.name}</span>
                  <span className="min-w-0 flex-1 truncate text-label text-muted-foreground">{entry.description}</span>
                  {tag ? <span className="shrink-0 text-label text-faint">{tag}</span> : null}
                </button>
              );
            })}
          </div>
        );
      })}
    </div>
  );
}
