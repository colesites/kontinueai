// A webhook's first message in a thread: shown as an incoming event, not as
// something you typed.

import { ChevronRight, Webhook } from "lucide-react";
import { useState } from "react";
import { MessageResponse } from "@/components/ai-elements/message";
import { cn } from "@/lib/utils";

const HEAD = /^Webhook "([^"]+)" fired \(([^)]*)\)\.\s*/;

export function isWebhookEvent(role: string, content: string): boolean {
  return role === "user" && HEAD.test(content);
}

export function WebhookEventCard({ content }: { content: string }) {
  const [open, setOpen] = useState(false);
  const match = content.match(HEAD);
  const name = match?.[1] ?? "Webhook";
  const source = match?.[2] ?? "";
  const body = content.replace(HEAD, "");
  const [summary, ...rest] = body.split(/\n{2,}/);
  return (
    <div className="mb-5 w-full rounded-xl border border-edge px-3.5 py-3">
      <p className="flex items-center gap-2 text-label text-muted-foreground">
        <Webhook size={13} strokeWidth={1.7} className="shrink-0" />
        <span className="text-foreground">{name}</span>
        {source}
      </p>
      <div className="mt-2 text-body">
        <MessageResponse>{summary ?? ""}</MessageResponse>
      </div>
      {rest.length ? (
        <>
          <button type="button" aria-expanded={open} onClick={() => setOpen((v) => !v)} className="mt-2 flex items-center gap-1.5 text-label text-muted-foreground hover:text-foreground">
            <ChevronRight size={12} className={cn("transition-transform", open && "rotate-90")} />
            What it sent
          </button>
          {open ? (
            <div className="mt-2 text-body text-muted-foreground">
              <MessageResponse>{rest.join("\n\n")}</MessageResponse>
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
