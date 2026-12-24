// The design's own chat: ask for a screen, or for a change to what is selected.

import { ArrowUp, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { ModelPickerPopover } from "@/components/chat/ModelPickerPopover";
import { toPlan, useKodePickerModels } from "@/components/settings/GeneralSection";
import { usePlanTier } from "@/hooks/use-plan-tier";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import type { DesignMessage } from "@/lib/kode-designs";

export type ChatState = { running: boolean; activity: string; error: string | null };

export function DesignComposer({
  modelId,
  onModel,
  state,
  target,
  onClearTarget,
  onSend,
  onStop,
  placeholder,
  autoFocus,
}: {
  modelId: string;
  onModel: (id: string) => void;
  state: ChatState;
  /** What the request is about, when something is selected. */
  target?: string | null;
  onClearTarget?: () => void;
  onSend: (text: string) => void;
  onStop: () => void;
  placeholder: string;
  autoFocus?: boolean;
}) {
  const [text, setText] = useState("");
  const input = useRef<HTMLTextAreaElement>(null);
  const models = useKodePickerModels();
  const plan = toPlan(usePlanTier());
  const { openSettings } = useKodeWorkspace();
  // biome-ignore lint/correctness/useExhaustiveDependencies: grows with what is typed
  useEffect(() => {
    const node = input.current;
    if (!node) return;
    node.style.height = "0";
    node.style.height = `${Math.min(node.scrollHeight, 180)}px`;
  }, [text]);
  const send = () => {
    const value = text.trim();
    if (!value || state.running) return;
    setText("");
    onSend(value);
  };
  return (
    <div className="surface-composer rounded-2xl p-2">
      {target ? (
        <span className="mb-1.5 inline-flex max-w-full items-center gap-1 rounded-lg bg-live/12 py-1 pr-1 pl-2 text-label text-live">
          <span className="truncate">{target}</span>
          <button type="button" aria-label="Ask about the whole design" onClick={onClearTarget} className="grid size-4 place-items-center rounded">
            <X size={11} />
          </button>
        </span>
      ) : null}
      <textarea
        ref={input}
        value={text}
        // biome-ignore lint/a11y/noAutofocus: the new-design screen is only this field
        autoFocus={autoFocus}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            send();
          }
        }}
        placeholder={placeholder}
        aria-label={placeholder}
        className="block max-h-[180px] min-h-10 w-full resize-none bg-transparent px-1.5 py-1 text-body leading-relaxed outline-none placeholder:text-faint"
      />
      <div className="mt-1 flex items-center justify-between gap-2">
        <ModelPickerPopover models={models} selectedModelId={modelId} onSelectModel={(model) => onModel(model.id)} onOpenSettings={() => openSettings("providers")} kodePlan={plan} />
        {state.running ? (
          <button type="button" aria-label="Stop" title="Stop" onClick={onStop} className="btn-primary grid size-7 place-items-center rounded-full">
            <Square size={10} fill="currentColor" />
          </button>
        ) : (
          <button type="button" aria-label="Send" title="Send" disabled={!text.trim()} onClick={send} className="btn-primary grid size-7 place-items-center rounded-full disabled:opacity-35">
            <ArrowUp size={14} strokeWidth={2.2} />
          </button>
        )}
      </div>
    </div>
  );
}

export function DesignMessages({ messages, state }: { messages: DesignMessage[]; state: ChatState }) {
  const end = useRef<HTMLDivElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follows what is said
  useEffect(() => {
    // Braces matter: newer browsers return a promise here, which React would run as a cleanup.
    end.current?.scrollIntoView({ block: "end" });
  }, [messages.length, state.running, state.error]);
  return (
    <div className="space-y-3 px-3.5 py-4 select-text">
      {messages.map((message) =>
        message.role === "user" ? (
          <p key={message.id} className="user-bubble ml-6 w-fit max-w-full justify-self-end rounded-xl px-3 py-2 text-body whitespace-pre-wrap">
            {message.text}
          </p>
        ) : (
          <p key={message.id} className="text-body leading-relaxed whitespace-pre-wrap">
            {message.text}
          </p>
        ),
      )}
      {state.running ? <p className="truncate text-label text-muted-foreground">{state.activity || "Working"}</p> : null}
      {state.error ? <p className="text-label text-danger">{state.error}</p> : null}
      <div ref={end} />
    </div>
  );
}
