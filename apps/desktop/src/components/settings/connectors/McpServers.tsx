// The MCP servers agents can use: the ones you added here and the ones your
// plugins bring. A server opens to its tools; adding one is a dialog, and so is
// bringing them over from Claude Code, Cursor and Codex.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, ChevronRight, Import, Loader2, MoreHorizontal, Package, Pencil, PlugZap, Plus, RefreshCw, RotateCcw, Trash2 } from "lucide-react";

import { Card, PillButton } from "@/components/settings/settings-ui";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import {
  clearMcpPermissions,
  listMcpTools,
  loadMcpConfigs,
  type McpServerConfig,
  type McpTool,
  mcpNeedsSignIn,
  mcpSignedIn,
  mcpSignIn,
  mcpSignOut,
  saveMcpConfigs,
  startMcpServer,
  stopMcpServer,
} from "@/lib/kode-mcp";
import { pluginMcpConfigs, setPluginServerEnabled, usePlugins } from "@/lib/kode-plugins";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

const errorText = (error: unknown) => (typeof error === "string" ? error : error instanceof Error ? error.message : "Something went wrong.");

const address = (server: McpServerConfig) => server.url ?? [server.command, ...(server.args ?? [])].filter(Boolean).join(" ");

export function McpServers() {
  const plugins = usePlugins();
  const [servers, setServers] = useState<McpServerConfig[]>(() => loadMcpConfigs());
  const [editing, setEditing] = useState<McpServerConfig | "new" | null>(null);
  const [importing, setImporting] = useState(false);
  const fromPlugins = pluginMcpConfigs(plugins);

  const save = (next: McpServerConfig[]) => {
    saveMcpConfigs(next);
    setServers(next);
  };

  return (
    <>
      <Card
        title="MCP servers"
        action={
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button" className="btn-quiet flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label font-medium">
                <Plus size={13} /> Add server
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-60">
              <DropdownMenuItem onClick={() => setEditing("new")}>
                <PlugZap size={13} /> By command or link
              </DropdownMenuItem>
              <DropdownMenuItem onClick={() => setImporting(true)}>
                <Import size={13} /> From your other agents
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem title="Agents ask again before they use a tool" onClick={() => clearMcpPermissions()}>
                <RotateCcw size={13} /> Forget what I allowed
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        }
      >
        {servers.length + fromPlugins.length === 0 ? <p className="px-5 py-4 text-body text-muted-foreground">None yet. Add one, or bring over the ones you use in Claude Code, Cursor or Codex.</p> : null}
        {servers.map((server) => (
          <ServerRow
            key={server.id}
            server={server}
            onToggle={(enabled) => save(servers.map((item) => (item.id === server.id ? { ...item, enabled } : item)))}
            onEdit={() => setEditing(server)}
            onRemove={() => {
              void stopMcpServer(server.id);
              save(servers.filter((item) => item.id !== server.id));
            }}
          />
        ))}
        {fromPlugins.map((server) => (
          <ServerRow key={server.id} server={server} plugin={server.plugin} onToggle={(on) => setPluginServerEnabled(server.id, on)} />
        ))}
      </Card>

      {editing ? (
        <ServerDialog
          server={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
          onSave={(fields) => {
            if (editing === "new") save([...servers, { id: `mcp-${Date.now()}`, ...fields, enabled: true }]);
            else {
              // It starts again with the new settings the next time it's used.
              void stopMcpServer(editing.id);
              save(servers.map((item) => (item.id === editing.id ? { ...item, ...fields } : item)));
            }
            setEditing(null);
          }}
        />
      ) : null}
      {importing ? <ImportServers servers={servers} onClose={() => setImporting(false)} onAdd={(added) => save([...servers, ...added])} /> : null}
    </>
  );
}

/** One server: what it runs, sign in when it needs it, and its tools. */
function ServerRow({ server, plugin, onToggle, onEdit, onRemove }: { server: McpServerConfig; plugin?: string; onToggle: (on: boolean) => void; onEdit?: () => void; onRemove?: () => void }) {
  const [access, setAccess] = useState<"open" | "signed-in" | "signed-out">("open");
  const [open, setOpen] = useState(false);
  const [tools, setTools] = useState<McpTool[] | null>(null);
  const [busy, setBusy] = useState<"sign-in" | "tools" | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Rows are rebuilt each render; check again only when the server changes.
  // biome-ignore lint/correctness/useExhaustiveDependencies: see above
  useEffect(() => {
    if (!server.url) return;
    let cancelled = false;
    void (async () => {
      const signedIn = await mcpSignedIn(server.url!).catch(() => false);
      const next = signedIn ? "signed-in" : (await mcpNeedsSignIn(server).catch(() => false)) ? "signed-out" : "open";
      if (!cancelled) setAccess(next);
    })();
    return () => {
      cancelled = true;
    };
  }, [server.id, server.url]);

  const act = async (kind: NonNullable<typeof busy>, action: () => Promise<void>) => {
    setBusy(kind);
    setError(null);
    try {
      await action();
    } catch (caught) {
      setError(errorText(caught));
    } finally {
      setBusy(null);
    }
  };
  const loadTools = () =>
    act("tools", async () => {
      await startMcpServer(server);
      setTools(await listMcpTools(server.id));
    });
  const signIn = () =>
    act("sign-in", async () => {
      await mcpSignIn(server.url!);
      setAccess("signed-in");
      if (!server.enabled) onToggle(true);
    });
  const toggleOpen = () => {
    setOpen(!open);
    if (!open && !tools && access !== "signed-out") void loadTools();
  };

  return (
    <div>
      <div className="flex items-center gap-3 px-5 py-3">
        <button type="button" aria-expanded={open} onClick={toggleOpen} className="flex min-w-0 flex-1 items-center gap-3 text-left">
          <ChevronRight size={13} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />
          <span className="min-w-0">
            <span className="flex items-baseline gap-2">
              <span className="truncate text-body font-medium">{server.name}</span>
              {plugin ? (
                <span className="flex shrink-0 items-center gap-1 text-label text-faint">
                  <Package size={11} /> {plugin}
                </span>
              ) : null}
            </span>
            <span className="block truncate font-mono text-label text-muted-foreground">{address(server)}</span>
          </span>
        </button>
        {access === "signed-out" ? (
          <PillButton disabled={busy !== null} onClick={() => void signIn()}>
            {busy === "sign-in" ? "Waiting for your browser" : "Sign in"}
          </PillButton>
        ) : (
          <Switch checked={server.enabled} onCheckedChange={onToggle} />
        )}
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" aria-label={`More for ${server.name}`} className="grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
              <MoreHorizontal size={14} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-44">
            {onEdit ? (
              <DropdownMenuItem onClick={onEdit}>
                <Pencil size={13} /> Edit
              </DropdownMenuItem>
            ) : null}
            <DropdownMenuItem
              onClick={() => {
                setOpen(true);
                void loadTools();
              }}
            >
              <RefreshCw size={13} /> Test it
            </DropdownMenuItem>
            {access === "signed-in" ? <DropdownMenuItem onClick={() => void mcpSignOut(server.url!).then(() => setAccess("signed-out"))}>Sign out</DropdownMenuItem> : null}
            {onRemove ? (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuItem variant="destructive" onClick={onRemove}>
                  <Trash2 size={13} /> Remove
                </DropdownMenuItem>
              </>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {error ? <p className="px-5 pb-3 pl-[45px] text-label text-danger">{error}</p> : null}
      {open && !error ? (
        <div className="px-5 pb-3.5 pl-[45px]">
          {busy === "tools" ? <p className="text-label text-muted-foreground">Starting it</p> : null}
          {tools?.length === 0 ? <p className="text-label text-muted-foreground">It has no tools.</p> : null}
          <ul className="space-y-1.5">
            {tools?.map((tool) => (
              <li key={tool.name} className="text-label">
                <span className="font-mono">{tool.name}</span>
                {tool.description ? <span className="line-clamp-2 text-muted-foreground">{tool.description}</span> : null}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}

function ServerDialog({ server, onClose, onSave }: { server: McpServerConfig | null; onClose: () => void; onSave: (fields: Omit<McpServerConfig, "id" | "enabled">) => void }) {
  const [draft, setDraft] = useState({
    name: server?.name ?? "",
    // One box: a link connects to it, anything else is run as a command.
    target: server?.url ?? server?.command ?? "",
    args: (server?.args ?? []).join("\n"),
    env: Object.entries(server?.env ?? {})
      .map(([key, value]) => `${key}=${value}`)
      .join("\n"),
  });
  const target = draft.target.trim();
  const remote = /^https?:\/\//.test(target);

  const save = () => {
    // "npx -y server-x" typed on one line is a command and its arguments.
    // Quotes keep a path with spaces together, and a command left as it was isn't split.
    const words = target === server?.command ? [target] : (target.match(/"[^"]*"|'[^']*'|\S+/g) ?? []).map((word) => word.replace(/^(["'])(.*)\1$/, "$2"));
    const [command, ...typed] = words;
    const args = [...typed, ...draft.args.split("\n").map((line) => line.trim())].filter(Boolean);
    const env = Object.fromEntries(
      draft.env.split("\n").flatMap((line) => {
        const at = line.indexOf("=");
        return at > 0 ? [[line.slice(0, at).trim(), line.slice(at + 1).trim()]] : [];
      }),
    );
    onSave({ name: draft.name.trim(), command: remote ? undefined : command, args: remote ? undefined : args, env: remote ? undefined : env, url: remote ? target : undefined });
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title={server ? `Edit ${server.name}` : "Add an MCP server"} size="lg">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
        >
          <DialogBody className="space-y-4">
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">Name</span>
              <input value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} placeholder="GitHub" className={fieldClassName("h-9")} />
            </label>
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">Command or link</span>
              <input value={draft.target} onChange={(event) => setDraft({ ...draft, target: event.target.value })} placeholder="npx -y @modelcontextprotocol/server-github" spellCheck={false} className={fieldClassName("h-9 font-mono text-label")} />
            </label>
            {remote ? null : (
              <>
                <label className="block">
                  <span className="mb-1.5 block text-label font-medium">Arguments, one on each line</span>
                  <textarea value={draft.args} onChange={(event) => setDraft({ ...draft, args: event.target.value })} rows={2} spellCheck={false} className={fieldClassName("resize-y py-2 font-mono text-label")} />
                </label>
                <label className="block">
                  <span className="mb-1.5 block text-label font-medium">Variables, one on each line</span>
                  <textarea value={draft.env} onChange={(event) => setDraft({ ...draft, env: event.target.value })} rows={2} placeholder="NAME=value" spellCheck={false} className={fieldClassName("resize-y py-2 font-mono text-label")} />
                </label>
              </>
            )}
          </DialogBody>
          <DialogFooter>
            <button type="button" onClick={onClose} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium">
              Cancel
            </button>
            <button type="submit" disabled={!draft.name.trim() || !target} className="btn-primary h-8 rounded-lg px-3 text-label font-medium disabled:opacity-50">
              {server ? "Save" : "Add"}
            </button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** A server set up in another tool (Claude Code, Cursor, Codex, a project's .mcp.json). */
type FoundServer = { source: string; name: string; command: string | null; args: string[]; env: Record<string, string>; url: string | null; hasHeaders: boolean };

const foundKey = (server: FoundServer) => `${server.source}:${server.name}`;
const same = (mine: McpServerConfig, found: FoundServer) => (found.url ? mine.url === found.url : mine.command === found.command && (mine.args ?? []).join(" ") === found.args.join(" "));

function ImportServers({ servers, onAdd, onClose }: { servers: McpServerConfig[]; onAdd: (added: McpServerConfig[]) => void; onClose: () => void }) {
  const { folders } = useKodeWorkspace();
  const [found, setFound] = useState<FoundServer[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: looks once, when it opens
  useEffect(() => {
    invoke<FoundServer[]>("kode_mcp_discover", { projectRoots: folders.map((folder) => folder.path) }).then(
      (list) => {
        setFound(list);
        setPicked(new Set(list.filter((server) => !servers.some((mine) => same(mine, server))).map(foundKey)));
      },
      (caught) => setError(errorText(caught)),
    );
  }, []);

  const add = () => {
    const now = Date.now();
    const added: McpServerConfig[] = [];
    for (const [index, server] of (found ?? []).entries()) {
      const all = [...servers, ...added];
      if (!picked.has(foundKey(server)) || all.some((mine) => same(mine, server))) continue;
      const taken = all.some((mine) => mine.name.toLowerCase() === server.name.toLowerCase());
      added.push({
        id: `mcp-${now}-${index}`,
        name: taken ? `${server.name} (${server.source})` : server.name,
        command: server.command ?? undefined,
        args: server.command ? server.args : undefined,
        env: server.command ? server.env : undefined,
        url: server.url ?? undefined,
        enabled: true,
      });
    }
    onAdd(added);
    onClose();
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title="Bring over MCP servers" size="lg" className="max-h-[80vh]">
        <DialogBody className="px-2.5">
          {error ? <p className="px-2.5 text-body text-danger">{error}</p> : null}
          {!found && !error ? <p className="px-2.5 text-body text-muted-foreground">Looking in your other agents</p> : null}
          {found?.length === 0 ? <p className="px-2.5 text-body text-muted-foreground">Claude Code, Claude Desktop, Cursor, Codex and your projects have none.</p> : null}
          {found?.map((server) => {
            const key = foundKey(server);
            const have = servers.some((mine) => same(mine, server));
            const on = have || picked.has(key);
            return (
              <button
                key={key}
                type="button"
                role="checkbox"
                aria-checked={on}
                disabled={have}
                onClick={() =>
                  setPicked((current) => {
                    const next = new Set(current);
                    if (!next.delete(key)) next.add(key);
                    return next;
                  })
                }
                className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left row-hover disabled:opacity-50"
              >
                <span className={cn("grid size-4 shrink-0 place-items-center rounded-[5px] border", on ? "border-foreground bg-foreground text-background" : "border-edge-strong")}>{on ? <Check size={11} strokeWidth={3} /> : null}</span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-body">{server.name}</span>
                  <span className="block truncate font-mono text-label text-muted-foreground">{server.url ?? `${server.command} ${server.args.join(" ")}`}</span>
                  {server.hasHeaders ? <span className="block text-label text-caution">You may need to sign in again.</span> : null}
                </span>
                <span className="shrink-0 text-label text-faint">{have ? "Added" : server.source}</span>
              </button>
            );
          })}
        </DialogBody>
        <DialogFooter>
          <button type="button" onClick={onClose} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium">
            Cancel
          </button>
          <button type="button" disabled={!picked.size} onClick={add} className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-50">
            {!found && !error ? <Loader2 size={12} className="animate-spin" /> : null}
            {picked.size ? `Add ${picked.size}` : "Add"}
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
