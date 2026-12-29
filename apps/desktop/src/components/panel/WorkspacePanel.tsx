import { deviceStore } from "@/lib/device-store";
import { useEffect, useState, type ReactNode } from "react";
import { FolderTree, GitBranch, GitPullRequest, Globe, PanelRight, ScanSearch } from "lucide-react";
import { cn } from "@/lib/utils";
import { EnvironmentTab } from "./EnvironmentTab";
import { SourceControlTab } from "./SourceControlTab";
import { ReviewTab } from "./ReviewTab";
import { PullRequestsTab } from "./PullRequestsTab";
import { FileTree, type OpenFile } from "./FileTree";
import { BrowserSidebar } from "./BrowserSidebar";
import type { useGitStatus } from "./use-git-status";
import { usePaneWidth } from "@/hooks/use-pane-width";
import { openPanel } from "@/lib/kode-panel";
import { useReview } from "@/lib/kode-review";
import { keyText } from "@/lib/kode-keybindings";

export type PanelTab = "environment" | "files" | "changes" | "review" | "prs" | "browser";

/** Rounded square with two bullet rows (like Claude Code's environment icon). */
function EnvironmentIcon({ size = 14, strokeWidth = 1.6 }: { size?: number; strokeWidth?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={strokeWidth} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <title>Environment</title>
      <rect x="3.5" y="3.5" width="17" height="17" rx="4" />
      <circle cx="8.25" cy="9.5" r="0.6" fill="currentColor" />
      <circle cx="8.25" cy="14.5" r="0.6" fill="currentColor" />
      <path d="M11 9.5h5.5M11 14.5h5.5" />
    </svg>
  );
}

type TabIcon = (props: { size?: number; strokeWidth?: number }) => React.ReactNode;

const TABS: { id: PanelTab; label: string; icon: TabIcon }[] = [
  { id: "environment", label: "Environment", icon: EnvironmentIcon },
  { id: "files", label: "Files", icon: FolderTree },
  { id: "changes", label: "Source control", icon: GitBranch },
  { id: "review", label: "Review", icon: ScanSearch },
  { id: "prs", label: "Pull requests", icon: GitPullRequest },
  { id: "browser", label: "Browser", icon: Globe },
];

const TAB_KEY = "kontinue.panel.tab";

function savedTab(): PanelTab {
  try {
    const raw = deviceStore.getItem(TAB_KEY);
    return TABS.find((entry) => entry.id === raw)?.id ?? "environment";
  } catch {
    return "environment";
  }
}

export type WorkspacePanelProps = {
  open: boolean;
  /** On screen, not behind another page. */
  visible: boolean;
  onClose: () => void;
  projectName: string | null;
  projectPath: string | null;
  git: ReturnType<typeof useGitStatus>;
  /** The last thing other UI asked to see here (lib/kode-panel.ts). */
  request?: { tab: PanelTab; path?: string; nonce: number };
  /** The file in front, marked in the tree. */
  currentFile: string | null;
  onOpenFile: OpenFile;
  onAttachFile: (path: string, isDir: boolean) => void;
  onOpenBrowserTab?: (url: string | null) => void;
};

// The right-hand workspace panel: its tabs line up with the main tab strip.
// Stays mounted while closed, so it opens where you left it.
export function WorkspacePanel({
  open,
  visible,
  onClose,
  projectName,
  projectPath,
  git,
  request,
  currentFile,
  onOpenFile,
  onAttachFile,
  onOpenBrowserTab,
}: WorkspacePanelProps) {
  const { width, outer, inner, grip } = usePaneWidth({ key: "kontinue.panel.width", initial: 420, min: 320, max: 900, handle: "left" });
  const [tab, setTab] = useState<PanelTab>(savedTab);

  // biome-ignore lint/correctness/useExhaustiveDependencies: every request counts, even for the same tab
  useEffect(() => {
    if (request) setTab(request.tab);
  }, [request?.nonce]);

  useEffect(() => {
    try {
      deviceStore.setItem(TAB_KEY, tab);
    } catch {
      // Storage unavailable: the tab just isn't remembered.
    }
  }, [tab]);

  const live = open && visible;
  const review = useReview(projectPath ?? "");
  const badge: Partial<Record<PanelTab, number>> = {
    changes: git.status?.files.length,
    review: review?.findings.filter((finding) => finding.state === "open").length,
  };

  return (
    <aside
      ref={outer}
      aria-label="Workspace panel"
      inert={!open}
      className={cn("relative h-full shrink-0 overflow-hidden transition-[width] duration-(--motion-slow) ease-(--ease-out)", open && "border-l border-edge")}
      style={{ width: open ? width : 0 }}
    >
      <div ref={inner} className="flex h-full" style={{ width }}>
        {/* In the layout, not over the page: a page is a native view above the
            app and would swallow a drag on a handle laid over it. */}
        <hr {...grip} aria-label="Resize panel" className="m-0 h-full w-1 shrink-0 cursor-col-resize border-0 bg-transparent outline-none focus-visible:bg-ring/40" />
        <div className="flex min-w-0 flex-1 flex-col">
          <div data-tauri-drag-region className="-ml-1 flex h-10 shrink-0 items-center gap-0.5 border-b border-edge pr-1.5 pl-2">
            {TABS.map(({ id, label, icon: Icon }) => {
              const active = tab === id;
              return (
                <button
                  key={id}
                  type="button"
                  title={active ? undefined : label}
                  aria-label={label}
                  aria-pressed={active}
                  onClick={() => setTab(id)}
                  className={cn(
                    "flex h-7 min-w-7 shrink-0 items-center justify-center gap-1.5 rounded-lg text-label transition-colors",
                    active ? "bg-selected px-2 text-foreground" : "text-muted-foreground row-hover hover:text-foreground",
                  )}
                >
                  <Icon size={14} strokeWidth={1.6} />
                  {active ? label : null}
                  {badge[id] ? <span className={cn("tnum text-caption text-faint", !active && "-ml-0.5 pr-1.5")}>{badge[id]}</span> : null}
                </button>
              );
            })}
            <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
            <button
              type="button"
              title={keyText("Hide panel (⌘J)")}
              aria-label="Hide panel"
              onClick={onClose}
              className="grid size-6 shrink-0 place-items-center rounded-md text-faint transition-colors row-hover hover:text-foreground"
            >
              <PanelRight size={15} strokeWidth={1.6} />
            </button>
          </div>

          <div className="relative min-h-0 flex-1">
          {!projectPath && tab !== "browser" ? (
            <EmptyState>Open a project folder to see its files and changes here.</EmptyState>
          ) : null}

          {projectPath ? (
            <>
              <TabPane active={tab === "environment"}>
                <EnvironmentTab
                  projectName={projectName}
                  projectPath={projectPath}
                  git={git}
                  onOpenTab={openPanel}
                />
              </TabPane>
              <TabPane active={tab === "changes"}>
                <SourceControlTab projectPath={projectPath} git={git} />
              </TabPane>
              <TabPane active={tab === "review"}>
                <ReviewTab projectPath={projectPath} status={git.status} />
              </TabPane>
              <TabPane active={tab === "prs"}>
                <PullRequestsTab projectPath={projectPath} active={live && tab === "prs"} />
              </TabPane>
              <TabPane active={tab === "files"}>
                <FileTree projectPath={projectPath} active={live && tab === "files"} status={git.status} current={currentFile} onOpen={onOpenFile} onAttach={onAttachFile} />
              </TabPane>
            </>
          ) : null}
          <TabPane active={tab === "browser"}>
            <BrowserSidebar active={live && tab === "browser"} onOpenInTab={onOpenBrowserTab} />
          </TabPane>
        </div>
        </div>
      </div>
    </aside>
  );
}

function TabPane({ active, children }: { active: boolean; children: ReactNode }) {
  return (
    <div className={cn("absolute inset-0 flex flex-col", !active && "invisible")}>
      {children}
    </div>
  );
}

export function EmptyState({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full items-center justify-center px-8 text-center text-label leading-relaxed text-muted-foreground">
      {children}
    </div>
  );
}
