// Automations → Queued prompts: prompts queued to send into a Kode chat later
// (kode-schedule.ts). Limit resets and Auto-fix queue them on their own; you
// can add one here too. A due prompt sends in the background.

import { useEffect, useMemo, useState } from "react";
import { Plus, X } from "lucide-react";
import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { getSettings } from "@/lib/app-settings";
import { formatCountdown, formatResetTime } from "@/lib/kode-limits";
import { getChatModel } from "@/lib/kode-pr-watch";
import {
  removeScheduledPrompt,
  reschedulePrompt,
  schedulePrompt,
  useScheduledPrompts,
  type ScheduledPrompt,
} from "@/lib/kode-schedule";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { Card, Empty, LinkButton, PillButton, Select, Tag, TextField } from "./settings-ui";

const HOUR = 3_600_000;

const REASON: Record<ScheduledPrompt["reason"], { label: string; tone: "strong" | "amber" | "green" }> = {
  manual: { label: "Scheduled", tone: "strong" },
  limit: { label: "After limit reset", tone: "amber" },
  pr: { label: "Auto-fix", tone: "green" },
};

/** yyyy-MM-ddTHH:mm in local time, for <input type="datetime-local">. */
function toLocalInput(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function ScheduledTasksSection() {
  const items = useScheduledPrompts();
  const { kodeChats, selectChat } = useKodeWorkspace();
  const [now, setNow] = useState(() => Date.now());
  const [adding, setAdding] = useState(false);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 15_000);
    return () => window.clearInterval(timer);
  }, []);

  const titleFor = (item: ScheduledPrompt) =>
    kodeChats.find((chat) => chat.id === item.chatId)?.title ?? item.chatTitle ?? "Untitled thread";


  return (
    <>
      <Card
        title="Queued prompts"
        action={
          !adding ? (
            <PillButton onClick={() => setAdding(true)}>
              <Plus size={12} />
              Queue a prompt
            </PillButton>
          ) : null
        }
      >
        {adding ? <NewTaskForm onDone={() => setAdding(false)} /> : null}
        {items.length === 0 && !adding ? (
          <Empty title="Nothing queued">
            Prompts for later, and ones waiting for a limit to reset.
          </Empty>
        ) : null}
        {items.map((item) => {
          const due = item.fireAt <= now;
          const reason = REASON[item.reason];
          return (
            <div key={item.id} className="flex items-start gap-4 px-5 py-3.5">
              <div className="min-w-0 flex-1">
                <p className="flex flex-wrap items-center gap-2 text-body font-medium">
                  <span className="truncate">{titleFor(item)}</span>
                  <Tag tone={reason.tone}>{reason.label}</Tag>
                </p>
                <p className="mt-0.5 line-clamp-2 whitespace-pre-wrap text-label leading-relaxed text-muted-foreground">
                  {item.text}
                </p>
                <p className="tnum mt-1 text-label text-faint">
                  {due ? "Sends when the thread is free" : `${formatResetTime(item.fireAt, now)}, ${formatCountdown(item.fireAt, now)}`}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <PillButton onClick={() => selectChat(item.chatId)}>
                  Open
                </PillButton>
                {!due ? (
                  <PillButton onClick={() => reschedulePrompt(item.id, Date.now())} title="Send it as soon as the thread is free">
                    Send now
                  </PillButton>
                ) : null}
                <button
                  type="button"
                  aria-label="Cancel task"
                  title="Cancel"
                  onClick={() => removeScheduledPrompt(item.id)}
                  className="flex size-7 items-center justify-center rounded-lg text-faint row-hover hover:text-foreground"
                >
                  <X size={13} />
                </button>
              </div>
            </div>
          );
        })}
      </Card>
    </>
  );
}

function NewTaskForm({ onDone }: { onDone: () => void }) {
  const { kodeChats } = useKodeWorkspace();
  const chats = useMemo(
    () => kodeChats.filter((chat) => !chat.archived).sort((a, b) => b.updatedAt - a.updatedAt),
    [kodeChats],
  );
  const [chatId, setChatId] = useState(chats[0]?.id ?? "");
  const [text, setText] = useState("");
  const [when, setWhen] = useState(() => toLocalInput(Date.now() + HOUR));

  const fireAt = new Date(when).getTime();
  const valid = !!chatId && !!text.trim() && Number.isFinite(fireAt);

  const save = () => {
    if (!valid) return;
    const settings = getSettings();
    const chat = chats.find((c) => c.id === chatId);
    schedulePrompt({
      chatId,
      chatTitle: chat?.title ?? null,
      text: text.trim(),
      modelId: getChatModel(chatId) ?? settings.defaultKodeModel ?? KODE_MODEL_ID,
      mode: settings.defaultKodeMode,
      fireAt: Math.max(fireAt, Date.now()),
      reason: "manual",
    });
    onDone();
  };

  const presets = [
    { label: "In 1 hour", at: Date.now() + HOUR },
    { label: "In 3 hours", at: Date.now() + 3 * HOUR },
    {
      label: "Tomorrow 9 AM",
      at: (() => {
        const d = new Date();
        d.setDate(d.getDate() + 1);
        d.setHours(9, 0, 0, 0);
        return d.getTime();
      })(),
    },
  ];

  if (chats.length === 0) {
    return (
      <Empty title="No threads yet">
        A queued prompt goes to a thread you already have.{" "}
        <button type="button" className="cursor-pointer underline" onClick={onDone}>
          Close
        </button>
      </Empty>
    );
  }

  return (
    <div className="space-y-3 px-5 py-4">
      <div className="flex flex-wrap items-center gap-2">
        <span className="w-16 text-label text-muted-foreground">Thread</span>
        <Select
          value={chatId}
          minWidth={260}
          options={chats.slice(0, 50).map((chat) => ({ value: chat.id, label: chat.title || "Untitled thread" }))}
          onChange={setChatId}
        />
      </div>
      <div className="flex gap-2">
        <span className="w-16 pt-2 text-label text-muted-foreground">Prompt</span>
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          rows={3}
          autoFocus
          placeholder="What should the agent do?"
          aria-label="Prompt"
          className="min-w-0 flex-1 resize-none rounded-lg border border-edge-strong bg-pane px-3 py-2 text-body outline-none placeholder:text-faint focus:border-ring"
        />
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <span className="w-16 text-label text-muted-foreground">When</span>
        <TextField type="datetime-local" value={when} onChange={setWhen} min={toLocalInput(Date.now())} />
        {presets.map((preset) => (
          <LinkButton key={preset.label} onClick={() => setWhen(toLocalInput(preset.at))}>
            {preset.label}
          </LinkButton>
        ))}
      </div>
      <div className="flex justify-end gap-1.5">
        <PillButton onClick={onDone}>Cancel</PillButton>
        <PillButton tone="primary" onClick={save} disabled={!valid}>
          Queue
        </PillButton>
      </div>
    </div>
  );
}
