// "Preview hand-off": the exact text the next model gets when it joins a chat
// with no session of its own (switching to a CLI model or another account).
// Secrets found in it (say, a token in a terminal log) are already removed;
// this shows how many and where, before you send.

import { ArrowRightLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { Dialog, DialogBody, DialogContent } from "@/components/ui/dialog";
import { SECRET_MARK } from "@/lib/kode-secrets";

export type HandoffPreviewData = {
  text: string;
  redactions: number;
  kinds: string[];
  includedMessages: number;
  omittedMessages: number;
  files: number;
  fromModel: string | null;
};

export function HandoffChip({ toModel, onOpen }: { toModel: string; onOpen: () => void }) {
  return (
    <button type="button" onClick={onOpen} title="See what the next model gets" className="pointer-events-auto mx-auto mb-1.5 flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
      <ArrowRightLeft size={12} strokeWidth={1.7} />
      {toModel} takes over from your next message
    </button>
  );
}

export function HandoffPreviewDialog({
  toModel,
  load,
  onClose,
}: {
  toModel: string;
  load: () => Promise<HandoffPreviewData | null>;
  onClose: () => void;
}) {
  const [data, setData] = useState<HandoffPreviewData | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    load().then(setData, (e) => setError(e instanceof Error ? e.message : String(e)));
  }, [load]);

  const parts = data ? data.text.split(SECRET_MARK) : [];
  const facts = data
    ? [
        `${data.includedMessages} message${data.includedMessages === 1 ? "" : "s"}`,
        data.omittedMessages ? `${data.omittedMessages} older left out` : "",
        data.files ? `${data.files} changed file${data.files === 1 ? "" : "s"}` : "",
        data.redactions ? `${data.redactions} secret${data.redactions === 1 ? "" : "s"} taken out` : "",
      ]
        .filter(Boolean)
        .join(", ")
    : undefined;
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title={`What ${toModel} gets`} description={facts} size="xl" className="max-h-[86vh]">
        {data ? (
          <DialogBody>
            <pre className="rounded-xl border border-edge px-4 py-3 font-mono text-label leading-relaxed whitespace-pre-wrap text-muted-foreground">
              {parts.map((part, index) => (
                <span key={index}>
                  {part}
                  {index < parts.length - 1 ? <mark className="rounded bg-caution/20 px-1 text-caution">{SECRET_MARK}</mark> : null}
                </span>
              ))}
            </pre>
          </DialogBody>
        ) : (
          <DialogBody>
            <p className={error ? "text-body text-danger" : "text-body text-muted-foreground"}>{error ?? (data === undefined ? "Putting it together" : "Nothing yet, this thread has no earlier messages.")}</p>
          </DialogBody>
        )}
      </DialogContent>
    </Dialog>
  );
}
