// Getting started: a checklist of what to set up and try, and on a first run a
// few questions before it.

import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { ArrowLeft, Check, FolderPlus, Monitor, Moon, Sun } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { MODE_OPTIONS } from "@/components/kode/schedule-options";
import { ChatOrTerminal } from "@/components/settings/agents/OpenAgentsAs";
import { openExternal, PillButton, Segmented } from "@/components/settings/settings-ui";
import { useTheme } from "@/components/theme/theme-provider";
import { Dialog, DialogContent } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { getSettings, type ProviderInstance, updateSettings, useAppSettings } from "@/lib/app-settings";
import { closeGettingStarted, useGettingStartedOpen } from "@/lib/getting-started";
import { cliPickerModels, cliPlanLabel, installUrl, kindName, parseCliModelId, providerLogo, useCliStore } from "@/lib/kode-cli";
import { setEnabled } from "@/lib/kode-open-agent";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { openPanel } from "@/lib/kode-panel";
import { cn } from "@/lib/utils";
import { STEPS, type StepId, useGettingStarted } from "./steps";
import { keyText } from "@/lib/kode-keybindings";
import { isMac, thisComputer } from "@/lib/platform";

export function GettingStarted() {
  const open = useGettingStartedOpen();
  const { onboarded } = useAppSettings();
  const { folders, kodeChats, chatsLoading } = useKodeWorkspace();
  const used = folders.length > 0 || kodeChats.length > 0;
  // Someone with threads already knows their way around.
  useEffect(() => {
    if (!onboarded && !chatsLoading && used) updateSettings({ onboarded: true });
  }, [onboarded, chatsLoading, used]);
  if (!onboarded && !chatsLoading && !used) return <FirstRun />;
  return open ? <Checklist /> : null;
}

// ---------------------------------------------------------------------------
// Checklist
// ---------------------------------------------------------------------------

function StepMark({ done }: { done: boolean }) {
  return (
    <span className={cn("grid size-4 shrink-0 place-items-center rounded-full border", done ? "border-success bg-success text-pane" : "border-edge-strong")}>
      {done ? <Check size={10} strokeWidth={3} /> : null}
    </span>
  );
}

function Checklist() {
  const { isDone, done, total } = useGettingStarted();
  const { importFolder, newChat, openSettings, setActiveTab } = useKodeWorkspace();
  const [id, setId] = useState<StepId>(() => STEPS.find((step) => !isDone(step.id))?.id ?? STEPS[0].id);
  const step = STEPS.find((item) => item.id === id) ?? STEPS[0];
  const act: Record<StepId, () => void> = {
    agent: () => openSettings("providers"),
    project: () => void importFolder(),
    thread: () => newChat(),
    phone: () => openSettings("remote"),
    parallel: () => newChat(),
    setup: () => {
      setActiveTab("kode");
      openPanel("environment");
    },
    browser: () => {
      setActiveTab("kode");
      openPanel("browser");
    },
    pr: () => setActiveTab("kode"),
    automation: () => setActiveTab("automations"),
    design: () => setActiveTab("design"),
  };
  return (
    <Dialog open onOpenChange={(open) => !open && closeGettingStarted()}>
      <DialogContent size="xl" title="Getting started" description={`${done} of ${total} done`}>
        <div className="mt-3 flex min-h-[340px] border-t border-edge">
          <div className="w-64 shrink-0 border-r border-edge p-2.5">
            {(["Set up", "Try next"] as const).map((group) => (
              <div key={group} className="mb-3">
                <p className="flex h-7 items-center px-2.5 text-label text-faint">{group}</p>
                {STEPS.filter((item) => item.group === group).map((item) => (
                  <button key={item.id} type="button" aria-current={item.id === id ? "step" : undefined} onClick={() => setId(item.id)} className={cn("flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-body", item.id === id ? "bg-selected" : "text-muted-foreground row-hover hover:text-foreground")}>
                    <StepMark done={isDone(item.id)} />
                    <span className="truncate">{item.title}</span>
                  </button>
                ))}
              </div>
            ))}
          </div>
          <div className="flex min-w-0 flex-1 flex-col items-start justify-center px-10 py-8">
            <step.icon size={22} strokeWidth={1.5} className="text-muted-foreground" />
            <h3 className="mt-5 text-lead font-semibold">{step.title}</h3>
            <p className="mt-1.5 max-w-[42ch] text-body leading-relaxed text-muted-foreground">{step.text}</p>
            <div className="mt-6">
              <PillButton
                tone="primary"
                onClick={() => {
                  closeGettingStarted();
                  act[step.id]();
                }}
              >
                {step.action}
              </PillButton>
            </div>
          </div>
        </div>
        <footer className="flex items-center justify-between border-t border-edge px-5 py-3 text-label">
          <button
            type="button"
            onClick={() => {
              updateSettings({ gettingStartedHidden: true });
              closeGettingStarted();
            }}
            className="text-muted-foreground hover:text-foreground"
          >
            Hide from the sidebar
          </button>
          <span className="text-faint">Always in Settings</span>
        </footer>
      </DialogContent>
    </Dialog>
  );
}

// ---------------------------------------------------------------------------
// First run
// ---------------------------------------------------------------------------

function Choice({ selected, onClick, children, className }: { selected: boolean; onClick: () => void; children: ReactNode; className?: string }) {
  return (
    <button type="button" aria-pressed={selected} onClick={onClick} className={cn("rounded-xl border p-3.5 text-left transition-colors", selected ? "border-foreground" : "border-edge hover:border-edge-strong", className)}>
      {children}
    </button>
  );
}

/** Kode and the agents found on this computer; the chosen one starts new threads. */
function DefaultAgent() {
  const settings = useAppSettings();
  const store = useCliStore();
  const [all, setAll] = useState(false);
  const found = settings.kodeProviders.filter((provider) => store.statuses?.some((status) => status.instance === provider.id && status.installed));
  const missing = settings.kodeProviders.filter((provider) => !found.includes(provider));
  const chosen = parseCliModelId(settings.defaultKodeModel)?.instanceId ?? null;
  const choose = (provider: ProviderInstance) => {
    setEnabled(provider, true);
    const model = cliPickerModels(getSettings(), store).find((option) => parseCliModelId(option.id)?.instanceId === provider.id);
    if (model) updateSettings({ defaultKodeModel: model.id });
  };
  const card = (id: string, logo: string, name: string, note: string, pick: () => void) => (
    <Choice key={id} selected={id === (chosen ?? "kode")} onClick={pick} className="flex items-center gap-2.5 px-3 py-2.5">
      <ModelSelectorLogo provider={logo} className="size-4 shrink-0" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-body font-medium">{name}</span>
        <span className="block truncate text-caption text-muted-foreground">{note}</span>
      </span>
    </Choice>
  );
  return (
    <>
      <p className="mb-2 text-label text-muted-foreground">{store.statuses ? `On ${thisComputer}` : `Looking for agents on ${thisComputer}`}</p>
      <div className="grid max-h-[176px] grid-cols-3 gap-2 overflow-y-auto">
        {card("kode", "kontinue", "Kode", "Ours, always here", () => updateSettings({ defaultKodeModel: KODE_MODEL_ID }))}
        {found.map((provider) => {
          const status = store.statuses?.find((item) => item.instance === provider.id);
          return card(provider.id, providerLogo(provider), provider.label || kindName(provider), status?.loggedIn === false ? "Not signed in" : (cliPlanLabel(provider) ?? "Ready"), () => choose(provider));
        })}
        {all
          ? missing.map((provider) => (
              <button key={provider.id} type="button" onClick={() => openExternal(installUrl(provider))} className="flex items-center gap-2.5 rounded-xl border border-edge px-3 py-2.5 text-left opacity-70 hover:border-edge-strong hover:opacity-100">
                <ModelSelectorLogo provider={providerLogo(provider)} className="size-4 shrink-0" />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-body font-medium">{provider.label || kindName(provider)}</span>
                  <span className="block truncate text-caption text-muted-foreground">Get it</span>
                </span>
              </button>
            ))
          : null}
      </div>
      {store.statuses && missing.length > 0 && !all ? (
        <button type="button" onClick={() => setAll(true)} className="mt-2.5 text-label text-muted-foreground hover:text-foreground">
          Show {missing.length} more
        </button>
      ) : null}
      <div className="mt-6 flex items-center justify-between gap-6 border-t border-edge pt-5">
        <div>
          <p className="text-body font-medium">What it may do alone</p>
          <p className="mt-0.5 text-label text-muted-foreground">{MODE_OPTIONS.find((mode) => mode.value === settings.defaultKodeMode)?.description ?? "Chosen per thread"}</p>
        </div>
        <Segmented value={settings.defaultKodeMode} options={MODE_OPTIONS} onChange={(defaultKodeMode) => updateSettings({ defaultKodeMode })} />
      </div>
    </>
  );
}

function LookAndNotices() {
  const { theme, setTheme } = useTheme();
  const { threadNotifications } = useAppSettings();
  return (
    <>
      <div className="grid grid-cols-3 gap-3">
        {([["dark", "Dark", Moon], ["light", "Light", Sun], ["system", `Match ${thisComputer}`, Monitor]] as const).map(([value, label, Icon]) => (
          <Choice key={value} selected={theme === value} onClick={() => setTheme(value)}>
            <Icon size={18} strokeWidth={1.5} />
            <span className="mt-6 block text-body font-medium">{label}</span>
          </Choice>
        ))}
      </div>
      {/* biome-ignore lint/a11y/noLabelWithoutControl: the switch is inside */}
      <label className="mt-6 flex items-center justify-between gap-6 border-t border-edge pt-5">
        <span>
          <span className="block text-body font-medium">Tell me when a thread finishes or needs me</span>
          <span className="mt-0.5 block text-label text-muted-foreground">{isMac ? "A macOS notification" : "A notification"} while you are in another app</span>
        </span>
        <Switch checked={threadNotifications !== "off"} onCheckedChange={(on) => updateSettings({ threadNotifications: on ? "background" : "off" })} aria-label="Thread notifications" />
      </label>
    </>
  );
}

function FirstRun() {
  const [page, setPage] = useState(0);
  const { importFolder } = useKodeWorkspace();
  const finish = () => updateSettings({ onboarded: true });

  const pages: { title: string; text: string; body: ReactNode }[] = [
    { title: "How do you want to work with agents?", text: "Pick where a new agent opens. You can switch any time.", body: <ChatOrTerminal /> },
    { title: "Pick your default agent", text: "New threads start with it, on the plan you already have.", body: <DefaultAgent /> },
    { title: "Make it yours", text: "All of this is in Settings too.", body: <LookAndNotices /> },
    {
      title: "Open your first project",
      text: `Pick a folder on ${thisComputer}. You can add more from the sidebar.`,
      body: (
        <PillButton
          tone="primary"
          onClick={() => {
            finish();
            void importFolder();
          }}
        >
          <FolderPlus size={14} strokeWidth={1.7} /> Choose a folder
        </PillButton>
      ),
    },
  ];
  const now = pages[page];
  const last = page === pages.length - 1;
  const next = () => (last ? finish() : setPage(page + 1));

  return (
    <Dialog open onOpenChange={(open) => !open && finish()}>
      <DialogContent
        size="lg"
        title={now.title}
        hideHeader
        onKeyDown={(event) => {
          if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;
          event.preventDefault();
          next();
        }}
      >
        <div className="flex items-center gap-1.5 px-7 pt-7" role="progressbar" aria-valuemin={1} aria-valuemax={pages.length} aria-valuenow={page + 1} aria-label="Setup">
          {pages.map((item, index) => (
            <span key={item.title} className={cn("h-[3px] rounded-full transition-[width,background-color]", index === page ? "w-7 bg-foreground" : "w-4", index < page ? "bg-muted-foreground" : index > page ? "bg-selected" : "")} />
          ))}
          <span className="tnum ml-2 text-label text-muted-foreground">
            {page + 1} of {pages.length}
          </span>
        </div>
        <div className="min-h-[400px] px-7 pt-6 pb-6">
          <h2 className="text-2xl font-semibold tracking-tight">{now.title}</h2>
          <p className="mt-1.5 mb-6 text-body text-muted-foreground">{now.text}</p>
          {now.body}
        </div>
        <footer className="flex items-center gap-2 border-t border-edge px-5 py-3.5">
          <button type="button" onClick={finish} className="mr-auto px-2 text-label text-muted-foreground hover:text-foreground">
            {last ? "Finish without a project" : "Set up later"}
          </button>
          {page > 0 ? (
            <PillButton onClick={() => setPage(page - 1)}>
              <ArrowLeft size={13} /> Back
            </PillButton>
          ) : null}
          {last ? null : (
            <PillButton tone="primary" onClick={next}>
              Continue <span className="text-caption opacity-60">{keyText("⌘↵")}</span>
            </PillButton>
          )}
        </footer>
      </DialogContent>
    </Dialog>
  );
}
