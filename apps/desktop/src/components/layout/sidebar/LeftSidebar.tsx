// The sidebar beside the rail. In Workspaces: what needs you, your bots, then
// projects and their threads. In Chat: your chats.

import { ArrowDownAZ, ArrowDownToLine, Check, Clock, FolderTree, History, ListFilter, Search, SquarePen } from "lucide-react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { useSidebar } from "@/components/ui/sidebar";
import { useGettingStarted } from "@/components/getting-started/steps";
import { usePaneWidth } from "@/hooks/use-pane-width";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { openGettingStarted } from "@/lib/getting-started";
import { openImport } from "@/lib/import-dialog";
import { keyLabel, runCommand, useBindings } from "@/lib/kode-keybindings";
import { useOpenAgent } from "@/lib/kode-open-agent";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { BackForward, chromeButton } from "../WindowControls";
import { BotsSection } from "./BotsSection";
import LeftSidebarChats from "./LeftSidebarChats";
import LeftSidebarProjects from "./LeftSidebarProjects";
import { SettledThreads } from "./SettledThreads";
import { SidebarQueue } from "./SidebarQueue";

function ProgressRing({ value }: { value: number }) {
  const length = 2 * Math.PI * 5.5;
  return (
    <svg viewBox="0 0 14 14" className="size-3.5 -rotate-90" aria-hidden="true">
      <circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" strokeOpacity="0.25" strokeWidth="1.5" />
      <circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeDasharray={`${length * value} ${length}`} />
    </svg>
  );
}

function GettingStartedRow() {
  const { gettingStartedHidden } = useAppSettings();
  const { done, total } = useGettingStarted();
  if (gettingStartedHidden || done === total) return null;
  return (
    <div className="group/started flex h-7 items-center rounded-lg text-muted-foreground row-hover hover:text-foreground">
      <button type="button" onClick={openGettingStarted} className="flex h-full min-w-0 flex-1 items-center gap-2.5 pl-2.5 text-left text-body">
        <ProgressRing value={done / total} />
        <span className="flex-1 truncate">Getting started</span>
        <span className="tnum pr-2 text-label text-faint group-hover/started:hidden">
          {done}/{total}
        </span>
      </button>
      <button
        type="button"
        onClick={() => updateSettings({ gettingStartedHidden: true })}
        className="hidden pr-2.5 text-label text-faint group-hover/started:block hover:text-foreground focus-visible:block"
      >
        Hide
      </button>
    </div>
  );
}

function FilterMenu() {
  const { sidebarGroup, projectOrder } = useAppSettings();
  const groups = [
    { value: "project", label: "By project", icon: FolderTree },
    { value: "recent", label: "One list", icon: History },
  ] as const;
  const orders = [
    { value: "recent", label: "Last used", icon: Clock },
    { value: "name", label: "Name", icon: ArrowDownAZ },
    { value: "added", label: "Date added", icon: FolderTree },
  ] as const;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button type="button" title="Arrange threads" aria-label="Arrange threads" className={cn(chromeButton, "size-7")}>
          <ListFilter size={15} strokeWidth={1.6} />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" sideOffset={6} className="w-48">
        <DropdownMenuLabel>Threads</DropdownMenuLabel>
        {groups.map(({ value, label, icon: Icon }) => (
          <DropdownMenuItem key={value} onSelect={() => updateSettings({ sidebarGroup: value })}>
            <Icon />
            <span className="flex-1">{label}</span>
            {sidebarGroup === value ? <Check aria-label="Selected" /> : null}
          </DropdownMenuItem>
        ))}
        <DropdownMenuSeparator />
        <DropdownMenuLabel>Projects by</DropdownMenuLabel>
        {orders.map(({ value, label, icon: Icon }) => (
          <DropdownMenuItem key={value} onSelect={() => updateSettings({ projectOrder: value })}>
            <Icon />
            <span className="flex-1">{label}</span>
            {projectOrder === value ? <Check aria-label="Selected" /> : null}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** Code or Chat: agents working in your projects, or a plain conversation. */
function ModeSwitch() {
  const { activeTab, setActiveTab } = useKodeWorkspace();
  const modes = [
    { tab: "kode", label: "Code", title: "Agents that work in your projects" },
    { tab: "home", label: "Chat", title: "Ask anything, no project needed" },
  ] as const;
  return (
    <div className="grid grid-cols-2 gap-0.5 rounded-lg bg-hover p-0.5">
      {modes.map(({ tab, label, title }) => (
        <button
          key={tab}
          type="button"
          title={title}
          aria-pressed={activeTab === tab}
          onClick={() => setActiveTab(tab)}
          className="h-7 rounded-md text-body text-muted-foreground transition-colors hover:text-foreground aria-pressed:bg-selected aria-pressed:font-medium aria-pressed:text-foreground"
        >
          {label}
        </button>
      ))}
    </div>
  );
}

export default function LeftSidebar() {
  const { state } = useSidebar();
  const { activeTab } = useKodeWorkspace();
  const { start } = useOpenAgent();
  const bindings = useBindings();
  const open = state === "expanded";
  const inKode = activeTab === "kode";
  const newLabel = inKode ? "New thread" : "New chat";
  const newKeys = inKode && bindings["kode.newChat"] ? ` (${keyLabel(bindings["kode.newChat"])})` : "";
  const { width, outer, inner, grip } = usePaneWidth({ key: "kontinue.sidebar.width", initial: 288, min: 240, max: 460, handle: "right" });

  return (
    <aside
      ref={outer}
      aria-label="Sidebar"
      inert={!open}
      className="relative z-10 h-full shrink-0 overflow-hidden bg-chrome transition-[width] duration-(--motion-slow) ease-(--ease-out)"
      style={{ width: open ? width : 0 }}
    >
      <div ref={inner} className="flex h-full flex-col select-none" style={{ width }}>
        <div data-tauri-drag-region className="flex h-10 shrink-0 items-center justify-end pr-2">
          <BackForward />
        </div>
        <div className="flex min-h-0 flex-1 flex-col border-l border-edge">
          <div className="shrink-0 space-y-1 px-2 pb-2">
            <ModeSwitch />
            <div className="flex items-center gap-0.5 pt-1">
              <button
                type="button"
                onClick={() => runCommand("app.commandPalette")}
                className="flex h-8 min-w-0 flex-1 items-center gap-2.5 rounded-lg bg-hover px-2.5 text-left text-body text-muted-foreground transition-colors hover:bg-selected hover:text-foreground"
              >
                <Search size={14} strokeWidth={1.7} className="shrink-0" />
                <span className="flex-1">Search</span>
                {bindings["app.commandPalette"] ? <span className="text-caption text-faint">{keyLabel(bindings["app.commandPalette"])}</span> : null}
              </button>
              {inKode ? <FilterMenu /> : null}
              <button type="button" title={`${newLabel}${newKeys}`} aria-label={newLabel} onClick={() => start()} className={cn(chromeButton, "size-7")}>
                <SquarePen size={15} strokeWidth={1.6} />
              </button>
            </div>
            <button
              type="button"
              onClick={() => openImport(inKode ? "computer" : "link")}
              className="flex h-7 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-body text-muted-foreground row-hover hover:text-foreground"
            >
              <ArrowDownToLine size={14} strokeWidth={1.7} className="shrink-0" />
              <span className="flex-1 truncate">{inKode ? "Import a session" : "Import a chat"}</span>
            </button>
            <GettingStartedRow />
          </div>
          <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-2 pb-2">
            {inKode ? <SidebarQueue /> : null}
            {inKode ? <BotsSection /> : null}
            <LeftSidebarProjects />
            {/* Kode threads live under their project, so there is no separate list there. */}
            {inKode ? null : <LeftSidebarChats />}
          </div>
          {inKode ? <SettledThreads /> : null}
        </div>
      </div>
      <hr
        {...grip}
        aria-label="Resize sidebar"
        className="absolute inset-y-0 right-0 m-0 h-full w-1.5 cursor-col-resize border-0 bg-transparent outline-none focus-visible:bg-ring/40"
      />
    </aside>
  );
}
