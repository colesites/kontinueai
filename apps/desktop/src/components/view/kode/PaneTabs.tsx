// The tab strip of one pane, like a browser's: threads, files, diffs, pages and
// terminals side by side. A thread's tab shows its agent and whether it is
// working, needs you or finished; one in italics is a preview the next thread
// replaces. Tabs drag to reorder, to another pane, or to a pane's edge to split.

import { FileDiff, FileSearch, Globe, PanelBottom, PanelRight, Plus, SplitSquareHorizontal, SplitSquareVertical, SquarePen, SquareTerminal, X } from "lucide-react";
import { type ReactNode, useEffect, useRef } from "react";
import { FileIcon } from "@/components/editor/file-icon";
import { AgentMark, ThreadMark } from "@/components/kode/AgentMark";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from "@/components/ui/context-menu";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuShortcut, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { useAppSettings } from "@/lib/app-settings";
import { useAttention } from "@/lib/kode-attention";
import { getProviders, providerLogo, terminalCommand, useCliProviders } from "@/lib/kode-cli";
import { keyLabel, useBindings } from "@/lib/kode-keybindings";
import type { Pane, SplitDirection, TabInfo } from "@/lib/kode-panes";
import type { KodeChat } from "@/lib/kode-workspace";
import { useUnsaved } from "@/lib/unsaved-files";
import { cn } from "@/lib/utils";

export const TAB_DRAG_TYPE = "application/x-kode-tab";
const ICON = { size: 13, strokeWidth: 1.6, className: "shrink-0" } as const;

export type PaneActions = {
  select: (tab: string) => void;
  close: (tab: string) => void;
  closeOthers: (tab: string) => void;
  keep: (tab: string) => void;
  /** Put a tab in a new pane beside or under this one; the front tab when none is given. */
  split: (dir: SplitDirection, tab?: string) => void;
  /** Drop `tab` here, in front of `before`. */
  drop: (tab: string, before?: string) => void;
  newThread: () => void;
  open: (kind: "file" | "browser" | "terminal") => void;
  openAgent: (agent: { name: string; command: string; logo: string }) => void;
};

function ThreadIcon({ chatId }: { chatId: string }) {
  return <ThreadMark chatId={chatId} attention={useAttention()(chatId)} className="size-4" />;
}

function describe(info: TabInfo, chats: KodeChat[], siblings: TabInfo[]): { label: string; /** Which one, when two files share a name. */ from?: string; title?: string; icon: ReactNode; italic?: boolean } {
  switch (info.kind) {
    case "thread":
      return { label: chats.find((chat) => chat.id === info.chatId)?.title || "Untitled", icon: <ThreadIcon chatId={info.chatId} />, italic: !info.kept };
    case "draft":
      return { label: "New thread", icon: <SquarePen {...ICON} /> };
    case "file": {
      const [label, ...folders] = info.path.split("/").reverse();
      const twin = siblings.some((other) => other.kind === "file" && other !== info && other.path !== info.path && other.path.split("/").pop() === label);
      return { label, from: twin ? folders[0] : undefined, title: info.path, icon: <FileIcon path={info.path} {...ICON} />, italic: !info.kept };
    }
    case "diff":
      return { label: info.path ? (info.path.split("/").pop() ?? info.path) : "All changes", title: info.path ?? undefined, icon: <FileDiff {...ICON} /> };
    case "browser":
      return { label: browserLabel(info.url), title: info.url ?? undefined, icon: <Globe {...ICON} /> };
    case "terminal":
      return { label: info.name, icon: info.logo ? <AgentMark logo={info.logo} className="size-4" /> : <SquareTerminal {...ICON} /> };
  }
}

function browserLabel(url: string | null) {
  if (!url) return "Browser";
  try {
    return new URL(url).host || "Browser";
  } catch {
    return "Browser";
  }
}

function Tab({ id, info, chats, siblings, active, focused, alone, actions, onDragging }: { id: string; info: TabInfo; chats: KodeChat[]; siblings: TabInfo[]; active: boolean; focused: boolean; alone: boolean; actions: PaneActions; onDragging: (tab: string | null) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const { label, from, title, icon, italic } = describe(info, chats, siblings);
  const unsaved = useUnsaved().has(id);
  const closable = !(info.kind === "draft" && alone);
  useEffect(() => {
    if (active) ref.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active]);
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          ref={ref}
          draggable
          onDragStart={(event) => {
            event.dataTransfer.setData(TAB_DRAG_TYPE, id);
            event.dataTransfer.effectAllowed = "move";
            // The drop targets cover the page; showing them now would cancel the drag.
            window.setTimeout(() => onDragging(id), 0);
          }}
          onDragEnd={() => onDragging(null)}
          onDragOver={(event) => event.dataTransfer.types.includes(TAB_DRAG_TYPE) && event.preventDefault()}
          onDrop={(event) => {
            const dropped = event.dataTransfer.getData(TAB_DRAG_TYPE);
            if (!dropped) return;
            event.preventDefault();
            event.stopPropagation();
            actions.drop(dropped, id);
          }}
          onAuxClick={(event) => {
            if (event.button === 1 && closable) actions.close(id);
          }}
          className={cn(
            "group/tab relative flex h-7 max-w-[210px] items-center rounded-lg text-label transition-colors",
            active ? "bg-selected" : "row-hover hover:text-foreground",
            // Long titles give way first.
            active || label.length <= 14 ? "shrink-0" : "min-w-[96px]",
            active && focused ? "text-foreground" : "text-muted-foreground",
          )}
        >
          <button type="button" role="tab" aria-selected={active} title={title ?? label} onClick={() => actions.select(id)} onDoubleClick={() => actions.keep(id)} className={cn("flex h-full min-w-0 flex-1 items-center gap-1.5 pl-2 text-left", closable ? "pr-6" : "pr-2.5")}>
            {icon}
            <span className={cn("truncate", italic && "italic")}>
              {label}
              {from ? <span className="ml-1.5 text-faint">{from}</span> : null}
            </span>
          </button>
          {closable ? (
            <button
              type="button"
              aria-label={`Close ${label}`}
              onClick={() => actions.close(id)}
              className={cn("absolute right-1 grid size-[18px] place-items-center rounded text-faint transition-colors hover:text-foreground focus-visible:opacity-100", active || unsaved ? "opacity-100" : "opacity-0 group-hover/tab:opacity-100")}
            >
              {/* A dot while it has edits to save, the × under the pointer. */}
              {unsaved ? <span className="size-[7px] rounded-full bg-foreground group-hover/tab:hidden" /> : null}
              <X size={12} strokeWidth={1.8} className={cn(unsaved && "hidden group-hover/tab:block")} />
            </button>
          ) : null}
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent>
        <ContextMenuItem disabled={alone} onSelect={() => actions.split("row", id)}>
          <SplitSquareHorizontal />
          Move to the right
        </ContextMenuItem>
        <ContextMenuItem disabled={alone} onSelect={() => actions.split("column", id)}>
          <SplitSquareVertical />
          Move below
        </ContextMenuItem>
        <ContextMenuSeparator />
        {italic ? <ContextMenuItem onSelect={() => actions.keep(id)}>Keep open</ContextMenuItem> : null}
        <ContextMenuItem disabled={!closable} onSelect={() => actions.close(id)}>
          Close
        </ContextMenuItem>
        <ContextMenuItem disabled={alone} onSelect={() => actions.closeOthers(id)}>
          Close others
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  );
}

function AddTab({ actions }: { actions: PaneActions }) {
  const bindings = useBindings();
  const settings = useAppSettings();
  const statuses = useCliProviders();
  const agents = getProviders(settings).flatMap((instance) => {
    const command = instance.enabled && statuses?.some((status) => status.instance === instance.id && status.installed) ? terminalCommand(instance) : null;
    return command ? [{ id: instance.id, name: instance.label, command, logo: providerLogo(instance) }] : [];
  });
  const keys = (id: string) => (bindings[id] ? <DropdownMenuShortcut>{keyLabel(bindings[id])}</DropdownMenuShortcut> : null);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button type="button" title="Open a tab" aria-label="Open a tab" className="grid size-6 shrink-0 place-items-center rounded-md text-faint transition-colors row-hover hover:text-foreground data-[state=open]:text-foreground">
          <Plus size={15} strokeWidth={1.6} />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" sideOffset={6} className="w-56">
        <DropdownMenuItem onSelect={actions.newThread}>
          <SquarePen />
          <span>New thread</span>
          {keys("kode.newChat")}
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => actions.open("terminal")}>
          <SquareTerminal />
          <span>Terminal</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => actions.open("browser")}>
          <Globe />
          <span>Browser</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => actions.open("file")}>
          <FileSearch />
          <span>File</span>
          {keys("file.goTo")}
        </DropdownMenuItem>
        {agents.length ? (
          <>
            <DropdownMenuSeparator />
            <p className="px-2 pt-1 pb-1.5 text-label text-faint">Agent in a terminal</p>
            {agents.map(({ id, name, command, logo }) => (
              <DropdownMenuItem key={id} onSelect={() => actions.openAgent({ name, command, logo })}>
                <AgentMark logo={logo} className="size-3.5" />
                <span className="truncate">{name}</span>
              </DropdownMenuItem>
            ))}
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

const edgeButton = "grid size-6 shrink-0 place-items-center rounded-md text-faint transition-colors row-hover hover:text-foreground aria-pressed:text-foreground";

export function PaneTabs({
  pane,
  tabs,
  chats,
  focused,
  actions,
  onDragging,
  terminal,
  panel,
}: {
  pane: Pane;
  tabs: Record<string, TabInfo>;
  chats: KodeChat[];
  focused: boolean;
  actions: PaneActions;
  onDragging: (tab: string | null) => void;
  /** The window's own toggles, at its top right corner. */
  terminal?: { open: boolean; toggle: () => void };
  panel?: { toggle: () => void };
}) {
  const bindings = useBindings();
  const hint = (label: string, id: string) => (bindings[id] ? `${label} (${keyLabel(bindings[id])})` : label);
  return (
    <>
      <div role="tablist" aria-label="Open tabs" className="no-scrollbar flex min-w-0 items-center gap-1 overflow-x-auto">
        {pane.tabs.map((id) => (tabs[id] ? <Tab key={id} id={id} info={tabs[id]} chats={chats} siblings={Object.values(tabs)} active={pane.active === id} focused={focused} alone={pane.tabs.length === 1} actions={actions} onDragging={onDragging} /> : null))}
      </div>
      <AddTab actions={actions} />
      {/* biome-ignore lint/a11y/noStaticElementInteractions: a drop target for tabs; every tab also moves from its menu */}
      <div
        data-tauri-drag-region
        onDragOver={(event) => event.dataTransfer.types.includes(TAB_DRAG_TYPE) && event.preventDefault()}
        onDrop={(event) => {
          const dropped = event.dataTransfer.getData(TAB_DRAG_TYPE);
          if (dropped) actions.drop(dropped);
        }}
        className="h-full min-w-4 flex-1"
      />
      <button type="button" title={hint("Split right", "pane.splitRight")} aria-label="Split right" onClick={() => actions.split("row")} className={edgeButton}>
        <SplitSquareHorizontal size={14} strokeWidth={1.6} />
      </button>
      <button type="button" title={hint("Split down", "pane.splitDown")} aria-label="Split down" onClick={() => actions.split("column")} className={edgeButton}>
        <SplitSquareVertical size={14} strokeWidth={1.6} />
      </button>
      {terminal ? (
        <button type="button" title={hint(terminal.open ? "Hide terminal" : "Show terminal", "app.terminal")} aria-label="Terminal" aria-pressed={terminal.open} onClick={terminal.toggle} className={edgeButton}>
          <PanelBottom size={15} strokeWidth={1.6} />
        </button>
      ) : null}
      {panel ? (
        <button type="button" title={hint("Show panel", "app.panel")} aria-label="Show panel" onClick={panel.toggle} className={edgeButton}>
          <PanelRight size={15} strokeWidth={1.6} />
        </button>
      ) : null}
    </>
  );
}
