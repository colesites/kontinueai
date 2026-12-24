// Shows whatever lib/confirm.ts asks. Mounted once, by the app's frame.

import { useRef, useSyncExternalStore } from "react";
import { getQuestion, onQuestion } from "@/lib/confirm";
import { cn } from "@/lib/utils";
import { Dialog, DialogContent } from "./dialog";

export function ConfirmDialog() {
  const question = useSyncExternalStore(onQuestion, getQuestion);
  const go = useRef<HTMLButtonElement>(null);
  if (!question) return null;
  return (
    <Dialog open onOpenChange={(open) => !open && question.answer(false)}>
      <DialogContent
        title={question.title}
        description={question.body}
        size="sm"
        hideHeader
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          go.current?.focus();
        }}
        className="gap-1.5 p-5"
      >
        <p aria-hidden className="text-lead font-medium">{question.title}</p>
        {question.body ? <p aria-hidden className="text-body leading-relaxed text-muted-foreground">{question.body}</p> : null}
        <div className="mt-4 flex justify-end gap-2">
          {question.first ? (
            <button type="button" onClick={() => question.answer(true)} className="mr-auto -ml-1 h-8 rounded-lg px-3 text-label font-medium text-danger transition-colors row-hover">
              {question.action}
            </button>
          ) : null}
          <button type="button" onClick={() => question.answer(false)} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium">
            Cancel
          </button>
          <button
            ref={go}
            type="button"
            onClick={async () => question.answer(question.first ? await question.first.run() : true)}
            className={cn("h-8 rounded-lg px-3 text-label font-medium", question.danger && !question.first ? "bg-danger/15 text-danger transition-colors hover:bg-danger/25" : "btn-primary")}
          >
            {question.first?.action ?? question.action}
          </button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
