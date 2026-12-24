// "Snapshot into a new thread": counts down so you can switch to the app you
// want, captures the screen and its accessibility tree, then starts a Kode
// thread with your question and the snapshot.

import { Camera, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { captureSnapshot, shrinkImage, snapshotPrompt, type Snapshot } from "@/lib/kode-snapshot";
import { schedulePrompt } from "@/lib/kode-schedule";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { useAppSettings } from "@/lib/app-settings";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { cn } from "@/lib/utils";

export function SnapshotDialog({ projectId, projectPath, onClose }: { projectId: string | null; projectPath: string | null; onClose: () => void }) {
  const { createKodeChatRecord, selectChat } = useKodeWorkspace();
  // Settings → Snapshots.
  const { snapshotDelay, snapshotIncludeTree, snapshotSaveImage, snapshotModel, snapshotMode } = useAppSettings();
  const delayMs = Math.max(0, snapshotDelay) * 1000;
  const [countdown, setCountdown] = useState<number | null>(null);
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [ask, setAsk] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const capture = async (delay: number) => {
    setError(null);
    setSnapshot(null);
    setCountdown(Math.ceil(delay / 1000));
    try {
      setSnapshot(await captureSnapshot(delay));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setCountdown(null);
    }
  };

  useEffect(() => {
    if (countdown === null || countdown <= 0) return;
    const timer = window.setTimeout(() => setCountdown((n) => (n === null ? null : n - 1)), 1000);
    return () => window.clearTimeout(timer);
  }, [countdown]);

  const start = async () => {
    if (!snapshot) return;
    setBusy(true);
    try {
      let saved: string | null = null;
      if (snapshotSaveImage && snapshot.image && projectPath) {
        saved = await invoke<string>("kode_save_attachment", { root: projectPath, filename: "snapshot.png", data: snapshot.image }).catch(() => null);
      }
      const where = snapshot.app ?? "screen";
      const chatId = await createKodeChatRecord({ title: `Snapshot: ${ask.trim().slice(0, 40) || where}`, projectId });
      const url = snapshot.image ? await shrinkImage(snapshot.image).catch(() => null) : null;
      schedulePrompt({
        chatId,
        chatTitle: null,
        text: snapshotPrompt(snapshotIncludeTree ? snapshot : { ...snapshot, tree: "" }, ask, saved),
        modelId: snapshotModel ?? KODE_MODEL_ID,
        mode: snapshotMode,
        attachments: url ? [{ id: `snap-${snapshot.takenAt}`, type: "file", mediaType: "image/jpeg", filename: "snapshot.jpg", url }] : undefined,
        fireAt: Date.now(),
        reason: "manual",
      });
      selectChat(chatId);
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
      setBusy(false);
    }
  };

  const elements = snapshot ? snapshot.tree.split("\n").filter(Boolean).length : 0;
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title="Ask about your screen" size="lg">
        <DialogBody className="space-y-3">
          {snapshot?.image ? <img src={`data:image/png;base64,${snapshot.image}`} alt="Your screen" className="max-h-64 w-full rounded-xl border border-edge object-contain" /> : null}
          {snapshot ? (
            <p className="text-label text-muted-foreground">
              {[snapshot.app, snapshot.window].filter(Boolean).join(", ") || "Screen"}
              {snapshotIncludeTree && elements ? `, with ${elements} buttons, fields and labels` : ""}
            </p>
          ) : (
            <p className="text-body text-muted-foreground">
              {countdown === null ? "Takes a picture of the app in front, and reads its buttons, fields and labels." : countdown > 0 ? `Switch to the app you want. Taking it in ${countdown}.` : "Taking it"}
            </p>
          )}
          {snapshot?.notes.map((note) => (
            <p key={note} className="text-label text-caution">
              {note}
            </p>
          ))}
          <textarea value={ask} onChange={(event) => setAsk(event.target.value)} rows={2} aria-label="What to do with it" placeholder="What should the agent do with it?" className={fieldClassName("resize-none py-2")} />
          {error ? <p className="text-label text-danger">{error}</p> : null}
        </DialogBody>
        <DialogFooter>
          <button type="button" onClick={() => void capture(delayMs)} disabled={countdown !== null || busy} className={cn("flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-60", snapshot ? "btn-quiet" : "btn-primary")}>
            {countdown !== null ? <Loader2 size={12} className="animate-spin" /> : <Camera size={13} strokeWidth={1.7} />}
            {snapshot ? "Take another" : delayMs ? `Take it in ${snapshotDelay} seconds` : "Take it now"}
          </button>
          {snapshot ? (
            <button type="button" onClick={() => void start()} disabled={busy} className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-60">
              {busy ? <Loader2 size={12} className="animate-spin" /> : null}
              Start thread
            </button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
