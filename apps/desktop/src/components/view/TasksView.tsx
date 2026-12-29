// Tasks: pull requests and issues from your projects, and your own tasks.
// Any of them can start a thread that works on it.

import { deviceStore } from "@/lib/device-store";
import { withoutWorktrees } from "@/lib/kode-worktree-home";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, CircleDot, FolderGit2, GitPullRequest, GitPullRequestDraft, Loader2, Plus, RefreshCw, Search } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Page, PageTab } from "@/components/layout/ViewHeader";
import { ProjectIcon } from "@/components/kode/Logo";
import { PillButton, TextField } from "@/components/settings/settings-ui";
import { MyTasks } from "@/components/tasks/MyTasks";
import { formatWhen } from "@/components/layout/sidebar/SidebarChatRow";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { errorText } from "@/components/panel/panel-api";
import { composeThread } from "@/lib/kode-compose";
import { createIssue, type Issue, type Label, listIssues, listPullRequests, prReadiness, prThreadFor, type PullRequest, reviewersOf, summarizeChecks, usePrThreads } from "@/lib/kode-prs";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { keyText } from "@/lib/kode-keybindings";

type Tab = "prs" | "issues" | "mine";
type Project = { id: string; name: string; path: string };
type Row<T> = T & { project: Project };
type Loaded = { prs: Row<PullRequest>[]; issues: Row<Issue>[]; problems: Record<string, string> };

const TAB_KEY = "kontinue.tasks.tab";
const COLUMNS = "grid grid-cols-[72px_minmax(0,1fr)_112px_112px_128px_64px_84px] items-center gap-4 px-5";
const TONE = { good: "text-success", wait: "text-caution", bad: "text-danger", muted: "text-muted-foreground" } as const;

// Kept between visits, so coming back shows the list at once and then refreshes it.
let cache: Loaded | null = null;

function matches(query: string, item: { number: number; title: string; author?: { login?: string } | null; labels?: Label[] | null }, extra = "") {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  const text = `#${item.number} ${item.title} ${item.author?.login ?? ""} ${(item.labels ?? []).map((label) => label.name).join(" ")} ${extra}`.toLowerCase();
  return needle.split(/\s+/).every((word) => text.includes(word));
}

function Labels({ labels }: { labels?: Label[] | null }) {
  return (labels ?? []).slice(0, 3).map((label) => (
    <span key={label.name} className="flex shrink-0 items-center gap-1 rounded-md border border-edge-strong px-1.5 text-micro leading-4 text-muted-foreground">
      <span className="size-1.5 rounded-full" style={{ backgroundColor: label.color ? `#${label.color}` : "currentColor" }} />
      {label.name}
    </span>
  ));
}

function ItemTitle({ icon, title, labels, context, url }: { icon: React.ReactNode; title: string; labels?: Label[] | null; context: React.ReactNode; url: string }) {
  return (
    <button type="button" onClick={() => void openUrl(url)} title={title} className="group/title flex min-w-0 items-start gap-2.5 text-left">
      <span className="mt-0.5 shrink-0">{icon}</span>
      <span className="min-w-0">
        <span className="flex min-w-0 items-center gap-2">
          <span className="truncate text-body font-medium group-hover/title:underline">{title}</span>
          <Labels labels={labels} />
        </span>
        <span className="mt-0.5 flex min-w-0 items-center gap-1.5 text-label text-muted-foreground">{context}</span>
      </span>
    </button>
  );
}

function StartButton({ onClick, label }: { onClick: () => void; label: string }) {
  return (
    <button type="button" onClick={onClick} className="btn-quiet flex h-7 items-center justify-center gap-1.5 rounded-lg px-2.5 text-label font-medium">
      {label}
    </button>
  );
}

const issuePrompt = (issue: Issue) =>
  `Work on issue #${issue.number}: ${issue.title}\n${issue.url}\n\n${(issue.body ?? "").trim().slice(0, 6000)}`.trim();

const prPrompt = (pr: PullRequest) => {
  const checks = summarizeChecks(pr.statusCheckRollup);
  const todo =
    pr.mergeable === "CONFLICTING"
      ? "Resolve its merge conflicts with the base branch."
      : checks.failed > 0
        ? "Find out why its checks fail and fix them."
        : pr.reviewDecision === "CHANGES_REQUESTED"
          ? "Address the changes its reviewers asked for."
          : "Review it: read the diff, run what makes sense, and tell me what to change before it merges.";
  return `Pull request #${pr.number}: ${pr.title}\n${pr.url}\nBranch ${pr.headRefName} into ${pr.baseRefName}.\n\n${todo}`;
};

function PullRequests({ rows, onStart }: { rows: Row<PullRequest>[]; onStart: (project: Project, text: string) => void }) {
  const threads = usePrThreads();
  const { selectChat } = useKodeWorkspace();
  return (
    <>
      <div className={cn(COLUMNS, "h-8 border-b border-edge text-label text-faint")}>
        <span>ID</span>
        <span>Title</span>
        <span>Reviewers</span>
        <span>Checks</span>
        <span>Merge</span>
        <span>Updated</span>
        <span />
      </div>
      {rows.map((pr) => {
        const checks = summarizeChecks(pr.statusCheckRollup);
        const ready = prReadiness(pr);
        const thread = prThreadFor(threads, pr.url);
        const reviewers = reviewersOf(pr);
        const Icon = pr.isDraft ? GitPullRequestDraft : GitPullRequest;
        return (
          <div key={pr.url} className={cn(COLUMNS, "min-h-[58px] border-b border-edge py-2 text-label row-hover")}>
            <span className="tnum text-muted-foreground">#{pr.number}</span>
            <ItemTitle
              icon={<Icon size={15} strokeWidth={1.7} className={pr.isDraft ? "text-faint" : "text-success"} />}
              title={pr.title}
              labels={pr.labels}
              url={pr.url}
              context={
                <>
                  <span className="shrink-0">{pr.project.name}</span>
                  <span className="truncate font-mono text-caption">{pr.headRefName}</span>
                  <span className="tnum shrink-0 font-mono text-caption">
                    <span className="text-success">+{pr.additions}</span> <span className="text-danger">−{pr.deletions}</span>
                  </span>
                </>
              }
            />
            <span className="truncate" title={reviewers.map((reviewer) => `${reviewer.login}: ${reviewer.state.toLowerCase().replace("_", " ")}`).join("\n")}>
              {reviewers.length === 0 ? (
                <span className="text-faint">None</span>
              ) : (
                reviewers.map((reviewer, index) => (
                  <span key={reviewer.login} className={reviewer.state === "APPROVED" ? "text-success" : reviewer.state === "CHANGES_REQUESTED" ? "text-danger" : "text-muted-foreground"}>
                    {index ? ", " : ""}
                    {reviewer.login}
                  </span>
                ))
              )}
            </span>
            <span className={checks.failed ? "text-danger" : checks.pending ? "text-caution" : checks.total ? "text-success" : "text-faint"}>
              {checks.failed ? `${checks.failed} failing` : checks.pending ? `${checks.pending} running` : checks.total ? `${checks.passed} passed` : "None"}
            </span>
            <span className={TONE[ready.tone]}>{ready.label}</span>
            <span className="tnum text-muted-foreground">{formatWhen(Date.parse(pr.updatedAt))}</span>
            {thread ? <StartButton label="Open thread" onClick={() => selectChat(thread.chatId)} /> : <StartButton label="Start" onClick={() => onStart(pr.project, prPrompt(pr))} />}
          </div>
        );
      })}
    </>
  );
}

const ISSUE_COLUMNS = "grid grid-cols-[72px_minmax(0,1fr)_150px_96px_64px_84px] items-center gap-4 px-5";

function Issues({ rows, onStart }: { rows: Row<Issue>[]; onStart: (project: Project, text: string) => void }) {
  return (
    <>
      <div className={cn(ISSUE_COLUMNS, "h-8 border-b border-edge text-label text-faint")}>
        <span>ID</span>
        <span>Title</span>
        <span>Assigned to</span>
        <span>Comments</span>
        <span>Updated</span>
        <span />
      </div>
      {rows.map((issue) => (
        <div key={issue.url} className={cn(ISSUE_COLUMNS, "min-h-[58px] border-b border-edge py-2 text-label row-hover")}>
          <span className="tnum text-muted-foreground">#{issue.number}</span>
          <ItemTitle
            icon={<CircleDot size={15} strokeWidth={1.7} className="text-success" />}
            title={issue.title}
            labels={issue.labels}
            url={issue.url}
            context={
              <>
                <span className="shrink-0">{issue.project.name}</span>
                {issue.author?.login ? <span className="truncate">opened by {issue.author.login}</span> : null}
              </>
            }
          />
          <span className="truncate text-muted-foreground">
            {(issue.assignees ?? []).map((person) => person.login).join(", ") || <span className="text-faint">Nobody</span>}
          </span>
          <span className="tnum text-muted-foreground">{issue.comments?.length ?? 0}</span>
          <span className="tnum text-muted-foreground">{formatWhen(Date.parse(issue.updatedAt))}</span>
          <StartButton label="Start" onClick={() => onStart(issue.project, issuePrompt(issue))} />
        </div>
      ))}
    </>
  );
}

function NewIssue({ projects, initial, onClose, onCreated }: { projects: Project[]; initial: Project; onClose: () => void; onCreated: () => void }) {
  const [project, setProject] = useState(initial);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const create = async () => {
    setBusy(true);
    setError(null);
    try {
      await createIssue(project.path, title, body);
      onCreated();
      onClose();
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm" title="New issue" description={`Opens on GitHub in ${project.name}.`}>
        <DialogBody className="space-y-3 pb-4">
          <ProjectSelect projects={projects} value={project.id} onChange={(id) => setProject(projects.find((item) => item.id === id) ?? project)} />
          <TextField value={title} onChange={setTitle} placeholder="Title" className="w-full" autoFocus />
          <textarea value={body} onChange={(event) => setBody(event.target.value)} placeholder="What is wrong, or what should exist?" aria-label="Description" className={fieldClassName("h-32 resize-none py-2")} />
          {error ? <p className="text-label text-danger">{error}</p> : null}
        </DialogBody>
        <DialogFooter>
          <PillButton onClick={onClose}>Cancel</PillButton>
          <PillButton tone="primary" disabled={busy || !title.trim()} onClick={() => void create()}>
            {busy ? "Creating" : "Create issue"}
          </PillButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function ProjectSelect({ projects, value, onChange, all }: { projects: Project[]; value: string | null; onChange: (id: string | null) => void; all?: boolean }) {
  const current = projects.find((project) => project.id === value);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button type="button" className="btn-quiet flex h-8 max-w-56 items-center gap-2 rounded-lg px-2.5 text-label">
          {current ? <ProjectIcon path={current.path} /> : <FolderGit2 size={13} strokeWidth={1.7} className="text-muted-foreground" />}
          <span className="truncate">{current?.name ?? "All projects"}</span>
          <ChevronDown size={12} className="shrink-0 text-muted-foreground" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" sideOffset={6} className="max-h-80 w-56 overflow-y-auto">
        {all ? (
          <>
            <DropdownMenuItem onSelect={() => onChange(null)}>
              <FolderGit2 />
              <span className="flex-1">All projects</span>
              {value === null ? <Check /> : null}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
          </>
        ) : null}
        {projects.map((project) => (
          <DropdownMenuItem key={project.id} onSelect={() => onChange(project.id)}>
            <ProjectIcon path={project.path} />
            <span className="min-w-0 flex-1 truncate">{project.name}</span>
            {project.id === value ? <Check /> : null}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function savedTab(): Tab {
  const saved = deviceStore.getItem(TAB_KEY);
  return saved === "issues" || saved === "mine" ? saved : "prs";
}

export default function TasksView() {
  const { folders, newChat } = useKodeWorkspace();
  const [tab, setTab] = useState<Tab>(savedTab);
  const [projectId, setProjectId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [data, setData] = useState<Loaded | null>(cache);
  const [loading, setLoading] = useState(false);
  const [creating, setCreating] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const projects = useMemo<Project[]>(() => withoutWorktrees(folders).filter((folder) => folder.path).map(({ id, name, path }) => ({ id, name, path })), [folders]);

  const load = useCallback(async () => {
    setLoading(true);
    const next: Loaded = { prs: [], issues: [], problems: {} };
    await Promise.all(
      projects.map(async (project) => {
        const [prs, issues] = await Promise.allSettled([listPullRequests(project.path, "open"), listIssues(project.path, "open")]);
        if (prs.status === "fulfilled") next.prs.push(...prs.value.map((pr) => ({ ...pr, project })));
        else next.problems[project.id] = errorText(prs.reason);
        if (issues.status === "fulfilled") next.issues.push(...issues.value.map((issue) => ({ ...issue, project })));
      }),
    );
    const newest = (a: { updatedAt: string }, b: { updatedAt: string }) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt);
    next.prs.sort(newest);
    next.issues.sort(newest);
    cache = next;
    setData(next);
    setLoading(false);
  }, [projects]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (tab === "mine") return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() === "f" && (event.metaKey || event.ctrlKey) && !event.shiftKey) {
        event.preventDefault();
        searchRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [tab]);

  const show = (next: Tab) => {
    setTab(next);
    deviceStore.setItem(TAB_KEY, next);
  };
  const start = (project: Project, text: string) => {
    newChat(project.id);
    composeThread(text);
  };

  const mine = (item: { project: Project }) => projectId === null || item.project.id === projectId;
  const prs = (data?.prs ?? []).filter((pr) => mine(pr) && matches(query, pr, `${pr.project.name} ${pr.headRefName}`));
  const issues = (data?.issues ?? []).filter((issue) => mine(issue) && matches(query, issue, issue.project.name));
  const rows = tab === "prs" ? prs : issues;
  const problems = Object.entries(data?.problems ?? {}).filter(([id, text]) => (projectId === null || id === projectId) && !/no GitHub remote/i.test(text));
  const noun = tab === "prs" ? "pull requests" : "issues";

  return (
    <Page
      title="Tasks"
      className="flex flex-col"
      controls={tab === "mine" ? null : <ProjectSelect all projects={projects} value={projectId} onChange={setProjectId} />}
      actions={
        tab === "mine" ? null : (
          <>
            <button
              type="button"
              title="Refresh"
              aria-label="Refresh"
              disabled={loading}
              onClick={() => void load()}
              className="grid size-8 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground"
            >
              <RefreshCw size={14} strokeWidth={1.7} className={loading ? "animate-spin" : undefined} />
            </button>
            <PillButton disabled={projects.length === 0} onClick={() => setCreating(true)}>
              <Plus size={13} /> New issue
            </PillButton>
          </>
        )
      }
      tabs={
        <>
          <PageTab active={tab === "prs"} onClick={() => show("prs")} count={data?.prs.filter(mine).length}>
            Pull requests
          </PageTab>
          <PageTab active={tab === "issues"} onClick={() => show("issues")} count={data?.issues.filter(mine).length}>
            Issues
          </PageTab>
          <PageTab active={tab === "mine"} onClick={() => show("mine")}>
            My tasks
          </PageTab>
        </>
      }
    >
      {tab === "mine" ? (
        <MyTasks />
      ) : (
        <>
          <div className="sticky top-0 z-10 flex h-12 shrink-0 items-center border-b border-edge bg-pane px-5">
            <div className="flex h-8 w-full items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
              <Search size={13} strokeWidth={1.7} className="text-muted-foreground" />
              <input
                ref={searchRef}
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onKeyDown={(event) => event.key === "Escape" && setQuery("")}
                placeholder={`Search open ${noun}`}
                aria-label={`Search ${noun}`}
                className="min-w-0 flex-1 bg-transparent text-body outline-none placeholder:text-faint"
              />
              <span className="text-caption text-faint">{keyText("⌘F")}</span>
            </div>
          </div>
          {problems.map(([id, text]) => (
            <p key={id} className="border-b border-edge px-5 py-2 text-label text-caution">
              {projects.find((project) => project.id === id)?.name}: {text}
            </p>
          ))}
          <div className="min-w-[920px]">
            {tab === "prs" ? prs.length > 0 && <PullRequests rows={prs} onStart={start} /> : issues.length > 0 && <Issues rows={issues} onStart={start} />}
          </div>
          {rows.length === 0 ? (
            <div className="grid flex-1 place-items-center py-24 text-body text-muted-foreground">
              {!data && projects.length ? (
                <Loader2 size={16} className="animate-spin" />
              ) : projects.length === 0 ? (
                "Add a project folder to see its pull requests and issues."
              ) : query ? (
                `No open ${noun} match "${query}".`
              ) : (
                `No open ${noun}.`
              )}
            </div>
          ) : null}
        </>
      )}
      {creating && projects.length ? (
        <NewIssue
          projects={projects}
          initial={projects.find((project) => project.id === projectId) ?? projects[0]}
          onClose={() => setCreating(false)}
          onCreated={() => {
            show("issues");
            void load();
          }}
        />
      ) : null}
    </Page>
  );
}
