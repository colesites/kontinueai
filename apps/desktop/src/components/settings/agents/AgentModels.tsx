// Which of an agent's models show in the model picker, plus ones you add by id.

import { AlertTriangle, Plus, RefreshCw, X } from "lucide-react";
import { type FormEvent, useState } from "react";
import { Switch } from "@/components/ui/switch";
import { cliModelCatalog, cliVersionIssue, type CliStore, getProvider, kindName, loadInstanceModels, type ProviderInstance, updateProvider } from "@/lib/kode-cli";
import { cn } from "@/lib/utils";
import { Card, LinkButton } from "../settings-ui";
import { field } from "./agent-ui";

export function AgentModels({ instance, store, installed, signedOut }: { instance: ProviderInstance; store: CliStore; installed: boolean; signedOut: boolean }) {
  const [filter, setFilter] = useState("");
  const [adding, setAdding] = useState(false);
  const catalog = cliModelCatalog(instance, store.accountModels);
  const disabled = new Set(instance.models.disabled);
  const needle = filter.trim().toLowerCase();
  const shown = catalog.filter((model) => `${model.name} ${model.id}`.toLowerCase().includes(needle));
  const on = catalog.filter((model) => !disabled.has(model.id)).length;
  const loadError = store.modelErrors[instance.id];

  // From the latest settings, so quick clicks one after another all count.
  const save = (change: (models: ProviderInstance["models"]) => Partial<ProviderInstance["models"]>) => {
    const { models } = getProvider(instance.id) ?? instance;
    updateProvider(instance.id, { models: { ...models, ...change(models) } });
  };
  const add = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const id = String(form.get("id")).trim();
    if (!id) return;
    save((models) => ({ custom: [...models.custom.filter((model) => model.id !== id), { id, name: String(form.get("name")).trim() || id }], disabled: models.disabled.filter((other) => other !== id) }));
    setAdding(false);
  };

  if (!installed || !instance.enabled)
    return (
      <Card title="Models">
        <p className="px-5 py-3.5 text-body text-muted-foreground">{installed ? `Turn ${instance.label} on to pick which of its models you see.` : `Install ${kindName(instance)} to see its models.`}</p>
      </Card>
    );
  return (
    <Card
      title={
        <>
          Models <span className="tnum ml-1 text-label font-normal text-faint">{catalog.length ? `${on} of ${catalog.length} on` : ""}</span>
        </>
      }
      action={
        <div className="flex items-center gap-4">
          {instance.kind === "acp" || instance.kind === "cursor" ? (
            <LinkButton onClick={() => void loadInstanceModels(instance)}>
              <RefreshCw size={12} /> Reload
            </LinkButton>
          ) : null}
          {catalog.length ? <LinkButton onClick={() => save(() => ({ disabled: on === catalog.length ? catalog.map((model) => model.id) : [] }))}>{on === catalog.length ? "Turn all off" : "Turn all on"}</LinkButton> : null}
          <LinkButton onClick={() => setAdding(!adding)}>
            <Plus size={12} /> Add by id
          </LinkButton>
        </div>
      }
    >
      {adding ? (
        <form onSubmit={add} className="flex items-center gap-2 px-5 py-3">
          {/* biome-ignore lint/a11y/noAutofocus: opened by a click to write here */}
          <input name="id" autoFocus aria-label="Model id" placeholder="Model id" spellCheck={false} className={cn(field, "min-w-0 flex-1 font-mono")} />
          <input name="name" aria-label="Name" placeholder="Name (optional)" className={cn(field, "w-44")} />
          <button type="submit" className="btn-primary h-8 rounded-lg px-3 text-label font-medium">
            Add
          </button>
        </form>
      ) : null}
      {loadError ? (
        <p className="flex items-start gap-2 px-5 py-3 text-label text-caution">
          <AlertTriangle size={13} className="mt-0.5 shrink-0" />
          Couldn't load the models. {loadError}
        </p>
      ) : null}
      {catalog.length > 8 ? (
        <div className="px-5 py-2.5">
          <input value={filter} onChange={(event) => setFilter(event.target.value)} aria-label="Filter models" placeholder="Filter models" className={cn(field, "w-full")} />
        </div>
      ) : null}
      {shown.length ? (
        <ul className="max-h-[420px] overflow-y-auto py-1.5">
          {shown.map((model) => {
            const issue = cliVersionIssue(model.id, instance, store.statuses);
            return (
              <li key={model.id} className="flex min-h-9 items-center gap-3 px-5 py-1">
                <span className="min-w-0 flex-1 truncate text-body">
                  {model.name}
                  {model.name === model.id ? null : <span className="ml-2.5 font-mono text-label text-faint">{model.id}</span>}
                </span>
                {issue ? <span className="shrink-0 text-label text-caution">{issue}</span> : null}
                {model.custom ? (
                  <button
                    type="button"
                    aria-label={`Remove ${model.name}`}
                    title="Remove"
                    onClick={() => save((models) => ({ custom: models.custom.filter((other) => other.id !== model.id), disabled: models.disabled.filter((other) => other !== model.id) }))}
                    className="grid size-7 place-items-center rounded-lg text-faint row-hover hover:text-foreground"
                  >
                    <X size={13} />
                  </button>
                ) : null}
                <Switch
                  aria-label={model.name}
                  checked={!disabled.has(model.id)}
                  onCheckedChange={(checked) => save((models) => ({ disabled: checked ? models.disabled.filter((other) => other !== model.id) : [...models.disabled, model.id] }))}
                />
              </li>
            );
          })}
        </ul>
      ) : (
        <p className="px-5 py-3.5 text-body text-muted-foreground">{needle ? `No models match "${filter}".` : instance.kind === "cursor" && signedOut ? "Sign in to see the models on your Cursor account." : "No models found. Add one by its id."}</p>
      )}
    </Card>
  );
}
