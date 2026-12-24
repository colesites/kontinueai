// The strip along the bottom of the window. Left: how much of each plan is
// used. Right: running agents, keep awake, activity, ports and updates.

import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useQuery } from "convex/react";
import { Activity, Check, Coffee, Download, ExternalLink, Loader2, Plug, Plus, RefreshCw, Square } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { ThreadMark } from "@/components/kode/AgentMark";
import { type DetectedServer, shortCommand } from "@/components/panel/BackgroundTasks";
import { formatBytes } from "@/components/settings/settings-ui";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useAgentTasks } from "@/components/settings/agents/AgentTask";
import { formatReset, PLAN_LABEL, UsageBar, usagePercent } from "@/components/usage/KodeUsageCard";
import { SpentRows } from "@/components/usage/SpentRows";
import { spentFrom, useAgentLedger } from "@/lib/agent-ledger";
import { readAgentUsage, type SavedUsage, type UsageAccount, type UsageLimit, usageAccount, usageDashboard, useSavedUsage } from "@/lib/agent-plan-usage";
import { spentShort } from "@/lib/agent-spent";
import { type ProviderInstance, updateSettings, useAppSettings } from "@/lib/app-settings";
import { api } from "@/lib/convex-api";
import { formatElapsed, runStartedAt, useActivity, useClock, useQueue } from "@/lib/kode-attention";
import { cliNeedsLogin, kindName, providerLogo, useCliStore } from "@/lib/kode-cli";
import { openPanel } from "@/lib/kode-panel";
import { type KodeChat, useKodeWorkspace } from "@/lib/kode-workspace";
import { checkForUpdates, useUpdater } from "@/lib/updater";
import { cn } from "@/lib/utils";
import { isWindows, thisComputer } from "@/lib/platform";

const item =
  "tnum flex h-5 shrink-0 items-center gap-1 rounded-md px-1.5 text-caption text-muted-foreground transition-colors row-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground";
const USAGE_EVERY_MS = 5 * 60_000;
const SERVERS_EVERY_MS = 12_000;
const ACTIVITY_EVERY_MS = 2_000;

const tone = (percent: number) => (percent >= 90 ? "text-danger" : percent >= 75 ? "text-caution" : undefined);
const live = (limit: UsageLimit, now: number) => (limit.resetsAt && limit.resetsAt < now ? 0 : Math.max(0, Math.min(100, Math.round(limit.percent))));

/** The limit closest to running out; a window that has since reset counts as empty. */
const tightest = (limits: UsageLimit[], now: number) => Math.max(0, ...limits.map((limit) => live(limit, now)));

function LimitRows({ limits }: { limits: UsageLimit[] }) {
  const now = Date.now();
  return limits.map((limit) => {
    const percent = live(limit, now);
    return (
      <div key={limit.label} className="space-y-1.5">
        <div className="flex justify-between gap-3 text-label">
          <span>{limit.label}</span>
          <span className="tnum truncate text-muted-foreground">
            {limit.resetsAt && limit.resetsAt > now ? `${formatReset(limit.resetsAt)}, ` : ""}
            {percent}%
          </span>
        </div>
        <UsageBar pct={percent} />
      </div>
    );
  });
}

/** One plan in the bar: its logo and how much is used, with every limit in a popover. */
function PlanItem({
  logo,
  name,
  plan,
  limits,
  value,
  action,
  empty = "–",
  loading,
  onOpen,
  children,
}: {
  logo: string;
  name: string;
  plan?: string | null;
  limits: UsageLimit[] | null;
  /** Used lately, for an agent without limits ("$0.56"). */
  value?: string | null;
  /** Something to do before there is a number ("Sign in"). */
  action?: string;
  /** In place of the number when there is none. */
  empty?: string;
  loading?: boolean;
  onOpen?: () => void;
  children?: ReactNode;
}) {
  const { openSettings } = useKodeWorkspace();
  const [open, setOpen] = useState(false);
  const percent = limits?.length ? tightest(limits, Date.now()) : null;
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) onOpen?.();
      }}
    >
      <PopoverTrigger asChild>
        <button type="button" title={action ? `${name}: ${action.toLowerCase()}` : percent !== null ? `${name}: ${percent}% used` : value ? `${name}: ${value} in the last 7 days` : name} aria-label={`${name} usage`} className={item}>
          <ModelSelectorLogo provider={logo} className="size-3" />
          {action ? (
            <span className="text-caution">{action}</span>
          ) : percent === null ? (
            <span className={value ? undefined : "text-faint"}>{value ?? empty}</span>
          ) : (
            <span className={tone(percent)}>{percent}%</span>
          )}
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="start" sideOffset={8} className="w-72 p-0">
        <div className="space-y-3 p-3.5">
          <p className="flex items-center gap-2 text-body font-medium">
            <ModelSelectorLogo provider={logo} className="size-3.5" />
            {name}
            {plan ? <span className="text-label font-normal text-muted-foreground capitalize">{plan}</span> : null}
          </p>
          {limits?.length ? (
            <LimitRows limits={limits} />
          ) : children ? null : (
            <p className="flex items-center gap-2 text-label text-muted-foreground">
              {loading ? <Loader2 size={12} className="animate-spin" /> : null}
              {loading ? "Checking" : "No usage reported yet."}
            </p>
          )}
          {children}
        </div>
        <div className="flex justify-end border-t border-edge p-1.5">
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              openSettings(action ? "providers" : "usage");
            }}
            className={item}
          >
            {action ? "All agents" : "All usage"}
          </button>
        </div>
      </PopoverContent>
    </Popover>
  );
}

/** Kontinue's own plan, from the account. */
function KontinuePlan() {
  const usage = useQuery(api.kodeUsage.getUsage, {});
  if (!usage) return null;
  return (
    <PlanItem
      logo="kontinue"
      name="Kontinue"
      plan={PLAN_LABEL[usage.plan]}
      limits={[
        { label: "5-hour limit", percent: usagePercent(usage.session.used, usage.session.limit), resetsAt: usage.session.resetAt },
        { label: "Weekly, all models", percent: usagePercent(usage.weekly.used, usage.weekly.limit), resetsAt: usage.weekly.resetAt },
      ]}
    />
  );
}

function CursorAsk({ onAllow }: { onAllow: () => void }) {
  return (
    <div className="space-y-2.5">
      <p className="text-label text-muted-foreground">
        Cursor keeps usage on cursor.com. Kontinue can ask for it with the sign-in the Cursor app saved on {thisComputer}. It is sent only to cursor.com.
      </p>
      <button type="button" onClick={onAllow} className="btn-primary h-7 rounded-lg px-3 text-label font-medium">
        Show Cursor usage
      </button>
    </div>
  );
}

function SignIn({ provider, task, onRun }: { provider: ProviderInstance; task: ReturnType<typeof useAgentTasks>["tasks"][string] | undefined; onRun: () => void }) {
  return (
    <div className="space-y-2.5">
      <p className="text-label text-muted-foreground">
        {task?.running ? "Finish signing in in your browser." : task?.result && !task.result.ok ? `That didn't work: ${task.result.text}` : `${kindName(provider)} says this account is signed out, so it can't run or show its limits.`}
      </p>
      <button type="button" disabled={task?.running} onClick={onRun} className="btn-primary flex h-7 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-60">
        {task?.running ? <Loader2 size={12} className="animate-spin" /> : null}
        {task?.running ? "Signing in" : "Sign in"}
      </button>
    </div>
  );
}

/** Which plans and agents the bar shows. */
function ChooseUsage({ providers }: { providers: ProviderInstance[] }) {
  const { usageHidden } = useAppSettings();
  const { openSettings } = useKodeWorkspace();
  const [open, setOpen] = useState(false);
  const rows = [{ id: "kontinue", label: "Kontinue", logo: "kontinue" }, ...providers.map((provider) => ({ id: provider.id, label: provider.label, logo: providerLogo(provider) }))];
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" title="Choose what shows here" aria-label="Choose what shows here" className={cn(item, "px-1 text-faint")}>
          <Plus size={12} />
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="start" sideOffset={8} className="w-60 p-1.5">
        {rows.map((row) => {
          const shown = !usageHidden.includes(row.id);
          return (
            <button
              key={row.id}
              type="button"
              role="menuitemcheckbox"
              aria-checked={shown}
              onClick={() => updateSettings({ usageHidden: shown ? [...usageHidden, row.id] : usageHidden.filter((id) => id !== row.id) })}
              className={cn("flex h-7 w-full items-center gap-2 rounded-lg px-2 text-left text-body row-hover", !shown && "text-muted-foreground")}
            >
              <ModelSelectorLogo provider={row.logo} className="size-3.5" />
              <span className="min-w-0 flex-1 truncate">{row.label}</span>
              {shown ? <Check size={13} /> : null}
            </button>
          );
        })}
        <div className="-mx-1.5 my-1.5 border-t border-edge" />
        <button
          type="button"
          onClick={() => {
            setOpen(false);
            openSettings("providers");
          }}
          className="flex h-7 w-full items-center gap-2 rounded-lg px-2 text-left text-body text-muted-foreground row-hover hover:text-foreground"
        >
          <Plus size={13} /> Add an agent
        </button>
      </PopoverContent>
    </Popover>
  );
}

function PlanUsage() {
  const { kodeProviders, cursorUsage, usageHidden } = useAppSettings();
  const { statuses } = useCliStore();
  const { tasks, run } = useAgentTasks();
  const saved = useSavedUsage();
  const ledger = useAgentLedger();
  const seenOnce = useRef(false);
  const [loading, setLoading] = useState(false);
  const enabled = kodeProviders.filter((provider) => provider.enabled);
  const providers = enabled.filter((provider) => !usageHidden.includes(provider.id));
  const accounts = providers
    .filter((provider) => !cliNeedsLogin(statuses, provider.id))
    .map(usageAccount)
    .filter((account): account is UsageAccount => account !== null);
  // Checking can make macOS ask for the keychain once, so the first check is
  // yours (a click here). After that the numbers keep themselves current.
  // OpenCode only counts its own files, so it never has to wait.
  const limited = accounts.filter((account) => account.kind !== "opencode");
  const known = saved.some((usage) => limited.some((account) => account.id === usage.id));
  const free = known ? accounts : accounts.filter((account) => account.kind === "opencode");
  const key = JSON.stringify([accounts, free.length, cursorUsage]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: accounts are compared by value (key)
  const refresh = useCallback(
    async (which: "all" | "free" = "all") => {
      const asked = which === "all" ? accounts : free;
      if (asked.length === 0) return;
      setLoading(true);
      // One by one: a keychain question for one agent must not hold up the
      // others. What can't be read keeps its last known numbers.
      await Promise.allSettled(asked.map((account) => readAgentUsage([account])));
      setLoading(false);
    },
    [key],
  );

  useEffect(() => {
    const check = () => {
      if (document.visibilityState !== "visible") return;
      seenOnce.current = true;
      void refresh("free");
    };
    check();
    const timer = window.setInterval(check, USAGE_EVERY_MS);
    // Started or left behind another window: catch up when it's looked at.
    let last = Date.now();
    const onShow = () => {
      if (document.visibilityState !== "visible" || (seenOnce.current && Date.now() - last < USAGE_EVERY_MS)) return;
      last = Date.now();
      check();
    };
    document.addEventListener("visibilitychange", onShow);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, [refresh]);

  const usageOf = (provider: ProviderInstance): SavedUsage | undefined => saved.find((usage) => usage.id === provider.id);
  return (
    <>
      <span className="pr-1 pl-1.5 text-caption text-faint">Used</span>
      {usageHidden.includes("kontinue") ? null : <KontinuePlan />}
      {providers.map((provider) => {
        const usage = usageOf(provider);
        const common = { logo: providerLogo(provider), name: provider.label, plan: usage?.plan, loading };
        if (cliNeedsLogin(statuses, provider.id)) {
          return (
            <PlanItem key={provider.id} {...common} limits={null} action="Sign in">
              <SignIn provider={provider} task={tasks[provider.id]} onRun={() => void run(provider, { kind: "login" }, `Signing in to ${provider.label}`)} />
            </PlanItem>
          );
        }
        if (provider.kind === "acp") {
          const own = usage?.spent?.length ? usage.spent : null;
          const spent = own ?? spentFrom(ledger, provider.id, Date.now());
          return (
            <PlanItem key={provider.id} {...common} limits={null} value={spentShort(spent)} onOpen={() => void refresh("free")}>
              <SpentRows spent={spent} name={provider.label} counted={own ? "agent" : "kontinue"} site={usageDashboard(provider)} />
            </PlanItem>
          );
        }
        const asksFirst = provider.kind === "cursor" && !cursorUsage;
        return (
          <PlanItem key={provider.id} {...common} limits={asksFirst ? null : (usage?.limits ?? null)} empty={asksFirst ? "Turn on" : known ? "–" : ""} onOpen={() => void refresh()}>
            {asksFirst ? <CursorAsk onAllow={() => updateSettings({ cursorUsage: true })} /> : null}
          </PlanItem>
        );
      })}
      {limited.length ? (
        <button type="button" title="Refresh usage" aria-label="Refresh usage" disabled={loading} onClick={() => void refresh()} className={cn(item, known ? "px-1 text-faint" : undefined)}>
          <RefreshCw size={11} className={loading ? "animate-spin" : undefined} />
          {known ? null : loading ? "Checking" : "Show usage"}
        </button>
      ) : null}
      <ChooseUsage providers={enabled} />
    </>
  );
}

function RunningRow({ chat, needs, onOpen }: { chat: KodeChat; needs: boolean; onOpen: () => void }) {
  const activity = useActivity(chat.id);
  const now = useClock();
  const started = runStartedAt(chat.id);
  return (
    <button type="button" onClick={onOpen} className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left row-hover">
      <ThreadMark chatId={chat.id} attention={needs ? "needs" : "working"} />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-body">{chat.title}</span>
        <span className="block truncate text-label text-muted-foreground">{needs ? "Waiting for your answer" : activity}</span>
      </span>
      {started ? <span className="tnum shrink-0 text-caption text-faint">{formatElapsed(now - started)}</span> : null}
    </button>
  );
}

function RunningAgents() {
  const { kodeChats, selectChat } = useKodeWorkspace();
  const [open, setOpen] = useState(false);
  const active = useQueue(kodeChats).filter((entry) => entry.attention !== "done");
  if (active.length === 0) return null;
  const needs = active.filter((entry) => entry.attention === "needs").length;
  const working = active.length - needs;
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" className={cn(item, "gap-2")}>
          {needs ? (
            <span className="flex items-center gap-1.5 text-caution">
              <span className="size-1.5 rounded-full bg-caution" />
              {needs} {needs === 1 ? "needs" : "need"} you
            </span>
          ) : null}
          {working ? (
            <span className="flex items-center gap-1.5">
              <span className="size-1.5 rounded-full bg-live" />
              {working} running
            </span>
          ) : null}
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="end" sideOffset={8} className="w-80 p-1">
        {active.map(({ chat, attention }) => (
          <RunningRow
            key={chat.id}
            chat={chat}
            needs={attention === "needs"}
            onOpen={() => {
              setOpen(false);
              selectChat(chat.id);
            }}
          />
        ))}
      </PopoverContent>
    </Popover>
  );
}

function KeepAwake() {
  const { keepAwake } = useAppSettings();
  useEffect(() => {
    void invoke("kode_keep_awake", { on: keepAwake, by: "status-bar" }).catch(() => {});
  }, [keepAwake]);
  const label = keepAwake ? `Keeping ${thisComputer} awake. Click to let it sleep.` : `Keep ${thisComputer} awake while Kontinue is open`;
  return (
    <button
      type="button"
      title={label}
      aria-label="Keep awake"
      aria-pressed={keepAwake}
      onClick={() => updateSettings({ keepAwake: !keepAwake })}
      className={cn(item, "px-1", keepAwake && "text-foreground")}
    >
      <Coffee size={13} strokeWidth={keepAwake ? 2.2 : 1.6} />
      {keepAwake ? <span className="size-1 rounded-full bg-success" /> : null}
    </button>
  );
}

type ProcessUse = { pid: number; name: string; cpu: number; memory: number; count: number };

function ActivityList() {
  const [rows, setRows] = useState<ProcessUse[] | null>(null);
  useEffect(() => {
    let stopped = false;
    const read = () =>
      void invoke<ProcessUse[]>("app_activity")
        .then((next) => !stopped && setRows(next))
        .catch(() => !stopped && setRows([]));
    read();
    const timer = window.setInterval(read, ACTIVITY_EVERY_MS);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, []);
  if (rows === null) return <p className="p-3 text-label text-muted-foreground">Reading</p>;
  const total = rows.reduce((sum, row) => ({ cpu: sum.cpu + row.cpu, memory: sum.memory + row.memory }), { cpu: 0, memory: 0 });
  const cells = "tnum grid grid-cols-[1fr_56px_72px] items-baseline gap-2 px-3";
  return (
    <>
      <div className={cn(cells, "border-b border-edge py-2.5 text-body font-medium")}>
        <span>Activity</span>
        <span className="text-right">{Math.round(total.cpu)}%</span>
        <span className="text-right">{formatBytes(total.memory)}</span>
      </div>
      <div className="max-h-72 space-y-1.5 overflow-y-auto py-2.5">
        {rows.map((row) => (
          <div key={row.pid} className={cn(cells, "text-label text-muted-foreground")}>
            <span className="truncate text-foreground">
              {row.name}
              {row.count > 1 ? <span className="text-faint"> +{row.count - 1}</span> : null}
            </span>
            <span className="text-right">{row.cpu.toFixed(row.cpu < 10 ? 1 : 0)}%</span>
            <span className="text-right">{formatBytes(row.memory)}</span>
          </div>
        ))}
      </div>
    </>
  );
}

function ActivityItem() {
  return (
    <Popover>
      <PopoverTrigger asChild>
        <button type="button" title="Processor and memory" aria-label="Activity" className={cn(item, "px-1")}>
          <Activity size={13} strokeWidth={1.6} />
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="end" sideOffset={8} className="w-80 p-0">
        <ActivityList />
      </PopoverContent>
    </Popover>
  );
}

function Ports() {
  const { folders } = useKodeWorkspace();
  const [servers, setServers] = useState<DetectedServer[]>([]);
  const roots = useMemo(() => folders.map((folder) => folder.path).filter(Boolean), [folders]);
  const refresh = useCallback(async () => {
    const next = roots.length ? await invoke<DetectedServer[]>("kode_detect_all_servers", { roots }).catch(() => []) : [];
    setServers((current) => (JSON.stringify(current) === JSON.stringify(next) ? current : next));
  }, [roots]);
  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, SERVERS_EVERY_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);
  return (
    <Popover onOpenChange={(open) => open && void refresh()}>
      <PopoverTrigger asChild>
        <button type="button" title="Servers in your projects" aria-label="Ports" className={item}>
          <Plug size={12} strokeWidth={1.7} />
          {servers.length}
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="end" sideOffset={8} className="w-80 p-1">
        {servers.length === 0 ? <p className="px-2 py-2 text-label text-muted-foreground">No servers are running in your projects.</p> : null}
        {servers.map((server) => (
          <div key={`${server.pid}-${server.port}`} className="group/port flex items-center gap-2 rounded-lg py-1.5 pr-1 pl-2 row-hover">
            <button type="button" onClick={() => openPanel("browser", `http://localhost:${server.port}`)} className="min-w-0 flex-1 text-left">
              <span className="tnum block text-body">localhost:{server.port}</span>
              <span className="block truncate text-label text-muted-foreground">
                {folders.find((folder) => folder.path === server.root)?.name ?? "Project"}, {shortCommand(server.command)}
              </span>
            </button>
            <button
              type="button"
              title="Open in your browser"
              aria-label={`Open localhost:${server.port} in your browser`}
              onClick={() => void openUrl(`http://localhost:${server.port}`)}
              className="grid size-6 place-items-center rounded-md text-faint row-hover hover:text-foreground"
            >
              <ExternalLink size={13} strokeWidth={1.6} />
            </button>
            <button
              type="button"
              title="Stop this server"
              aria-label={`Stop localhost:${server.port}`}
              onClick={() => void invoke("kode_stop_detected_server", { root: server.root, pid: server.pid }).then(refresh, refresh)}
              className="grid size-6 place-items-center rounded-md text-faint row-hover hover:text-danger"
            >
              <Square size={11} strokeWidth={2} fill="currentColor" />
            </button>
          </div>
        ))}
      </PopoverContent>
    </Popover>
  );
}

function Updates() {
  const { state } = useUpdater();
  if (state.status !== "available" && state.status !== "downloading" && state.status !== "ready") return null;
  const label = state.status === "ready" ? "Restart to update" : state.status === "downloading" ? "Downloading" : `Update to ${state.version}`;
  return (
    <button type="button" onClick={() => void checkForUpdates({ interactive: true })} className={cn(item, "bg-selected text-foreground")}>
      <Download size={12} strokeWidth={1.7} />
      {label}
    </button>
  );
}

export function StatusBar() {
  return (
    <footer aria-label="Status" className="relative z-30 flex h-[26px] shrink-0 items-center gap-0.5 bg-chrome px-1.5">
      <PlanUsage />
      <div className="min-w-2 flex-1" />
      <RunningAgents />
      <KeepAwake />
      {/* Windows has no quick way to ask which programs the app started. */}
      {isWindows ? null : <ActivityItem />}
      <Ports />
      <Updates />
    </footer>
  );
}
