// Settings, Agents: how agents open, what new threads start with, every agent
// on this computer, and your own API keys. An agent's own page opens in place.

import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronRight, Loader2, MessageSquare, MoreHorizontal, Plus, RefreshCw, SquareTerminal } from "lucide-react";
import { useState } from "react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { accountKey } from "@/lib/kode-accounts";
import { cliPickerModels, getProvider, installUrl, kindName, managedAgentId, parseCliModelId, type ProviderInstance, refreshCliProviders, terminalCommand, updateProvider, useCliStore } from "@/lib/kode-cli";
import { useAgentUpdates } from "@/lib/kode-agent-updates";
import { opensInTerminal, setEnabled, useOpenAgent } from "@/lib/kode-open-agent";
import { cn } from "@/lib/utils";
import { NewThreadsCard } from "../GeneralSection";
import { Card, LinkButton, PillButton, Row, Segmented, Select } from "../settings-ui";
import { AddAgentDialog } from "./AddAgentDialog";
import { AgentDetail } from "./AgentDetail";
import { AgentTask, useAgentTasks } from "./AgentTask";
import { ApiKeys } from "./ApiKeys";
import { AgentTile, standingOf, TONE } from "./agent-ui";
import { OpenAgentsAs } from "./OpenAgentsAs";

const CHECK_EVERY = [
  { value: "0", label: "Never" },
  { value: "60", label: "Every minute" },
  { value: "300", label: "Every 5 minutes" },
  { value: "900", label: "Every 15 minutes" },
  { value: "3600", label: "Every hour" },
];

const iconButton = "grid size-7 shrink-0 place-items-center rounded-lg text-muted-foreground transition-colors row-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground";

export function AgentsPage({ openId, onOpen, onClose }: { openId: string | null; onOpen: (id: string | null) => void; onClose: () => void }) {
  const settings = useAppSettings();
  const store = useCliStore();
  const { tasks, run, dismiss } = useAgentTasks();
  const agent = useOpenAgent();
  const newer = useAgentUpdates();
  const [adding, setAdding] = useState<{ like: ProviderInstance | null } | null>(null);

  const providers = settings.kodeProviders;
  const statusOf = (id: string) => store.statuses?.find((status) => status.instance === id);
  const installed = providers.filter((instance) => statusOf(instance.id)?.installed);
  const missing = providers.filter((instance) => !statusOf(instance.id)?.installed);
  const updatable = installed.filter((instance) => newer(instance, statusOf(instance.id)));
  const running = Object.values(tasks).some((task) => task.running);
  const open = providers.find((instance) => instance.id === openId);

  const updateAll = async () => {
    // Accounts of one agent share its program, so each program updates once.
    const done = new Set<string>();
    for (const instance of updatable) {
      const path = statusOf(instance.id)?.path;
      if (!path || done.has(path)) continue;
      done.add(path);
      await run(instance, { kind: "update" }, `Updating ${instance.label}`);
    }
  };
  const makeDefault = (instance: ProviderInstance) => {
    const model = cliPickerModels(settings, store).find((option) => parseCliModelId(option.id)?.instanceId === instance.id);
    if (model) updateSettings({ defaultKodeModel: model.id });
  };
  const start = (instance: ProviderInstance, as: "chat" | "terminal") => {
    onClose();
    agent.open(instance, as);
  };
  const interval = String(settings.kodeCliHealthInterval ?? 300);

  const dialog = adding ? (
    <AddAgentDialog
      like={adding.like}
      onClose={() => setAdding(null)}
      onAdded={(id, installAgentId) => {
        onOpen(id);
        const added = getProvider(id);
        if (installAgentId && added) void run(added, { kind: "install", agentId: installAgentId }, `Installing ${kindName(added)}`);
      }}
    />
  ) : null;

  if (open)
    return (
      <>
        <AgentDetail key={open.id} instance={open} store={store} task={tasks[open.id]} onTask={run} onDismissTask={() => dismiss(open.id)} onOpen={onOpen} onAddAccount={() => setAdding({ like: open })} />
        {dialog}
      </>
    );

  return (
    <>
      <OpenAgentsAs />
      <NewThreadsCard />

      <Card
        title={
          <>
            Installed <span className="tnum ml-1 text-label font-normal text-faint">{store.statuses ? installed.length : ""}</span>
          </>
        }
        action={
          <div className="flex items-center gap-4">
            {updatable.length > 1 ? (
              <LinkButton disabled={running} onClick={() => void updateAll()}>
                Update all
              </LinkButton>
            ) : null}
            <LinkButton onClick={() => void refreshCliProviders()}>
              <RefreshCw size={12} className={cn(store.checking && "animate-spin")} /> {store.checking ? "Checking" : "Refresh"}
            </LinkButton>
            <LinkButton onClick={() => setAdding({ like: null })}>
              <Plus size={13} /> Add agent
            </LinkButton>
          </div>
        }
      >
        {!store.statuses ? (
          <p className="flex items-center gap-2 px-5 py-3.5 text-body text-muted-foreground">
            <Loader2 size={13} className="animate-spin" /> Looking for agents on this computer
          </p>
        ) : installed.length === 0 ? (
          <p className="px-5 py-3.5 text-body text-muted-foreground">None of your agents is installed on this computer yet.</p>
        ) : null}
        {installed.map((instance) => {
          const status = statusOf(instance.id);
          const { text, tone } = standingOf(status, store.checking);
          const command = terminalCommand(instance);
          const task = tasks[instance.id];
          const isDefault = parseCliModelId(settings.defaultKodeModel)?.instanceId === instance.id;
          return (
            <div key={instance.id} className="group/row">
              <div className="flex items-center gap-3 py-2.5 pr-3 pl-5">
                <button type="button" onClick={() => onOpen(instance.id)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
                  <AgentTile instance={instance} />
                  <span className="min-w-0 flex-1">
                    <span className="flex items-baseline gap-2 text-body font-medium">
                      <span className="truncate">{instance.label}</span>
                      {isDefault ? <span className="text-label font-normal text-faint">Default</span> : null}
                    </span>
                    <span className="mt-0.5 flex min-w-0 items-baseline gap-2 text-label">
                      <span className="truncate font-mono text-muted-foreground">{command ?? instance.config.command}</span>
                      {tone === "ok" ? null : <span className={cn("shrink-0", TONE[tone])}>{text}</span>}
                    </span>
                  </span>
                </button>
                {newer(instance, status) ? (
                  <PillButton disabled={task?.running} title={`${status?.version} to ${newer(instance, status)}`} onClick={() => void run(instance, { kind: "update" }, `Updating ${instance.label}`)}>
                    Update
                  </PillButton>
                ) : null}
                {status?.loggedIn === false ? (
                  <PillButton disabled={task?.running} onClick={() => void run(instance, { kind: "login" }, `Signing in to ${instance.label}`)}>
                    Sign in
                  </PillButton>
                ) : null}
                {command ? (
                  <Segmented
                    value={opensInTerminal(instance, settings) ? "terminal" : "chat"}
                    options={[
                      { value: "chat", label: "Chat" },
                      { value: "terminal", label: "Terminal" },
                    ]}
                    onChange={(openAs) => updateProvider(instance.id, { openAs })}
                  />
                ) : null}
                <Switch aria-label={`Use ${instance.label}`} checked={instance.enabled} onCheckedChange={(on) => setEnabled(instance, on)} className="mx-1.5" />
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <button type="button" aria-label={`${instance.label} options`} className={iconButton}>
                      <MoreHorizontal size={15} />
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" className="w-52">
                    <DropdownMenuItem disabled={!instance.enabled} onSelect={() => start(instance, "chat")}>
                      <MessageSquare size={14} /> New chat
                    </DropdownMenuItem>
                    {command ? (
                      <DropdownMenuItem onSelect={() => start(instance, "terminal")}>
                        <SquareTerminal size={14} /> Open in a terminal
                      </DropdownMenuItem>
                    ) : null}
                    <DropdownMenuSeparator />
                    <DropdownMenuItem disabled={!instance.enabled || isDefault} onSelect={() => makeDefault(instance)}>
                      Make default
                    </DropdownMenuItem>
                    {accountKey(instance) === "acp:custom" ? null : <DropdownMenuItem onSelect={() => setAdding({ like: instance })}>Add another account</DropdownMenuItem>}
                    {status?.updateCommand ? <DropdownMenuItem onSelect={() => void run(instance, { kind: "update" }, `Updating ${instance.label}`)}>Update</DropdownMenuItem> : null}
                    {status?.loggedIn ? <DropdownMenuItem onSelect={() => void run(instance, { kind: "logout" }, `Signing out of ${instance.label}`)}>Sign out</DropdownMenuItem> : null}
                    {instance.openAs ? <DropdownMenuItem onSelect={() => updateProvider(instance.id, { openAs: undefined })}>Open the way the others do</DropdownMenuItem> : null}
                  </DropdownMenuContent>
                </DropdownMenu>
                <button type="button" aria-label={`Open ${instance.label}`} onClick={() => onOpen(instance.id)} className={cn(iconButton, "-ml-2")}>
                  <ChevronRight size={15} />
                </button>
              </div>
              {task ? (
                <div className="px-5 pb-3.5">
                  <AgentTask task={task} onDismiss={() => dismiss(instance.id)} />
                </div>
              ) : null}
            </div>
          );
        })}
      </Card>

      {store.statuses && missing.length ? (
        <Card title="Not installed">
          {missing.map((instance) => {
            const managed = managedAgentId(instance);
            const task = tasks[instance.id];
            return (
              <div key={instance.id}>
                <div className="flex items-center gap-3 py-2.5 pr-3 pl-5">
                  <button type="button" onClick={() => onOpen(instance.id)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
                    <AgentTile instance={instance} />
                    <span className="min-w-0 flex-1 truncate text-body font-medium">{instance.label}</span>
                  </button>
                  {managed ? (
                    <PillButton disabled={task?.running} onClick={() => void run(instance, { kind: "install", agentId: managed }, `Installing ${kindName(instance)}`)}>
                      Install
                    </PillButton>
                  ) : (
                    <PillButton onClick={() => void openUrl(installUrl(instance))}>How to install</PillButton>
                  )}
                  <button type="button" aria-label={`Open ${instance.label}`} onClick={() => onOpen(instance.id)} className={iconButton}>
                    <ChevronRight size={15} />
                  </button>
                </div>
                {task ? (
                  <div className="px-5 pb-3.5">
                    <AgentTask task={task} onDismiss={() => dismiss(instance.id)} />
                  </div>
                ) : null}
              </div>
            );
          })}
        </Card>
      ) : null}

      <ApiKeys />

      <Card>
        <Row label="Check agents" description="Look for new versions, sign-ins and models while the app is open.">
          <Select
            value={interval}
            options={CHECK_EVERY.some((option) => option.value === interval) ? CHECK_EVERY : [...CHECK_EVERY, { value: interval, label: `Every ${interval} seconds` }]}
            onChange={(value) => {
              updateSettings({ kodeCliHealthInterval: Number(value) });
              void refreshCliProviders();
            }}
          />
        </Row>
      </Card>
      {dialog}
    </>
  );
}
