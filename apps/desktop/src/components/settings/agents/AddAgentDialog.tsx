// Add an agent: pick one (a second account of an agent you have, a known one,
// anything in the ACP registry, or your own command), then give it a name and
// whatever it needs to start.

import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowLeft, ChevronRight, ExternalLink, Loader2, Search, SquareTerminal } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useMemo, useState } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { Dialog, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import type { ProviderVariable, RegistryRef } from "@/lib/app-settings";
import {
  ACP_PRESETS,
  type AcpPreset,
  type AcpRegistry,
  addProvider,
  dataFolderInfo,
  getProviders,
  INSTANCE_ID_PATTERN,
  kindName,
  loadAcpRegistry,
  managedAgentId,
  newInstance,
  providerLogo,
  type ProviderInstance,
  type ProviderKind,
  registryLaunch,
  saveSecret,
  suggestInstanceId,
} from "@/lib/kode-cli";
import { cn } from "@/lib/utils";
import { PillButton, Select } from "../settings-ui";

type Choice = { kind: ProviderKind; preset?: AcpPreset; registry?: RegistryRef; command?: string };

const KNOWN: Choice[] = [
  { kind: "claude" },
  { kind: "codex" },
  { kind: "cursor" },
  ...(["gemini", "antigravity", "opencode", "copilot", "qwen"] as const).map((preset) => ({ kind: "acp" as const, preset })),
];
/** Registry entries that are one of the above. */
const KNOWN_IN_REGISTRY = new Set(["gemini", "antigravity-acp", "opencode", "github-copilot-cli", "qwen-code", "cursor"]);

const sameAs = (choice: Choice) => getProviders().filter((other) => other.kind === choice.kind && other.preset === choice.preset && other.registry?.id === choice.registry?.id);
const asChoice = (like: ProviderInstance): Choice => ({ kind: like.kind, preset: like.preset, registry: like.registry, command: like.kind === "acp" ? like.config.command || undefined : undefined });

type Props = { onAdded: (id: string, installAgentId?: string) => void; onClose: () => void };

/** `like`: another account of this agent, so there is nothing to pick. */
export function AddAgentDialog({ like, ...props }: Props & { like: ProviderInstance | null }) {
  const [choice, setChoice] = useState<Choice | null>(like ? asChoice(like) : null);
  const [registry, setRegistry] = useState<AcpRegistry | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => {
    setError(null);
    loadAcpRegistry().then(setRegistry, (reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason)));
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, on opening
  useEffect(load, []);
  return (
    <Dialog open onOpenChange={(open) => !open && props.onClose()}>
      <DialogContent title={!choice ? "Add an agent" : like || sameAs(choice).length ? `Add a ${kindName(choice)} account` : `Add ${kindName(choice)}`} size="lg" className={choice ? undefined : "h-[min(620px,86vh)]"}>
        {choice ? <Details choice={choice} registry={registry} onBack={like ? undefined : () => setChoice(null)} {...props} /> : <Picker registry={registry} error={error} onRetry={load} onPick={setChoice} />}
      </DialogContent>
    </Dialog>
  );
}

function AgentRow({ logo, name, about, end, onClick }: { logo: string; name: string; about: string; end?: ReactNode; onClick?: () => void }) {
  return (
    <li className={cn("group/agent flex items-center rounded-xl pr-2", onClick ? "row-hover" : "opacity-50")}>
      <button type="button" disabled={!onClick} onClick={onClick} className="flex min-w-0 flex-1 items-center gap-3 px-2.5 py-2 text-left">
        <span className="grid size-8 shrink-0 place-items-center rounded-lg border border-edge bg-pane">{logo ? <ModelSelectorLogo provider={logo} className="size-4" /> : <SquareTerminal size={15} className="text-muted-foreground" />}</span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-body font-medium">{name}</span>
          <span className="block truncate text-label text-muted-foreground" title={about}>
            {about}
          </span>
        </span>
      </button>
      {end}
      {onClick ? <ChevronRight size={14} className="shrink-0 text-faint" /> : null}
    </li>
  );
}

function Picker({ registry, error, onRetry, onPick }: { registry: AcpRegistry | null; error: string | null; onRetry: () => void; onPick: (choice: Choice) => void }) {
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const has = (...words: string[]) => words.join(" ").toLowerCase().includes(needle);
  const known = KNOWN.map((choice) => ({ choice, name: kindName(choice), about: sameAs(choice).length ? "Another account" : choice.kind === "acp" ? ACP_PRESETS[choice.preset ?? "custom"].description : "Runs with your own plan" })).filter(({ name, about }) => has(name, about));
  const more = useMemo(() => (registry?.agents ?? []).filter((agent) => !KNOWN_IN_REGISTRY.has(agent.id)).sort((a, b) => a.name.localeCompare(b.name)), [registry]);
  const found = more.filter((agent) => has(agent.name, agent.description));
  const own = has("your own command", ACP_PRESETS.custom.description);
  return (
    <>
      <div className="mx-5 mt-3 mb-2 flex h-9 shrink-0 items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
        <Search size={14} className="shrink-0 text-muted-foreground" />
        {/* biome-ignore lint/a11y/noAutofocus: the dialog is a search */}
        <input autoFocus value={query} onChange={(event) => setQuery(event.target.value)} aria-label="Search agents" placeholder="Search agents" className="min-w-0 flex-1 bg-transparent text-body outline-none placeholder:text-faint" />
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-4">
        <ul>
          {known.map(({ choice, name, about }) => (
            <AgentRow key={`${choice.kind}-${choice.preset}`} logo={providerLogo(choice)} name={name} about={about} onClick={() => onPick(choice)} />
          ))}
          {own ? <AgentRow logo="" name="Your own command" about={ACP_PRESETS.custom.description} onClick={() => onPick({ kind: "acp", preset: "custom" })} /> : null}
        </ul>
        {error ? (
          <div className="mt-3 flex items-center gap-3 px-2.5 text-label text-muted-foreground">
            <span className="min-w-0 flex-1">Couldn't load more agents. {error}</span>
            <PillButton onClick={onRetry}>Try again</PillButton>
          </div>
        ) : !registry ? (
          <p className="flex items-center gap-2 px-2.5 py-4 text-label text-muted-foreground">
            <Loader2 size={13} className="animate-spin" /> Loading more agents
          </p>
        ) : found.length ? (
          <>
            <p className="px-2.5 pt-4 pb-1.5 text-label text-faint">More agents</p>
            <ul>
              {found.map((agent) => {
                const launch = registryLaunch(agent, registry.platform);
                const link = agent.website ?? agent.repository;
                return (
                  <AgentRow
                    key={agent.id}
                    logo={agent.icon ?? ""}
                    name={agent.name}
                    about={launch ? agent.description : "Not available for this computer"}
                    onClick={launch ? () => onPick({ kind: "acp", preset: "custom", registry: launch.ref, command: launch.command }) : undefined}
                    end={
                      link ? (
                        <button type="button" aria-label={`${agent.name} website`} title={link.replace(/^https?:\/\//, "")} onClick={() => void openUrl(link)} className="grid size-7 shrink-0 place-items-center rounded-lg text-faint opacity-0 row-hover group-hover/agent:opacity-100 hover:text-foreground focus-visible:opacity-100">
                          <ExternalLink size={13} />
                        </button>
                      ) : null
                    }
                  />
                );
              })}
            </ul>
          </>
        ) : null}
        {!known.length && !own && registry && !found.length ? <p className="px-2.5 py-3 text-body text-muted-foreground">No agents match "{query.trim()}".</p> : null}
      </div>
    </>
  );
}

function Field({ label, hint, error, children }: { label: string; hint?: string; error?: string | null; children: ReactNode }) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is the child
    <label className="block">
      <span className="mb-1.5 block text-label font-medium">{label}</span>
      {children}
      {error || hint ? <span className={cn("mt-1.5 block text-label", error ? "text-danger" : "text-muted-foreground")}>{error ?? hint}</span> : null}
    </label>
  );
}

const input = fieldClassName("h-9");
const mono = fieldClassName("h-9 font-mono text-label");

function Details({ choice, registry, onBack, onAdded, onClose }: Props & { choice: Choice; registry: AcpRegistry | null; onBack?: () => void }) {
  const isAcp = choice.kind === "acp";
  const preset = ACP_PRESETS[choice.preset ?? "custom"];
  const methods = isAcp && !choice.registry ? preset.authMethods : undefined;
  const folder = isAcp ? dataFolderInfo(choice) : null;
  // A second Claude or Codex account needs its own folder, or it would share the first one's sign-in.
  const base = choice.kind === "claude" ? "~/.claude" : choice.kind === "codex" ? "~/.codex" : null;

  const [draft, setDraft] = useState(() => {
    const count = sameAs(choice).length;
    const name = kindName(choice);
    // Agents the app downloads start with the registry's command for this computer.
    const agent = isAcp && !choice.registry && preset.registryId ? registry?.agents.find((other) => other.id === preset.registryId) : undefined;
    const launch = agent && registry ? registryLaunch(agent, registry.platform) : null;
    return {
      label: count ? `${name} ${count + 1}` : name,
      id: suggestInstanceId(choice.registry?.id.replace(/-acp$/, "") ?? (isAcp ? (choice.preset ?? "agent") : choice.kind)),
      command: isAcp ? (choice.command ?? launch?.command ?? preset.command) : "",
      homeDir: base && count ? `${base}-${count + 1}` : "",
      binaryPath: "",
      launchArgs: "",
      authMethod: methods?.[0]?.id ?? "",
      apiKey: "",
      project: "",
      location: "",
    };
  });
  const [more, setMore] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = (key: keyof typeof draft) => (event: { target: { value: string } }) => setDraft((now) => ({ ...now, [key]: event.target.value }));

  const cloud = draft.authMethod === "vertex-ai" || draft.authMethod === "agent-platform";
  const idError = !draft.id ? "Needed." : !INSTANCE_ID_PATTERN.test(draft.id) ? "Use letters, digits, - or _." : getProviders().some((other) => other.id === draft.id) ? "Another agent uses this id." : null;
  const ready = draft.label.trim() && !idError && (!isAcp || draft.command.trim());

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!ready || saving) return;
    setSaving(true);
    setError(null);
    try {
      const instance = newInstance(choice.kind, choice.preset, draft.id, draft.label.trim());
      if (choice.registry) instance.registry = choice.registry;
      instance.config = { ...instance.config, homeDir: draft.homeDir.trim(), binaryPath: draft.binaryPath.trim(), command: draft.command.trim(), launchArgs: draft.launchArgs.trim(), authMethod: draft.authMethod };
      const variables: ProviderVariable[] = [];
      if (methods) {
        if (draft.apiKey.trim()) {
          const name = cloud ? "GOOGLE_API_KEY" : "GEMINI_API_KEY";
          await saveSecret(draft.id, name, draft.apiKey.trim());
          variables.push({ name, value: "", secret: true });
        }
        if (draft.project.trim()) variables.push({ name: "GOOGLE_CLOUD_PROJECT", value: draft.project.trim(), secret: false });
        if (draft.location.trim()) variables.push({ name: "GOOGLE_CLOUD_LOCATION", value: draft.location.trim(), secret: false });
        if (cloud) variables.push({ name: "GOOGLE_GENAI_USE_VERTEXAI", value: "true", secret: false });
      }
      instance.variables = variables;
      addProvider(instance);
      onAdded(draft.id, managedAgentId(instance) ?? undefined);
      onClose();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setSaving(false);
    }
  };

  return (
    <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 pt-3 pb-5">
        <Field label="Name">
          {/* biome-ignore lint/a11y/noAutofocus: the first field of a dialog */}
          <input autoFocus value={draft.label} onChange={set("label")} className={input} />
        </Field>
        {methods ? (
          <>
            <div>
              <p className="mb-1.5 text-label font-medium">Sign-in method</p>
              <Select value={draft.authMethod} onChange={(authMethod) => setDraft((now) => ({ ...now, authMethod }))} minWidth={260} options={methods.map(({ id, label, description }) => ({ value: id, label, description }))} />
            </div>
            {draft.authMethod.startsWith("oauth") ? null : (
              <Field label="API key" hint={`${cloud ? "Only for a Vertex AI express key. " : ""}Saved in your keychain.`}>
                <input type="password" autoComplete="off" value={draft.apiKey} onChange={set("apiKey")} className={mono} />
              </Field>
            )}
            <Field label="Google Cloud project" hint="Only for Workspace accounts and Vertex AI.">
              <input value={draft.project} onChange={set("project")} placeholder="my-project-id" spellCheck={false} className={mono} />
            </Field>
            {cloud ? (
              <Field label="Region">
                <input value={draft.location} onChange={set("location")} placeholder="us-central1" spellCheck={false} className={mono} />
              </Field>
            ) : null}
          </>
        ) : null}
        {base ? (
          <Field label="Config folder" hint="Its own folder keeps this account's sign-in apart from your other one.">
            <input value={draft.homeDir} onChange={set("homeDir")} placeholder={base} spellCheck={false} className={mono} />
          </Field>
        ) : folder ? (
          <Field label={folder.label} hint={folder.description}>
            <input value={draft.homeDir} onChange={set("homeDir")} placeholder={folder.placeholder} spellCheck={false} className={mono} />
          </Field>
        ) : null}
        {isAcp && (more || !choice.registry) ? (
          <Field label="Command" hint="Starts the agent in ACP mode.">
            <input value={draft.command} onChange={set("command")} placeholder="my-agent --acp" spellCheck={false} className={mono} />
          </Field>
        ) : null}
        {more ? (
          <>
            {isAcp ? null : (
              <Field label="Program" hint="A command or full path.">
                <input value={draft.binaryPath} onChange={set("binaryPath")} placeholder="Found automatically" spellCheck={false} className={mono} />
              </Field>
            )}
            <Field label="Extra arguments">
              <input value={draft.launchArgs} onChange={set("launchArgs")} placeholder="None" spellCheck={false} className={mono} />
            </Field>
            <Field label="Id" hint="Can't be changed later." error={idError}>
              <input value={draft.id} onChange={set("id")} spellCheck={false} className={mono} />
            </Field>
          </>
        ) : (
          <button type="button" onClick={() => setMore(true)} className="flex items-center gap-1 text-label text-muted-foreground hover:text-foreground">
            <ChevronRight size={12} /> More options
          </button>
        )}
        {error ? <p className="text-label text-danger">{error}</p> : null}
      </div>
      <DialogFooter>
        {onBack ? (
          <button type="button" onClick={onBack} className="mr-auto flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
            <ArrowLeft size={13} /> All agents
          </button>
        ) : null}
        <button type="button" onClick={onClose} className="h-8 rounded-lg px-3 text-label text-muted-foreground row-hover hover:text-foreground">
          Cancel
        </button>
        <button type="submit" disabled={!ready || saving} className="btn-primary h-8 rounded-lg px-3 text-label font-medium disabled:opacity-40">
          {saving ? "Adding" : "Add"}
        </button>
      </DialogFooter>
    </form>
  );
}
