// Messages typed while Kode is still working. They wait above the composer
// and go out together as the next message as soon as the current turn ends.
// "Send now" adds them to the running turn at its next step instead
// (lib/kode-steer.ts), without stopping the work.

import { Clock3, Loader2, Paperclip, Send, X } from "lucide-react";
import type { StagedAttachment } from "@/components/chat/ChatInput";
import type { KodeAnnotation } from "@/lib/kode-annotations";
import type { SteerMessage } from "@/lib/kode-steer";

export type QueuedMessage = {
  id: string;
  text: string;
  modelId: string;
  attachments?: StagedAttachment[];
  reasoning?: boolean;
  annotations: KodeAnnotation[];
};

/** Several queued messages become one turn, in the order they were typed. */
export function mergeQueued(items: QueuedMessage[]): QueuedMessage | null {
  if (items.length === 0) return null;
  const last = items[items.length - 1];
  const attachments = items.flatMap((item) => item.attachments ?? []);
  return {
    id: last.id,
    text: items.map((item) => item.text.trim()).filter(Boolean).join("\n\n"),
    modelId: last.modelId,
    attachments: attachments.length > 0 ? attachments : undefined,
    reasoning: last.reasoning,
    annotations: items.flatMap((item) => item.annotations),
  };
}

export function QueuedMessages({
  items,
  sending = [],
  onRemove,
  onSendNow,
}: {
  items: QueuedMessage[];
  /** Sent into the running turn, not read yet. */
  sending?: SteerMessage[];
  onRemove: (id: string) => void;
  onSendNow: () => void;
}) {
  if (items.length === 0 && sending.length === 0) return null;
  return (
    <div className="flex w-full min-w-0 flex-col gap-1">
      {sending.map((item) => (
        <div key={item.id} className="flex min-w-0 items-center gap-1.5 text-caption text-muted-foreground">
          <Loader2 size={12} className="shrink-0 animate-spin" />
          <span className="shrink-0">Joining at the next step</span>
          <span className="min-w-0 truncate">{item.text || "(notes)"}</span>
        </div>
      ))}
      {items.length === 0 ? null : (
      <div className="flex items-center gap-1.5 text-caption text-muted-foreground">
        <Clock3 size={12} className="shrink-0" />
        <span className="flex-1">
          {items.length === 1 ? "1 message queued" : `${items.length} messages queued`}, sends when Kode finishes
        </span>
        <button
          type="button"
          onClick={onSendNow}
          title="Add this to the work that's running, without stopping it"
          className="flex items-center gap-1 rounded-md px-2 py-0.5 text-caption font-medium text-muted-foreground row-hover hover:text-foreground"
        >
          <Send size={11} />
          Send now
        </button>
      </div>
      )}
      {items.map((item) => (
        <div key={item.id} className="group flex min-w-0 items-center gap-2 rounded-lg bg-hover py-1 pr-1 pl-3">
          <p className="min-w-0 flex-1 truncate text-label">{item.text || "(attachments)"}</p>
          {item.attachments?.length ? (
            <span className="flex shrink-0 items-center gap-0.5 text-caption text-muted-foreground">
              <Paperclip size={10} />
              {item.attachments.length}
            </span>
          ) : null}
          <button
            type="button"
            onClick={() => onRemove(item.id)}
            aria-label="Remove queued message"
            title="Remove"
            className="flex size-5 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:text-foreground"
          >
            <X size={11} />
          </button>
        </div>
      ))}
    </div>
  );
}
