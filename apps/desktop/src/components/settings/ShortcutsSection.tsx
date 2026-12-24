// Settings → Keyboard shortcuts: every shortcut in one searchable list.
// Rebindable ones (kode-keybindings.ts) record a new combo on click; the rest
// are handled inside inputs and are listed for reference.

import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, RotateCcw, Search } from "lucide-react";
import { eventToKeys, findConflicts, formatKeys, isMac, KEYBINDING_COMMANDS, KEYBINDING_GROUPS, keyNames, keyText, pauseKeybindings, resetBindings, setBinding, useBindings } from "@/lib/kode-keybindings";
import { cn } from "@/lib/utils";
import { Card, Empty, Keys, PillButton, Tag } from "./settings-ui";

type Fixed = { keys: string[]; label: string; when: string };

// Keys handled inside inputs and components; not rebindable.
const ALL_FIXED: { group: string; items: Fixed[] }[] = [
  {
    group: "Composer",
    items: [
      { keys: ["Enter"], label: "Send (or new line, if ⌘ Enter sends)", when: "Composer focused" },
      { keys: ["⌘", "Enter"], label: "Send, or save an edited message", when: "Composer focused" },
      { keys: ["⇧", "Enter"], label: "New line", when: "Composer focused" },
      { keys: ["⇧", "Tab"], label: "Cycle permission mode", when: "Kode composer focused" },
      { keys: ["@"], label: "Tag a file or folder", when: "Composer focused" },
      { keys: ["/"], label: "Commands, skills and connectors", when: "Composer focused" },
      { keys: ["⌘", "S"], label: "Stash the draft", when: "Composer focused" },
    ],
  },
  {
    group: "Editor",
    items: [
      { keys: ["⌘", "S"], label: "Save", when: "Editor focused" },
      { keys: ["⌥", "⌘", "S"], label: "Save all", when: "Editor focused" },
      { keys: ["⌘", "Z"], label: "Undo (⇧⌘Z to redo)", when: "Editor focused" },
      { keys: ["⌘", "F"], label: "Find", when: "Editor focused" },
      { keys: isMac ? ["⌥", "⌘", "F"] : ["⌘", "H"], label: "Replace", when: "Editor focused" },
      { keys: ["⌘", "/"], label: "Comment lines", when: "Editor focused" },
      { keys: ["⌘", "D"], label: "Select the next match", when: "Editor focused" },
      { keys: ["⇧", "⌘", "L"], label: "Select every match", when: "Editor focused" },
      { keys: ["⌥", "↑"], label: "Move line up (⌥↓ down, add ⇧ to copy)", when: "Editor focused" },
      { keys: ["⇧", "⌘", "K"], label: "Delete line", when: "Editor focused" },
      { keys: ["⌃", "Space"], label: "Suggestions (or ⌘I)", when: "Editor focused" },
      { keys: ["⌘", "."], label: "Quick fix", when: "Editor focused" },
      { keys: ["F2"], label: "Rename symbol", when: "Editor focused" },
      { keys: ["F12"], label: "Go to definition", when: "Editor focused" },
      { keys: ["⇧", "⌘", "O"], label: "Go to symbol", when: "Editor focused" },
      { keys: ["⇧", "⌥", "F"], label: "Format document", when: "Editor focused" },
      { keys: ["⇧", "⌥", "O"], label: "Organize imports", when: "Editor focused" },
      { keys: ["⇧", "⌘", "P"], label: "All editor commands", when: "Editor focused" },
      { keys: ["⇧", "⌘", "M"], label: "Problems", when: "Editor focused" },
    ],
  },
  {
    group: "Settings",
    items: [
      { keys: ["/"], label: "Search settings", when: "In settings" },
      { keys: ["Esc"], label: "Close settings, menus and dialogs", when: "Always" },
    ],
  },
];

const FIXED = ALL_FIXED.map(({ group, items }) => ({
  group,
  items: items.map((item) => ({ ...item, keys: keyNames(item.keys), label: keyText(item.label) })),
}));

/** Said by the group's own name. */
const FOCUSED = new Set(["Always", "Editor focused", "Composer focused", "In settings"]);

export function ShortcutsSection() {
  const bindings = useBindings();
  const [recording, setRecording] = useState<string | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const [query, setQuery] = useState("");

  useEffect(() => {
    if (!recording) return;
    pauseKeybindings(true);
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "Escape") {
        setRecording(null);
        return;
      }
      const keys = eventToKeys(event);
      if (!keys) return;
      if (!keys.includes("+")) {
        setWarning(isMac ? "Use at least one modifier (⌘, ⌃, ⌥ or ⇧) so typing isn't affected." : "Use at least one of Ctrl, Alt and Shift so typing isn't affected.");
        return;
      }
      const conflicts = findConflicts(recording, keys, bindings);
      for (const id of conflicts) setBinding(id, "");
      setWarning(
        conflicts.length
          ? `Moved from "${KEYBINDING_COMMANDS.find((c) => c.id === conflicts[0])?.label}", which now has none.`
          : null,
      );
      setBinding(recording, keys);
      setRecording(null);
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () => {
      window.removeEventListener("keydown", onKey, { capture: true });
      pauseKeybindings(false);
    };
  }, [recording, bindings]);

  const needle = query.trim().toLowerCase();
  const matches = (text: string) => !needle || text.toLowerCase().includes(needle);

  // Rebindable shortcuts that collide with a fixed one.
  const fixedCombos = useMemo(() => new Set(FIXED.flatMap((g) => g.items.map((i) => i.keys.join("+")))), []);

  const groups = KEYBINDING_GROUPS
    .map((group) => ({
      group,
      items: KEYBINDING_COMMANDS.filter(
        (c) => c.group === group && matches(`${group} ${c.label} ${c.when} ${formatKeys(bindings[c.id] || "").join(" ")}`),
      ),
    }))
    .filter((g) => g.items.length);
  const fixedGroups = FIXED.map((g) => ({
    ...g,
    items: g.items.filter((i) => matches(`${g.group} ${i.label} ${i.when} ${i.keys.join(" ")}`)),
  })).filter((g) => g.items.length);
  const customCount = KEYBINDING_COMMANDS.filter((c) => bindings[c.id] !== c.defaultKeys).length;

  return (
    <>
      <div className="mb-8 flex items-center gap-2">
        <div className="flex h-9 flex-1 items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
          <Search size={14} className="shrink-0 text-muted-foreground" />
          <input value={query} onChange={(event) => setQuery(event.target.value)} aria-label="Search shortcuts" placeholder="Search shortcuts" className="w-full bg-transparent text-body outline-none placeholder:text-faint" />
        </div>
        {customCount ? (
          <PillButton onClick={() => resetBindings()} title="Put every shortcut back to its default">
            <RotateCcw size={12} />
            Reset all
          </PillButton>
        ) : null}
      </div>

      {warning ? <p className="-mt-4 mb-6 text-label text-caution">{warning}</p> : null}

      {groups.map(({ group, items }) => (
        <Card key={group} title={group}>
          {items.map((command) => {
            const keys = bindings[command.id];
            const custom = keys !== command.defaultKeys;
            const isRecording = recording === command.id;
            const clash = keys && fixedCombos.has(formatKeys(keys).join("+"));
            return (
              <div key={command.id} className="flex min-h-11 items-center gap-3 px-5 py-1.5">
                <p className="flex min-w-0 flex-1 items-baseline gap-2.5 text-body">
                  <span className="shrink-0">{command.label}</span>
                  {command.when === "Always" ? null : <span className="truncate text-label text-faint">{command.when}</span>}
                  {custom ? <Tag>Changed</Tag> : null}
                </p>
                {clash ? (
                  <span title="Also used by a built-in shortcut">
                    <AlertTriangle size={13} className="text-caution" />
                  </span>
                ) : null}
                {custom ? (
                  <button
                    type="button"
                    title="Reset to default"
                    aria-label={`Reset ${command.label}`}
                    onClick={() => setBinding(command.id, null)}
                    className="grid size-7 place-items-center rounded-lg text-faint row-hover hover:text-foreground"
                  >
                    <RotateCcw size={12} />
                  </button>
                ) : null}
                <button
                  type="button"
                  onClick={() => setRecording(isRecording ? null : command.id)}
                  title={isRecording ? "Press keys, Esc to cancel" : "Click to change"}
                  className={cn(
                    "-mr-1.5 flex h-8 min-w-[92px] items-center justify-end rounded-lg px-1.5 transition-colors row-hover",
                    isRecording && "ring-1 ring-ring",
                  )}
                >
                  {isRecording ? (
                    <span className="px-2 text-label text-foreground">Press the keys</span>
                  ) : keys ? (
                    <Keys keys={formatKeys(keys)} size="sm" />
                  ) : (
                    <span className="px-2 text-label text-muted-foreground">None</span>
                  )}
                </button>
              </div>
            );
          })}
        </Card>
      ))}

      {fixedGroups.map((group) => (
        <Card key={group.group} title={group.group}>
          {group.items.map((item) => (
            <div key={`${item.label}-${item.keys.join("")}`} className="flex min-h-11 items-center gap-3 px-5 py-1.5">
              <p className="flex min-w-0 flex-1 items-baseline gap-2.5 text-body">
                <span className="shrink-0">{item.label}</span>
                {FOCUSED.has(item.when) ? null : <span className="truncate text-label text-faint">{item.when}</span>}
              </p>
              <Keys keys={item.keys} size="sm" />
            </div>
          ))}
        </Card>
      ))}

      {!groups.length && !fixedGroups.length ? (
        <Card>
          <Empty title="No matching shortcuts" />
        </Card>
      ) : null}
    </>
  );
}
