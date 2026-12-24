// Moving a project to another machine: the sender dialog (project menu →
// "Move to another machine") and the receiving card on the Kode home screen.

import { FolderInput, Loader2, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useConvex } from "convex/react";
import { projectMovesApi, type ProjectBundle } from "@/lib/convex-api";
import { deviceId } from "@/lib/kode-webhooks";
import { formatActivity } from "@/lib/kode-import";
import { Dialog, DialogBody, DialogContent, DialogFooter } from "@/components/ui/dialog";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

type Incoming = Awaited<ReturnType<typeof listMoves>>[number];

function listMoves(convex: ReturnType<typeof useConvex>) {
  return convex.query(projectMovesApi.kodeProjectMoves.listProjectMoves, {});
}

const errorText = (error: unknown) => (typeof error === "string" ? error : error instanceof Error ? error.message : String(error));

export function MoveProjectDialog({ project, chatIds, onClose }: { project: { name: string; path: string }; chatIds: string[]; onClose: () => void }) {
  const convex = useConvex();
  const [bundle, setBundle] = useState<ProjectBundle | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(false);

  useEffect(() => {
    invoke<ProjectBundle>("kode_project_bundle", { root: project.path }).then(setBundle, (e) => setError(errorText(e)));
  }, [project.path]);

  const send = async () => {
    if (!bundle) return;
    setSending(true);
    setError(null);
    try {
      const fromDevice = await invoke<string>("kode_device_name").catch(() => "another computer");
      await convex.mutation(projectMovesApi.kodeProjectMoves.sendProjectMove, {
        name: bundle.name,
        remoteUrl: bundle.remoteUrl ?? undefined,
        branch: bundle.branch ?? undefined,
        headSha: bundle.headSha ?? undefined,
        headPushed: bundle.headPushed,
        patch: bundle.patch,
        changedFiles: bundle.changedFiles,
        chatIds,
        fromDevice,
      });
      setSent(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSending(false);
    }
  };

  const rows: [string, string][] = bundle
    ? [
        ["Branch", bundle.branch ?? "None"],
        ["Uncommitted files", bundle.changedFiles.length ? String(bundle.changedFiles.length) : "None"],
        ["Threads", String(chatIds.length)],
      ]
    : [];
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title={sent ? `${project.name} is on its way` : `Move ${project.name}`} description={sent ? "Open Kontinue on the other computer to set it up there." : "To another computer signed in to your account"}>
        {sent ? null : (
          <DialogBody className="space-y-3">
            {rows.length ? (
              <dl className="divide-y divide-edge rounded-xl border border-edge">
                {rows.map(([label, value]) => (
                  <div key={label} className="flex h-10 items-center justify-between gap-4 px-3.5 text-body">
                    <dt>{label}</dt>
                    <dd className="tnum truncate text-muted-foreground">{value}</dd>
                  </div>
                ))}
              </dl>
            ) : error ? null : (
              <p className="text-body text-muted-foreground">Checking the project</p>
            )}
            {bundle && !bundle.remoteUrl ? <p className="text-label text-caution">It has no git remote, so the other computer needs its own copy already.</p> : null}
            {bundle?.remoteUrl && !bundle.headPushed ? <p className="text-label text-caution">Your latest commits aren't pushed, so they won't be there. Push first to bring them.</p> : null}
            {error ? <p className="text-label text-danger">{error}</p> : null}
          </DialogBody>
        )}
        <DialogFooter className={sent ? "pt-4" : undefined}>
          <button type="button" onClick={onClose} className={cn("h-8 rounded-lg px-3 text-label font-medium", sent ? "btn-primary" : "btn-quiet")}>
            {sent ? "Done" : "Cancel"}
          </button>
          {sent ? null : (
            <button type="button" onClick={() => void send()} disabled={!bundle || sending} className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-60">
              {sending ? <Loader2 size={12} className="animate-spin" /> : null} Move
            </button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Kode home: projects sent from your other machines, ready to set up here. */
export function IncomingProjectMoves() {
  const convex = useConvex();
  const { ensureFolder, assignChatsToFolder, newChat } = useKodeWorkspace();
  const [moves, setMoves] = useState<Incoming[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const refresh = useCallback(() => {
    listMoves(convex).then(setMoves, () => setMoves([]));
  }, [convex]);
  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, 30_000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const setUp = async (move: Incoming) => {
    const picked = await openDialog({ directory: true, multiple: false, title: `Where should ${move.name} go? Pick an existing checkout or a parent folder.` });
    if (typeof picked !== "string") return;
    setBusy(move.id);
    setMessage(null);
    let claimed = false;
    try {
      const isRepo = await invoke<boolean>("kode_path_exists", { path: `${picked}/.git` }).catch(() => false);
      const target = isRepo || picked.split(/[\\/]/).pop() === move.name ? picked : `${picked.replace(/[\\/]+$/, "")}/${move.name}`;
      const bundle = await convex.mutation(projectMovesApi.kodeProjectMoves.claimProjectMove, { id: move.id, deviceId: deviceId() });
      if (!bundle) {
        setMessage("Another machine already set this project up.");
        refresh();
        return;
      }
      claimed = true;
      const result = await invoke<{ path: string; cloned: boolean; warnings: string[] }>("kode_project_restore", { target, bundle });
      const folderId = ensureFolder(result.path);
      assignChatsToFolder(bundle.chatIds, folderId);
      setMessage(
        `${move.name} is set up at ${result.path}${result.warnings.length ? `. ${result.warnings.join(" ")}` : "."}`,
      );
      newChat(folderId);
      refresh();
    } catch (e) {
      if (claimed) await convex.mutation(projectMovesApi.kodeProjectMoves.releaseProjectMove, { id: move.id }).catch(() => {});
      setMessage(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const dismiss = async (move: Incoming) => {
    await convex.mutation(projectMovesApi.kodeProjectMoves.releaseProjectMove, { id: move.id, cancel: true }).catch(() => {});
    refresh();
  };

  if (moves.length === 0 && !message) return null;
  return (
    <div className="mx-auto w-full max-w-md space-y-2 text-left">
      {moves.map((move) => (
        <div key={move.id} className="flex items-center gap-3 rounded-xl border border-edge py-2 pr-2 pl-3.5">
          <FolderInput size={15} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
          <div className="min-w-0 flex-1">
            <p className="truncate text-body">
              {move.name} from {move.fromDevice}
            </p>
            <p className="tnum truncate text-label text-muted-foreground">
              {move.branch ?? "No branch"}, {move.chats} thread{move.chats === 1 ? "" : "s"}, {formatActivity(move.createdAt)}
            </p>
          </div>
          <button type="button" onClick={() => void setUp(move)} disabled={busy !== null} className="btn-primary flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-label font-medium disabled:opacity-60">
            {busy === move.id ? <Loader2 size={11} className="animate-spin" /> : null}
            Set up here
          </button>
          <button type="button" onClick={() => void dismiss(move)} aria-label="Dismiss" title="Dismiss" className="grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
            <X size={13} />
          </button>
        </div>
      ))}
      {message ? <p className="px-2 text-label text-muted-foreground">{message}</p> : null}
    </div>
  );
}
