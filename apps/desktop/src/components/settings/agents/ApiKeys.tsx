// Your own API keys for the models Kode runs itself. Kept in this computer's
// keychain; only whether one is saved ever comes back here.

import { Loader2 } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { type ByokProvider, getAgentRouterBaseUrl, removeByokKey, saveAgentRouterExtras, saveByokKey, useByokStatus } from "@/lib/kode-byok";
import { cn } from "@/lib/utils";
import { Card, PillButton, Row } from "../settings-ui";
import { field } from "./agent-ui";

const PROVIDERS: { id: ByokProvider; name: string; about: string; start: string }[] = [
  { id: "anthropic", name: "Anthropic", about: "Claude models, billed to your Anthropic account.", start: "sk-ant-…" },
  { id: "openai", name: "OpenAI", about: "GPT models, billed to your OpenAI account.", start: "sk-…" },
  { id: "agent_router", name: "Agent Router", about: "Claude and GPT models through an Agent Router address of your choice.", start: "Key" },
];

function KeyForm({ provider, saved, systemSaved, onDone }: { provider: (typeof PROVIDERS)[number]; saved: boolean; systemSaved: boolean; onDone: () => void }) {
  const router = provider.id === "agent_router";
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (router) void getAgentRouterBaseUrl().then(setUrl);
  }, [router]);
  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const key = String(form.get("key")).trim();
    const system = router ? String(form.get("system")).trim() || undefined : undefined;
    // The address and system key can change without typing the key again.
    if (!key && !(router && saved)) return;
    setBusy(true);
    setError(null);
    try {
      if (key) await saveByokKey(provider.id, key, router ? url : undefined, system);
      else await saveAgentRouterExtras(url, system);
      onDone();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setBusy(false);
    }
  };
  const input = cn(field, "w-full font-mono");
  return (
    <form onSubmit={submit} className="space-y-2 px-5 pb-4">
      {router ? (
        <>
          <input value={url} onChange={(event) => setUrl(event.target.value)} aria-label="Address" placeholder="Address" spellCheck={false} className={input} />
          <input name="system" type="password" autoComplete="off" aria-label="System access key" placeholder={systemSaved ? "System access key (saved)" : "System access key, if your host gave you one"} className={input} />
        </>
      ) : null}
      {/* biome-ignore lint/a11y/noAutofocus: opened by a click to write here */}
      <input name="key" type="password" autoComplete="off" autoFocus aria-label={`${provider.name} key`} placeholder={saved ? "Paste a new key to replace the saved one" : provider.start} className={input} />
      {error ? <p className="text-label text-danger">{error}</p> : null}
      <div className="flex justify-end gap-1.5 pt-1">
        <button type="button" onClick={onDone} className="h-8 rounded-lg px-3 text-label text-muted-foreground row-hover hover:text-foreground">
          Cancel
        </button>
        <button type="submit" disabled={busy} className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-50">
          {busy ? <Loader2 size={13} className="animate-spin" /> : null}
          Save
        </button>
      </div>
    </form>
  );
}

export function ApiKeys() {
  const status = useByokStatus();
  const [editing, setEditing] = useState<ByokProvider | null>(null);
  const [error, setError] = useState<string | null>(null);
  return (
    <Card title="Your API keys">
      {PROVIDERS.map((provider) => {
        const saved = status.has(provider.id);
        return (
          <div key={provider.id}>
            <Row label={provider.name} description={provider.about}>
              {saved ? <span className="text-label text-success">Saved</span> : null}
              {editing === provider.id ? null : (
                <>
                  {saved ? (
                    <PillButton
                      onClick={() => {
                        setError(null);
                        removeByokKey(provider.id).catch((reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason)));
                      }}
                    >
                      Remove
                    </PillButton>
                  ) : null}
                  <PillButton onClick={() => setEditing(provider.id)}>{saved ? "Change" : "Add key"}</PillButton>
                </>
              )}
            </Row>
            {editing === provider.id ? <KeyForm provider={provider} saved={saved} systemSaved={status.has("agent_router_system_key")} onDone={() => setEditing(null)} /> : null}
          </div>
        );
      })}
      {error ? <p className="px-5 py-3 text-label text-danger">{error}</p> : null}
    </Card>
  );
}
