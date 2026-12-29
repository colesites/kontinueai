// Where this thread works: the computer, the folder, the apps that can open
// it, its scripts, branch and changes, then what is running there.

import { rememberHome } from "@/lib/kode-worktree-home";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, ChevronRight, CodeXml, Copy, FileDiff, Folder, FolderOpen, GitBranch, GitFork, Laptop, Plug2, Plus, SlidersHorizontal, SquareTerminal } from "lucide-react";
import { useQuery } from "convex/react";
import { useState } from "react";
import { BranchPicker } from "@/components/kode/BranchPicker";
import { useBranches } from "@/lib/git-branches";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { UsageBar } from "@/components/usage/KodeUsageCard";
import { ModelPlanUsage } from "@/components/usage/ModelPlanUsage";
import { api } from "@/lib/convex-api";
import { isWorktreePath } from "@/lib/kode-branches";
import { useChatContext } from "@/lib/kode-chat-context";
import { type OpenInApp, useOpenIn } from "@/lib/kode-open-in";
import { useComputerName } from "@/lib/kode-remote-host";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { BackgroundTasksSections } from "./BackgroundTasks";
import { EditEnvironmentDialog } from "./EditEnvironmentDialog";
import { Group, Line, LineButton } from "./environment-ui";
import { errorText } from "./panel-api";
import { ProjectScripts } from "./ProjectScripts";
import { Counts } from "./SourceControlTab";
import { SubagentsSection } from "./SubagentsSection";
import type { useGitStatus } from "./use-git-status";
import type { PanelTab } from "./WorkspacePanel";
import { showInFolder } from "@/lib/platform";

const down = <ChevronDown size={13} className="shrink-0 text-faint" />;
const compact = new Intl.NumberFormat("en-US", { notation: "compact" });

function AppIcon({ app, size = 14 }: { app: OpenInApp; size?: number }) {
  if (app.id === "cursor") return <ModelSelectorLogo provider="cursor" className="size-3.5" />;
  return app.terminal ? <SquareTerminal size={size} strokeWidth={1.6} /> : <CodeXml size={size} strokeWidth={1.6} />;
}

function OpenIn({ path }: { path: string }) {
  const { apps, preferred, open } = useOpenIn();
  const [error, setError] = useState<string | null>(null);
  if (!preferred) return null;
  const go = (app: OpenInApp) => {
    setError(null);
    open(app, path).catch((reason: unknown) => setError(errorText(reason)));
  };
  return (
    <>
      <div className="flex items-center">
        <LineButton icon={<AppIcon app={preferred} />} onClick={() => go(preferred)} className={apps.length > 1 ? "rounded-r-none pr-0" : undefined}>
          Open in {preferred.name}
        </LineButton>
        {apps.length > 1 ? (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button" aria-label="Open in another app" title="Open in another app" className="grid h-8 w-8 shrink-0 place-items-center rounded-r-lg row-hover data-[state=open]:bg-selected">
                {down}
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-52">
              {apps.map((app) => (
                <DropdownMenuItem key={app.id} onSelect={() => go(app)}>
                  <AppIcon app={app} />
                  <span className="flex-1">{app.name}</span>
                  {app.id === preferred.id ? <Check size={13} /> : null}
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </div>
      {error ? <p className="px-2.5 pb-1 text-label text-danger">{error}</p> : null}
    </>
  );
}

function Checkout({ path, onEdit }: { path: string; onEdit: () => void }) {
  const { newChat, ensureFolder } = useKodeWorkspace();
  const { branches, reload } = useBranches(path);
  const inWorktree = isWorktreePath(path);
  const others = (branches?.worktrees ?? []).filter((worktree) => worktree.path !== path);
  return (
    <DropdownMenu onOpenChange={(open) => open && void reload()}>
      <DropdownMenuTrigger asChild>
        <LineButton icon={inWorktree ? <GitFork size={14} strokeWidth={1.6} /> : <Folder size={14} strokeWidth={1.6} />} title={path} end={down}>
          {inWorktree ? "This worktree" : "Current checkout"}
        </LineButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-(--radix-dropdown-menu-trigger-width) min-w-60">
        {others.length ? (
          <>
            <p className="px-2.5 pt-1 pb-1.5 text-label text-faint">Start a thread in</p>
            {others.map((worktree) => (
              <DropdownMenuItem key={worktree.path} title={worktree.path} onSelect={() => {
                  rememberHome(worktree.path, path);
                  newChat(ensureFolder(worktree.path));
                }}>
                <GitFork size={14} strokeWidth={1.5} />
                <span className="truncate">{worktree.branch}</span>
              </DropdownMenuItem>
            ))}
            <DropdownMenuSeparator />
          </>
        ) : null}
        <DropdownMenuItem onSelect={onEdit}>
          <Plus size={14} strokeWidth={1.5} />
          New worktree
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void revealItemInDir(path).catch(() => undefined)}>
          <FolderOpen size={14} strokeWidth={1.5} />
          {showInFolder}
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void navigator.clipboard.writeText(path).catch(() => undefined)}>
          <Copy size={14} strokeWidth={1.5} />
          Copy path
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function Context() {
  const { openSettings } = useKodeWorkspace();
  const context = useChatContext();
  const [open, setOpen] = useState(false);
  if (!context || context.max <= 0) return null;
  const share = Math.min(100, (context.used / context.max) * 100);
  return (
    <Group>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-body row-hover">
        <span className="flex-1 text-left">Context</span>
        <span className="w-14">
          <UsageBar pct={share} className="h-1" />
        </span>
        <span className="tnum text-label text-muted-foreground">{share > 0 && share < 1 ? "<1" : Math.round(share)}%</span>
        <ChevronRight size={12} className={cn("text-faint transition-transform", open && "rotate-90")} />
      </button>
      {open ? (
        <div className="space-y-3.5 px-2.5 pt-1.5 pb-2">
          <p className="tnum text-label text-muted-foreground">
            {compact.format(context.used)} of {compact.format(context.max)} tokens, {context.modelName}
          </p>
          <ModelPlanUsage modelId={context.modelId} onSeeAll={() => openSettings("usage")} />
        </div>
      ) : null}
    </Group>
  );
}

export function EnvironmentTab({ projectName, projectPath, git, onOpenTab }: { projectName: string | null; projectPath: string; git: ReturnType<typeof useGitStatus>; onOpenTab: (tab: PanelTab | "terminal") => void }) {
  const { activeChatId, setActiveTab } = useKodeWorkspace();
  const computer = useComputerName();
  const connectors = useQuery(api.connectors.listConnectors, {});
  const [editing, setEditing] = useState(false);
  const { status } = git;
  const edit = () => setEditing(true);
  const now = Date.now();
  const stale = (connectors ?? []).filter((connector) => connector.connected && connector.tokenExpiresAt && connector.tokenExpiresAt < now).length;
  const connected = (connectors ?? []).filter((connector) => connector.connected).length - stale;

  return (
    <div className="flex-1 overflow-y-auto">
      {editing ? <EditEnvironmentDialog projectName={projectName} projectPath={projectPath} onClose={() => setEditing(false)} /> : null}
      <Group>
        <Line icon={<Laptop size={14} strokeWidth={1.6} />} className="text-muted-foreground">
          {computer}
        </Line>
        <Checkout path={projectPath} onEdit={edit} />
        <OpenIn path={projectPath} />
        <ProjectScripts root={projectPath} />
        <LineButton icon={<SlidersHorizontal size={13} strokeWidth={1.7} />} onClick={edit}>
          Variables and settings
        </LineButton>
      </Group>

      <Group>
        {status?.isRepo ? (
          <>
            <BranchPicker root={projectPath} repoName={projectName} side="bottom" onChanged={() => void git.refresh()}>
              <LineButton
                icon={<GitBranch size={14} strokeWidth={1.6} />}
                end={
                  <>
                    {status.ahead || status.behind ? (
                      <span className="tnum shrink-0 text-label text-muted-foreground" title={`${status.ahead} to push, ${status.behind} to pull`}>
                        {status.ahead ? `↑${status.ahead}` : ""} {status.behind ? `↓${status.behind}` : ""}
                      </span>
                    ) : null}
                    {down}
                  </>
                }
              >
                {status.branch ?? "No branch"}
              </LineButton>
            </BranchPicker>
            <LineButton icon={<FileDiff size={14} strokeWidth={1.6} />} onClick={() => onOpenTab("changes")} end={status.files.length ? <Counts additions={status.additions} deletions={status.deletions} /> : null}>
              Changes <span className="text-muted-foreground">{status.files.length ? "Uncommitted" : "None"}</span>
            </LineButton>
          </>
        ) : (
          <Line icon={<GitBranch size={14} strokeWidth={1.6} />} className="text-muted-foreground">
            {git.error ?? (status ? "Not a git repository" : "Reading the repository")}
          </Line>
        )}
      </Group>

      <SubagentsSection />
      <BackgroundTasksSections chatId={activeChatId} root={projectPath} />
      <Context />
      {connectors ? (
        <Group>
          <LineButton icon={<Plug2 size={14} strokeWidth={1.6} />} onClick={() => setActiveTab("plugins")} end={<span className={cn("shrink-0 text-label", stale ? "text-caution" : "text-muted-foreground")}>{stale ? `${stale} to reconnect` : connected ? `${connected} connected` : "None"}</span>}>
            Connected apps
          </LineButton>
        </Group>
      ) : null}
    </div>
  );
}
