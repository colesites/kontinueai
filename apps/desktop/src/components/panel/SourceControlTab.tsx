// Source control: write the message, commit, and go through what changed.
// Diffs open as a tab in the main area.

import { deviceStore } from "@/lib/device-store";
import { ArrowDown, ArrowUp, Check, ChevronDown, FolderTree, GitBranch, Loader2, Minus, Plus, RefreshCw, ScanSearch, PenLine, Undo2 } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { BranchPicker } from "@/components/kode/BranchPicker";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { fallbackDraft, draftShip, gitCommit, isDefaultBranch, type ShipAction, shipInfo } from "@/lib/kode-ship";
import { openDiff, openPanel } from "@/lib/kode-panel";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { errorText, GIT_MARK, gitDiscard, type GitFileChange, githubWebUrl, gitPull, gitPush, gitStage, type GitStatus } from "./panel-api";
import { ShipDialog } from "./ShipDialog";
import { EmptyState } from "./WorkspacePanel";
import { theTrash } from "@/lib/platform";

type GitState = { status: GitStatus | null; error: string | null; loading: boolean; refresh: () => Promise<void> };

const TREE_KEY = "kontinue.changes.tree";
const iconButton = "grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground transition-colors row-hover hover:text-foreground disabled:opacity-40";

export function Counts({ additions, deletions }: { additions: number; deletions: number }) {
  return (
    <span className="tnum shrink-0 text-label">
      {additions > 0 ? <span className="text-success">+{additions.toLocaleString()}</span> : null}
      {additions > 0 && deletions > 0 ? " " : null}
      {deletions > 0 ? <span className="text-danger">−{deletions.toLocaleString()}</span> : null}
    </span>
  );
}

function FileRow({ file, staged, busy, hideFolder, onStage, onDiscard }: { file: GitFileChange; staged: boolean; busy: boolean; hideFolder: boolean; onStage: () => void; onDiscard: () => void }) {
  const [asking, setAsking] = useState(false);
  const slash = file.path.lastIndexOf("/");
  const { letter, tone } = GIT_MARK[file.status];
  return (
    <div onMouseLeave={() => setAsking(false)} className={cn("group/file relative flex h-7 items-center rounded-lg pr-2 transition-colors row-hover", hideFolder ? "pl-6" : "pl-2.5")}>
      <button type="button" title={file.path} onClick={() => openDiff(file.path)} className="flex min-w-0 flex-1 items-baseline gap-2 text-left text-body">
        <span className={cn("truncate", file.status === "deleted" && "text-muted-foreground line-through")}>{file.path.slice(slash + 1)}</span>
        {hideFolder ? null : <span className="min-w-0 flex-1 truncate text-label text-faint">{file.path.slice(0, Math.max(0, slash))}</span>}
      </button>
      <span className="flex shrink-0 items-center gap-2 pl-2 group-focus-within/file:invisible group-hover/file:invisible">
        <Counts additions={file.additions} deletions={file.deletions} />
        <span className={cn("w-3 text-center text-label", tone)}>{letter}</span>
      </span>
      <span className="absolute right-1.5 flex items-center opacity-0 group-focus-within/file:opacity-100 group-hover/file:opacity-100">
        {staged ? null : asking ? (
          <button type="button" disabled={busy} onClick={onDiscard} className="h-6 rounded-md px-2 text-label text-danger row-hover">
            Discard?
          </button>
        ) : (
          <button type="button" disabled={busy} title={`Discard (your version goes to ${theTrash})`} aria-label={`Discard ${file.path}`} onClick={() => setAsking(true)} className={iconButton}>
            <Undo2 size={13} />
          </button>
        )}
        <button type="button" disabled={busy} title={staged ? "Unstage" : "Stage"} aria-label={`${staged ? "Unstage" : "Stage"} ${file.path}`} onClick={onStage} className={iconButton}>
          {staged ? <Minus size={14} /> : <Plus size={14} />}
        </button>
      </span>
    </div>
  );
}

function Group({ title, files, actions, children }: { title: string; files: GitFileChange[]; actions: ReactNode; children: ReactNode }) {
  const [open, setOpen] = useState(true);
  if (files.length === 0) return null;
  return (
    <section className="px-1.5 pb-2">
      <div className="group/head flex h-8 items-center pr-1 pl-2.5">
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-w-0 flex-1 items-center gap-1.5 text-label text-muted-foreground hover:text-foreground">
          {title}
          <span className="tnum text-faint">{files.length}</span>
          <ChevronDown size={12} className={cn("text-faint transition-transform", !open && "-rotate-90")} />
        </button>
        {actions}
      </div>
      {open ? children : null}
    </section>
  );
}

export function SourceControlTab({ projectPath, git }: { projectPath: string; git: GitState }) {
  const { activeChatId, chats } = useKodeWorkspace();
  const { status } = git;
  const [message, setMessage] = useState("");
  const [writing, setWriting] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [ship, setShip] = useState<ShipAction | null>(null);
  const [tree, setTree] = useState(() => deviceStore.getItem(TREE_KEY) === "1");
  const input = useRef<HTMLTextAreaElement>(null);
  const abort = useRef<AbortController | null>(null);
  const chatTitle = chats.find((chat) => chat.id === activeChatId)?.title ?? null;

  // biome-ignore lint/correctness/useExhaustiveDependencies: another project starts clean
  useEffect(() => {
    setMessage("");
    setError(null);
    setNotice(null);
    return () => abort.current?.abort();
  }, [projectPath]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: grows with the message
  useEffect(() => {
    const node = input.current;
    if (!node) return;
    node.style.height = "0";
    node.style.height = `${Math.min(160, Math.max(56, node.scrollHeight))}px`;
  }, [message]);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 5000);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const staged = useMemo(() => status?.files.filter((file) => file.staged) ?? [], [status]);
  const unstaged = useMemo(() => status?.files.filter((file) => file.unstaged) ?? [], [status]);

  if (!status) return <EmptyState>{git.error ?? <Loader2 className="size-4 animate-spin" />}</EmptyState>;
  if (!status.isRepo) return <EmptyState>This folder isn't a git repository.</EmptyState>;

  const run = async (name: string, work: () => Promise<unknown>, done?: string) => {
    setBusy(name);
    setError(null);
    try {
      await work();
      if (done) setNotice(done);
      return true;
    } catch (reason) {
      setError(errorText(reason));
      return false;
    } finally {
      setBusy(null);
      void git.refresh();
    }
  };
  const paths = (files: GitFileChange[]) => files.flatMap((file) => (file.oldPath ? [file.path, file.oldPath] : [file.path]));
  const stage = (files: GitFileChange[], on: boolean) => void run("stage", () => gitStage(projectPath, paths(files), on));
  const discard = (files: GitFileChange[]) =>
    void run(
      "discard",
      async () => {
        for (const file of files) await gitDiscard(projectPath, file);
      },
      files.some((file) => file.status !== "deleted") ? `Your version is in ${theTrash}` : undefined,
    );

  const writeMessage = async () => {
    abort.current?.abort();
    const controller = new AbortController();
    abort.current = controller;
    setWriting(true);
    try {
      const draft = await draftShip(await shipInfo(projectPath, staged.length > 0), chatTitle, controller.signal);
      if (!controller.signal.aborted) setMessage(draft.commitMessage);
    } catch (reason) {
      if (!controller.signal.aborted) setError(errorText(reason));
    } finally {
      if (abort.current === controller) setWriting(false);
    }
  };

  const count = status.files.length;
  const github = githubWebUrl(status.remoteUrl);
  const commit = async (push: boolean) => {
    const onlyStaged = staged.length > 0;
    const ok = await run(
      "commit",
      async () => {
        const text = message.trim() || fallbackDraft(await shipInfo(projectPath, onlyStaged), chatTitle).commitMessage;
        await gitCommit(projectPath, text, onlyStaged);
        setMessage("");
        if (push) await gitPush(projectPath);
      },
      push ? "Committed and pushed" : "Committed",
    );
    if (ok) input.current?.blur();
  };
  const setTreeMode = (next: boolean) => {
    setTree(next);
    deviceStore.setItem(TREE_KEY, next ? "1" : "0");
  };

  const rows = (files: GitFileChange[], on: boolean) => {
    const row = (file: GitFileChange, hideFolder: boolean) => (
      <FileRow key={file.path} file={file} staged={on} busy={busy !== null} hideFolder={hideFolder} onStage={() => stage([file], !on)} onDiscard={() => discard([file])} />
    );
    if (!tree) return files.map((file) => row(file, false));
    const folders = new Map<string, GitFileChange[]>();
    for (const file of files) {
      const folder = file.path.slice(0, Math.max(0, file.path.lastIndexOf("/")));
      folders.set(folder, [...(folders.get(folder) ?? []), file]);
    }
    return [...folders]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([folder, list]) => (
        <div key={folder}>
          <p title={folder} className="truncate px-2.5 pt-1.5 pb-0.5 text-label text-faint">
            {folder || "Project folder"}
          </p>
          {list.map((file) => row(file, true))}
        </div>
      ));
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-11 shrink-0 items-center gap-1 pr-2 pl-1.5">
        <BranchPicker root={projectPath} side="bottom" onChanged={() => void git.refresh()}>
          <button type="button" title="Switch branch" className="flex h-7 min-w-0 items-center gap-1.5 rounded-lg px-2 text-body row-hover data-[state=open]:bg-selected">
            <GitBranch size={13} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
            <span className="truncate">{status.branch ?? "No branch"}</span>
            <ChevronDown size={11} className="shrink-0 text-faint" />
          </button>
        </BranchPicker>
        <div className="flex-1" />
        {status.behind > 0 ? (
          <button type="button" disabled={busy !== null} title="Pull" onClick={() => void run("pull", () => gitPull(projectPath), "Up to date")} className="tnum flex h-6 items-center gap-0.5 rounded-md px-1.5 text-label text-muted-foreground row-hover hover:text-foreground">
            {busy === "pull" ? <Loader2 size={12} className="animate-spin" /> : <ArrowDown size={12} />}
            {status.behind}
          </button>
        ) : null}
        {status.ahead > 0 ? (
          <button type="button" disabled={busy !== null} title="Push" onClick={() => void run("push", () => gitPush(projectPath), "Pushed")} className="tnum flex h-6 items-center gap-0.5 rounded-md px-1.5 text-label text-muted-foreground row-hover hover:text-foreground">
            {busy === "push" ? <Loader2 size={12} className="animate-spin" /> : <ArrowUp size={12} />}
            {status.ahead}
          </button>
        ) : null}
        {github ? (
          <button type="button" onClick={() => setShip("pr")} className="btn-quiet h-7 rounded-lg px-2.5 text-label font-medium">
            Create PR
          </button>
        ) : null}
      </div>

      <div className="shrink-0 space-y-2 px-3 pb-3">
        <div className="relative">
          <textarea
            ref={input}
            value={message}
            onChange={(event) => setMessage(event.target.value)}
            onKeyDown={(event) => {
              event.stopPropagation();
              if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && count > 0) {
                event.preventDefault();
                void commit(false);
              }
            }}
            placeholder="Message"
            aria-label="Commit message"
            className="block min-h-14 w-full resize-none rounded-xl border border-edge bg-transparent py-2 pr-9 pl-3 text-body leading-relaxed outline-none placeholder:text-faint focus:border-edge-strong"
          />
          <button type="button" disabled={count === 0} title={writing ? "Writing" : "Write the message from the diff"} aria-label="Write the message from the diff" onClick={() => (writing ? abort.current?.abort() : void writeMessage())} className={cn(iconButton, "absolute top-1.5 right-1.5")}>
            {writing ? <Loader2 size={13} className="animate-spin" /> : <PenLine size={13} />}
          </button>
        </div>
        <div className="flex">
          <button type="button" disabled={count === 0 || busy !== null} onClick={() => void commit(false)} className="btn-primary flex h-8 min-w-0 flex-1 items-center justify-center gap-1.5 rounded-l-lg text-label font-medium disabled:opacity-40">
            {busy === "commit" ? <Loader2 size={13} className="animate-spin" /> : <Check size={13} strokeWidth={2.2} />}
            {staged.length ? `Commit ${staged.length} staged` : "Commit"}
          </button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button" aria-label="More ways to commit" disabled={count === 0 || busy !== null} className="btn-primary ml-px grid h-8 w-8 place-items-center rounded-r-lg disabled:opacity-40">
                <ChevronDown size={13} />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-60">
              <DropdownMenuItem onSelect={() => void commit(false)}>Commit</DropdownMenuItem>
              {status.remoteUrl ? <DropdownMenuItem onSelect={() => (isDefaultBranch(status.branch, null) ? setShip("push") : void commit(true))}>Commit and push</DropdownMenuItem> : null}
              {github ? <DropdownMenuItem onSelect={() => setShip("pr")}>Commit and create a pull request</DropdownMenuItem> : null}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        {error ? <p className="text-label break-words text-danger select-text">{error}</p> : notice ? <p role="status" className="text-label text-muted-foreground">{notice}</p> : null}
      </div>

      <div className="flex h-9 shrink-0 items-center gap-0.5 border-t border-edge pr-2 pl-4 text-label">
        <span className="flex min-w-0 flex-1 items-center gap-2">
          {count === 0 ? "No changes" : `${count} change${count === 1 ? "" : "s"}`}
          <Counts additions={status.additions} deletions={status.deletions} />
        </span>
        <button type="button" disabled={count === 0} onClick={() => openPanel("review")} title="Have an agent review this" className="mr-0.5 flex h-6 items-center gap-1.5 rounded-md px-1.5 text-muted-foreground row-hover hover:text-foreground disabled:opacity-40">
          <ScanSearch size={13} strokeWidth={1.7} />
          Review
        </button>
        <button type="button" title={tree ? "Show as a list" : "Group by folder"} aria-label="Group by folder" aria-pressed={tree} onClick={() => setTreeMode(!tree)} className={cn(iconButton, "aria-pressed:text-foreground")}>
          <FolderTree size={13} strokeWidth={1.7} />
        </button>
        <button type="button" title="Refresh" aria-label="Refresh" onClick={() => void git.refresh()} className={iconButton}>
          <RefreshCw size={13} strokeWidth={1.7} />
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        <Group
          title="Staged"
          files={staged}
          actions={
            <>
              <button type="button" disabled={busy !== null} title="Unstage all" aria-label="Unstage all" onClick={() => stage(staged, false)} className={iconButton}>
                <Minus size={14} />
              </button>
              <button type="button" onClick={() => openDiff(null)} className="h-6 rounded-md px-1.5 text-label text-muted-foreground row-hover hover:text-foreground">
                View all
              </button>
            </>
          }
        >
          {rows(staged, true)}
        </Group>
        <Group
          title={staged.length ? "Not staged" : "Changes"}
          files={unstaged}
          actions={
            <>
              <DiscardAll disabled={busy !== null} onDiscard={() => discard(unstaged)} />
              <button type="button" disabled={busy !== null} title="Stage all" aria-label="Stage all" onClick={() => stage(unstaged, true)} className={iconButton}>
                <Plus size={14} />
              </button>
              <button type="button" onClick={() => openDiff(null)} className="h-6 rounded-md px-1.5 text-label text-muted-foreground row-hover hover:text-foreground">
                View all
              </button>
            </>
          }
        >
          {rows(unstaged, false)}
        </Group>
      </div>

      <ShipDialog open={ship !== null} onOpenChange={(open) => !open && setShip(null)} root={projectPath} chatTitle={chatTitle} initialAction={ship ?? "pr"} onDone={() => void git.refresh()} onViewPullRequests={() => openPanel("prs")} />
    </div>
  );
}

function DiscardAll({ disabled, onDiscard }: { disabled: boolean; onDiscard: () => void }) {
  const [asking, setAsking] = useState(false);
  return asking ? (
    <button
      type="button"
      disabled={disabled}
      onBlur={() => setAsking(false)}
      onMouseLeave={() => setAsking(false)}
      onClick={() => {
        setAsking(false);
        onDiscard();
      }}
      className="h-6 rounded-md px-1.5 text-label text-danger row-hover"
    >
      Discard all?
    </button>
  ) : (
    <button type="button" disabled={disabled} title={`Discard all (your versions go to ${theTrash})`} aria-label="Discard all" onClick={() => setAsking(true)} className={iconButton}>
      <Undo2 size={13} />
    </button>
  );
}
