import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  Check,
  ChevronRight,
  FolderOpen,
  Loader2,
  MoreHorizontal,
  X,
  Plus,
  RefreshCw,
  Search,
  Trash2,
} from "lucide-react";
import { Switch } from "@/components/ui/switch";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  discardPluginStaging,
  inspectPluginSource,
  installPlugin,
  pluginSourceRef,
  removePlugin,
  setPluginEnabled,
  setPluginHooksAllowed,
  updatePlugin,
  usePlugins,
  useMarketplaces,
  isKnownMarketplace,
  removeMarketplace,
  saveMarketplace,
  type InstalledPlugin,
  type SourceListing,
  type SourcePlugin,
} from "@/lib/kode-plugins";
import { pluginOwner } from "@/lib/logos";
import { cn } from "@/lib/utils";
import { PublisherLogo } from "@/components/kode/Logo";
import { PillButton, Segmented, TextField } from "./settings-ui";
import { thisComputer } from "@/lib/platform";

// Plugins: packages that bundle commands, skills, agents and MCP servers, in
// the Claude Code plugin format.

const errorText = (error: unknown) =>
  typeof error === "string" ? error : error instanceof Error ? error.message : "Something went wrong.";

function pluginSummary(plugin: InstalledPlugin): string {
  const parts: string[] = [];
  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  if (plugin.commands.length) parts.push(count(plugin.commands.length, "command"));
  if (plugin.skills.length) parts.push(count(plugin.skills.length, "skill"));
  const servers = Object.keys(plugin.mcpServers ?? {}).length;
  if (servers) parts.push(count(servers, "connector"));
  if (plugin.agents.length) parts.push(count(plugin.agents.length, "agent"));
  const hooks = hookCommands(plugin).length;
  if (hooks) parts.push(count(hooks, "hook"));
  return parts.join(", ") || "Nothing Kode can use yet";
}

/** Every hook command a plugin would run, with its event. */
function hookCommands(plugin: InstalledPlugin): { event: string; command: string }[] {
  return Object.entries(plugin.hooks ?? {}).flatMap(([event, groups]) =>
    groups.flatMap((group) =>
      (group.hooks ?? []).filter((h) => h.command).map((h) => ({ event, command: h.command as string })),
    ),
  );
}

// Kept for the session: opening a marketplace again shows it at once.
const opened = new Map<string, SourceListing>();

export function PluginsTab() {
  const plugins = usePlugins();
  const marketplaces = useMarketplaces();
  const [show, setShow] = useState<"all" | "installed">("all");
  const [source, setSource] = useState(marketplaces[0]?.source ?? "");
  const [listing, setListing] = useState<SourceListing | null>(opened.get(source) ?? null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [adding, setAdding] = useState(false);
  const [custom, setCustom] = useState("");

  const open = async (from: string, fresh = false) => {
    const value = from.trim();
    if (!value) return;
    setSource(value);
    setShow("all");
    setError(null);
    const known = opened.get(value);
    if (known && !fresh) return setListing(known);
    setListing(null);
    setLoading(true);
    try {
      const found = await inspectPluginSource(value);
      if (known) void discardPluginStaging(known.stagingDir);
      // One plugin, not a marketplace: what was asked for is that plugin.
      if (found.plugins.length === 1 && !found.marketplace && found.plugins[0].relPath !== null) {
        await installPlugin(found, found.plugins[0], value);
        await discardPluginStaging(found.stagingDir);
        setShow("installed");
      } else {
        opened.set(value, found);
        setListing(found);
      }
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: opens the first marketplace once
  useEffect(() => {
    if (!listing && source) void open(source);
  }, []);

  const install = async (plugin: SourcePlugin) => {
    if (!listing) return;
    setBusy(plugin.name);
    setError(null);
    try {
      if (plugin.relPath !== null) {
        await installPlugin(listing, plugin, listing.marketplace ? pluginSourceRef(source, { plugin: plugin.name }) : source);
      } else if (plugin.remote) {
        // The marketplace points at another repo (optionally a folder in it).
        const remote = await inspectPluginSource(plugin.remote, plugin.remotePath);
        const target = remote.plugins.find((p) => p.relPath !== null);
        if (!target) throw new Error("That plugin's repository has no plugin in it.");
        await installPlugin(remote, target, pluginSourceRef(plugin.remote, { path: plugin.remotePath }));
        await discardPluginStaging(remote.stagingDir);
      }
    } catch (err) {
      setError(`${plugin.name}: ${errorText(err)}`);
    } finally {
      setBusy(null);
    }
  };

  const needle = filter.trim().toLowerCase();
  const found = <T extends { name: string; description?: string }>(items: T[]) =>
    needle ? items.filter((item) => `${item.name} ${item.description ?? ""}`.toLowerCase().includes(needle)) : items;
  const available = found(listing?.plugins ?? []);
  const installed = found(plugins);
  const installedNames = new Set(plugins.map((p) => p.name));

  return (
    <div>
      <div className="flex flex-wrap items-center gap-2">
        <Segmented<"all" | "installed">
          value={show}
          options={[
            { value: "all", label: "All" },
            { value: "installed", label: plugins.length ? `Installed ${plugins.length}` : "Installed" },
          ]}
          onChange={setShow}
        />
        <div className="flex h-8 min-w-48 flex-1 items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
          <Search size={13} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
          <input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Search plugins"
            aria-label="Search plugins"
            className="min-w-0 flex-1 bg-transparent text-body outline-none placeholder:text-faint"
          />
        </div>
        <button type="button" title="Refresh" aria-label="Refresh plugins" disabled={loading} onClick={() => void open(source, true)} className="grid size-8 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground">
          <RefreshCw size={14} strokeWidth={1.7} className={loading ? "animate-spin" : undefined} />
        </button>
        <PillButton tone="primary" onClick={() => setAdding((on) => !on)}>
          <Plus size={13} /> Add plugin
        </PillButton>
      </div>

      {adding ? (
        <form
          className="mt-3 flex items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void open(custom);
            setAdding(false);
          }}
        >
          <TextField value={custom} onChange={setCustom} placeholder="GitHub owner/repo, git URL or folder" className="min-w-0 flex-1" autoFocus />
          <PillButton
            title="Choose a folder"
            onClick={() =>
              void openDialog({ directory: true, multiple: false, title: "Plugin folder" }).then((picked) => {
                if (typeof picked === "string") setCustom(picked);
              })
            }
          >
            <FolderOpen size={13} /> Folder
          </PillButton>
          <PillButton disabled={!custom.trim()} onClick={() => { void open(custom); setAdding(false); }}>
            Open
          </PillButton>
        </form>
      ) : null}

      {show === "all" ? (
        <div className="mt-4 flex flex-wrap items-center gap-1">
          {marketplaces.map((market) => {
            const active = source.toLowerCase() === market.source.toLowerCase();
            return (
              <span key={market.source} className="group/market relative">
                <button
                  type="button"
                  title={market.source}
                  disabled={loading}
                  onClick={() => void open(market.source)}
                  className={cn(
                    "flex h-7 items-center rounded-lg px-2.5 text-label transition-colors",
                    active ? "bg-selected text-foreground" : "text-muted-foreground row-hover hover:text-foreground",
                    !market.builtIn && "pr-7",
                  )}
                >
                  {market.label}
                </button>
                {!market.builtIn ? (
                  <button
                    type="button"
                    title="Remove from the list"
                    aria-label={`Remove ${market.label}`}
                    onClick={() => removeMarketplace(market.source)}
                    className="absolute top-1 right-1 grid size-5 place-items-center rounded-md text-faint row-hover hover:text-foreground"
                  >
                    <X size={11} />
                  </button>
                ) : null}
              </span>
            );
          })}
          {listing?.marketplace && !isKnownMarketplace(source) ? (
            <PillButton onClick={() => saveMarketplace(source, listing.marketplace ?? source)}>Save this marketplace</PillButton>
          ) : null}
        </div>
      ) : null}

      {error ? <p className="mt-4 text-label text-danger">{error}</p> : null}

      {show === "installed" ? (
        installed.length === 0 ? (
          <p className="py-20 text-center text-body text-muted-foreground">{needle ? "No installed plugins match." : "Plugins you install show here."}</p>
        ) : (
          <div className="settings-card mt-5">
            {installed.map((plugin) => (
              <PluginCard key={plugin.name} plugin={plugin} />
            ))}
          </div>
        )
      ) : loading ? (
        <div aria-busy="true" className="mt-5 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
          {Array.from({ length: 9 }, (_, index) => (
            <div key={index} className="h-[132px] animate-pulse rounded-xl border border-edge bg-card" />
          ))}
        </div>
      ) : (
        <div className="mt-5 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
          {available.map((plugin) => (
            <article key={plugin.name} className="flex min-h-[132px] flex-col rounded-xl border border-edge bg-card p-4">
              <div className="flex items-start gap-3">
                <PublisherLogo owner={pluginOwner(plugin.name, plugin.remote ?? source)} />
                <div className="min-w-0 flex-1">
                  <h3 className="truncate text-body font-semibold">{plugin.name}</h3>
                  <p className="mt-0.5 line-clamp-2 text-label leading-relaxed text-muted-foreground">{plugin.description || "No description."}</p>
                </div>
              </div>
              <div className="mt-auto flex items-center justify-between gap-3 pt-3">
                <span className="truncate text-label text-faint">{plugin.remote ? plugin.remote.replace(/^https:\/\/github\.com\//, "").replace(/\.git$/, "") : source.split("/")[0]}</span>
                {installedNames.has(plugin.name) ? (
                  <span className="flex items-center gap-1 text-label text-success">
                    <Check size={12} /> Installed
                  </span>
                ) : (
                  <PillButton disabled={busy !== null} onClick={() => void install(plugin)}>
                    {busy === plugin.name ? <Loader2 size={12} className="animate-spin" /> : null}
                    Install
                  </PillButton>
                )}
              </div>
            </article>
          ))}
          {available.length === 0 && listing ? <p className="col-span-full py-20 text-center text-body text-muted-foreground">No plugins match.</p> : null}
        </div>
      )}
    </div>
  );
}

function PluginCard({ plugin }: { plugin: InstalledPlugin }) {
  const [busy, setBusy] = useState<"update" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showHooks, setShowHooks] = useState(false);
  const [hookBusy, setHookBusy] = useState(false);
  const [hookStatus, setHookStatus] = useState<string | null>(null);
  const hooks = hookCommands(plugin);

  const toggleHooks = async (on: boolean) => {
    setHookBusy(true);
    setHookStatus(on ? "Installing what they need" : null);
    setError(null);
    try {
      setHookStatus(await setPluginHooksAllowed(plugin.name, on));
    } catch (err) {
      setHookStatus(null);
      setError(errorText(err));
    } finally {
      setHookBusy(false);
    }
  };

  const update = async () => {
    setBusy("update");
    setError(null);
    try {
      await updatePlugin(plugin);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div>
      <div className="flex items-center gap-3 px-5 py-3">
        <PublisherLogo owner={pluginOwner(plugin.name, plugin.source)} />
        <div className="min-w-0 flex-1">
          <p className="flex items-baseline gap-2">
            <span className="truncate text-body font-medium">{plugin.name}</span>
            {plugin.version ? <span className="tnum shrink-0 text-label text-faint">{plugin.version}</span> : null}
          </p>
          <p className="truncate text-label text-muted-foreground" title={plugin.agents.length ? `Agents: ${plugin.agents.map((agent) => agent.name).join(", ")}` : undefined}>
            {plugin.description || pluginSummary(plugin)}
          </p>
          {plugin.description ? <p className="truncate text-label text-faint">{pluginSummary(plugin)}</p> : null}
        </div>
        {busy ? <Loader2 size={13} className="shrink-0 animate-spin text-muted-foreground" /> : null}
        <Switch checked={plugin.enabled} onCheckedChange={(on) => void setPluginEnabled(plugin.name, on)} aria-label={`Use ${plugin.name}`} />
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" aria-label={`More for ${plugin.name}`} className="grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
              <MoreHorizontal size={14} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-44">
            <DropdownMenuItem disabled={busy !== null} onClick={() => void update()}>
              <RefreshCw size={13} /> Update
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" onClick={() => void removePlugin(plugin.name)}>
              <Trash2 size={13} /> Remove
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {error ? <p className="px-5 pb-3 text-label text-danger">{error}</p> : null}

      {hooks.length > 0 ? (
        <div className="mx-5 mb-3 rounded-xl border border-edge">
          <div className="flex h-10 items-center gap-2 pr-3 pl-3.5">
            <button type="button" aria-expanded={showHooks} onClick={() => setShowHooks((shown) => !shown)} className="flex min-w-0 flex-1 items-center gap-2 text-left text-label">
              <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", showHooks && "rotate-90")} />
              <span className="truncate">{hookStatus ?? `Let it run ${hooks.length === 1 ? "a command" : `${hooks.length} commands`} on ${thisComputer} while Kode works`}</span>
            </button>
            {hookBusy ? <Loader2 size={13} className="animate-spin text-muted-foreground" /> : null}
            <Switch checked={plugin.hooksAllowed} disabled={!plugin.enabled || hookBusy} onCheckedChange={(on) => void toggleHooks(on)} aria-label={`Let ${plugin.name} run commands`} />
          </div>
          {showHooks ? (
            <ul className="space-y-1.5 border-t border-edge px-3.5 py-2.5">
              {hooks.map((hook, index) => (
                <li key={index} className="text-label">
                  <span className="text-muted-foreground">{hook.event}</span>
                  <span className="block font-mono break-all">{hook.command}</span>
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
