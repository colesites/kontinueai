// Making and changing a bot: its face and name, its job, where it works, and
// when it starts by itself.

import { withoutWorktrees } from "@/lib/kode-worktree-home";
import { useQuery } from "convex/react";
import { Plus, Trash2 } from "lucide-react";
import { useState, useSyncExternalStore } from "react";
import { DAY_OPTIONS, MODE_OPTIONS, REPEAT_OPTIONS } from "@/components/kode/schedule-options";
import { ModelPickerPopover } from "@/components/chat/ModelPickerPopover";
import { toPlan, useKodePickerModels } from "@/components/settings/GeneralSection";
import { PillButton, Select, TextField } from "@/components/settings/settings-ui";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { usePlanTier } from "@/hooks/use-plan-tier";
import { getSettings } from "@/lib/app-settings";
import { confirm } from "@/lib/confirm";
import { webhooksApi } from "@/lib/convex-api";
import { type Automation, removeAutomation, removeBot, type Repeat, saveAutomation, useAutomations } from "@/lib/kode-automations";
import { type Bot, type BotInput, getBots, saveBot, useBotThreads } from "@/lib/kode-bots";
import type { KodeAgentMode } from "@/lib/kode-tools";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { BOT_FACES, BotFace } from "./BotFace";

/** The dialog that is open: a bot's id, "new", or none. */
let shown: string | null = null;
const listeners = new Set<() => void>();
export function openBot(id: string | null) {
  shown = id;
  for (const listener of listeners) listener();
}

type Work = Pick<Automation, "name" | "prompt" | "repeat" | "time" | "day"> & { key: string; /** The automation it already is. */ id?: string };

const IDEAS: { name: string; face: number; hint: string; job: string; work?: Omit<Work, "key"> }[] = [
  {
    name: "Scout",
    face: 0,
    hint: "A digest every morning",
    job: "Keep me up to date on this repository: what changed, what is stuck and what needs me.",
    work: { name: "Morning digest", prompt: "Write the digest: what was merged since your last one, pull requests waiting on me, failing checks, and the one thing I should do first. Keep it under a page.", repeat: "weekdays", time: "08:30", day: 1 },
  },
  {
    name: "Tidy",
    face: 1,
    hint: "Weekly upkeep",
    job: "Keep this project healthy: dependencies, flaky tests, dead code. Make small changes that are easy to review.",
    work: { name: "Weekly upkeep", prompt: "Update the dependencies that are safe to update and run the tests. Tell me what you left alone and why.", repeat: "weekly", time: "09:00", day: 1 },
  },
  { name: "Triage", face: 2, hint: "Reads new issues and failures", job: "When an issue comes in or a check fails, find the cause, say how serious it is and propose the fix. Don't push anything." },
];

const label = "mb-1.5 block text-label text-muted-foreground";

export function BotDialogHost() {
  const id = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => shown,
  );
  if (!id) return null;
  const bot = getBots().find((item) => item.id === id);
  return <BotDialog key={id} bot={bot} onClose={() => openBot(null)} />;
}

function BotDialog({ bot, onClose }: { bot?: Bot; onClose: () => void }) {
  const { folders, kodeChats, selectChat, setActiveTab, renameChat } = useKodeWorkspace();
  const retire = useRetireBot();
  const { thread } = useBotThreads();
  const plan = toPlan(usePlanTier());
  const models = useKodePickerModels();
  const hooks = useQuery(webhooksApi.kodeWebhooks.listWebhooks, {});
  const before = useAutomations().filter((item) => item.botId && item.botId === bot?.id);
  const defaultMode = getSettings().defaultKodeMode;
  const [value, setValue] = useState<BotInput>(
    () =>
      bot ?? {
        name: "",
        face: getBots().length % BOT_FACES.length,
        job: "",
        projectPath: folders[0]?.path ?? null,
        modelId: getSettings().defaultKodeModel ?? KODE_MODEL_ID,
        mode: MODE_OPTIONS.some((mode) => mode.value === defaultMode) ? defaultMode : "supervised",
        webhooks: [],
      },
  );
  const [work, setWork] = useState<Work[]>(() => before.map(({ id, name, prompt, repeat, time, day }) => ({ key: id, id, name, prompt, repeat, time, day })));
  const set = (change: Partial<BotInput>) => setValue((current) => ({ ...current, ...change }));
  const setItem = (key: string, change: Partial<Work>) => setWork((current) => current.map((item) => (item.key === key ? { ...item, ...change } : item)));
  const valid = value.name.trim() !== "" && work.every((item) => item.prompt.trim() && /^\d\d:\d\d$/.test(item.time));

  const save = () => {
    const { name, face, job, projectPath, modelId, mode, webhooks } = value;
    const saved = saveBot({ name: name.trim(), face, job: job.trim(), projectPath, modelId, mode, webhooks }, bot?.id);
    for (const gone of before.filter((item) => !work.some((kept) => kept.id === item.id))) removeAutomation(gone.id);
    for (const { id, name: title, prompt, repeat, time, day } of work) {
      const was = before.find((item) => item.id === id);
      const same = was && was.name === title && was.prompt === prompt && was.repeat === repeat && was.time === time && was.day === day;
      if (!same) saveAutomation({ name: title.trim() || saved.name, prompt: prompt.trim(), repeat, time, day, botId: saved.id, projectPath, modelId, mode }, id);
    }
    onClose();
    // Its thread follows the new name, unless you gave the thread its own.
    if (bot?.chatId && saved.name !== bot.name && kodeChats.some((chat) => chat.id === bot.chatId && chat.title === bot.name)) void renameChat(bot.chatId, saved.name, "kode").catch(() => {});
    if (bot) return;
    setActiveTab("kode");
    void thread(saved.id).then(selectChat);
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" title={bot ? `Edit ${bot.name}` : "New bot"} description="A bot keeps one thread, so it remembers what it did before.">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            if (valid) save();
          }}
        >
          <DialogBody className="space-y-5">
            {bot ? null : (
              <div className="grid grid-cols-3 gap-2">
                {IDEAS.map((idea) => (
                  <button
                    key={idea.name}
                    type="button"
                    onClick={() => {
                      set({ name: idea.name, face: idea.face, job: idea.job });
                      setWork(idea.work ? [{ ...idea.work, key: crypto.randomUUID() }] : []);
                    }}
                    className={cn("flex items-center gap-2.5 rounded-xl border border-edge px-3 py-2.5 text-left row-hover", value.job === idea.job && "border-edge-strong bg-selected")}
                  >
                    <BotFace face={idea.face} className="size-6" />
                    <span className="min-w-0">
                      <span className="block truncate text-body font-medium">{idea.name}</span>
                      <span className="block truncate text-caption text-muted-foreground">{idea.hint}</span>
                    </span>
                  </button>
                ))}
              </div>
            )}
            <div className="flex items-end gap-4">
              <div className="min-w-0 flex-1">
                <label htmlFor="bot-name" className={label}>
                  Name
                </label>
                <input id="bot-name" value={value.name} onChange={(event) => set({ name: event.target.value })} placeholder="Scout" className={fieldClassName("h-9")} />
              </div>
              <fieldset className="flex h-9 items-center gap-0.5">
                <legend className="sr-only">Face</legend>
                {BOT_FACES.map(({ colour }, face) => (
                  <button
                    key={colour}
                    type="button"
                    aria-label={`Face ${face + 1}`}
                    aria-pressed={value.face === face}
                    onClick={() => set({ face })}
                    className="grid size-8 place-items-center rounded-lg opacity-55 row-hover hover:opacity-100 aria-pressed:bg-selected aria-pressed:opacity-100"
                  >
                    <BotFace face={face} className="size-5" />
                  </button>
                ))}
              </fieldset>
            </div>
            <div>
              <label htmlFor="bot-job" className={label}>
                What is its job?
              </label>
              <textarea id="bot-job" value={value.job} onChange={(event) => set({ job: event.target.value })} placeholder="Keep me up to date on this repository" className={fieldClassName("h-20 resize-none py-2")} />
            </div>
            <div>
              <span className={label}>Works in</span>
              <div className="flex flex-wrap items-center gap-2">
                <Select
                  value={value.projectPath ?? ""}
                  options={[...withoutWorktrees(folders).filter((folder) => folder.path).map((folder) => ({ value: folder.path, label: folder.name })), { value: "", label: "No project" }]}
                  onChange={(path) => set({ projectPath: path || null })}
                />
                <Select<KodeAgentMode> value={value.mode} options={MODE_OPTIONS} minWidth={130} onChange={(mode) => set({ mode })} />
                <ModelPickerPopover models={models} selectedModelId={value.modelId} onSelectModel={(model) => set({ modelId: model.id })} kodePlan={plan} side="bottom" />
              </div>
            </div>
            <div>
              <span className={label}>Starts by itself</span>
              <div className="space-y-2">
                {work.map((item) => (
                  <div key={item.key} className="space-y-2 rounded-xl border border-edge p-3">
                    <div className="flex items-center gap-2">
                      <Select<Repeat> value={item.repeat} options={REPEAT_OPTIONS} minWidth={112} onChange={(repeat) => setItem(item.key, { repeat })} />
                      {item.repeat === "weekly" ? <Select value={String(item.day)} options={DAY_OPTIONS} minWidth={118} onChange={(day) => setItem(item.key, { day: Number(day) })} /> : null}
                      <TextField type="time" value={item.time} onChange={(time) => setItem(item.key, { time })} />
                      <input value={item.name} onChange={(event) => setItem(item.key, { name: event.target.value })} aria-label="Schedule name" placeholder="Name" className={fieldClassName("h-8 min-w-0 flex-1 text-label")} />
                      <button type="button" aria-label="Remove schedule" title="Remove" onClick={() => setWork((current) => current.filter((other) => other.key !== item.key))} className="grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
                        <Trash2 size={13} strokeWidth={1.7} />
                      </button>
                    </div>
                    <textarea
                      value={item.prompt}
                      onChange={(event) => setItem(item.key, { prompt: event.target.value })}
                      aria-label="What to do"
                      placeholder="What should it do?"
                      className={fieldClassName("h-16 resize-none py-2")}
                    />
                  </div>
                ))}
                {hooks?.map((hook) => (
                  <label key={hook.id} className="flex items-center gap-2.5 text-body">
                    <input
                      type="checkbox"
                      checked={value.webhooks.includes(hook.name)}
                      onChange={(event) => set({ webhooks: event.target.checked ? [...value.webhooks, hook.name] : value.webhooks.filter((name) => name !== hook.name) })}
                      className="size-3.5 accent-foreground"
                    />
                    When the webhook {hook.name} is called
                  </label>
                ))}
                <button
                  type="button"
                  onClick={() => setWork((current) => [...current, { key: crypto.randomUUID(), name: "", prompt: "", repeat: "daily", time: "09:00", day: 1 }])}
                  className="flex h-7 items-center gap-1.5 rounded-lg pr-2.5 pl-1.5 text-label text-muted-foreground row-hover hover:text-foreground"
                >
                  <Plus size={13} /> Add a schedule
                </button>
              </div>
            </div>
          </DialogBody>
          <DialogFooter>
            {bot ? (
              <button type="button" onClick={() => void retire(bot).then((gone) => gone && onClose())} className="mr-auto h-8 rounded-lg px-2.5 text-label text-danger row-hover">
                Remove bot
              </button>
            ) : null}
            <PillButton onClick={onClose}>Cancel</PillButton>
            <button type="submit" disabled={!valid} className="btn-primary h-8 rounded-lg px-3 text-label font-medium disabled:opacity-40">
              {bot ? "Save" : "Create"}
            </button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** Asks, then removes the bot and its schedules. A thread it never used goes too. */
export function useRetireBot() {
  const { kodeChats, deleteChat } = useKodeWorkspace();
  return async (bot: Bot): Promise<boolean> => {
    const unused = kodeChats.some((chat) => chat.id === bot.chatId && chat.unused);
    const sure = await confirm({ title: `Remove ${bot.name}?`, body: unused ? "Its schedules stop." : "Its schedules stop. Its thread moves to your other threads.", action: "Remove" });
    if (!sure) return false;
    removeBot(bot.id);
    if (unused && bot.chatId) await deleteChat(bot.chatId, "kode", { confirm: false }).catch(() => {});
    return true;
  };
}
