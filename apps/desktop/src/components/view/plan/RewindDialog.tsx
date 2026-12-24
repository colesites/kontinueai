// "Rewind to here" when Kode has a checkpoint of the files from before that
// message: rewind the chat only, or the chat and the code (kode-checkpoints.ts).
import { useState } from "react";
import { Loader2 } from "lucide-react";
import { Dialog, DialogBody, DialogContent, DialogFooter } from "@/components/ui/dialog";
import type { RestorePlan } from "@/lib/kode-checkpoints";

export type RewindRequest = {
  messageId: string;
  text: string;
  plan: RestorePlan | null;
  /** The checkpoint couldn't be read (e.g. git cleaned it up). */
  error?: string;
};

const MAX_LISTED = 8;

export function RewindDialog({
  request,
  onClose,
  onChatOnly,
  onChatAndCode,
}: {
  request: RewindRequest | null;
  onClose: () => void;
  onChatOnly: (request: RewindRequest) => void;
  /** Restores the files, then rewinds the chat. Throws with a readable message. */
  onChatAndCode: (request: RewindRequest) => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const plan = request?.plan;
  const files = plan ? [...plan.restored.map((f) => ({ f, kind: "restore" })), ...plan.removed.map((f) => ({ f, kind: "delete" }))] : [];

  return (
    <Dialog
      open={!!request}
      onOpenChange={(open) => {
        if (!open && !busy) {
          setFailed(null);
          onClose();
        }
      }}
    >
      {request ? (
        <DialogContent
          title="Rewind to this message"
          description={
            request.error
              ? request.error
              : `${files.length} file${files.length === 1 ? "" : "s"} changed since this message. Put the code back as it was too?`
          }
          size="md"
        >
          {files.length ? (
            <DialogBody>
              <ul className="space-y-1">
                {files.slice(0, MAX_LISTED).map(({ f, kind }) => (
                  <li key={f} className="flex items-center gap-2 text-label">
                    <span className={kind === "delete" ? "text-danger" : "text-muted-foreground"}>
                      {kind === "delete" ? "Delete" : "Restore"}
                    </span>
                    <code className="truncate font-mono">{f}</code>
                  </li>
                ))}
                {files.length > MAX_LISTED ? (
                  <li className="text-label text-muted-foreground">and {files.length - MAX_LISTED} more</li>
                ) : null}
              </ul>
              {failed ? <p className="mt-2 text-label text-danger">{failed}</p> : null}
            </DialogBody>
          ) : null}
          <DialogFooter>
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                onChatOnly(request);
                onClose();
              }}
              className="btn-quiet h-8 rounded-lg px-3 text-label font-medium disabled:opacity-50"
            >
              Chat only
            </button>
            {files.length && !request.error ? (
              <button
                type="button"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  setFailed(null);
                  try {
                    await onChatAndCode(request);
                    onClose();
                  } catch (error) {
                    setFailed(error instanceof Error ? error.message : String(error));
                  } finally {
                    setBusy(false);
                  }
                }}
                className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-50"
              >
                {busy ? <Loader2 size={13} className="animate-spin" /> : null}
                Chat and code
              </button>
            ) : null}
          </DialogFooter>
        </DialogContent>
      ) : null}
    </Dialog>
  );
}
