// Automations: prompts on a schedule, prompts queued for later, and webhooks
// that start a thread when something happens.

import { withoutWorktrees } from "@/lib/kode-worktree-home";
import { CalendarClock, Pencil, Play, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { Page, PageTab } from "@/components/layout/ViewHeader";
import { openBot } from "@/components/kode/BotDialog";
import { BotFace } from "@/components/kode/BotFace";
import { ProjectIcon } from "@/components/kode/Logo";
import { DAY_OPTIONS, MODE_OPTIONS, REPEAT_OPTIONS } from "@/components/kode/schedule-options";
import { ScheduledTasksSection } from "@/components/settings/ScheduledTasksSection";
import { PillButton, Segmented, Select, TextField } from "@/components/settings/settings-ui";
import { WebhooksSection } from "@/components/settings/WebhooksSection";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { getSettings } from "@/lib/app-settings";
import {
  type Automation,
  type AutomationInput,
  describeSchedule,
  removeAutomation,
  type Repeat,
  saveAutomation,
  setAutomationEnabled,
  useAutomations,
  runAutomation,
} from "@/lib/kode-automations";
import { useBots } from "@/lib/kode-bots";
import { formatCountdown } from "@/lib/kode-limits";
import { useScheduledPrompts } from "@/lib/kode-schedule";
import type { KodeAgentMode } from "@/lib/kode-tools";
import { useKodeWorkspace } from "@/lib/kode-workspace";

type Tab = "schedules" | "queue" | "webhooks";

const IDEAS: { name: string; prompt: string; repeat: Repeat; time: string }[] = [
  { name: "Update dependencies", prompt: "Check for outdated dependencies. Update the ones that are safe, run the tests, and tell me what you left alone and why.", repeat: "weekly", time: "09:00" },
  { name: "Review yesterday's commits", prompt: "Read every commit from the last working day. List bugs, risky changes and missing tests, with file and line.", repeat: "weekdays", time: "08:30" },
  { name: "Fix failing checks", prompt: "Look at the open pull requests in this repository. For any with failing checks, find the cause and propose a fix.", repeat: "daily", time: "13:00" },
];

function AutomationDialog({ automation, idea, onClose }: { automation?: Automation; idea?: (typeof IDEAS)[number]; onClose: () => void }) {
  const { folders } = useKodeWorkspace();
  const bots = useBots();
  const defaultMode = getSettings().defaultKodeMode;
  const [value, setValue] = useState<AutomationInput>({
    name: automation?.name ?? idea?.name ?? "",
    prompt: automation?.prompt ?? idea?.prompt ?? "",
    projectPath: automation ? automation.projectPath : (folders[0]?.path ?? null),
    modelId: automation?.modelId ?? null,
    botId: automation?.botId ?? null,
    mode: automation?.mode ?? (MODE_OPTIONS.some((mode) => mode.value === defaultMode) ? defaultMode : "supervised"),
    repeat: automation?.repeat ?? idea?.repeat ?? "daily",
    time: automation?.time ?? idea?.time ?? "09:00",
    day: automation?.day ?? 1,
  });
  const set = (change: Partial<AutomationInput>) => setValue((current) => ({ ...current, ...change }));
  const valid = value.name.trim() && value.prompt.trim() && /^\d\d:\d\d$/.test(value.time);
  const label = "mb-1.5 block text-label text-muted-foreground";
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md" title={automation ? "Edit automation" : "New automation"} description="It runs in the background, even while you work on something else.">
        <DialogBody className="space-y-4 pb-4">
          <div>
            <label htmlFor="automation-name" className={label}>
              Name
            </label>
            <input id="automation-name" value={value.name} onChange={(event) => set({ name: event.target.value })} className={fieldClassName("h-9")} placeholder="Update dependencies" />
          </div>
          <div>
            <label htmlFor="automation-prompt" className={label}>
              What should the agent do?
            </label>
            <textarea id="automation-prompt" value={value.prompt} onChange={(event) => set({ prompt: event.target.value })} className={fieldClassName("h-28 resize-none py-2")} />
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Segmented<Repeat> value={value.repeat} options={REPEAT_OPTIONS} onChange={(repeat) => set({ repeat })} />
            {value.repeat === "weekly" ? <Select value={String(value.day)} options={DAY_OPTIONS} minWidth={120} onChange={(day) => set({ day: Number(day) })} /> : null}
            <TextField type="time" value={value.time} onChange={(time) => set({ time })} />
          </div>
          <div className="flex flex-wrap gap-2">
            {bots.length > 0 ? (
              <Select
                value={value.botId ?? ""}
                options={[{ value: "", label: "A new thread each time" }, ...bots.map((bot) => ({ value: bot.id, label: bot.name, description: "In its own thread, with its project and model" }))]}
                onChange={(id) => set({ botId: id || null })}
              />
            ) : null}
            {value.botId ? null : (
              <>
                <Select
                  value={value.projectPath ?? ""}
                  options={[...withoutWorktrees(folders).filter((folder) => folder.path).map((folder) => ({ value: folder.path, label: folder.name })), { value: "", label: "No project" }]}
                  onChange={(path) => set({ projectPath: path || null })}
                />
                <Select<KodeAgentMode> value={value.mode} options={MODE_OPTIONS} onChange={(mode) => set({ mode })} />
              </>
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <PillButton onClick={onClose}>Cancel</PillButton>
          <PillButton
            tone="primary"
            disabled={!valid}
            onClick={() => {
              saveAutomation({ ...value, name: value.name.trim(), prompt: value.prompt.trim() }, automation?.id);
              onClose();
            }}
          >
            {automation ? "Save" : "Create"}
          </PillButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

const iconButton = "grid size-7 place-items-center rounded-lg text-muted-foreground transition-colors row-hover hover:text-foreground";

function Schedules({ onEdit }: { onEdit: (automation: Automation) => void }) {
  const automations = useAutomations();
  const { folders, selectChat, kodeChats } = useKodeWorkspace();
  const bots = useBots();
  const now = Date.now();
  return automations.map((automation) => {
    const bot = bots.find((item) => item.id === automation.botId);
    const project = folders.find((folder) => folder.path === automation.projectPath);
    const last = kodeChats.find((chat) => chat.id === automation.lastChatId);
    return (
      <div key={automation.id} className="group/automation flex items-center gap-4 border-b border-edge px-5 py-3.5">
        {bot ? <BotFace face={bot.face} /> : project ? <ProjectIcon path={project.path} /> : <CalendarClock size={16} strokeWidth={1.6} className="text-muted-foreground" />}
        <button type="button" onClick={() => onEdit(automation)} className="min-w-0 flex-1 text-left">
          <span className="block truncate text-body font-medium">{automation.name}</span>
          <span className="mt-0.5 block truncate text-label text-muted-foreground">
            {describeSchedule(automation)}
            {bot ? `, ${bot.name}` : project ? ` in ${project.name}` : ""}
            {automation.enabled ? `, next ${formatCountdown(automation.nextRunAt, now)}` : ""}
          </span>
        </button>
        {last ? (
          <button type="button" onClick={() => selectChat(last.id)} className="shrink-0 text-label text-muted-foreground hover:text-foreground hover:underline">
            Last run
          </button>
        ) : null}
        <button type="button" title="Run now" aria-label={`Run ${automation.name} now`} onClick={() => void runAutomation(automation).then((chatId) => chatId && selectChat(chatId))} className={iconButton}>
          <Play size={14} strokeWidth={1.7} />
        </button>
        <button type="button" title="Edit" aria-label={`Edit ${automation.name}`} onClick={() => onEdit(automation)} className={iconButton}>
          <Pencil size={13} strokeWidth={1.7} />
        </button>
        <button type="button" title="Delete" aria-label={`Delete ${automation.name}`} onClick={() => removeAutomation(automation.id)} className={iconButton}>
          <Trash2 size={13} strokeWidth={1.7} />
        </button>
        <Switch checked={automation.enabled} onCheckedChange={(on) => setAutomationEnabled(automation.id, on)} aria-label={`${automation.name} on`} />
      </div>
    );
  });
}

export default function AutomationsView() {
  const [tab, setTab] = useState<Tab>("schedules");
  const [editing, setEditing] = useState<{ automation?: Automation; idea?: (typeof IDEAS)[number] } | null>(null);
  const automations = useAutomations();
  const queued = useScheduledPrompts();
  return (
    <Page
      title="Automations"
      actions={
        tab === "schedules" ? (
          <>
            <PillButton onClick={() => openBot("new")}>New bot</PillButton>
            <PillButton tone="primary" onClick={() => setEditing({})}>
              <Plus size={13} /> New automation
            </PillButton>
          </>
        ) : null
      }
      tabs={
        <>
          <PageTab active={tab === "schedules"} onClick={() => setTab("schedules")} count={automations.length}>
            Schedules
          </PageTab>
          <PageTab active={tab === "queue"} onClick={() => setTab("queue")} count={queued.length}>
            Queued prompts
          </PageTab>
          <PageTab active={tab === "webhooks"} onClick={() => setTab("webhooks")}>
            Webhooks
          </PageTab>
        </>
      }
    >
      {tab === "schedules" ? (
        <>
          <Schedules onEdit={(automation) => setEditing({ automation })} />
          {automations.length === 0 ? (
            <div className="mx-auto w-full max-w-[560px] px-5 pt-20">
              <h2 className="text-lead font-semibold">Work that starts itself</h2>
              <p className="mt-1 text-body text-muted-foreground">Pick one to start from, or write your own.</p>
              <div className="settings-card mt-5">
                {IDEAS.map((idea) => (
                  <button key={idea.name} type="button" onClick={() => setEditing({ idea })} className="flex w-full items-center gap-4 px-5 py-3 text-left">
                    <span className="min-w-0 flex-1">
                      <span className="block text-body font-medium">{idea.name}</span>
                      <span className="mt-0.5 block text-label text-muted-foreground">{describeSchedule({ ...idea, day: 1 })}</span>
                    </span>
                    <Plus size={14} className="text-muted-foreground" />
                  </button>
                ))}
              </div>
            </div>
          ) : null}
        </>
      ) : (
        <div className="mx-auto w-full max-w-[840px] px-6 py-8">{tab === "queue" ? <ScheduledTasksSection /> : <WebhooksSection />}</div>
      )}
      {editing ? <AutomationDialog {...editing} onClose={() => setEditing(null)} /> : null}
    </Page>
  );
}
