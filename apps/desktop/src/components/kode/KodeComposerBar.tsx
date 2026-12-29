import { homeOf, withoutWorktrees } from "@/lib/kode-worktree-home";
import {
  Check,
  ChevronDown,
  FolderPlus,
  GitBranch,
  GitFork,
  Laptop,
  Loader2,
  Search,
  X,
} from "lucide-react";
import { type ComponentProps, type ReactNode, useState } from "react";
import { type KodeProject, useKodeWorkspace } from "../../lib/kode-workspace";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "../ui/dropdown-menu";
import { ProjectIcon } from "./Logo";
import { BranchPicker } from "./BranchPicker";
import { useBranches } from "@/lib/git-branches";
import { updateSettings, useAppSettings } from "../../lib/app-settings";
import { addWorktree, branchPrefix, isWorktreePath, setWorktreeBase, useWorktreeBase } from "../../lib/kode-branches";

const errorText = (error: unknown) =>
  typeof error === "string"
    ? error
    : error instanceof Error
      ? error.message
      : "Something went wrong.";

/** A control in the row under the composer. */
export function BarButton({ icon, label, chevron = true, ...props }: { icon: ReactNode; label: string; chevron?: boolean } & ComponentProps<"button">) {
  return (
    <button
      type="button"
      {...props}
      className="flex h-7 max-w-[220px] min-w-0 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground transition-colors row-hover hover:text-foreground disabled:cursor-default disabled:opacity-45 data-[state=open]:bg-selected data-[state=open]:text-foreground"
    >
      <span className="shrink-0">{icon}</span>
      <span className="truncate">{label}</span>
      {chevron ? <ChevronDown size={11} className="shrink-0" /> : null}
    </button>
  );
}

/** Search field inside a menu; stops the menu from stealing keystrokes. */
function MenuSearch({
  value,
  onChange,
  placeholder,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder: string;
}) {
  return (
    <div className="flex items-center gap-2 px-3 pt-1.5 pb-2">
      <Search size={12} className="shrink-0 text-muted-foreground" />
      <input
        // biome-ignore lint/a11y/noAutofocus: the search field should take focus when the menu opens
        autoFocus
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => e.stopPropagation()}
        placeholder={placeholder}
        className="w-full bg-transparent text-body outline-none placeholder:text-faint"
      />
    </div>
  );
}

/** Inline "name it" field (new branch / new worktree). */
function NameField({
  placeholder,
  busy,
  onSubmit,
  onCancel,
  initial = "",
}: {
  placeholder: string;
  busy: boolean;
  onSubmit: (name: string) => void;
  onCancel: () => void;
  initial?: string;
}) {
  const [name, setName] = useState(initial);
  return (
    <form
      className="flex items-center gap-1.5 px-2 py-1.5"
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) onSubmit(name.trim());
      }}
    >
      <input
        // biome-ignore lint/a11y/noAutofocus: the name field should take focus when it opens
        autoFocus
        value={name}
        disabled={busy}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") onCancel();
        }}
        placeholder={placeholder}
        className="btn-quiet h-7 min-w-0 flex-1 rounded-lg px-2.5 text-label outline-none placeholder:text-faint"
      />
      <button
        type="submit"
        disabled={busy || !name.trim()}
        className="btn-primary flex h-7 shrink-0 items-center rounded-lg px-2.5 text-label font-medium disabled:opacity-50"
      >
        {busy ? <Loader2 size={12} className="animate-spin" /> : "Create"}
      </button>
    </form>
  );
}

/**
 * Footer under the new-session composer: which project, where to work
 * (local folder or a new git worktree) and which branch. Renders nothing
 * when there is no project — the caller should omit the footer entirely.
 */
export function KodeComposerBar({
  project,
  end,
}: {
  project: KodeProject | null;
  /** Sits in the banner, to the left of the branch. */
  end?: ReactNode;
}) {
  const { projects, newChat, importFolder, ensureFolder } = useKodeWorkspace();
  const { newThreadWorkspace } = useAppSettings();
  const autoWorktree = newThreadWorkspace === "worktree";
  const projectPath = project?.path ?? null;
  const inWorktree = isWorktreePath(projectPath);

  // Project picker
  const [projectQuery, setProjectQuery] = useState("");
  const home = project && homeOf(project, projects);
  const visibleProjects = withoutWorktrees(projects).filter((p: KodeProject) =>
    `${p.name} ${p.path}`.toLowerCase().includes(projectQuery.trim().toLowerCase()),
  );

  // Work in → new worktree
  const [worktreeOpen, setWorktreeOpen] = useState(false);
  const [worktreeBusy, setWorktreeBusy] = useState(false);
  const [worktreeError, setWorktreeError] = useState<string | null>(null);

  const { branches, reload: reloadBranches } = useBranches(projectPath);
  // In "New worktree" mode the branch chip picks where the worktree starts;
  // it doesn't switch this folder's branch.
  const worktreeBase = useWorktreeBase(projectPath);
  const choosingBase = autoWorktree && !inWorktree;

  const createWorktree = async (branch: string) => {
    if (!projectPath) return;
    setWorktreeBusy(true);
    setWorktreeError(null);
    try {
      const path = await addWorktree(projectPath, branch, worktreeBase);
      newChat(ensureFolder(path));
      setWorktreeOpen(false);
    } catch (error) {
      setWorktreeError(errorText(error));
    } finally {
      setWorktreeBusy(false);
    }
  };

  if (!project || !projectPath || !home) return null;

  return (
    <>
      <div className="flex min-w-0 flex-1 items-center gap-0.5">
        {/* Project */}
        <DropdownMenu
          onOpenChange={(open: boolean) => {
            if (!open) setProjectQuery("");
          }}
        >
          <DropdownMenuTrigger asChild>
            <BarButton icon={<ProjectIcon path={home.path} />} label={home.name} />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" side="top" sideOffset={8} className="w-72">
            <MenuSearch
              value={projectQuery}
              onChange={setProjectQuery}
              placeholder="Search projects"
            />
            <DropdownMenuSeparator />
            <div className="max-h-64 overflow-y-auto">
              {visibleProjects.map((p: KodeProject) => (
                <DropdownMenuItem
                  key={p.id}
                  onSelect={() => newChat(p.id)}
                  className="flex items-center gap-2.5"
                >
                  <ProjectIcon path={p.path} />
                  <span className="min-w-0 flex-1 truncate text-body">{p.name}</span>
                  {p.id === home.id ? (
                    <Check size={12} className="shrink-0 text-foreground" />
                  ) : null}
                </DropdownMenuItem>
              ))}
              {visibleProjects.length === 0 ? (
                <p className="px-3 py-2 text-label text-muted-foreground">No matching projects.</p>
              ) : null}
            </div>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              onSelect={() => void importFolder()}
              className="flex items-center gap-2.5"
            >
              <FolderPlus size={12} className="shrink-0" />
              <span className="text-body">Add project folder…</span>
            </DropdownMenuItem>
            <DropdownMenuItem
              onSelect={() => newChat(null)}
              className="flex items-center gap-2.5"
            >
              <X size={12} className="shrink-0" />
              <span className="text-body">Don't work in a project</span>
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>

        {/* Work in */}
        <DropdownMenu
          onOpenChange={(open: boolean) => {
            if (!open) {
              setWorktreeOpen(false);
              setWorktreeError(null);
            }
          }}
        >
          <DropdownMenuTrigger asChild>
            <BarButton
              icon={inWorktree || autoWorktree ? <GitFork size={13} /> : <Laptop size={13} />}
              label={inWorktree ? "This worktree" : autoWorktree ? "New worktree" : "Current checkout"}
            />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" side="top" sideOffset={8} className="w-72">
            <p className="px-2.5 pt-1 pb-1.5 text-label text-faint">
              Work in
            </p>
            <DropdownMenuItem
              onSelect={() => updateSettings({ newThreadWorkspace: "local" })}
              className="flex items-center gap-2.5"
            >
              <Laptop size={12} className="shrink-0" />
              <span className="flex-1 text-body">{inWorktree ? "This worktree" : "Current checkout"}</span>
              {inWorktree || !autoWorktree ? <Check size={12} className="shrink-0 text-foreground" /> : null}
            </DropdownMenuItem>
            {!inWorktree ? (
              <DropdownMenuItem
                onSelect={() => updateSettings({ newThreadWorkspace: "worktree" })}
                className="flex items-center gap-2.5"
              >
                <GitFork size={12} className="shrink-0" />
                <span className="min-w-0 flex-1">
                  <span className="block text-body">New worktree, named from your message</span>
                  <span className="block text-label text-muted-foreground">
                    On its own branch, the default for new threads
                  </span>
                </span>
                {autoWorktree ? <Check size={12} className="shrink-0 text-foreground" /> : null}
              </DropdownMenuItem>
            ) : null}
            {worktreeOpen ? (
              <>
                <NameField
                  initial={branchPrefix()}
                  placeholder="Branch for the new worktree"
                  busy={worktreeBusy}
                  onSubmit={(name) => void createWorktree(name)}
                  onCancel={() => setWorktreeOpen(false)}
                />
                {worktreeError ? (
                  <p className="px-3 pb-1.5 text-caption text-danger">{worktreeError}</p>
                ) : null}
              </>
            ) : (
              <DropdownMenuItem
                onSelect={(event: Event) => {
                  event.preventDefault();
                  setWorktreeOpen(true);
                }}
                className="flex items-center gap-2.5"
              >
                <GitFork size={12} className="shrink-0" />
                <span className="min-w-0 flex-1">
                  <span className="block text-body">New worktree with a branch name…</span>
                  <span className="block text-label text-muted-foreground">
                    Separate folder on its own branch
                  </span>
                </span>
              </DropdownMenuItem>
            )}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      <div className="ml-auto flex min-w-0 items-center gap-1">
        {end}
        <BranchPicker
          root={projectPath}
          repoName={home.name}
          align="end"
          onChanged={() => void reloadBranches()}
          onPickBase={choosingBase ? (branch) => setWorktreeBase(projectPath, branch) : undefined}
          base={worktreeBase}
        >
          <BarButton
            icon={<GitBranch size={13} />}
            label={
              choosingBase
                ? `from ${worktreeBase ?? branches?.current ?? "current branch"}`
                : (branches?.current ?? "Branch")
            }
          />
        </BranchPicker>
      </div>
    </>
  );
}
