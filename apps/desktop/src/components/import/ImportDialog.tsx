// Import: carry on from work you started somewhere else. On this Mac are the
// sessions Claude Code, Codex, Cursor and the others saved here; From a link is
// a chat shared from ChatGPT, Claude, Gemini and more.

import { ArrowLeft, Check, ChevronDown, ChevronRight, FileUp, Folder, Loader2, RefreshCw, Search } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { Segmented } from "@/components/settings/settings-ui";
import { Dialog, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import { buildContinuationBundle, type CodingSession, type CodingSessionSummary, type ContinuationBundle, detectSessionSources, findImportBySession, formatActivity, limitLabel, nativeCliKind, type NativeContinue, providerLabel, providerLogoKey, sessionTitle, readCodingSession, readProjectState, scanCodingSessions, sortCodingSessions, type SessionSource, type StoredImportContext } from "@/lib/kode-import";
import { importSessionAsChat, syncImportContext } from "@/lib/kode-import-sync";
import { applyReview, findRedactions } from "@/lib/kode-import-review";
import { parseTranscriptFile } from "@/lib/kode-import-files";
import { generateImportSummary } from "@/lib/kode-import-summary";
import { useImportSyncDeps } from "@/components/kode/ImportedChatBar";
import { closeImport, type ImportFrom, openImport, useImportFrom } from "@/lib/import-dialog";
import { isMac } from "@/lib/kode-keybindings";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { SharedLink } from "./SharedLink";

type Props = {
  from: ImportFrom;
  /** The project on screen, which is where a session goes unless you pick another. */
  projectPath: string | null;
  projectName: string | null;
  onClose: () => void;
};

/** Mounted once, beside the screens; `openImport` opens it from anywhere. */
export function ImportDialog() {
  const from = useImportFrom();
  const { activeTab, folders, kodeChats, activeChatId, draftProjectId } = useKodeWorkspace();
  if (!from) return null;
  const projectId = activeTab === "home" ? null : (kodeChats.find((chat) => chat.id === activeChatId)?.projectId ?? draftProjectId);
  const project = folders.find((folder) => folder.id === projectId);
  return <ImportWindow from={from} projectPath={project?.path ?? null} projectName={project?.name ?? null} onClose={closeImport} />;
}

type ProjectOption = {
  path: string;
  name: string;
  role: "root" | "current" | "session";
};

function normalizePath(path: string): string {
  return path.replace(/[\\/]+$/, "");
}

function samePath(a: string, b: string): boolean {
  return normalizePath(a) === normalizePath(b);
}

function isAncestor(parent: string, child: string): boolean {
  const p = normalizePath(parent);
  const c = normalizePath(child);
  return c === p || c.startsWith(`${p}/`) || c.startsWith(`${p}\\`);
}

function buildProjectOptions(currentPath: string | null, currentName: string | null, sessionCwd: string | null, sessionRoot: string | null): ProjectOption[] {
  const options: ProjectOption[] = [];
  const add = (path: string | null, name: string | null, role: ProjectOption["role"]) => {
    if (!path) return;
    if (options.some((option) => samePath(option.path, path))) return;
    options.push({ path, name: name ?? baseName(path), role });
  };

  // If the user is already viewing a project above the session folder (e.g.
  // the monorepo root), that is the best target. Otherwise prefer the resolved
  // repository/workspace root over the subfolder Claude/Codex was run in.
  const currentIsBroader = currentPath && sessionCwd && isAncestor(currentPath, sessionCwd) && !samePath(currentPath, sessionCwd);

  if (currentIsBroader) add(currentPath, currentName, "current");
  add(sessionRoot, sessionRoot ? baseName(sessionRoot) : null, "root");
  add(currentPath, currentName, "current");
  add(sessionCwd, sessionCwd ? baseName(sessionCwd) : null, "session");

  return options;
}

function projectRoleLabel(option: ProjectOption): string {
  if (option.role === "current") return "Current project";
  if (option.role === "session") return "Session folder";
  return "Repository root";
}

function ImportWindow({ from, projectPath, projectName, onClose }: Props) {
  const { ensureFolder, importKodeSession, folders, kodeChats, selectChat, setActiveTab } = useKodeWorkspace();
  const syncDeps = useImportSyncDeps();
  const [sources, setSources] = useState<SessionSource[]>([]);
  const [hooks, setHooks] = useState<{ claude: boolean; codex: boolean; codexNotifyTaken: boolean } | null>(null);
  const [review, setReview] = useState<{ terms: string; excluded: Set<number> }>({ terms: "", excluded: new Set() });
  const [withSummary, setWithSummary] = useState(false);
  const [duplicate, setDuplicate] = useState<StoredImportContext | { chatId: string; title: string } | null>(null);

  useEffect(() => {
    void detectSessionSources().then(setSources).catch(() => setSources([]));
    void invoke<{ claude: boolean; codex: boolean; codexNotifyTaken: boolean }>("kode_sync_hooks_status").then(setHooks).catch(() => setHooks(null));
  }, []);

  const toggleHooks = async () => {
    try {
      setHooks(await invoke("kode_sync_hooks_set", { enabled: !(hooks?.claude || hooks?.codex) }));
    } catch (error) {
      setActionError(errorText(error, "Could not change the sync hooks."));
    }
  };

  const [sessions, setSessions] = useState<CodingSessionSummary[]>([]);
  const [scanning, setScanning] = useState(true);
  const [scanError, setScanError] = useState<string | null>(null);
  const [scanAll, setScanAll] = useState(!projectPath);
  const [query, setQuery] = useState("");
  const [agent, setAgent] = useState<CodingSessionSummary["provider"] | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  const [preview, setPreview] = useState<ContinuationBundle | null>(null);
  const [previewSession, setPreviewSession] = useState<CodingSession | null>(null);
  const [projectOptions, setProjectOptions] = useState<ProjectOption[]>([]);
  const [selectedTarget, setSelectedTarget] = useState<string | null>(null);
  const [switchingProject, setSwitchingProject] = useState(false);
  const [readingPath, setReadingPath] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [native, setNative] = useState<NativeContinue>("resume");
  const [actionError, setActionError] = useState<string | null>(null);
  const scanSequence = useRef(0);

  const refresh = useCallback(async () => {
    const sequence = ++scanSequence.current;
    setScanning(true);
    setScanError(null);
    try {
      const found = await scanCodingSessions(scanAll ? null : projectPath, folders.map((folder) => folder.path));
      if (sequence === scanSequence.current) setSessions(found);
      // Codex's app-server knows thread names (and threads outside the default
      // folder); merge them in when it answers.
      void invoke<{ id: string; title: string; cwd: string | null; model: string | null; updatedAt: number | null; path: string | null }[]>("kode_codex_threads", { cwd: scanAll ? null : projectPath, limit: 60 })
        .then((threads) => {
          if (sequence !== scanSequence.current) return;
          setSessions((current) => {
            const next = [...current];
            for (const thread of threads) {
              if (!thread.path) continue;
              const existing = next.find((item) => item.provider === "codex" && (item.sessionId === thread.id || item.sourcePath === thread.path));
              if (existing) {
                if (thread.title) existing.title = thread.title;
                continue;
              }
              next.push({ provider: "codex", sessionId: thread.id, title: thread.title, projectPath: thread.cwd, projectRoot: thread.cwd, projectExists: true, gitBranch: null, model: thread.model, lastActivity: thread.updatedAt, sourcePath: thread.path, sizeBytes: 0 });
            }
            return sortCodingSessions(next);
          });
        })
        .catch(() => {});
    } catch (error) {
      if (sequence === scanSequence.current) {
        setSessions([]);
        setScanError(errorText(error, "Could not read local coding sessions."));
      }
    } finally {
      if (sequence === scanSequence.current) setScanning(false);
    }
  }, [projectPath, scanAll, folders]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!preview && from === "computer") searchRef.current?.focus();
  }, [preview, from]);

  /** Whose sessions there are, most first. */
  const agents = useMemo(() => {
    const counts = new Map<CodingSessionSummary["provider"], number>();
    for (const session of sessions) counts.set(session.provider, (counts.get(session.provider) ?? 0) + 1);
    return [...counts].sort((a, b) => b[1] - a[1]);
  }, [sessions]);
  const chosen = agents.some(([provider]) => provider === agent) ? agent : null;

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const mine = chosen ? sessions.filter((session) => session.provider === chosen) : sessions;
    if (!needle) return mine;
    return mine.filter((session) => [session.title, session.projectRoot, session.projectPath, session.gitBranch].flatMap((value) => (value ? [value] : [])).some((value) => value.toLowerCase().includes(needle)));
  }, [query, sessions, chosen]);

  const backToList = () => {
    if (importing) return;
    setPreview(null);
    setPreviewSession(null);
    setProjectOptions([]);
    setSelectedTarget(null);
    setActionError(null);
    setReview({ terms: "", excluded: new Set() });
    setDuplicate(null);
  };

  const openPreview = async (summary: CodingSessionSummary) => {
    if (readingPath) return;
    setReadingPath(summary.sourcePath);
    setActionError(null);
    try {
      const session = await readCodingSession(summary.provider, summary.sourcePath);
      await showSession(session);
    } catch (error) {
      setActionError(errorText(error, "Could not read this coding session."));
    } finally {
      setReadingPath(null);
    }
  };

  const importFile = async () => {
    setActionError(null);
    const picked = await openDialog({ multiple: false, filters: [{ name: "Transcript", extensions: ["json", "md", "markdown", "txt"] }] });
    if (typeof picked !== "string") return;
    try {
      const root = picked.replace(/[\\/][^\\/]*$/, "");
      const text = await invoke<string>("kode_read_file", { root, path: picked.slice(root.length + 1) });
      await showSession(parseTranscriptFile(text, picked.slice(root.length + 1)));
    } catch (error) {
      setActionError(errorText(error, "Could not read this file."));
    }
  };

  const showSession = async (session: CodingSession) => {
    {
      // Same session imported before? Offer to open or sync it instead.
      const stored = findImportBySession(session.provider, session.sessionId, session.sourcePath);
      const remote = kodeChats.find((chat) => chat.importSource?.provider === session.provider && chat.importSource.sessionId === session.sessionId);
      setDuplicate(stored && kodeChats.some((chat) => chat.id === stored.chatId) ? stored : remote ? { chatId: remote.id, title: remote.title } : null);
      // The selected Kode project is the default target, because that is what
      // the user is looking at. The session's own folders stay selectable.
      const options = buildProjectOptions(projectPath, projectName, session.projectPath, session.projectRoot);
      const initial = options[0]?.path ?? null;
      let project = null;
      if (initial) {
        try {
          project = await readProjectState(initial);
        } catch {
          // The folder may have moved or been deleted since the session ended.
          project = null;
        }
      }
      setPreviewSession(session);
      setProjectOptions(options);
      setSelectedTarget(project ? initial : null);
      setPreview(buildContinuationBundle(session, project));
    }
  };

  const openDuplicate = async (sync: boolean) => {
    if (!duplicate) return;
    if (sync && "sourcePath" in duplicate) {
      setImporting(true);
      try {
        await syncImportContext(duplicate, syncDeps);
      } catch (error) {
        setActionError(errorText(error, "Could not sync the existing chat."));
        setImporting(false);
        return;
      }
    }
    selectChat(duplicate.chatId);
    onClose();
  };

  const changeTarget = async (path: string | null) => {
    if (!previewSession) return;
    setSelectedTarget(path);
    setActionError(null);
    if (!path) {
      setPreview(buildContinuationBundle(previewSession, null));
      return;
    }
    setSwitchingProject(true);
    try {
      const project = await readProjectState(path);
      setPreview(buildContinuationBundle(previewSession, project));
    } catch (error) {
      setPreview(buildContinuationBundle(previewSession, null));
      setActionError(errorText(error, "Could not inspect the selected project folder."));
    } finally {
      setSwitchingProject(false);
    }
  };

  const confirmImport = async () => {
    if (!preview || importing) return;
    // What gets uploaded: the user's extra terms scrubbed, excluded turns out.
    const session = applyReview(preview.session, {
      terms: review.terms.split(","),
      excluded: review.excluded,
    });
    if (session.messages.length === 0) {
      setActionError("Every turn is left out, so there is nothing to import.");
      return;
    }
    // Only use a project root we could inspect on disk, so file tools never
    // point at a moved/deleted folder.
    const projectRoot = preview.project?.root ?? null;
    const folderId = projectRoot ? ensureFolder(projectRoot) : null;

    setImporting(true);
    setActionError(null);
    try {
      const summary = withSummary ? (await generateImportSummary(session)).summary : undefined;
      await importSessionAsChat(session, {
        project: preview.project,
        folderId,
        summary,
        native: nativeCliKind(session.provider) ? native : undefined,
        importChat: importKodeSession,
      });
      onClose();
    } catch (error) {
      setActionError(errorText(error, "Could not import this session."));
      setImporting(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && !importing && onClose()}>
      <DialogContent
        title={preview ? sessionTitle(preview.session.title) : "Import"}
        size="lg"
        className={preview ? "max-h-[min(820px,90vh)]" : "h-[min(620px,86vh)]"}
        onEscapeKeyDown={(event) => {
          if (!preview) return;
          event.preventDefault();
          backToList();
        }}
      >
        {preview ? (
          <ConfirmStep native={native} onNativeChange={setNative} duplicate={duplicate} onOpenDuplicate={(sync) => void openDuplicate(sync)} review={review} onReviewChange={setReview} withSummary={withSummary} onSummaryChange={setWithSummary} preview={preview} projectOptions={projectOptions} selectedTarget={selectedTarget} switchingProject={switchingProject} importing={importing} error={actionError} onTargetChange={(path) => void changeTarget(path)} onBack={backToList} onConfirm={() => void confirmImport()} />
        ) : (
          <>
            <div className="px-5 pt-2.5 pb-3">
              <Segmented
                value={from}
                options={[
                  { value: "computer", label: isMac ? "On this Mac" : "On this computer" },
                  { value: "link", label: "From a link" },
                ]}
                onChange={openImport}
              />
            </div>
            {from === "link" ? (
              <SharedLink
                onStarted={(chatId) => {
                  onClose();
                  setActiveTab("home");
                  selectChat(chatId);
                }}
              />
            ) : (
              <>
            <div className="flex items-center gap-1.5 px-5 pb-2">
              <div className="flex h-9 min-w-0 flex-1 items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
                <Search size={14} className="shrink-0 text-muted-foreground" />
                <input ref={searchRef} value={query} onChange={(event) => setQuery(event.target.value)} aria-label="Search sessions" placeholder="Search sessions" className="w-full bg-transparent text-body outline-none placeholder:text-faint" />
              </div>
              {projectPath ? (
                <button type="button" onClick={() => setScanAll((current) => !current)} title={scanAll ? `Only show ${projectName ?? "this project"}` : "Show every project"} className="flex h-9 max-w-[160px] shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
                  <Folder size={13} className="shrink-0" />
                  <span className="truncate">{scanAll ? "All projects" : (projectName ?? "This project")}</span>
                </button>
              ) : null}
              <IconButton label="Open a JSON or Markdown export" onClick={() => void importFile()}>
                <FileUp size={14} />
              </IconButton>
              <IconButton label="Look again" onClick={() => void refresh()} disabled={scanning}>
                <RefreshCw size={14} className={cn(scanning && "animate-spin")} />
              </IconButton>
            </div>

            {agents.length > 1 ? (
              <div className="flex shrink-0 flex-wrap gap-1 px-5 pb-2">
                {[[null, sessions.length] as const, ...agents].map(([provider, count]) => (
                  <button
                    key={provider ?? "all"}
                    type="button"
                    aria-pressed={chosen === provider}
                    onClick={() => setAgent(provider)}
                    className="flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-label text-muted-foreground transition-colors row-hover hover:text-foreground aria-pressed:bg-selected aria-pressed:text-foreground"
                  >
                    {provider ? <ModelSelectorLogo provider={providerLogoKey(provider)} className="size-3.5" /> : null}
                    {provider ? providerLabel(provider) : "All"}
                    <span className="tnum text-faint">{count}</span>
                  </button>
                ))}
              </div>
            ) : null}

            <div className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
              {scanError ? (
                <EmptyState tone="error">{scanError}</EmptyState>
              ) : scanning && sessions.length === 0 ? (
                <EmptyState>Looking through your agents' sessions</EmptyState>
              ) : filtered.length === 0 ? (
                <EmptyState>
                  {query ? `No sessions match "${query}".` : !scanAll && projectPath ? `No sessions for ${projectName ?? "this project"} yet.` : "No sessions on this computer yet."}
                  {!query && !scanAll && projectPath ? (
                    <button type="button" onClick={() => setScanAll(true)} className="ml-1.5 text-foreground underline underline-offset-4">
                      Show every project
                    </button>
                  ) : null}
                </EmptyState>
              ) : (
                filtered.map((session) => {
                  const project = baseName(session.projectRoot ?? session.projectPath ?? "") || "Unknown project";
                  const limit = limitLabel(session);
                  const reading = readingPath === session.sourcePath;
                  return (
                    <button key={`${session.provider}:${session.sourcePath}`} type="button" onClick={() => void openPreview(session)} disabled={!!readingPath && !reading} className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left row-hover disabled:opacity-50">
                      <ModelSelectorLogo provider={providerLogoKey(session.provider)} className="size-4 shrink-0" />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-body font-medium">{sessionTitle(session.title)}</span>
                        <span className="block truncate text-label text-muted-foreground">
                          {project}
                          {session.projectExists ? null : <span className="text-caution">, folder missing</span>}
                          {limit ? <span className="text-caution">, {limit}</span> : null}
                        </span>
                      </span>
                      {reading ? <Loader2 size={14} className="shrink-0 animate-spin text-muted-foreground" /> : <span className="tnum shrink-0 text-label text-faint">{formatActivity(session.lastActivity)}</span>}
                    </button>
                  );
                })
              )}
            </div>
            {actionError ? <p className="border-t border-edge px-5 py-2.5 text-label text-danger">{actionError}</p> : null}
            {hooks ? (
              <label className="flex shrink-0 items-center gap-3 border-t border-edge px-5 py-3">
                <span className="min-w-0 flex-1 text-label text-muted-foreground" title={sources.filter((source) => source.detected).map((source) => source.label).join(", ")}>
                  Keep imported threads up to date while you work in Claude Code or Codex
                </span>
                <Switch checked={hooks.claude || hooks.codex} onCheckedChange={() => void toggleHooks()} />
              </label>
            ) : null}
              </>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}

function ConfirmStep({
  duplicate,
  onOpenDuplicate,
  review,
  onReviewChange,
  withSummary,
  onSummaryChange,
  preview,
  projectOptions,
  selectedTarget,
  switchingProject,
  importing,
  error,
  onTargetChange,
  onBack,
  onConfirm,
  native,
  onNativeChange,
}: {
  native: NativeContinue;
  onNativeChange: (value: NativeContinue) => void;
  duplicate: StoredImportContext | { chatId: string; title: string } | null;
  onOpenDuplicate: (sync: boolean) => void;
  review: { terms: string; excluded: Set<number> };
  onReviewChange: (review: { terms: string; excluded: Set<number> }) => void;
  withSummary: boolean;
  onSummaryChange: (value: boolean) => void;
  preview: ContinuationBundle;
  projectOptions: ProjectOption[];
  selectedTarget: string | null;
  switchingProject: boolean;
  importing: boolean;
  error: string | null;
  onTargetChange: (path: string | null) => void;
  onBack: () => void;
  onConfirm: () => void;
}) {
  const session = preview.session;
  // What the preview shows: the session after the user's review.
  const reviewed = useMemo(() => applyReview(session, { terms: review.terms.split(","), excluded: review.excluded }), [session, review]);
  const selected = projectOptions.find((option) => selectedTarget && samePath(option.path, selectedTarget));

  const meta = [providerLabel(session.provider), `${session.messages.length} messages`, preview.project?.branch, formatActivity(session.lastActivity)].filter(Boolean).join(", ");

  return (
    <>
      <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-5 pt-1 pb-5">
        <p className="flex items-center gap-2 text-label text-muted-foreground">
          <ModelSelectorLogo provider={providerLogoKey(session.provider)} className="size-3.5" />
          {meta}
        </p>

        {duplicate ? (
          <div className="flex items-center gap-3 rounded-xl border border-edge py-2 pr-2 pl-3.5">
            <span className="min-w-0 flex-1 text-body">You already have this one.</span>
            <button type="button" onClick={() => onOpenDuplicate("sourcePath" in duplicate)} disabled={importing} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium disabled:opacity-60">
              {"sourcePath" in duplicate ? "Update and open it" : "Open it"}
            </button>
          </div>
        ) : null}

        <div>
          <p className="mb-1.5 text-label font-medium">Project</p>
          <DropdownMenu>
            <DropdownMenuTrigger asChild disabled={importing || switchingProject}>
              <button type="button" className="flex h-9 w-full items-center gap-2.5 rounded-lg border border-edge-strong px-3 text-left row-hover disabled:opacity-60">
                <Folder size={14} className="shrink-0 text-muted-foreground" />
                <span className="min-w-0 flex-1 truncate text-body">
                  {selected ? selected.name : "None, only the conversation"}
                  {selected ? <span className="ml-2 text-faint">{projectRoleLabel(selected)}</span> : null}
                </span>
                {switchingProject ? <Loader2 size={13} className="shrink-0 animate-spin text-muted-foreground" /> : <ChevronDown size={13} className="shrink-0 text-muted-foreground" />}
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" className="w-(--radix-dropdown-menu-trigger-width)">
              {projectOptions.map((option) => (
                <DropdownMenuItem key={option.path} onClick={() => onTargetChange(option.path)}>
                  <div className="min-w-0 flex-1">
                    <p className="truncate">{option.name}</p>
                    <p className="truncate font-mono text-label text-faint">{option.path}</p>
                  </div>
                  {selectedTarget && samePath(option.path, selectedTarget) ? <Check size={13} className="shrink-0" /> : null}
                </DropdownMenuItem>
              ))}
              <DropdownMenuItem onClick={() => onTargetChange(null)}>
                <span className="flex-1">None, only the conversation</span>
                {!selectedTarget ? <Check size={13} className="shrink-0" /> : null}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
          {selectedTarget && !preview.project && !switchingProject ? <p className="mt-1.5 text-label text-caution">That folder is gone, so only the conversation comes in.</p> : null}
        </div>

        {nativeCliKind(session.provider) ? <NativeChoice provider={session.provider} value={native} onChange={onNativeChange} disabled={importing} /> : null}

        <label className="flex items-center gap-3">
          <span className="min-w-0 flex-1 text-body">Add an AI summary of its decisions</span>
          <Switch checked={withSummary} onCheckedChange={onSummaryChange} disabled={importing} />
        </label>

        <div className="divide-y divide-edge rounded-xl border border-edge">
          <UploadPreview session={reviewed} contextPrompt={preview.contextPrompt} />
          <RedactionReview session={session} review={review} onChange={onReviewChange} disabled={importing} />
        </div>
        {session.messagesDropped > 0 ? <p className="text-label text-muted-foreground">The {session.messagesDropped} oldest messages are left out to fit.</p> : null}
        {error ? <p className="text-label text-danger">{error}</p> : null}
      </div>

      <DialogFooter className="border-t border-edge pt-3 pb-3">
        <button type="button" onClick={onBack} disabled={importing} className="mr-auto flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground disabled:opacity-50">
          <ArrowLeft size={13} /> All sessions
        </button>
        <button type="button" onClick={onConfirm} disabled={importing || !preview.conversationFound} className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-50">
          {importing ? <Loader2 size={13} className="animate-spin" /> : null}
          {importing ? "Importing" : "Import"}
        </button>
      </DialogFooter>
    </>
  );
}

const NATIVE_OPTIONS: { value: NativeContinue; label: string; hint: (agent: string) => string }[] = [
  { value: "resume", label: "Same session", hint: (agent) => `Carries on in your ${agent} session. New turns show up there too.` },
  { value: "fork", label: "Fork", hint: (agent) => `A new ${agent} session branched from this one. The original stays as it is.` },
  { value: "off", label: "Hand off", hint: () => "Starts fresh from what was said, on any model." },
];

function NativeChoice({ provider, value, onChange, disabled }: { provider: string; value: NativeContinue; onChange: (value: NativeContinue) => void; disabled: boolean }) {
  const agent = providerLabel(provider as CodingSessionSummary["provider"]);
  const selected = NATIVE_OPTIONS.find((option) => option.value === value) ?? NATIVE_OPTIONS[0];
  return (
    <fieldset disabled={disabled}>
      <legend className="mb-1.5 text-label font-medium">Continue in {agent}</legend>
      <Segmented value={value} options={NATIVE_OPTIONS.map((option) => ({ value: option.value, label: option.label }))} onChange={onChange} />
      <p className="mt-1.5 text-label text-muted-foreground">{selected.hint(agent)}</p>
    </fieldset>
  );
}

/** A line that opens to show what is behind it. */
function Fold({ label, detail, children }: { label: string; detail: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-10 w-full items-center gap-2 px-3.5 text-left text-body">
        <ChevronRight size={13} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />
        {label}
        <span className="ml-auto truncate text-label text-muted-foreground">{detail}</span>
      </button>
      {open ? <div className="space-y-2 px-3.5 pb-3.5">{children}</div> : null}
    </div>
  );
}

function RedactionReview({ session, review, onChange, disabled }: { session: CodingSession; review: { terms: string; excluded: Set<number> }; onChange: (review: { terms: string; excluded: Set<number> }) => void; disabled: boolean }) {
  const hits = useMemo(() => findRedactions(session, review.terms.split(",")), [session, review.terms]);
  const turns = useMemo(() => [...new Set(hits.filter((hit) => hit.messageIndex >= 0).map((hit) => hit.messageIndex))], [hits]);
  const elsewhere = useMemo(() => hits.filter((hit) => hit.messageIndex < 0), [hits]);
  const shownSecrets = hits.filter((hit) => hit.kind === "secret").length;
  // Some redactions sit in older turns or tool output that aren't imported.
  const notShown = Math.max(0, session.redactions - shownSecrets);
  const toggle = (index: number) => {
    const excluded = new Set(review.excluded);
    if (excluded.has(index)) excluded.delete(index);
    else excluded.add(index);
    onChange({ ...review, excluded });
  };
  return (
    <Fold label="Secrets taken out" detail={`${session.redactions}${review.excluded.size ? `, ${review.excluded.size} turn${review.excluded.size === 1 ? "" : "s"} left out` : ""}`}>
      <input
        value={review.terms}
        onChange={(event) => onChange({ ...review, terms: event.target.value })}
        disabled={disabled}
        aria-label="More words to hide"
        placeholder="More words to hide, separated by commas"
        className={fieldClassName("h-8 text-label")}
      />
      <div className="max-h-48 space-y-1 overflow-y-auto">
        {turns.length === 0 && elsewhere.length === 0 ? <p className="text-label text-muted-foreground">Nothing was hidden in what gets imported.</p> : null}
        {turns.map((index) => {
          const turnHits = hits.filter((hit) => hit.messageIndex === index);
          const out = review.excluded.has(index);
          return (
            <div key={index} className={cn("flex items-start gap-2 rounded-lg bg-hover px-2.5 py-1.5", out && "opacity-50")}>
              <div className="min-w-0 flex-1">
                <p className="text-caption text-muted-foreground">
                  {turnHits[0].role}, turn {index + 1}
                </p>
                {turnHits.slice(0, 2).map((hit, i) => (
                  <p key={i} className="truncate font-mono text-caption">
                    {hit.snippet}
                  </p>
                ))}
              </div>
              <button type="button" onClick={() => toggle(index)} disabled={disabled} className="h-6 shrink-0 rounded-md px-2 text-label text-muted-foreground row-hover hover:text-foreground">
                {out ? "Put back" : "Leave out"}
              </button>
            </div>
          );
        })}
        {elsewhere.slice(0, 30).map((hit, i) => (
          <div key={`x-${i}`} className="rounded-lg bg-hover px-2.5 py-1.5">
            <p className="text-caption text-muted-foreground">{hit.role}</p>
            <p className="truncate font-mono text-caption">{hit.snippet}</p>
          </div>
        ))}
      </div>
      {notShown > 0 ? <p className="text-label text-muted-foreground">{notShown} more in parts that aren't imported.</p> : null}
    </Fold>
  );
}

/** Exactly what gets uploaded: the turns (after review) and the context text. */
function UploadPreview({ session, contextPrompt }: { session: CodingSession; contextPrompt: string }) {
  const [tab, setTab] = useState<"turns" | "context">("turns");
  const mark = (text: string) =>
    text.split(/(\[REDACTED(?:_SECRET)?\])/).map((part, i) =>
      /^\[REDACTED/.test(part) ? (
        <mark key={i} className="rounded bg-caution/20 px-0.5 text-caution">{part}</mark>
      ) : (
        <span key={i}>{part}</span>
      ),
    );
  return (
    <Fold label="What gets uploaded" detail={`${session.messages.length} messages, ${session.toolEvents.filter((event) => event.detail).length} tool calls`}>
      <Segmented
        value={tab}
        options={[
          { value: "turns", label: "Conversation" },
          { value: "context", label: "Notes for the next agent" },
        ]}
        onChange={setTab}
      />
      <div className="max-h-[42vh] overflow-y-auto">
        {tab === "turns" ? (
          <div className="space-y-1">
            {session.messages.map((message, index) => (
              <div key={index} className="rounded-lg bg-hover px-2.5 py-1.5">
                <p className="text-caption text-muted-foreground">
                  {message.role}
                  {message.images?.length ? `, ${message.images.length} image${message.images.length === 1 ? "" : "s"}` : ""}
                </p>
                <p className="line-clamp-4 font-mono text-caption whitespace-pre-wrap">{mark(message.content.slice(0, 1200))}</p>
              </div>
            ))}
          </div>
        ) : (
          <pre className="font-mono text-caption whitespace-pre-wrap">{mark(contextPrompt)}</pre>
        )}
      </div>
    </Fold>
  );
}

function IconButton({ label, onClick, disabled, children }: { label: string; onClick: () => void; disabled?: boolean; children: React.ReactNode }) {
  return (
    <button type="button" aria-label={label} title={label} onClick={onClick} disabled={disabled} className="grid size-9 shrink-0 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground disabled:opacity-50">
      {children}
    </button>
  );
}

function EmptyState({ tone, children }: { tone?: "error"; children: React.ReactNode }) {
  return <p className={cn("px-2.5 py-3 text-body", tone === "error" ? "text-danger" : "text-muted-foreground")}>{children}</p>;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

function errorText(error: unknown, fallback: string): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return fallback;
}
