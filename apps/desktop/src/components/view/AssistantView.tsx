// Assistant: the same background assistant as the web and phone
// (convex/assistant.ts). A morning brief from your connected apps, checks
// through the day, and changes it proposes that only run when you say so.

import { useConvexAuth, useMutation, useQuery } from "convex/react";
import { Check, ExternalLink, Loader2, Radar, Sunrise, X } from "lucide-react";
import { useEffect, useState } from "react";
import FloatingSidebarButtonGroup from "@/components/layout/sidebar/FloatingSidebarButtonGroup";
import { MessageResponse } from "@/components/ai-elements/message";
import { Card, Empty, openExternal, PillButton, Row, Segmented, Select, TextField } from "@/components/settings/settings-ui";
import { Switch } from "@/components/ui/switch";
import { useSidebar } from "@/components/ui/sidebar";
import { useIsFullscreen } from "@/hooks/use-is-fullscreen";
import { assistantApi, type AssistantItem, type AssistantSettings } from "@/lib/convex-api";
import { cn } from "@/lib/utils";

const PROVIDERS: Record<string, string> = {
  github: "GitHub",
  gmail: "Gmail",
  google_calendar: "Google Calendar",
  google_drive: "Google Drive",
  notion: "Notion",
  vercel: "Vercel",
  todoist: "Todoist",
  google_sheets: "Google Sheets",
  microsoft: "Microsoft 365",
};
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEB_URL = (import.meta.env.VITE_WEB_APP_URL as string | undefined) || "https://chat.kontinueai.com";

const providerLabel = (provider: string | null) => (provider ? (PROVIDERS[provider] ?? provider.replace(/_/g, " ")) : "");

function timeAgo(at: number): string {
  const minutes = Math.round((Date.now() - at) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return `${Math.round(hours / 24)}d ago`;
}

function when(at: number | null, timeZone?: string): string {
  if (!at) return "";
  try {
    return new Intl.DateTimeFormat(undefined, { weekday: "short", hour: "numeric", minute: "2-digit", timeZone }).format(at);
  } catch {
    return new Date(at).toLocaleString();
  }
}

function errorText(error: unknown): string {
  const data = (error as { data?: { message?: string } } | null)?.data;
  return data?.message ?? (error instanceof Error ? error.message : "Something went wrong.");
}

const localTimeZone = () => {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
};

function ActionItem({ item, onError }: { item: AssistantItem; onError: (message: string) => void }) {
  const approve = useMutation(assistantApi.assistant.approve);
  const dismiss = useMutation(assistantApi.assistant.dismiss);
  const running = item.status === "running";
  return (
    <div className="space-y-2 px-5 py-3.5">
      <div className="flex items-baseline justify-between gap-3">
        <p className="text-body font-medium text-foreground/90">{item.title}</p>
        <span className="shrink-0 text-caption text-muted-foreground">{providerLabel(item.source)}</span>
      </div>
      {item.body ? <p className="text-label text-muted-foreground">{item.body}</p> : null}
      {item.actionSummary ? (
        <p className="text-label text-muted-foreground">
          <span className="font-medium text-foreground/80">Will do:</span> {item.actionSummary}
        </p>
      ) : null}
      {item.status === "failed" && item.result ? <p className="text-label text-rose-500">{item.result}</p> : null}
      <div className="flex items-center gap-2 pt-0.5">
        <PillButton
          tone="primary"
          disabled={running}
          onClick={() => void approve({ itemId: item._id }).catch((e) => onError(errorText(e)))}
        >
          {running ? <Loader2 size={13} className="animate-spin" /> : <Check size={13} />}
          {running ? "Running…" : item.status === "failed" ? "Try again" : "Do it"}
        </PillButton>
        <PillButton disabled={running} onClick={() => void dismiss({ itemId: item._id })}>
          <X size={13} /> Dismiss
        </PillButton>
      </div>
    </div>
  );
}

function AlertItem({ item }: { item: AssistantItem }) {
  const dismiss = useMutation(assistantApi.assistant.dismiss);
  return (
    <div className="group flex items-start gap-3 px-5 py-3">
      <span className={cn("mt-2 size-1.5 shrink-0 rounded-full", item.status === "new" ? "bg-[var(--brand)]" : "bg-transparent")} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline justify-between gap-3">
          <p className="text-body font-medium text-foreground/90">{item.title}</p>
          <span className="shrink-0 text-caption text-muted-foreground">
            {[providerLabel(item.source), timeAgo(item.createdAt)].filter(Boolean).join(" · ")}
          </span>
        </div>
        <div className="text-label text-muted-foreground">
          <MessageResponse>{item.body}</MessageResponse>
        </div>
        {item.url ? (
          <button
            type="button"
            onClick={() => openExternal(item.url as string)}
            className="mt-1 inline-flex cursor-pointer items-center gap-1 text-caption text-[var(--brand)] hover:underline"
          >
            Open <ExternalLink size={11} />
          </button>
        ) : null}
      </div>
      <button
        type="button"
        aria-label="Dismiss"
        title="Dismiss"
        onClick={() => void dismiss({ itemId: item._id })}
        className="mt-0.5 shrink-0 cursor-pointer text-muted-foreground opacity-0 transition hover:text-foreground group-hover:opacity-100"
      >
        <X size={14} />
      </button>
    </div>
  );
}

function Inbox({ items, onError }: { items: AssistantItem[]; onError: (message: string) => void }) {
  const pending = items.filter((i) => i.kind === "action" && (i.status === "pending" || i.status === "running" || i.status === "failed"));
  const brief = items.find((i) => i.kind === "brief");
  const alerts = items.filter((i) => i.kind === "alert");
  const done = items.filter((i) => i.kind === "action" && i.status === "done").slice(0, 5);
  return (
    <>
      {pending.length ? (
        <Card title="Needs your OK">
          {pending.map((item) => (
            <ActionItem key={item._id} item={item} onError={onError} />
          ))}
        </Card>
      ) : null}
      {brief ? (
        <Card title={`${brief.title} · ${timeAgo(brief.createdAt)}`}>
          <div className="px-5 py-4 text-body">
            <MessageResponse>{brief.body}</MessageResponse>
          </div>
        </Card>
      ) : null}
      {alerts.length ? (
        <Card title="Heads up">
          {alerts.map((item) => (
            <AlertItem key={item._id} item={item} />
          ))}
        </Card>
      ) : null}
      {done.length ? (
        <Card title="Done">
          {done.map((item) => (
            <div key={item._id} className="flex items-center gap-3 px-5 py-2.5 text-label">
              <Check size={13} className="shrink-0 text-[var(--brand)]" />
              <span className="min-w-0 flex-1 truncate text-foreground/90">{item.title}</span>
              <span className="shrink-0 text-caption text-muted-foreground">{timeAgo(item.createdAt)}</span>
            </div>
          ))}
        </Card>
      ) : null}
    </>
  );
}

// Plans set the shortest interval (Plus 4h, Pro 2h, Max 1h).
const WATCH_OPTIONS = [
  { value: "1", label: "Every hour" },
  { value: "2", label: "Every 2 hours" },
  { value: "4", label: "Every 4 hours" },
  { value: "8", label: "Twice a day" },
];

function SettingsPane({
  initial,
  canWatch,
  minWatchHours,
  onSaved,
}: {
  initial: AssistantSettings;
  canWatch: boolean;
  minWatchHours: number | null;
  onSaved: () => void;
}) {
  const save = useMutation(assistantApi.assistant.save);
  const connectors = useQuery(assistantApi.connectors.listConnectors, {});
  const [draft, setDraft] = useState<AssistantSettings>(() =>
    initial.enabled ? initial : { ...initial, enabled: true, timezone: localTimeZone() },
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = (patch: Partial<AssistantSettings>) => setDraft((d) => ({ ...d, ...patch }));
  const connected = (connectors ?? []).filter((c) => c.connected).map((c) => c.provider);
  const sourceOn = (p: string) => !draft.sources.length || draft.sources.includes(p);
  const toggleSource = (p: string) => {
    const all = draft.sources.length ? draft.sources : connected;
    const next = all.includes(p) ? all.filter((x) => x !== p) : [...all, p];
    set({ sources: next.length === connected.length ? [] : next });
  };
  const chip = (on: boolean) =>
    cn(
      "cursor-pointer rounded-full px-2.5 py-1 text-caption transition-colors",
      on ? "bg-[var(--brand)] text-white" : "bg-foreground/[0.06] text-muted-foreground hover:text-foreground",
    );

  const onSave = async () => {
    setSaving(true);
    setError(null);
    try {
      await save({ settings: { ...draft, notes: draft.notes ?? "" } });
      onSaved();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <>
      <Card>
        <Row label="Assistant" description="Works in the background. It only reads your apps; changes wait for your OK.">
          <Switch checked={draft.enabled} onCheckedChange={(enabled) => set({ enabled })} />
        </Row>
      </Card>
      <div className={cn(!draft.enabled && "pointer-events-none opacity-50")}>
        <Card title="Morning brief">
          <Row label="Send a brief" description={`At this time in ${draft.timezone}.`}>
            <input
              type="time"
              value={draft.briefTime}
              disabled={!draft.briefEnabled}
              onChange={(e) => set({ briefTime: e.target.value })}
              aria-label="Brief time"
              className="kontinue-3d h-8 rounded-full bg-transparent px-3 text-label outline-none disabled:opacity-50"
            />
            <Switch checked={draft.briefEnabled} onCheckedChange={(briefEnabled) => set({ briefEnabled })} />
          </Row>
          <div className="flex flex-wrap gap-1.5 px-5 py-3">
            {DAYS.map((label, day) => (
              <button
                key={label}
                type="button"
                className={chip(draft.briefDays.includes(day))}
                onClick={() =>
                  set({
                    briefDays: draft.briefDays.includes(day)
                      ? draft.briefDays.filter((d) => d !== day)
                      : [...draft.briefDays, day].sort(),
                  })
                }
              >
                {label}
              </button>
            ))}
          </div>
        </Card>
        <Card title="Through the day">
          <Row
            label="Check for what needs you"
            description={canWatch ? "Between 7am and 9pm. You get a notification only when something new comes up." : "Included with Plus and up."}
          >
            <Select<string>
              value={String(draft.watchEveryHours)}
              options={WATCH_OPTIONS.filter((o) => Number(o.value) >= (minWatchHours ?? 4))}
              onChange={(value) => set({ watchEveryHours: Number(value) })}
            />
            <Switch
              checked={canWatch && draft.watchEnabled}
              disabled={!canWatch}
              onCheckedChange={(watchEnabled) => set({ watchEnabled })}
            />
          </Row>
          <div className="space-y-2 px-5 py-3.5">
            <p className="text-body font-medium text-foreground/90">Anything to watch for?</p>
            <TextField
              value={draft.notes ?? ""}
              onChange={(notes) => set({ notes })}
              placeholder="For example: emails from my manager, failing deploys"
              className="w-full"
            />
          </div>
        </Card>
        <Card
          title="Apps it reads"
          action={
            <button
              type="button"
              onClick={() => openExternal(`${WEB_URL}/settings/connectors`)}
              className="cursor-pointer text-caption text-[var(--brand)] hover:underline"
            >
              Connect apps
            </button>
          }
        >
          {connected.length ? (
            <div className="flex flex-wrap gap-1.5 px-5 py-3.5">
              {connected.map((p) => (
                <button key={p} type="button" className={chip(sourceOn(p))} onClick={() => toggleSource(p)}>
                  {providerLabel(p)}
                </button>
              ))}
            </div>
          ) : (
            <Empty title="No apps connected">Connect Gmail, Calendar, GitHub and others on the web.</Empty>
          )}
        </Card>
        <Card title="Notify me">
          <Row label="Push notifications" description="On your phone and in the browser.">
            <Switch checked={draft.deliverPush} onCheckedChange={(deliverPush) => set({ deliverPush })} />
          </Row>
          <Row label="Email">
            <Switch checked={draft.deliverEmail} onCheckedChange={(deliverEmail) => set({ deliverEmail })} />
          </Row>
        </Card>
      </div>
      <div className="flex items-center gap-3 pb-10">
        <PillButton tone="primary" disabled={saving} onClick={() => void onSave()}>
          {saving ? "Saving…" : "Save"}
        </PillButton>
        {error ? <span className="text-label text-rose-500">{error}</span> : null}
      </div>
    </>
  );
}

export default function AssistantView() {
  const { state } = useSidebar();
  const sidebarCollapsed = state === "collapsed";
  const isFullscreen = useIsFullscreen();
  const { isAuthenticated } = useConvexAuth();
  const assistant = useQuery(assistantApi.assistant.get, isAuthenticated ? {} : "skip");
  const items = useQuery(assistantApi.assistant.inbox, isAuthenticated ? { limit: 60 } : "skip");
  const markAllSeen = useMutation(assistantApi.assistant.markAllSeen);
  const runNow = useMutation(assistantApi.assistant.runNow);
  const [pane, setPane] = useState<"inbox" | "settings">("inbox");
  const [starting, setStarting] = useState<"brief" | "watch" | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const enabled = assistant?.settings.enabled ?? false;
  const hasNew = items?.some((i) => i.status === "new") ?? false;
  useEffect(() => {
    if (!hasNew || pane !== "inbox") return;
    const timer = window.setTimeout(() => void markAllSeen({}), 2500);
    return () => window.clearTimeout(timer);
  }, [hasNew, pane, markAllSeen]);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 5000);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const start = async (mode: "brief" | "watch") => {
    setStarting(mode);
    try {
      await runNow({ mode });
      setNotice(mode === "brief" ? "Making your brief. It shows up here in a minute." : "Checking your apps now.");
    } catch (e) {
      setNotice(errorText(e));
    } finally {
      setStarting(null);
    }
  };

  const tz = assistant?.settings.timezone;
  const summary = !isAuthenticated
    ? "Sign in to use the assistant"
    : !assistant
      ? "Loading"
      : !enabled
        ? "Off"
        : [assistant.nextBriefAt ? `Next brief ${when(assistant.nextBriefAt, tz)}` : null, assistant.nextWatchAt ? `next check ${when(assistant.nextWatchAt, tz)}` : null]
            .filter(Boolean)
            .join(" · ") || "On";

  return (
    <div className="relative flex h-full w-full bg-transparent text-foreground dark:bg-background">
      {sidebarCollapsed ? <FloatingSidebarButtonGroup /> : null}
      <div className="flex min-w-0 flex-1 flex-col">
        <header
          data-tauri-drag-region
          className={cn(
            "flex h-13 shrink-0 items-center justify-between gap-4 px-6",
            sidebarCollapsed && (isFullscreen ? "pl-[120px]" : "pl-[214px]"),
          )}
        >
          <div data-tauri-drag-region className="flex min-w-0 items-baseline gap-2.5">
            <h1 className="text-lead font-semibold">Assistant</h1>
            <p className="truncate text-label text-muted-foreground" aria-live="polite">
              {notice ?? summary}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {enabled && pane === "inbox" ? (
              <>
                <PillButton disabled={starting !== null} onClick={() => void start("brief")} title="Make today's brief now">
                  {starting === "brief" ? <Loader2 size={13} className="animate-spin" /> : <Sunrise size={13} />} Brief now
                </PillButton>
                {assistant?.canWatch ? (
                  <PillButton disabled={starting !== null} onClick={() => void start("watch")} title="Check your apps now">
                    {starting === "watch" ? <Loader2 size={13} className="animate-spin" /> : <Radar size={13} />} Check now
                  </PillButton>
                ) : null}
              </>
            ) : null}
            {assistant?.canUse ? (
              <Segmented<"inbox" | "settings">
                value={pane}
                options={[
                  { value: "inbox", label: "Inbox" },
                  { value: "settings", label: "Settings" },
                ]}
                onChange={setPane}
              />
            ) : null}
          </div>
        </header>

        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-[720px] px-6 pt-4">
            {!isAuthenticated || !assistant ? null : !assistant.canUse ? (
              <Card>
                <div className="space-y-3 px-5 py-4">
                  <p className="text-body font-medium text-foreground/90">The Assistant is included with paid plans</p>
                  <ul className="list-disc space-y-1 pl-4 text-label text-muted-foreground">
                    <li>Starter: a morning brief from your calendar, email, GitHub, tasks and other connected apps.</li>
                    <li>Plus and up: checks through the day that flag what needs you, more often on Pro and Max.</li>
                    <li>Suggestions like adding a task or a meeting, which only run when you click Do it.</li>
                  </ul>
                  <PillButton tone="primary" onClick={() => openExternal(`${WEB_URL}/pricing`)}>
                    See plans
                  </PillButton>
                </div>
              </Card>
            ) : pane === "settings" ? (
              <SettingsPane
                key={assistant.settings.enabled ? "on" : "off"}
                initial={assistant.settings}
                canWatch={assistant.canWatch}
                minWatchHours={assistant.minWatchHours}
                onSaved={() => {
                  setPane("inbox");
                  setNotice("Saved.");
                }}
              />
            ) : !enabled ? (
              <Card>
                <div className="space-y-3 px-5 py-4">
                  <p className="text-body font-medium text-foreground/90">Let Kontinue keep an eye on things</p>
                  <ul className="list-disc space-y-1 pl-4 text-label text-muted-foreground">
                    <li>A morning brief from your calendar, email, GitHub, tasks and other connected apps.</li>
                    <li>Checks through the day that flag what needs you{assistant.canWatch ? "" : " (Plus and up)"}.</li>
                    <li>Suggestions like adding a task or a meeting, which only run when you click Do it.</li>
                  </ul>
                  <PillButton tone="primary" onClick={() => setPane("settings")}>
                    Turn on
                  </PillButton>
                </div>
              </Card>
            ) : items && items.length === 0 ? (
              <Empty title="Nothing yet">
                Your first brief arrives {assistant.nextBriefAt ? when(assistant.nextBriefAt, tz) : "at the time you set"}, or click Brief
                now.
              </Empty>
            ) : items ? (
              <Inbox items={items} onError={setNotice} />
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}
