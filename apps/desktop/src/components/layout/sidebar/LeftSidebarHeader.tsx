import { Component, type ReactNode, useMemo, useState } from "react";
import { useConvexAuth, useQuery } from "convex/react";
import {
  Bot,
  Code2,
  Home,
  ListTodo,
  MonitorSmartphone,
  Palette,
  PanelLeft,
  Plug2,
  Plus,
  Search,
  Sunrise,
} from "lucide-react";
import { useSidebar } from "@/components/ui/sidebar";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { useAppSettings } from "@/lib/app-settings";
import { SearchModal } from "@/components/search/SearchModal";
import { useIsFullscreen } from "@/hooks/use-is-fullscreen";
import { assistantApi, tasksApi } from "@/lib/convex-api";
import { bucketFor } from "@/lib/tasks";
import { cn } from "@/lib/utils";
import { SidebarNavItem } from "./SidebarNavItem";

const iconButton =
  "flex size-6 items-center justify-center rounded-full text-muted-foreground transition-colors kontinue-hover hover:text-foreground";

/** Home | Kode. Canvas and Tasks belong to Home, so Home stays lit there. */
function ModeSwitch({ kode, onChange }: { kode: boolean; onChange: (kode: boolean) => void }) {
  const option = (active: boolean) =>
    cn(
      "flex h-7 items-center justify-center gap-1.5 rounded-full border text-label transition-colors",
      active
        ? "kontinue-capsule font-semibold text-purple-900 dark:text-purple-100"
        : "border-transparent text-zinc-500 hover:text-zinc-900 dark:text-muted-foreground dark:hover:text-foreground",
    );
  return (
    <div role="tablist" aria-label="Workspace" className="kontinue-3d grid grid-cols-2 rounded-full p-0.5">
      <button type="button" role="tab" aria-selected={!kode} onClick={() => onChange(false)} className={option(!kode)}>
        <Home size={13} strokeWidth={1.5} />
        Home
      </button>
      <button type="button" role="tab" aria-selected={kode} onClick={() => onChange(true)} className={option(kode)}>
        <Code2 size={13} strokeWidth={1.5} />
        Kode
      </button>
    </div>
  );
}

/** A sidebar badge is never worth crashing the window over (for example a
 * backend that doesn't have the assistant yet): on error it just hides. */
class QuietBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error: unknown) {
    console.warn("[sidebar] badge hidden after error", error);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Assistant items that are new or waiting for approval. */
function AssistantCount() {
  const { isAuthenticated } = useConvexAuth();
  const count = useQuery(assistantApi.assistant.attentionCount, isAuthenticated ? {} : "skip") ?? 0;
  if (count === 0) return null;
  const label = `${count} new in Assistant`;
  return (
    <span
      title={label}
      aria-label={label}
      className="flex h-[18px] min-w-[18px] shrink-0 items-center justify-center rounded-full px-1.5 text-micro font-semibold tabular-nums"
      style={{ color: "var(--brand)", backgroundColor: "color-mix(in srgb, var(--brand) 14%, transparent)" }}
    >
      {count > 9 ? "9+" : count}
    </span>
  );
}

function TaskCount() {
  const tasks = useQuery(tasksApi.tasks.listTasks, {});
  const { overdue, today } = useMemo(() => {
    let overdue = 0;
    let today = 0;
    for (const task of tasks ?? []) {
      const bucket = bucketFor(task);
      if (bucket === "overdue") overdue += 1;
      else if (bucket === "today") today += 1;
    }
    return { overdue, today };
  }, [tasks]);

  const count = overdue + today;
  if (count === 0) return null;
  const label = overdue > 0 ? `${overdue} overdue${today ? `, ${today} due today` : ""}` : `${today} due today`;
  return (
    <span
      title={label}
      aria-label={label}
      className="flex h-[18px] min-w-[18px] shrink-0 items-center justify-center rounded-full px-1.5 text-micro font-semibold tabular-nums"
      style={
        overdue > 0
          ? { color: "var(--status-danger)", backgroundColor: "color-mix(in srgb, var(--status-danger) 14%, transparent)" }
          : { color: "var(--muted-foreground)", backgroundColor: "color-mix(in srgb, var(--muted-foreground) 16%, transparent)" }
      }
    >
      {count}
    </span>
  );
}

/** Remote control is on: this computer is reachable from your other devices. */
function RemoteDot() {
  return (
    <span
      title="Remote control is on"
      aria-label="Remote control is on"
      className="size-1.5 shrink-0 rounded-full"
      style={{ backgroundColor: "var(--status-success, #10b981)" }}
    />
  );
}

export default function LeftSidebarHeader() {
  const { toggleSidebar } = useSidebar();
  const { activeTab, setActiveTab, newChat, activeChatId, openSettings } = useKodeWorkspace();
  const [searchOpen, setSearchOpen] = useState(false);
  const isFullscreen = useIsFullscreen();
  const { remoteControl } = useAppSettings();

  const inKode = activeTab === "kode";
  const isNewActive = (activeTab === "home" || inKode) && activeChatId === null;

  return (
    <div className="select-none space-y-2 px-2 pt-1 pb-1">
      {/* Sidebar toggle and search, in the window's drag region. Same x
          positions as FloatingSidebarButtonGroup (left-[92px] + p-1 capsule,
          size-6 icons, gap-1) so they don't jump when the sidebar toggles. */}
      <div
        data-tauri-drag-region
        className={cn("flex items-center gap-1 pt-1.5 pb-1", isFullscreen ? "pr-1 pl-2.5" : "pr-1 pl-[88px]")}
      >
        <button type="button" onClick={toggleSidebar} title="Hide sidebar (⌘B)" aria-label="Hide sidebar" className={iconButton}>
          <PanelLeft size={15} strokeWidth={1.5} />
        </button>
        <button
          type="button"
          onClick={() => setSearchOpen(true)}
          title={inKode ? "Search threads" : "Search chats"}
          aria-label={inKode ? "Search threads" : "Search chats"}
          className={iconButton}
        >
          <Search size={15} strokeWidth={1.5} />
        </button>
      </div>

      <ModeSwitch kode={inKode} onChange={(kode) => setActiveTab(kode ? "kode" : "home")} />

      <nav aria-label="Main" className="space-y-0.5 pt-0.5">
        <SidebarNavItem icon={Plus} label={inKode ? "New thread" : "New chat"} active={isNewActive} onClick={() => newChat()} />

        {inKode ? (
          // Run Kode here from your phone or the web (Settings → Remote control).
          <SidebarNavItem
            icon={MonitorSmartphone}
            label="Remote control"
            onClick={() => openSettings("remote")}
            trailing={remoteControl ? <RemoteDot /> : null}
          />
        ) : (
          <>
            <SidebarNavItem icon={Palette} label="Canvas" active={activeTab === "canvas"} onClick={() => setActiveTab("canvas")} />
            <SidebarNavItem
              icon={ListTodo}
              label="Tasks"
              active={activeTab === "tasks"}
              onClick={() => setActiveTab("tasks")}
              trailing={<TaskCount />}
            />
            <SidebarNavItem
              icon={Sunrise}
              label="Assistant"
              active={activeTab === "assistant"}
              onClick={() => setActiveTab("assistant")}
              trailing={
                <QuietBoundary>
                  <AssistantCount />
                </QuietBoundary>
              }
            />
            {/* Agents are for the Kontinue chat only; Customize shows everywhere. */}
            <SidebarNavItem icon={Bot} label="Agents" onClick={() => openSettings("agents")} />
          </>
        )}

        <SidebarNavItem icon={Plug2} label="Customize" onClick={() => openSettings("customize")} />
      </nav>

      <SearchModal open={searchOpen} onOpenChange={setSearchOpen} />
    </div>
  );
}
