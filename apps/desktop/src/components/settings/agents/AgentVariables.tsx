// Environment variables an agent starts with: an API key instead of the
// subscription, a proxy address. Locked values live in the keychain, are only
// read when the agent starts, and never come back to this screen.

import { Lock, LockOpen, Plus, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ProviderVariable } from "@/lib/app-settings";
import { getProvider, loadInstanceModels, type ProviderInstance, removeSecret, saveSecret, secretStatus, updateProvider } from "@/lib/kode-cli";
import { cn } from "@/lib/utils";
import { Card, LinkButton } from "../settings-ui";
import { field } from "./agent-ui";

const VARIABLE_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
// Names that usually hold secrets start locked.
const LOOKS_SECRET = /KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL/i;
type Draft = { key: number; name: string; value: string; secret: boolean; error?: string };

export function AgentVariables({ instance }: { instance: ProviderInstance }) {
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [saved, setSaved] = useState<Record<string, boolean>>({});
  const nextKey = useRef(1);
  const secrets = useMemo(() => instance.variables.filter((variable) => variable.secret).map((variable) => variable.name), [instance.variables]);
  const refreshSaved = () => secretStatus(instance.id, secrets).then((flags) => setSaved(Object.fromEntries(secrets.map((name, index) => [name, flags[index] ?? false]))));
  // biome-ignore lint/correctness/useExhaustiveDependencies: reads both of them
  useEffect(() => {
    void refreshSaved();
  }, [instance.id, secrets]);

  const variables = () => (getProvider(instance.id) ?? instance).variables;
  const store = (next: ProviderVariable[]) => {
    updateProvider(instance.id, { variables: next });
    const latest = getProvider(instance.id);
    if (latest?.kind === "acp" && latest.enabled) void loadInstanceModels(latest);
  };
  const put = (variable: ProviderVariable) => store([...variables().filter((other) => other.name !== variable.name), variable]);
  const patch = (key: number, change: Partial<Draft>) => setDrafts((rows) => rows.map((row) => (row.key === key ? { ...row, ...change } : row)));
  const drop = (key: number) => setDrafts((rows) => rows.filter((row) => row.key !== key));

  const commitDraft = async (row: Draft) => {
    const name = row.name.trim();
    if (!name || !row.value) return;
    if (!VARIABLE_NAME.test(name)) return patch(row.key, { error: "Use letters, digits and _, and don't start with a digit." });
    try {
      if (row.secret) await saveSecret(instance.id, name, row.value);
      put({ name, value: row.secret ? "" : row.value, secret: row.secret });
      drop(row.key);
      void refreshSaved();
    } catch (reason) {
      patch(row.key, { error: reason instanceof Error ? reason.message : String(reason) });
    }
  };
  const commitValue = async (variable: ProviderVariable, value: string) => {
    if (!variable.secret) return value === variable.value ? undefined : put({ ...variable, value });
    if (!value) return; // left empty: the stored one stays
    await saveSecret(instance.id, variable.name, value);
    void refreshSaved();
    put(variable);
  };
  // Unlocking clears the value: a stored secret can't be read back.
  const toggleLock = async (variable: ProviderVariable) => {
    if (variable.secret) await removeSecret(instance.id, variable.name);
    else if (variable.value) await saveSecret(instance.id, variable.name, variable.value);
    put({ ...variable, secret: !variable.secret, value: "" });
    void refreshSaved();
  };

  return (
    <Card
      title="Variables"
      action={
        <LinkButton onClick={() => setDrafts((rows) => [...rows, { key: nextKey.current++, name: "", value: "", secret: false }])}>
          <Plus size={12} /> Add variable
        </LinkButton>
      }
    >
      {instance.variables.length + drafts.length === 0 ? <p className="px-5 py-3.5 text-body text-muted-foreground">None. Add an API key or address this agent should start with.</p> : null}
      {instance.variables.map((variable) => (
        <VariableRow
          key={variable.name}
          name={variable.name}
          value={variable.secret ? "" : variable.value}
          placeholder={!variable.secret ? "Value" : saved[variable.name] ? "Saved in your keychain" : "Not saved yet"}
          secret={variable.secret}
          onCommit={(value) => void commitValue(variable, value)}
          onToggleLock={() => void toggleLock(variable)}
          onRemove={() => {
            if (variable.secret) void removeSecret(instance.id, variable.name);
            store(variables().filter((other) => other.name !== variable.name));
          }}
        />
      ))}
      {drafts.map((row) => (
        <div key={row.key}>
          <VariableRow
            name={row.name}
            value={row.value}
            placeholder="Value"
            secret={row.secret}
            onName={(name) => patch(row.key, { name, error: undefined, secret: row.secret || LOOKS_SECRET.test(name) })}
            onValue={(value) => patch(row.key, { value, error: undefined })}
            onCommit={() => void commitDraft(row)}
            onToggleLock={() => patch(row.key, { secret: !row.secret })}
            onRemove={() => drop(row.key)}
          />
          {row.error ? <p className="px-5 pb-2.5 text-label text-danger">{row.error}</p> : null}
        </div>
      ))}
    </Card>
  );
}

const small = "grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground";

function VariableRow({ name, value, placeholder, secret, onName, onValue, onCommit, onToggleLock, onRemove }: { name: string; value: string; placeholder: string; secret: boolean; /** Only while it isn't saved yet. */ onName?: (name: string) => void; onValue?: (value: string) => void; onCommit: (value: string) => void; onToggleLock: () => void; onRemove: () => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const current = onValue ? value : draft;
  const lockLabel = secret ? "In your keychain. Click to keep it as plain text" : "Plain text. Click to keep it in your keychain";
  return (
    <div className="flex items-center gap-2 px-5 py-2">
      <input
        value={name}
        readOnly={!onName}
        // biome-ignore lint/a11y/noAutofocus: a row you just added
        autoFocus={!!onName}
        aria-label="Name"
        placeholder="NAME"
        spellCheck={false}
        onChange={(event) => onName?.(event.target.value.toUpperCase().replace(/\s+/g, "_"))}
        className={cn(field, "w-2/5 min-w-0 font-mono")}
      />
      <input
        value={current}
        type={secret ? "password" : "text"}
        autoComplete="off"
        spellCheck={false}
        aria-label={`Value of ${name || "the new variable"}`}
        placeholder={placeholder}
        onChange={(event) => (onValue ?? setDraft)(event.target.value)}
        onBlur={() => onCommit(current)}
        onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
        className={cn(field, "min-w-0 flex-1 font-mono")}
      />
      <button type="button" aria-label={lockLabel} title={lockLabel} aria-pressed={secret} onClick={onToggleLock} className={cn(small, secret && "text-foreground")}>
        {secret ? <Lock size={13} /> : <LockOpen size={13} />}
      </button>
      <button type="button" aria-label={`Remove ${name || "variable"}`} title="Remove" onClick={onRemove} className={small}>
        <X size={13} />
      </button>
    </div>
  );
}
