// One agent: its account, models, variables and how it starts.

import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Plus } from "lucide-react";
import { useState } from "react";
import { Switch } from "@/components/ui/switch";
import type { CliConfigSetting } from "@/lib/app-settings";
import { accountKey, activeAccountId, setActiveAccount } from "@/lib/kode-accounts";
import { ACP_PRESETS, CLAUDE_LATEST_COMMAND, cliLoginCommand, type CliStatus, type CliStore, dataFolderInfo, getProvider, installUrl, kindName, loadInstanceModels, managedAgentId, type ProviderInstance, refreshCliProviders, removeProvider, terminalCommand, updateProvider } from "@/lib/kode-cli";
import { opensInTerminal, setEnabled } from "@/lib/kode-open-agent";
import { useAppSettings } from "@/lib/app-settings";
import { cn } from "@/lib/utils";
import { Card, LinkButton, PillButton, Row, Segmented, Select } from "../settings-ui";
import { AgentModels } from "./AgentModels";
import { AgentTask, type RunTask, type TaskState } from "./AgentTask";
import { AgentVariables } from "./AgentVariables";
import { AgentTile, standingOf, TextRow, TONE } from "./agent-ui";

function ConfigRow({ instance, name, label, description, placeholder }: { instance: ProviderInstance; name: keyof CliConfigSetting; label: string; description?: string; placeholder: string }) {
  return (
    <TextRow
      mono
      label={label}
      description={description}
      value={instance.config[name]}
      placeholder={placeholder}
      onCommit={(next) => {
        const latest = getProvider(instance.id) ?? instance;
        updateProvider(instance.id, { config: { ...latest.config, [name]: next } });
        // The others change what is found on this computer.
        if (name !== "launchArgs") void refreshCliProviders();
      }}
    />
  );
}

function Accounts({ instance, statuses, onOpen, onAdd }: { instance: ProviderInstance; statuses: CliStatus[] | null; onOpen: (id: string) => void; onAdd: () => void }) {
  const { kodeProviders, kodeActiveAccounts } = useAppSettings();
  const key = accountKey(instance);
  if (key === "acp:custom") return null;
  const accounts = kodeProviders.filter((other) => accountKey(other) === key);
  const active = activeAccountId(key, kodeProviders, kodeActiveAccounts ?? {});
  return (
    <Card
      title="Accounts"
      action={
        <LinkButton onClick={onAdd}>
          <Plus size={12} /> Add account
        </LinkButton>
      }
    >
      {accounts.map((account) => {
        const { text, tone } = standingOf(
          statuses?.find((status) => status.instance === account.id),
          false,
        );
        const inUse = account.id === active && account.enabled;
        return (
          <Row key={account.id} label={account.label} description={<span className={TONE[tone]}>{text}</span>}>
            {account.id === instance.id ? null : <PillButton onClick={() => onOpen(account.id)}>Open</PillButton>}
            {inUse ? (
              <span className="flex h-8 items-center gap-1.5 px-2 text-label">
                <Check size={13} /> In use
              </span>
            ) : accounts.length > 1 ? (
              <PillButton disabled={!account.enabled} onClick={() => setActiveAccount(account)}>
                Use this one
              </PillButton>
            ) : null}
          </Row>
        );
      })}
    </Card>
  );
}

export function AgentDetail({ instance, store, task, onTask, onDismissTask, onOpen, onAddAccount }: { instance: ProviderInstance; store: CliStore; task?: TaskState; onTask: RunTask; onDismissTask: () => void; onOpen: (id: string | null) => void; onAddAccount: () => void }) {
  const settings = useAppSettings();
  const [sure, setSure] = useState(false);
  const [copiedLatest, setCopiedLatest] = useState(false);
  const status = store.statuses?.find((other) => other.instance === instance.id);
  const standing = standingOf(status, store.checking);
  const installed = !!status?.installed;
  const busy = !!task?.running;
  const preset = ACP_PRESETS[instance.preset ?? "custom"];
  const managed = managedAgentId(instance);
  const login = cliLoginCommand(instance);
  const folder = instance.kind === "claude" || instance.kind === "codex" ? null : dataFolderInfo(instance);
  const name = kindName(instance);

  return (
    <>
      <div className="mb-8 flex items-center gap-3.5">
        <AgentTile instance={instance} size="lg" />
        <div className="min-w-0 flex-1">
          <h1 className="flex items-baseline gap-2.5 truncate text-[22px] leading-7 font-semibold tracking-tight">
            {instance.label}
            {status?.version ? <span className="tnum text-label font-normal tracking-normal text-faint">{status.version}</span> : null}
          </h1>
          <p className="mt-0.5 truncate text-label text-muted-foreground" title={status?.path ?? undefined}>
            <span className={TONE[standing.tone]}>{standing.text}</span>
            {instance.label === name ? null : `, ${name}`}
            {status?.path ? <span className="ml-2.5 font-mono text-faint">{status.path}</span> : null}
          </p>
        </div>
        {!installed ? (
          managed ? (
            <PillButton tone="primary" disabled={busy} onClick={() => void onTask(instance, { kind: "install", agentId: managed }, `Installing ${name}`)}>
              Install
            </PillButton>
          ) : (
            <PillButton onClick={() => void openUrl(installUrl(instance))}>How to install</PillButton>
          )
        ) : (
          <>
            {status?.stableChannel ? (
              // `brew upgrade` on the stable cask stops a week or more behind and
              // says "up to date", so offer the cask that gets every release.
              <PillButton
                title={`Homebrew's claude-code cask follows the stable channel and lags behind the latest release. Copies: ${CLAUDE_LATEST_COMMAND}`}
                onClick={() => {
                  void navigator.clipboard.writeText(CLAUDE_LATEST_COMMAND);
                  setCopiedLatest(true);
                  window.setTimeout(() => setCopiedLatest(false), 1600);
                }}
              >
                {copiedLatest ? "Copied, run it in a terminal" : "Get latest"}
              </PillButton>
            ) : status?.updateCommand ? (
              <PillButton disabled={busy} title={`Runs ${status.updateCommand}`} onClick={() => void onTask(instance, { kind: "update" }, `Updating ${instance.label}`)}>
                Update
              </PillButton>
            ) : null}
            {status?.loggedIn ? (
              <PillButton disabled={busy} onClick={() => void onTask(instance, { kind: "logout" }, `Signing out of ${instance.label}`)}>
                Sign out
              </PillButton>
            ) : (
              <PillButton
                tone={status?.loggedIn === false ? "primary" : "neutral"}
                disabled={busy}
                title={login ? `Opens your browser. You can also run ${login} in a terminal.` : "Opens your browser"}
                onClick={() => void onTask(instance, { kind: "login" }, `Signing in to ${instance.label}`)}
              >
                Sign in
              </PillButton>
            )}
            <Switch aria-label={`Use ${instance.label}`} checked={instance.enabled} onCheckedChange={(on) => setEnabled(instance, on)} className="ml-1.5" />
          </>
        )}
      </div>
      {task ? (
        <div className="mb-8">
          <AgentTask task={task} onDismiss={onDismissTask} />
        </div>
      ) : null}

      <AgentModels instance={instance} store={store} installed={installed} signedOut={status?.loggedIn === false} />
      <Accounts instance={instance} statuses={store.statuses} onOpen={onOpen} onAdd={onAddAccount} />

      <Card title="In Kontinue">
        <TextRow label="Name" description="In the model picker and the agent list." value={instance.label} placeholder={name} onCommit={(value) => updateProvider(instance.id, { label: value || name })} />
        <Row label="Color" description="A small dot on its logo, to tell accounts apart.">
          {instance.accent ? <LinkButton onClick={() => updateProvider(instance.id, { accent: null })}>Clear</LinkButton> : null}
          <label className="btn-quiet relative grid size-8 place-items-center overflow-hidden rounded-lg">
            <span className={cn("size-3.5 rounded-full", !instance.accent && "border border-dashed border-faint")} style={{ backgroundColor: instance.accent ?? undefined }} />
            <input type="color" aria-label="Color" value={instance.accent ?? "#62aeff"} onChange={(event) => updateProvider(instance.id, { accent: event.target.value })} className="absolute inset-0 opacity-0" />
          </label>
        </Row>
        {terminalCommand(instance) ? (
          <Row label="Opens as">
            <Segmented
              value={opensInTerminal(instance, settings) ? "terminal" : "chat"}
              options={[
                { value: "chat", label: "Chat" },
                { value: "terminal", label: "Terminal" },
              ]}
              onChange={(openAs) => updateProvider(instance.id, { openAs })}
            />
          </Row>
        ) : null}
      </Card>

      <AgentVariables instance={instance} />

      <Card title="How it starts">
        {instance.kind === "acp" ? (
          <>
            <ConfigRow instance={instance} name="command" label="Command" description="Starts the agent in ACP mode." placeholder={preset.command || "my-agent --acp"} />
            {preset.authMethods ? (
              <Row label="Sign-in method">
                <Select
                  value={instance.config.authMethod || (preset.authMethods[0]?.id ?? "")}
                  options={preset.authMethods.map(({ id, label, description }) => ({ value: id, label, description }))}
                  onChange={(authMethod) => {
                    const latest = getProvider(instance.id) ?? instance;
                    updateProvider(instance.id, { config: { ...latest.config, authMethod } });
                    const updated = getProvider(instance.id);
                    if (updated) void loadInstanceModels(updated);
                  }}
                />
              </Row>
            ) : null}
          </>
        ) : null}
        <ConfigRow instance={instance} name="binaryPath" label="Program" description={instance.kind === "acp" ? "Used in place of the command's first word." : "A command or full path."} placeholder="Found automatically" />
        {instance.kind === "claude" || instance.kind === "codex" ? (
          <ConfigRow instance={instance} name="homeDir" label="Config folder" description={`${instance.kind === "claude" ? "CLAUDE_CONFIG_DIR" : "CODEX_HOME"}. Another folder keeps its own sign-in.`} placeholder={instance.kind === "claude" ? "~/.claude" : "~/.codex"} />
        ) : folder ? (
          <ConfigRow instance={instance} name="homeDir" label={folder.label} description={folder.description} placeholder={folder.placeholder} />
        ) : null}
        <ConfigRow instance={instance} name="launchArgs" label="Extra arguments" description="Added every time it starts." placeholder="None" />
      </Card>

      {instance.builtIn ? null : (
        <Card>
          <Row label={`Remove ${instance.label}`} description="Also removes its saved secrets. The agent itself stays on this computer.">
            {sure ? <PillButton onClick={() => setSure(false)}>Cancel</PillButton> : null}
            <PillButton
              tone="danger"
              onClick={() => {
                if (!sure) return setSure(true);
                removeProvider(instance.id);
                onOpen(null);
              }}
            >
              {sure ? "Remove it" : "Remove"}
            </PillButton>
          </Row>
        </Card>
      )}
    </>
  );
}
