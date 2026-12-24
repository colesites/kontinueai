import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useClerk, useUser } from "@clerk/clerk-react";
import {
  Archive,
  ArrowLeft,
  ArrowUpRight,
  Bell,
  Bot,
  CalendarCheck,
  CalendarClock,
  Camera,
  ChevronRight,
  Code2,
  ExternalLink,
  Gauge,
  GitBranch,
  HardDrive,
  Home,
  Keyboard,
  Laptop,
  ListChecks,
  LogOut,
  type LucideIcon,
  Megaphone,
  MessageSquareText,
  MonitorSmartphone,
  Moon,
  Palette,
  Plug,
  RotateCcw,
  Puzzle,
  Search,
  SquareTerminal,
  Sun,
  Telescope,
  Trash2,
  UserRound,
  X,
} from "lucide-react";
import { useTheme } from "@/components/theme/theme-provider";
import { Switch } from "@/components/ui/switch";
import { RemoteControlSection } from "./RemoteControlSection";
import { AgentsPage } from "./agents/AgentsPage";
import { UsageSection } from "./UsageSection";
import { DiffsCard, GeneralSection, NotificationsSection, restoreGeneralDefaults } from "./GeneralSection";
import { PersonalizationSection } from "./PersonalizationSection";
import { ShortcutsSection } from "./ShortcutsSection";
import { SnapshotsSection } from "./SnapshotsSection";
import { SourceControlSection } from "./SourceControlSection";
import { StorageSection } from "./StorageSection";
import { TerminalEditorSection } from "./TerminalEditorSection";
import { Card, LinkButton, openExternal, PillButton, Row, Segmented, Tag } from "./settings-ui";
import { useGettingStarted } from "@/components/getting-started/steps";
import { openGettingStarted } from "@/lib/getting-started";
import { useKodeWorkspace, type SettingsNavTab } from "@/lib/kode-workspace";
import {
  resetSettings,
  updateSettings,
  useAppSettings,
  type InterfaceFont,
  type TextSize,
} from "@/lib/app-settings";
import { AGENTS, type AgentDefinition } from "@repo/ai/lib/agents";
import { usePlanTier } from "@/hooks/use-plan-tier";
import { cn } from "@/lib/utils";
import { isMac } from "@/lib/platform";

const WEB_APP = "https://chat.kontinueai.com";

export interface SettingsViewProps {
  onBack: () => void;
  initialTab?: SettingsNavTab | string;
}

type NavItem = {
  id: SettingsNavTab;
  label: string;
  icon: LucideIcon;
  /** Extra words the settings search matches. */
  keywords?: string;
};

const NAV_GROUPS: { label: string | null; items: NavItem[] }[] = [
  {
    label: null,
    items: [
      { id: "general", label: "General", icon: Home, keywords: "send enter navigator delete version about privacy update" },
    ],
  },
  {
    label: "Agents",
    items: [
      { id: "providers", label: "Agents", icon: Bot, keywords: "accounts model mode permissions reasoning fast default chat terminal providers claude codex cursor gemini opencode api key byok cli models subscription sign in" },
      { id: "personalization", label: "Personalization", icon: MessageSquareText, keywords: "about me name custom instructions style concise memory remember forget agents.md claude.md kode.md permissions always allow" },
      { id: "agents", label: "Chat agents", icon: Telescope, keywords: "research code marketing planner specialist" },
    ],
  },
  {
    label: "Connections",
    items: [
      { id: "remote", label: "Remote control", icon: MonitorSmartphone, keywords: "phone mobile web remote away anywhere qr pair approve" },
    ],
  },
  {
    label: "Workspace",
    items: [
      { id: "source-control", label: "Git and review", icon: GitBranch, keywords: "git github gitlab bitbucket pull request pr merge auto-fix ci diff whitespace source control" },
      { id: "terminal", label: "Terminal and editor", icon: SquareTerminal, keywords: "shell font size cursor scrollback copy format on save wrap minimap tags" },
      { id: "storage", label: "Worktrees and storage", icon: HardDrive, keywords: "worktrees disk space cleanup delete" },
      ...(isMac ? [{ id: "snapshots" as const, label: "Snapshots", icon: Camera, keywords: "screenshot screen capture accessibility" }] : []),
    ],
  },
  {
    label: "App",
    items: [
      { id: "appearance", label: "Appearance", icon: Palette, keywords: "dark light theme font zoom animation text size motion" },
      { id: "notifications", label: "Notifications", icon: Bell, keywords: "alerts sound toast reminders limit resume" },
      { id: "shortcuts", label: "Keyboard shortcuts", icon: Keyboard, keywords: "keybindings hotkeys keys" },
      { id: "data", label: "Data", icon: Archive, keywords: "archive archived clear" },
    ],
  },
];

/** Pages of their own on the rail that people look for in settings. */
const ELSEWHERE: Record<string, { tab: string; label: string; icon: LucideIcon }[]> = {
  Agents: [
    { tab: "skills", label: "Plugins and skills", icon: Puzzle },
    { tab: "scheduled", label: "Automations", icon: CalendarClock },
  ],
  Connections: [{ tab: "mcp", label: "Apps and MCP servers", icon: Plug }],
};

/** Under the list, always in reach. */
const FOOTER: NavItem[] = [
  { id: "usage", label: "Usage", icon: Gauge, keywords: "limits credits billing plan" },
  { id: "account", label: "Account", icon: UserRound, keywords: "sign out plan billing profile" },
];

const NAV: NavItem[] = [...NAV_GROUPS.flatMap((group) => group.items), ...FOOTER];

/** Settings pages, for the command palette. */
export const SETTINGS_PAGES = NAV.map(({ id, label, icon, keywords }) => ({ id, label, icon, keywords: keywords ?? "" }));

// Older ids used by openSettings() callers.
const ALIASES: Record<string, SettingsNavTab> = {
  byok: "providers",
  models: "providers",
  keybindings: "shortcuts",
  archive: "data",
  git: "source-control",
  worktrees: "storage",
  memory: "personalization",
  permissions: "personalization",
};

function normalizeTab(tab: string | undefined): SettingsNavTab {
  if (!tab) return "general";
  if (ALIASES[tab]) return ALIASES[tab];
  return NAV.some((item) => item.id === tab) ? (tab as SettingsNavTab) : "general";
}

function NavButton({ item, active, onClick, end }: { item: NavItem; active: boolean; onClick: () => void; end?: ReactNode }) {
  const Icon = item.icon;
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={cn(
        "flex h-[34px] w-full items-center gap-2.5 rounded-lg px-3 text-left text-body transition-colors",
        active ? "bg-selected text-foreground" : "text-muted-foreground row-hover hover:text-foreground",
      )}
    >
      <Icon size={15} strokeWidth={1.6} className="shrink-0" />
      <span className="min-w-0 flex-1 truncate">{item.label}</span>
      {end}
    </button>
  );
}

export function SettingsView({ onBack, initialTab }: SettingsViewProps) {
  const [active, setActive] = useState<SettingsNavTab>(() => normalizeTab(initialTab));
  const [agentId, setAgentId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const mainRef = useRef<HTMLElement>(null);
  const progress = useGettingStarted();

  useEffect(() => setActive(normalizeTab(initialTab)), [initialTab]);
  // Block body on purpose: Chromium (WebView2 on Windows) returns a Promise from
  // scrollTo, and an arrow that returns it would hand React a Promise as the
  // effect's cleanup, which crashes ("m is not a function") on the next change.
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 });
  }, [active, agentId]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const typing =
        event.target instanceof HTMLElement &&
        (event.target.tagName === "INPUT" || event.target.tagName === "TEXTAREA");
      if (event.key === "Escape") {
        // Let open menus and dialogs close first.
        if (document.querySelector("[data-radix-popper-content-wrapper], [role=dialog], [role=alertdialog]")) return;
        event.preventDefault();
        if (agentId) setAgentId(null);
        else onBack();
      } else if (event.key === "/" && !typing) {
        event.preventDefault();
        searchRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onBack, agentId]);

  const visibleGroups = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return NAV_GROUPS;
    const hits = NAV.filter((item) => `${item.label} ${item.keywords ?? ""}`.toLowerCase().includes(needle));
    return hits.length ? [{ label: null, items: hits }] : [];
  }, [query]);

  const current = NAV.find((item) => item.id === active) ?? NAV[0];
  const { kodeProviders } = useAppSettings();
  const { openSettings } = useKodeWorkspace();
  const agent = active === "providers" ? kodeProviders.find((instance) => instance.id === agentId) : undefined;
  const go = (id: SettingsNavTab) => {
    setActive(id);
    setAgentId(null);
  };

  return (
    <section aria-label="Settings" className="absolute inset-0 z-40 flex bg-chrome text-foreground">
      <div className="flex w-64 shrink-0 flex-col">
        <div data-tauri-drag-region className="h-10 shrink-0" />
        <div className="flex min-h-0 flex-1 flex-col border-l border-edge">
          <div className="space-y-2 px-2.5 pb-3">
            <button
              type="button"
              onClick={onBack}
              className="flex h-8 w-full items-center gap-2.5 rounded-lg px-3 text-body text-muted-foreground transition-colors row-hover hover:text-foreground"
            >
              <ArrowLeft size={15} strokeWidth={1.6} />
              Back to app
            </button>
            <div className="flex h-8 items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
              <Search size={14} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
              <input
                ref={searchRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  const first = visibleGroups[0]?.items[0];
                  if (e.key === "Enter" && first) go(first.id);
                }}
                placeholder="Search settings"
                aria-label="Search settings"
                className="w-full min-w-0 bg-transparent text-body outline-none placeholder:text-faint"
              />
            </div>
          </div>

          <nav aria-label="Settings pages" className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
            {visibleGroups.map((group) => (
              <div key={group.label ?? "top"} className="mb-4">
                {group.label ? <p className="flex h-7 items-center px-3 text-label text-faint">{group.label}</p> : null}
                {group.items.map((item) => (
                  <NavButton key={item.id} item={item} active={item.id === active} onClick={() => go(item.id)} />
                ))}
                {(query ? [] : (ELSEWHERE[group.label ?? ""] ?? [])).map(({ tab, label, icon: Icon }) => (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => {
                      onBack();
                      openSettings(tab);
                    }}
                    className="group/link flex h-[34px] w-full items-center gap-2.5 rounded-lg px-3 text-left text-body text-muted-foreground transition-colors row-hover hover:text-foreground"
                  >
                    <Icon size={15} strokeWidth={1.6} className="shrink-0" />
                    <span className="min-w-0 flex-1 truncate">{label}</span>
                    <ArrowUpRight size={13} className="text-faint opacity-0 group-hover/link:opacity-100" />
                  </button>
                ))}
              </div>
            ))}
            {visibleGroups.length === 0 ? <p className="px-3 py-2 text-label text-muted-foreground">No matching settings.</p> : null}
          </nav>
          <div className="shrink-0 border-t border-edge px-2.5 py-2">
            {FOOTER.map((item) => (
              <NavButton key={item.id} item={item} active={item.id === active} onClick={() => go(item.id)} />
            ))}
            <button
              type="button"
              onClick={openGettingStarted}
              className="flex h-[34px] w-full items-center gap-2.5 rounded-lg px-3 text-left text-body text-muted-foreground transition-colors row-hover hover:text-foreground"
            >
              <ListChecks size={15} strokeWidth={1.6} />
              <span className="flex-1">Getting started</span>
              <span className="tnum text-label text-faint">
                {progress.done}/{progress.total}
              </span>
            </button>
          </div>
        </div>
      </div>

      <div className="flex min-w-0 flex-1 flex-col">
        <div data-tauri-drag-region className="h-10 shrink-0" />
        <div className="flex min-h-0 flex-1 flex-col rounded-tl-xl border-t border-b border-l border-edge bg-pane">
          <header className="flex h-12 shrink-0 items-center gap-2 pr-3 pl-5 text-body">
            <span className="text-muted-foreground">Settings</span>
            <ChevronRight size={13} className="text-faint" />
            {agent ? (
              <>
                <button type="button" onClick={() => setAgentId(null)} className="text-muted-foreground hover:text-foreground">
                  {current.label}
                </button>
                <ChevronRight size={13} className="text-faint" />
              </>
            ) : null}
            <span className="flex-1 truncate font-medium">{agent?.label ?? current.label}</span>
            {active === "general" ? (
              <LinkButton onClick={restoreGeneralDefaults}>
                <RotateCcw size={12} />
                Restore defaults
              </LinkButton>
            ) : null}
            <button type="button" aria-label="Close settings" title="Close (Esc)" onClick={onBack} className="grid size-8 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground">
              <X size={16} strokeWidth={1.7} />
            </button>
          </header>
          <main ref={mainRef} className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
            <div className={cn("mx-auto w-full px-8 pt-6 pb-20", active === "providers" || active === "shortcuts" ? "max-w-[960px]" : "max-w-[844px]")}>
              {agent ? null : <h1 className="mb-8 text-[22px] font-semibold tracking-tight">{current.label}</h1>}
              {active === "general" && <GeneralSection />}
              {active === "personalization" && <PersonalizationSection />}
              {active === "appearance" && <AppearanceSection />}
              {active === "notifications" && <NotificationsSection />}
              {active === "shortcuts" && <ShortcutsSection />}
              {active === "snapshots" && <SnapshotsSection onOpenShortcuts={() => setActive("shortcuts")} />}
              {active === "usage" && <UsageSection />}
              {active === "providers" && <AgentsPage openId={agentId} onOpen={setAgentId} onClose={onBack} />}
              {active === "agents" && <AgentsSection onClose={onBack} />}
              {active === "source-control" && (
                <>
                  <SourceControlSection onClose={onBack} />
                  <DiffsCard />
                </>
              )}
              {active === "storage" && <StorageSection />}
              {active === "terminal" && <TerminalEditorSection />}
              {active === "remote" && <RemoteControlSection />}
              {active === "account" && <AccountSection />}
              {active === "data" && <DataSection />}
            </div>
          </main>
        </div>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

const THEMES = [
  { value: "system", label: "System", icon: Laptop },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
] as const;

function ThemePreview({ kind }: { kind: "system" | "light" | "dark" }) {
  const pane = (dark: boolean) => (
    <div className={cn("flex h-full flex-1 gap-1 p-1.5", dark ? "bg-black" : "bg-[#fafafa]")}>
      <div className={cn("w-1/4 rounded-[4px]", dark ? "bg-white/[0.06]" : "bg-black/[0.06]")} />
      <div className="flex flex-1 flex-col gap-1">
        <div className={cn("h-1.5 w-2/3 rounded-full", dark ? "bg-white/20" : "bg-black/15")} />
        <div className={cn("h-1.5 w-1/2 rounded-full", dark ? "bg-white/10" : "bg-black/10")} />
        <div className="mt-auto h-2.5 rounded-full bg-foreground/70" />
      </div>
    </div>
  );
  return (
    <div className="flex h-24 w-full overflow-hidden rounded-lg border border-edge">
      {kind === "system" ? (
        <>
          {pane(false)}
          {pane(true)}
        </>
      ) : (
        pane(kind === "dark")
      )}
    </div>
  );
}

function AppearanceSection() {
  const { theme, setTheme } = useTheme();
  const settings = useAppSettings();

  return (
    <>
      <Card title="Theme">
        <div role="radiogroup" aria-label="Theme" className="grid grid-cols-3 gap-3 p-4">
          {THEMES.map((option) => {
            const selected = theme === option.value;
            const Icon = option.icon;
            return (
              // biome-ignore lint/a11y/useSemanticElements: the whole picture is the choice
              <button
                key={option.value}
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => setTheme(option.value)}
                className={cn("rounded-2xl border p-2 text-left transition-colors", selected ? "border-foreground" : "border-edge hover:border-edge-strong")}
              >
                <ThemePreview kind={option.value} />
                <span className="flex items-center gap-2 px-1 pt-2 pb-0.5 text-body font-medium">
                  <Icon size={13} className="text-muted-foreground" />
                  {option.label}
                </span>
              </button>
            );
          })}
        </div>
      </Card>

      <Card title="Text">
        <Row label="Interface font" description="System uses San Francisco. Figtree is Kontinue's rounded typeface.">
          <Segmented<InterfaceFont>
            value={settings.interfaceFont}
            options={[
              { value: "system", label: "System" },
              { value: "figtree", label: "Figtree" },
            ]}
            onChange={(value) => updateSettings({ interfaceFont: value })}
          />
        </Row>
        <Row label="Text size" description="Scales all text and controls in the app.">
          <Segmented<TextSize>
            value={settings.textSize}
            options={[
              { value: "small", label: "Small" },
              { value: "default", label: "Default" },
              { value: "large", label: "Large" },
            ]}
            onChange={(value) => updateSettings({ textSize: value })}
          />
        </Row>
      </Card>

      <Card title="Motion">
        <Row label="Reduce motion" description="Turn off animations and transitions.">
          <Switch
            checked={settings.reduceMotion}
            onCheckedChange={(checked) => updateSettings({ reduceMotion: checked })}
          />
        </Row>
      </Card>
    </>
  );
}

const AGENT_ICONS: Record<string, typeof Bot> = { Telescope, Code2, Megaphone, CalendarCheck, Bot };

function AgentsSection({ onClose }: { onClose: () => void }) {
  const { createChatRecord, setActiveTab, selectChat } = useKodeWorkspace();
  const [starting, setStarting] = useState<string | null>(null);

  const start = async (agent: AgentDefinition) => {
    setStarting(agent.id);
    try {
      const chatId = await createChatRecord({ title: agent.name });
      onClose();
      setActiveTab("home");
      selectChat(chatId);
    } catch (err) {
      console.error("[Settings] Could not start agent chat:", err);
    } finally {
      setStarting(null);
    }
  };

  return (
    <Card>
      {AGENTS.map((agent) => {
        const Icon = AGENT_ICONS[agent.icon] ?? Bot;
        return (
          <div key={agent.id} className="flex items-center gap-3.5 px-5 py-3">
            <span className="grid size-8 shrink-0 place-items-center rounded-lg border border-edge bg-pane text-muted-foreground">
              <Icon size={15} strokeWidth={1.7} />
            </span>
            <div className="min-w-0 flex-1" title={agent.capabilities.join(", ")}>
              <p className="text-body font-medium">{agent.name}</p>
              <p className="mt-0.5 truncate text-label text-muted-foreground">{agent.description}</p>
            </div>
            <PillButton onClick={() => void start(agent)} disabled={starting === agent.id}>
              {starting === agent.id ? "Starting" : "New chat"}
            </PillButton>
          </div>
        );
      })}
    </Card>
  );
}

const PLAN_LABEL: Record<string, string> = {
  free: "Free",
  starter: "Starter",
  plus: "Plus",
  pro: "Pro",
  max: "Max",
};

function AccountSection() {
  const { user } = useUser();
  const { signOut } = useClerk();
  const plan = usePlanTier();
  const email = user?.primaryEmailAddress?.emailAddress;

  return (
    <>
      <Card>
        <div className="flex items-center gap-3.5 px-5 py-3.5">
          {user?.imageUrl ? (
            <img src={user.imageUrl} alt="" className="size-10 rounded-full object-cover" />
          ) : (
            <div className="grid size-10 place-items-center rounded-full bg-selected text-lead font-medium">
              {(user?.fullName ?? email ?? "?").slice(0, 1).toUpperCase()}
            </div>
          )}
          <div className="min-w-0 flex-1">
            <p className="truncate text-lead font-semibold">{user?.fullName || "Your account"}</p>
            <p className="truncate text-label text-muted-foreground">{email}</p>
          </div>
          <Tag tone="strong">{PLAN_LABEL[plan] ?? plan}</Tag>
        </div>
      </Card>

      <Card>
        <Row label="Plan and billing" description="Change plan, payment method or invoices.">
          <PillButton onClick={() => openExternal(`${WEB_APP}/pricing`)}>
            {plan === "free" ? "Upgrade" : "Manage"}
            <ExternalLink size={11} className="opacity-60" />
          </PillButton>
        </Row>
        <Row label="Profile and security" description="Name, email, password and sessions.">
          <PillButton onClick={() => openExternal(`${WEB_APP}/settings`)}>
            Open on web
            <ExternalLink size={11} className="opacity-60" />
          </PillButton>
        </Row>
        <Row label="Sign out" description="Signs out of Kontinue on this device.">
          <PillButton tone="danger" onClick={() => void signOut()}>
            <LogOut size={12} />
            Sign out
          </PillButton>
        </Row>
      </Card>
    </>
  );
}

// Local keys this app writes. Clearing them never touches account data.
const LOCAL_KEYS = [
  "kontinue:kode-import-context:v1",
  "kontinue.favorite-models",
  "kontinue.panel.width",
  "kontinue.panel.tab",
];

function DataSection() {
  const { archivedChats: archived, setChatArchived, deleteChat } = useKodeWorkspace();
  const [confirmClear, setConfirmClear] = useState(false);
  const [cleared, setCleared] = useState(false);

  const clearLocal = () => {
    for (const key of LOCAL_KEYS) {
      try {
        localStorage.removeItem(key);
      } catch {
        // ignore
      }
    }
    resetSettings();
    setConfirmClear(false);
    setCleared(true);
  };

  return (
    <>
      <Card title={<>Archived <span className="tnum ml-1 text-label font-normal text-faint">{archived.length || ""}</span></>}>
        {archived.length === 0 ? (
          <p className="px-5 py-3.5 text-body text-muted-foreground">Nothing archived. Archive a chat from its menu in the sidebar.</p>
        ) : (
          archived.map((chat) => (
            <div key={chat.id} className="flex items-center gap-3 px-5 py-2.5">
              <div className="min-w-0 flex-1">
                <p className="truncate text-body font-medium">{chat.title}</p>
                <p className="mt-0.5 text-label text-muted-foreground">
                  {chat.kind === "kode" ? "Thread" : "Chat"}, {new Date(chat.updatedAt).toLocaleDateString()}
                </p>
              </div>
              <PillButton onClick={() => void setChatArchived(chat.id, chat.kind, false)}>Restore</PillButton>
              <button
                type="button"
                title="Delete permanently"
                aria-label={`Delete ${chat.title}`}
                onClick={() => void deleteChat(chat.id, chat.kind)}
                className="grid size-7 place-items-center rounded-lg text-faint row-hover hover:text-danger"
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))
        )}
      </Card>

      <Card title="This device">
        <Row
          label="Clear local data"
          description={
            cleared
              ? "Cleared. Preferences are back to their defaults."
              : "Puts preferences, favorite models and the layout back to how they came. Your chats and account stay."
          }
        >
          {confirmClear ? (
            <div className="flex items-center gap-1.5">
              <PillButton onClick={() => setConfirmClear(false)}>Cancel</PillButton>
              <PillButton tone="danger" onClick={clearLocal}>
                Clear
              </PillButton>
            </div>
          ) : (
            <PillButton tone="danger" onClick={() => setConfirmClear(true)}>
              Clear
            </PillButton>
          )}
        </Row>
      </Card>
    </>
  );
}
