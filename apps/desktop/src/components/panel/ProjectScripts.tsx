// Commands you run often in this project. Each runs in its own shell in the
// terminal along the bottom.

import { invoke } from "@tauri-apps/api/core";
import { Play, Plus, X } from "lucide-react";
import { useState } from "react";
import { getEnvironment, type ProjectScript, saveEnvironment, useEnvironment } from "@/lib/kode-environments";
import { runInTerminal } from "@/lib/kode-panel";
import { LineButton, SmallButton } from "./environment-ui";

/** What package.json offers, as this project's package manager would run it. */
async function suggestions(root: string): Promise<ProjectScript[]> {
  const read = (path: string) => invoke<string>("kode_read_file", { root, path });
  try {
    const scripts = (JSON.parse(await read("package.json")) as { scripts?: Record<string, string> }).scripts ?? {};
    const files = await invoke<{ name: string }[]>("kode_list_dir", { root, path: "" }).catch(() => []);
    const has = (name: string) => files.some((file) => file.name === name);
    const manager = has("bun.lock") || has("bun.lockb") ? "bun" : has("pnpm-lock.yaml") ? "pnpm" : has("yarn.lock") ? "yarn" : "npm";
    return Object.keys(scripts).map((name) => ({ name, command: `${manager} run ${name}` }));
  } catch {
    return [];
  }
}

const field = "h-7 w-full min-w-0 rounded-lg border border-edge bg-pane px-2.5 text-label outline-none placeholder:text-faint focus:border-ring";

function AddScript({ root, taken, onAdd, onClose }: { root: string; taken: ProjectScript[]; onAdd: (script: ProjectScript) => void; onClose: () => void }) {
  const [name, setName] = useState("");
  const [command, setCommand] = useState("");
  const [offers, setOffers] = useState<ProjectScript[] | null>(null);
  if (!offers) {
    setOffers([]);
    void suggestions(root).then(setOffers);
  }
  const open = (offers ?? []).filter((offer) => !taken.some((script) => script.command === offer.command)).slice(0, 8);
  const save = () => command.trim() && onAdd({ name: name.trim() || command.trim(), command: command.trim() });
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      className="m-1 space-y-1.5 rounded-xl border border-edge bg-raised p-2"
    >
      {/* biome-ignore lint/a11y/noAutofocus: opened by a click to write here */}
      <input autoFocus value={command} onChange={(event) => setCommand(event.target.value)} placeholder="Command, like bun run dev" aria-label="Command" spellCheck={false} className={`${field} font-mono`} />
      <input value={name} onChange={(event) => setName(event.target.value)} placeholder="Name (optional)" aria-label="Name" className={field} />
      {open.length ? (
        <div className="flex flex-wrap gap-1">
          {open.map((offer) => (
            <button key={offer.name} type="button" title={offer.command} onClick={() => onAdd(offer)} className="h-6 rounded-md bg-hover px-2 text-label text-muted-foreground hover:text-foreground">
              {offer.name}
            </button>
          ))}
        </div>
      ) : null}
      <div className="flex justify-end gap-1">
        <button type="button" onClick={onClose} className="h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
          Cancel
        </button>
        <button type="submit" disabled={!command.trim()} className="btn-primary h-7 rounded-lg px-2.5 text-label font-medium disabled:opacity-40">
          Add
        </button>
      </div>
    </form>
  );
}

export function ProjectScripts({ root }: { root: string }) {
  const scripts = useEnvironment(root).scripts ?? [];
  const [adding, setAdding] = useState(false);
  const save = (next: ProjectScript[]) => saveEnvironment(root, { ...getEnvironment(root), scripts: next });
  return (
    <>
      {scripts.map((script, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the same script can be listed twice
        <div key={index} className="group/script relative">
          <LineButton icon={<Play size={13} strokeWidth={1.7} />} title={script.command} onClick={() => runInTerminal(script)} className="pr-9">
            {script.name}
          </LineButton>
          <SmallButton label={`Remove ${script.name}`} onClick={() => save(scripts.filter((_, at) => at !== index))} className="absolute top-1 right-1.5 opacity-0 group-hover/script:opacity-100 focus-visible:opacity-100">
            <X size={12} />
          </SmallButton>
        </div>
      ))}
      {adding ? (
        <AddScript
          root={root}
          taken={scripts}
          onClose={() => setAdding(false)}
          onAdd={(script) => {
            save([...scripts, script]);
            setAdding(false);
          }}
        />
      ) : (
        <LineButton icon={<Plus size={14} strokeWidth={1.7} />} onClick={() => setAdding(true)}>
          Add project script
        </LineButton>
      )}
    </>
  );
}
