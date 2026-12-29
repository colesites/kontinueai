// The model picker every screen uses. A rail picks whose models you see (Kode's
// own, or an agent on this computer), the list picks one, and the strip below
// sets how it works. Chat has its own models: there the rail lists labs.

import { deviceStore } from "@/lib/device-store";
import { getDefaultKodeModel, getKodeModelAccess, KODE_MODELS, type KodeModelOption, type KodePlan, minimumKodePlan } from "@repo/ai/lib/kode";
import { kodeUsageMultiplier } from "@repo/ai/lib/kode-usage";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, Copy, LayoutGrid, Loader2, Lock, Plus, Search, Star, Zap } from "lucide-react";
import { Tooltip as TooltipPrimitive } from "radix-ui";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useAgentTasks } from "@/components/settings/agents/AgentTask";
import { useAppSettings } from "@/lib/app-settings";
import { canUseByokModel, useByokProviders } from "@/lib/kode-byok";
import { cliLoginCommand, cliModelDisplayName, cliNeedsLogin, cliUpdateStep, cliVersionIssue, getProvider, kindName, parseCliModelId, useCliStore } from "@/lib/kode-cli";
import { keyLabel, useBindings, useKeybinding } from "@/lib/kode-keybindings";
import { cn } from "@/lib/utils";
import { Popover, PopoverContent, PopoverTrigger } from "../ui/popover";
import { ModelSelectorLogo } from "./model-picker/ModelSelectorLogo";
import { EFFORT_LABEL, type ModelTuning, PickerFooter, useTunedEffort } from "./model-picker/PickerFooter";
import { type AnyModelOption, KODE_SECTION, type PickerGroup, type PickerSection, pickerSections, searchSections, sectionGroups, shortName } from "./model-picker/sections";

export type { AnyModelOption, ModelTuning };
export { ModelSelectorLogo };

const ALL = "all";
const STARRED = "starred";
const FAVORITES_KEY = "kontinue.favorite-models";
const PRICING = "https://chat.kontinueai.com/pricing";
const PLAN_LABEL: Record<KodePlan, string> = { free: "Free", starter: "Starter", plus: "Plus", pro: "Pro", max: "Max" };

interface ModelPickerProps {
  selectedModelId: string;
  onSelectModel: (model: AnyModelOption) => void;
  models?: AnyModelOption[];
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Opens Settings, Agents (the rail's +). */
  onOpenSettings?: () => void;
  /** Where typing goes on after the picker closes. */
  onClosed?: () => void;
  /** Coding models: plan locks, usage and Fast mode. Left out, this is Chat. */
  kodePlan?: KodePlan;
  /** Adds the strip with reasoning, Ultra and context. */
  tuning?: ModelTuning;
  side?: "top" | "bottom";
  align?: "start" | "end";
}

function readFavorites(): string[] {
  try {
    const stored = JSON.parse(deviceStore.getItem(FAVORITES_KEY) ?? "[]") as unknown;
    return Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : [];
  } catch {
    return [];
  }
}

export function ModelPickerPopover({ selectedModelId, onSelectModel, models = KODE_MODELS, open: controlledOpen, onOpenChange, onOpenSettings, onClosed, kodePlan, tuning, side = "top", align = "start" }: ModelPickerProps) {
  const { kodeFastMode } = useAppSettings();
  const [ownOpen, setOwnOpen] = useState(false);
  const open = controlledOpen ?? ownOpen;
  const setOpen = onOpenChange ?? setOwnOpen;

  const selected = models.find((model) => model.id === selectedModelId);
  const name = shortName(selected?.name ?? cliModelDisplayName(selectedModelId) ?? (selectedModelId || "Choose a model"));
  const { effort } = useTunedEffort(selectedModelId, selected?.name, tuning);
  const level = !tuning ? null : tuning.ultra ? "Ultra" : effort ? (effort === "off" ? "No thinking" : EFFORT_LABEL[effort]) : null;
  const fast = !!tuning && kodeFastMode && !!selected && "fast" in selected && !!selected.fast;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={`Model: ${[name, level].filter(Boolean).join(", ")}`}
          className="flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground transition-colors select-none row-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground"
        >
          <ModelSelectorLogo provider={selected?.provider} className="size-3.5" />
          <span className="max-w-44 truncate text-foreground @max-[34rem]/composer:max-w-24 @max-[18rem]/composer:hidden">{name}</span>
          {level ? <span className="@max-[30rem]/composer:hidden">{level}</span> : null}
          {fast ? <Zap size={11} fill="currentColor" strokeWidth={0} aria-label="Fast" /> : null}
          <ChevronDown size={11} className="@max-[26rem]/composer:hidden" />
        </button>
      </PopoverTrigger>
      <PopoverContent align={align} side={side} sideOffset={8} onCloseAutoFocus={onClosed ? (event) => (event.preventDefault(), onClosed()) : undefined} className="w-[432px] overflow-hidden p-0 select-none">
        <PickerBody
          models={models}
          selected={selected}
          selectedModelId={selectedModelId}
          kodePlan={kodePlan}
          tuning={tuning}
          onChoose={(model) => {
            onSelectModel(model);
            setOpen(false);
          }}
          onOpenSettings={
            onOpenSettings
              ? () => {
                  setOpen(false);
                  onOpenSettings();
                }
              : undefined
          }
        />
      </PopoverContent>
    </Popover>
  );
}

/** Mounted while open, so it always starts at the chosen model. */
function PickerBody({
  models,
  selected,
  selectedModelId,
  kodePlan,
  tuning,
  onChoose,
  onOpenSettings,
}: {
  models: AnyModelOption[];
  selected: AnyModelOption | undefined;
  selectedModelId: string;
  kodePlan?: KodePlan;
  tuning?: ModelTuning;
  onChoose: (model: AnyModelOption) => void;
  onOpenSettings?: () => void;
}) {
  const store = useCliStore();
  const byok = useByokProviders();
  const sections = useMemo(() => pickerSections(models, kodePlan ? "kode" : "chat"), [models, kodePlan]);
  const [view, setView] = useState(() => {
    const home = sections.find((section) => section.models.some((model) => model.id === selectedModelId));
    return kodePlan ? (home?.key ?? KODE_SECTION) : ALL;
  });
  const [query, setQuery] = useState("");
  const [favorites, setFavorites] = useState(readFavorites);
  const section = sections.find((item) => item.key === view);
  const [showOlder, setShowOlder] = useState(() => !!selected && "older" in selected && !!selected.older);

  const issueOf = (model: AnyModelOption): string | null => {
    const cli = parseCliModelId(model.id);
    const instance = cli ? getProvider(cli.instanceId) : undefined;
    return cli && instance ? cliVersionIssue(cli.model, instance, store.statuses) : null;
  };
  const groups: PickerGroup[] = query.trim()
    ? searchSections(sections, query)
    : view === STARRED
      ? sections.map((item) => ({ label: item.label, logo: item.logo, models: item.models.filter((model) => favorites.includes(model.id)) })).filter((group) => group.models.length > 0)
      : view === ALL || !section
        ? sections.map((item) => ({ label: item.label, models: item.models }))
        : sectionGroups(section, { showOlder, needsUpdate: (model) => issueOf(model) !== null });
  const listed = groups.flatMap((group) => group.models);
  /** What ⌘1 to ⌘9 choose: the first ones that can run. */
  const numbered = listed.filter((model) => issueOf(model) === null).slice(0, 9);
  const older = section && !query.trim() ? section.models.filter((model) => "older" in model && model.older).length : 0;

  const [active, setActive] = useState(() => Math.max(0, listed.findIndex((model) => model.id === selectedModelId)));
  const list = useRef<HTMLDivElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: also when another list shows
  useEffect(() => {
    list.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active, view]);
  const show = (key: string) => {
    setView(key);
    setQuery("");
    const next = sections.find((item) => item.key === key);
    const at = next ? sectionGroups(next, { showOlder, needsUpdate: (model) => issueOf(model) !== null }).flatMap((group) => group.models).findIndex((model) => model.id === selectedModelId) : -1;
    setActive(Math.max(0, at));
  };

  const access = (model: AnyModelOption) => (kodePlan && "tier" in model ? getKodeModelAccess(model, kodePlan) : "included");
  // A personal API key unlocks a model whatever the plan.
  const isLocked = (model: AnyModelOption) => access(model) === "locked" && !canUseByokModel(model.id, byok);
  /** What to know before picking it: what it needs, or what pays for it. */
  const noteOf = (model: AnyModelOption): { text: string; detail?: string } | null => {
    if (!kodePlan || parseCliModelId(model.id)) return null;
    if (canUseByokModel(model.id, byok)) return { text: "Your key" };
    if (isLocked(model)) return { text: PLAN_LABEL[minimumKodePlan(model as KodeModelOption)] };
    if (access(model) === "credits") return { text: "Credits", detail: "Uses credits, on top of your plan." };
    const base = getDefaultKodeModel();
    const times = "tier" in model && model.id !== base.id ? kodeUsageMultiplier(model, base) : null;
    return times === null ? null : { text: formatMultiplier(times), detail: `Each request uses about ${formatMultiplier(times)} what ${base.name} does.` };
  };

  const choose = (model: AnyModelOption | undefined) => {
    if (!model || issueOf(model)) return;
    if (isLocked(model)) void openUrl(PRICING).catch(() => window.open(PRICING, "_blank"));
    else onChoose(model);
  };
  const star = (id: string) => {
    const next = favorites.includes(id) ? favorites.filter((other) => other !== id) : [...favorites, id];
    setFavorites(next);
    deviceStore.setItem(FAVORITES_KEY, JSON.stringify(next));
  };

  return (
    <>
      {JUMPS.map((n) => (
        <JumpKey key={n} n={n} onPress={() => choose(numbered[n - 1])} />
      ))}
      <div className="flex h-10 shrink-0 items-center gap-2.5 border-b border-edge px-3.5">
        <Search size={14} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
        <input
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
          onKeyDown={(event) => {
            if (event.key === "ArrowDown") setActive((at) => Math.min(at + 1, Math.max(listed.length - 1, 0)));
            else if (event.key === "ArrowUp") setActive((at) => Math.max(at - 1, 0));
            else if (event.key === "Enter") choose(listed[active]);
            else return;
            event.preventDefault();
          }}
          aria-label="Search models"
          placeholder={kodePlan ? "Search all models and agents" : "Search models"}
          // biome-ignore lint/a11y/noAutofocus: the search field should take focus when the picker opens
          autoFocus
          className="w-full bg-transparent text-body outline-none placeholder:text-faint"
        />
      </div>

      <div className="flex h-[352px]">
        <div className="flex w-12 shrink-0 flex-col items-center border-r border-edge">
        <nav aria-label="Whose models" className="no-scrollbar flex min-h-0 w-full flex-1 flex-col items-center gap-1 overflow-y-auto py-1.5">
          <RailButton active={!query && view === STARRED} onClick={() => show(STARRED)} title="Starred">
            <Star size={15} strokeWidth={1.7} />
          </RailButton>
          {kodePlan ? null : (
            <RailButton active={!query && view === ALL} onClick={() => show(ALL)} title="All models">
              <LayoutGrid size={15} strokeWidth={1.7} />
            </RailButton>
          )}
          <span className="h-px w-6 shrink-0 bg-edge" />
          {sections.map((item) => (
            <RailButton key={item.key} active={!query && view === item.key} onClick={() => show(item.key)} title={item.label}>
              <ModelSelectorLogo provider={item.logo} className="size-[17px]" />
            </RailButton>
          ))}
        </nav>
          {kodePlan && onOpenSettings ? (
            <div className="shrink-0 py-1.5">
              <RailButton active={false} onClick={onOpenSettings} title="Add or manage agents">
                <Plus size={16} strokeWidth={1.7} />
              </RailButton>
            </div>
          ) : null}
        </div>

        <TooltipPrimitive.Provider delayDuration={450} skipDelayDuration={150}>
          <div ref={list} role="listbox" aria-label="Models" className="min-h-0 min-w-0 flex-1 overflow-y-auto p-1.5">
            {section?.instanceId && !query.trim() ? <AgentNotice key={section.key} section={section} outdated={section.models.filter((model) => issueOf(model))} onOpenSettings={onOpenSettings} /> : null}
            {listed.length === 0 ? <p className="px-2.5 py-2 text-body text-muted-foreground">{query.trim() ? "No models match." : "Star a model to keep it here."}</p> : null}
            {groups.map((group) => (
              <div key={`${group.label}:${group.models[0].id}`} className="pb-1 last:pb-0">
                {group.label ? (
                  <p className="flex items-center gap-1.5 px-2.5 pt-1.5 pb-1 text-label text-faint">
                    {group.logo ? <ModelSelectorLogo provider={group.logo} className="size-3 opacity-70" /> : null}
                    {group.label}
                  </p>
                ) : null}
                {group.models.map((model) => {
                  const index = listed.indexOf(model);
                  return (
                    <ModelRow
                      key={model.id}
                      model={model}
                      index={index}
                      jump={numbered.indexOf(model) + 1}
                      active={index === active}
                      selected={model.id === selectedModelId}
                      starred={favorites.includes(model.id)}
                      // The rail already says whose it is, except for Kode, which runs every lab's.
                      logo={section?.key === KODE_SECTION && !query.trim()}
                      issue={issueOf(model)}
                      locked={isLocked(model)}
                      note={noteOf(model)}
                      onActive={() => setActive(index)}
                      onChoose={() => choose(model)}
                      onStar={() => star(model.id)}
                    />
                  );
                })}
              </div>
            ))}
            {older ? (
              <button type="button" onClick={() => setShowOlder(!showOlder)} className="h-7 px-2.5 text-label text-muted-foreground hover:text-foreground">
                {showOlder ? "Show less" : `Show ${older} older`}
              </button>
            ) : null}
          </div>
        </TooltipPrimitive.Provider>
      </div>

      {tuning && kodePlan ? <PickerFooter modelId={selectedModelId} modelName={selected?.name} kodePlan={kodePlan} tuning={tuning} /> : null}
    </>
  );
}

const JUMPS = [1, 2, 3, 4, 5, 6, 7, 8, 9];

/** While the picker is open, ⌘1 to ⌘9 choose a model instead of a thread. */
function JumpKey({ n, onPress }: { n: number; onPress: () => void }) {
  useKeybinding(`thread.jump${n}`, () => {
    onPress();
    return true;
  });
  return null;
}

/** Above an agent's models when something stands in the way: signed out, out of date, or it didn't answer. */
function AgentNotice({ section, outdated, onOpenSettings }: { section: PickerSection; outdated: AnyModelOption[]; onOpenSettings?: () => void }) {
  const store = useCliStore();
  const { tasks, run } = useAgentTasks();
  const [copied, setCopied] = useState(false);
  const instance = section.instanceId ? getProvider(section.instanceId) : undefined;
  if (!instance) return null;

  const button = "btn-quiet flex h-6 shrink-0 items-center gap-1 rounded-md px-2 text-label disabled:opacity-60";
  const line = (text: ReactNode, action?: ReactNode, title?: string) => (
    <div title={title} className="flex min-h-8 items-center gap-2 py-1 pr-1 pl-2.5">
      <span className="line-clamp-3 min-w-0 flex-1 text-label text-muted-foreground">{text}</span>
      {action}
    </div>
  );
  const settings = (label: string) =>
    onOpenSettings ? (
      <button type="button" onClick={onOpenSettings} className={button}>
        {label}
      </button>
    ) : undefined;

  if (cliNeedsLogin(store.statuses, instance.id)) {
    const command = cliLoginCommand(instance);
    return line(`${instance.label} isn't signed in.`, settings("Sign in"), command ? `Or run "${command}" in a terminal` : undefined);
  }
  if (store.modelErrors[instance.id]) return line(store.modelErrors[instance.id], settings("Set up"));

  const step = outdated.length ? cliUpdateStep(instance, store.statuses) : null;
  if (!step) return null;
  const { command } = step;
  if (command)
    return line(
      step.title,
      <button
        type="button"
        onClick={() => {
          void navigator.clipboard.writeText(command);
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1600);
        }}
        className={button}
      >
        {copied ? <Check size={11} /> : <Copy size={11} />}
        {copied ? "Copied" : "Copy"}
      </button>,
      `Homebrew's stable Claude Code doesn't have these yet. Run this in a terminal: ${command}`,
    );
  const task = tasks[instance.id];
  const names = outdated.map((model) => shortName(model.name)).join(" and ");
  return line(
    task?.result && !task.result.ok ? task.result.text : `Update ${kindName(instance)} to use ${names}`,
    <button type="button" disabled={task?.running} onClick={() => void run(instance, { kind: "update" }, step.title)} className={button}>
      {task?.running ? <Loader2 size={11} className="animate-spin" /> : null}
      {task?.running ? "Updating" : "Update"}
    </button>,
  );
}

function ModelRow({
  model,
  index,
  jump,
  active,
  selected,
  starred,
  logo,
  issue,
  locked,
  note,
  onActive,
  onChoose,
  onStar,
}: {
  model: AnyModelOption;
  index: number;
  /** Its number key, or 0. */
  jump: number;
  active: boolean;
  selected: boolean;
  starred: boolean;
  logo: boolean;
  issue: string | null;
  locked: boolean;
  note: { text: string; detail?: string } | null;
  onActive: () => void;
  onChoose: () => void;
  onStar: () => void;
}) {
  const bindings = useBindings();
  const keys = jump ? bindings[`thread.jump${jump}`] : "";
  const accent = "accent" in model ? model.accent : null;
  const about = issue ?? model.description;
  return (
    <TooltipPrimitive.Root>
      <TooltipPrimitive.Trigger asChild>
        <div
          role="option"
          data-index={index}
          aria-selected={selected}
          aria-disabled={!!issue}
          tabIndex={-1}
          onMouseMove={onActive}
          onClick={onChoose}
          className={cn("group flex h-8 items-center gap-2.5 rounded-lg px-2.5", active && "bg-hover", issue && "text-faint", locked && "text-muted-foreground")}
        >
          {logo ? <ModelSelectorLogo provider={model.provider} className={cn("size-3.5 shrink-0", locked && "opacity-50")} /> : null}
          <span className="flex min-w-0 flex-1 items-center gap-2 text-body">
            {accent ? <span className="size-1.5 shrink-0 rounded-full" style={{ backgroundColor: accent }} /> : null}
            <span className="truncate">{shortName(model.name)}</span>
            {selected ? <Check size={13} aria-label="Selected" className="shrink-0 text-muted-foreground" /> : null}
          </span>
          <button
            type="button"
            tabIndex={-1}
            aria-label={starred ? "Remove the star" : "Star"}
            onClick={(event) => {
              event.stopPropagation();
              onStar();
            }}
            className={cn("shrink-0 text-faint hover:text-foreground", !starred && "opacity-0 group-hover:opacity-100")}
          >
            <Star size={12} strokeWidth={1.7} className={starred ? "fill-current" : undefined} />
          </button>
          {note ? (
            <span className="tnum flex shrink-0 items-center gap-1 text-label text-faint">
              {locked ? <Lock size={10} /> : null}
              {note.text}
            </span>
          ) : null}
          <kbd className="tnum min-w-6 shrink-0 text-right font-sans text-caption text-faint">{keys ? keyLabel(keys) : null}</kbd>
        </div>
      </TooltipPrimitive.Trigger>
      {about || note?.detail ? (
        <TooltipPrimitive.Portal>
          <TooltipPrimitive.Content side="right" align="center" sideOffset={12} collisionPadding={12} className="surface-overlay z-50 w-60 px-3 py-2.5 text-label leading-relaxed text-muted-foreground animate-in fade-in-0">
            {about}
            {note?.detail ? <p className="mt-1.5 text-foreground">{note.detail}</p> : null}
          </TooltipPrimitive.Content>
        </TooltipPrimitive.Portal>
      ) : null}
    </TooltipPrimitive.Root>
  );
}

function formatMultiplier(value: number): string {
  if (value < 0.95) return `${value.toFixed(1)}×`;
  return value < 10 ? `${value.toFixed(1).replace(/\.0$/, "")}×` : `${Math.round(value)}×`;
}

function RailButton({ active, onClick, title, children }: { active: boolean; onClick: () => void; title: string; children: ReactNode }) {
  return (
    <button
      type="button"
      title={title}
      data-tooltip-side="left"
      aria-label={title}
      aria-pressed={active}
      onClick={onClick}
      className={cn("grid size-8 shrink-0 place-items-center rounded-lg transition-colors", active ? "bg-selected text-foreground" : "text-muted-foreground row-hover hover:text-foreground")}
    >
      {children}
    </button>
  );
}
