// The strip above an imported chat: where it came from, sync state, and the
// fixes when sync stops (conflicts). Also hosts the hooks that keep the
// import context current: store subscription, cross-device rebuild,
// migration of old imports, and the shared sync dependencies.

import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { AlignLeft, Download, FileJson, Loader2, MoreHorizontal, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";

import { DropdownMenu, DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import {
  formatActivity,
  getImportContext,
  providerLogoKey,
  providerLabel,
  readCodingSession,
  readProjectState,
  saveImportContext,
  scanCodingSessions,
  subscribeImportContexts,
  type StoredImportContext,
} from "@/lib/kode-import";
import {
  importSessionAsChat,
  migrateImportContext,
  resolveConflict,
  scheduleImportContinue,
  stripImportDecorations,
  syncImportContext,
  type SyncDeps,
} from "@/lib/kode-import-sync";
import { contextFromRemote, resolveFolderForPath } from "@/lib/kode-import-remote";
import { fetchRemoteContext } from "@/lib/kode-import-cloud";
import { useConvex } from "convex/react";
import { exportMarkdown } from "@/lib/kode-import-files";
import { generateImportSummary } from "@/lib/kode-import-summary";
import { useKodeWorkspace, type KodeChat, type KodeProject } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

/** Sync dependencies shared by the open chat and the background sync. */
export function useImportSyncDeps(): SyncDeps {
  const { appendImportedMessages, chats } = useKodeWorkspace();
  return useMemo<SyncDeps>(
    () => ({
      append: appendImportedMessages,
      onLimit: (context, hit) =>
        scheduleImportContinue(context, hit, {
          modelId: KODE_MODEL_ID,
          chatTitle: chats.find((chat) => chat.id === context.chatId)?.title ?? null,
        }),
    }),
    [appendImportedMessages, chats],
  );
}

/**
 * The stored import context for a chat, kept current when the background
 * sync or another view changes it. On a device that never saw the import, it
 * is rebuilt from Convex's `importSource` (cross-device project context).
 */
export function useImportContext(
  chatId: string | null,
  chats: KodeChat[],
  projects: KodeProject[],
): StoredImportContext | null {
  const [context, setContext] = useState<StoredImportContext | null>(() => (chatId ? getImportContext(chatId) : null));
  useEffect(() => {
    const read = () => setContext(chatId ? getImportContext(chatId) : null);
    read();
    return subscribeImportContexts(read);
  }, [chatId]);

  const convex = useConvex();
  const source = chatId ? chats.find((chat) => chat.id === chatId)?.importSource : undefined;
  useEffect(() => {
    if (!chatId || !source || getImportContext(chatId)) return;
    let cancelled = false;
    const folder = resolveFolderForPath(source.projectPath, projects);
    void (async () => {
      const remote = await fetchRemoteContext(convex, chatId);
      let sourcePath: string | undefined;
      try {
        const found = await scanCodingSessions(folder?.path ?? null);
        sourcePath = found.find((s) => s.provider === source.provider && s.sessionId === source.sessionId)?.sourcePath;
      } catch {
        // No local transcript: the chat still opens with a minimal context.
      }
      if (cancelled || getImportContext(chatId)) return;
      saveImportContext(contextFromRemote(chatId, source, { projectPath: folder?.path ?? null, sourcePath }, remote));
    })();
    return () => {
      cancelled = true;
    };
  }, [chatId, source, projects, convex]);

  return context;
}

type Persisted = { role: string; content: string }[];

export function ImportedChatBar({
  context,
  loadPersisted,
  syncing,
  error,
  onSync,
  chatTitle,
  className,
}: {
  context: StoredImportContext;
  /** Every saved turn of the chat (the view only loads the newest page). */
  loadPersisted: () => Promise<Persisted>;
  syncing: boolean;
  error: string | null;
  onSync: () => void;
  chatTitle: string;
  className?: string;
}) {
  const { importKodeSession, ensureFolder, selectChat } = useKodeWorkspace();
  const deps = useImportSyncDeps();
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // Migrate imports made before sync fingerprints, from the chat's own turns.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs per context, not per history page
  useEffect(() => {
    if (context.version === 2 || !context.sourcePath) return;
    let cancelled = false;
    void (async () => {
      try {
        const persisted = await loadPersisted();
        const session = await readCodingSession(context.provider as never, context.sourcePath!);
        if (cancelled) return;
        const migrated = migrateImportContext(context, session, persisted);
        saveImportContext(
          migrated ?? {
            ...context,
            version: 2,
            autoSync: false,
            conflict: { kind: "diverged", message: "This older import doesn't match its source anymore.", at: Date.now() },
          },
        );
      } catch {
        if (!cancelled) saveImportContext({ ...context, version: 2, conflict: { kind: "missing", message: "The source transcript is no longer on this device.", at: Date.now() } });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [context]);

  const update = (next: StoredImportContext) => saveImportContext(next);

  const fix = useCallback(
    async (action: "reanchor" | "after_kode_turns" | "fresh" | "stop") => {
      if (!context.sourcePath && action !== "stop") return;
      setBusy(action);
      setNotice(null);
      try {
        if (action === "stop") {
          update({ ...context, conflict: undefined, autoSync: false });
          return;
        }
        if (action === "after_kode_turns") {
          const next = resolveConflict(context, action, { chatMessageCount: (await loadPersisted()).length });
          update(next);
          await syncImportContext(next, deps);
          return;
        }
        const session = await readCodingSession(context.provider as never, context.sourcePath!);
        if (action === "reanchor") {
          update(resolveConflict(context, action, { session, chatMessageCount: (await loadPersisted()).length }));
          setNotice("Sync point moved. New turns from now on will sync.");
          return;
        }
        let project = null;
        if (context.projectPath) project = await readProjectState(context.projectPath).catch(() => null);
        const chatId = await importSessionAsChat(session, {
          project,
          folderId: project ? ensureFolder(project.root) : null,
          summary: context.summary,
          importChat: importKodeSession,
        });
        update({ ...context, conflict: undefined, autoSync: false });
        selectChat(chatId);
      } catch (cause) {
        setNotice(cause instanceof Error ? cause.message : String(cause));
      } finally {
        setBusy(null);
      }
    },
    [context, deps, ensureFolder, importKodeSession, loadPersisted, selectChat],
  );

  const summarize = async () => {
    if (!context.sourcePath) return;
    setBusy("summary");
    setNotice(null);
    try {
      const session = await readCodingSession(context.provider as never, context.sourcePath);
      const { summary, ai } = await generateImportSummary(session);
      const next = { ...context, summary, summaryAt: Date.now() };
      update(next);
      await syncImportContext(next, deps); // rebuild the prompt with it
      setNotice(ai ? "Architecture summary added to the context." : "Model unavailable, so a local summary was added.");
    } catch (cause) {
      setNotice(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(null);
    }
  };

  const exportChat = async (format: "md" | "json") => {
    const turns = (await loadPersisted()).map((m) => ({ role: m.role, content: stripImportDecorations(m.content) }));
    const safe = chatTitle.replace(/[^\w.-]+/g, "-").slice(0, 60) || "chat";
    const path = await save({ defaultPath: `${safe}.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    const text =
      format === "md"
        ? exportMarkdown(chatTitle, turns, [`Source: ${providerLabel(context.provider)}`, `Session: ${context.sessionId}`])
        : JSON.stringify({ format: "kontinue-session", version: 1, session: { provider: "file", sessionId: context.sessionId, title: chatTitle, messages: turns } }, null, 2);
    const root = path.replace(/[\\/][^\\/]*$/, "");
    const name = path.slice(root.length + 1);
    try {
      await invoke("kode_write_file", { root, path: name, content: text });
      setNotice(`Saved ${name}.`);
    } catch (cause) {
      setNotice(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const conflict = context.conflict;
  const folder = context.projectPath?.split(/[\\/]/).filter(Boolean).pop() ?? context.projectName;
  const live = context.autoSync !== false;

  return (
    <div className={cn("mx-auto mb-2 w-[min(48rem,calc(100%-3rem))]", className)}>
      <div className="flex h-8 items-center gap-2 text-label text-muted-foreground">
        <ModelSelectorLogo provider={providerLogoKey(context.provider)} className="size-3.5 shrink-0" />
        <span className="min-w-0 truncate" title={[folder, context.redactions > 0 ? `${context.redactions} secrets taken out` : ""].filter(Boolean).join(", ")}>
          From {providerLabel(context.provider)}
          {context.lastActivity ? `, ${formatActivity(context.lastActivity)}` : ""}
        </span>
        <span className="ml-auto" />
        {context.sourcePath ? (
          <button type="button" onClick={onSync} disabled={syncing} title="Read new turns from the original" className="flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2 row-hover hover:text-foreground disabled:opacity-60">
            <RefreshCw size={12} strokeWidth={1.7} className={cn(syncing && "animate-spin")} />
            {syncing ? "Updating" : "Update"}
          </button>
        ) : null}
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className="grid size-7 shrink-0 place-items-center rounded-lg row-hover hover:text-foreground" aria-label="More for the imported session">
              <MoreHorizontal size={14} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-64">
            {context.lastMessageHash && context.sourcePath ? (
              <DropdownMenuCheckboxItem checked={live} onCheckedChange={(on) => update({ ...context, autoSync: on, conflict: on ? undefined : context.conflict })}>
                Keep it up to date
              </DropdownMenuCheckboxItem>
            ) : null}
            <DropdownMenuCheckboxItem checked={context.autoContinue !== false} onCheckedChange={(on) => update({ ...context, autoContinue: on })}>
              Continue when limits reset
            </DropdownMenuCheckboxItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem disabled={!context.sourcePath || busy === "summary"} onClick={() => void summarize()}>
              <AlignLeft size={13} />
              {context.summary ? "Summarize its decisions again" : "Summarize its decisions"}
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => void exportChat("md")}>
              <Download size={13} /> Export as Markdown
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => void exportChat("json")}>
              <FileJson size={13} /> Export as JSON
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      {conflict ? (
        <div className="mt-1 flex flex-wrap items-center gap-1.5 rounded-xl border border-edge py-2 pr-2 pl-3.5 text-body">
          <span className="min-w-48 flex-1">{conflict.message}</span>
          {conflict.kind === "chat_changed" ? (
            <ConflictButton busy={busy === "after_kode_turns"} onClick={() => void fix("after_kode_turns")}>
              Add its new turns after mine
            </ConflictButton>
          ) : null}
          {conflict.kind !== "missing" ? (
            <>
              <ConflictButton busy={busy === "reanchor"} onClick={() => void fix("reanchor")}>
                Update from now on
              </ConflictButton>
              <ConflictButton busy={busy === "fresh"} onClick={() => void fix("fresh")}>
                Import again
              </ConflictButton>
            </>
          ) : null}
          <ConflictButton busy={false} onClick={() => void fix("stop")}>
            Stop updating
          </ConflictButton>
        </div>
      ) : null}

      {error || notice ? <p className={cn("mt-1 text-label", error ? "text-caution" : "text-muted-foreground")}>{error ?? notice}</p> : null}
    </div>
  );
}

function ConflictButton({ busy, onClick, children }: { busy: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button type="button" onClick={onClick} disabled={busy} className="btn-quiet flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label font-medium disabled:opacity-60">
      {busy ? <Loader2 size={12} className="animate-spin" /> : null}
      {children}
    </button>
  );
}
