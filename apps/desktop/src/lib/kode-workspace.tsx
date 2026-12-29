import { deviceStore } from "@/lib/device-store";
import { type PluginsTabId, setPluginsTab } from "./plugins-tab";
import { mergeWorkspaces, readSharedWorkspace, writeSharedWorkspace } from "./kode-shared-workspace";
import { quickTitle } from "@/lib/kode-chat-title";
import { resolveFolderForPath } from "./kode-import-remote";
import { open } from "@tauri-apps/plugin-dialog";
import { confirm } from "@/lib/confirm";
import { focusMessageBox } from "./kode-panel";
import { getSettings } from "./app-settings";
import { homeDir } from "@tauri-apps/api/path";
import type { LanguageModelUsage } from "ai";
import { useConvexAuth, useConvexConnectionState, useMutation, useQuery } from "convex/react";
import { useStableUserId } from "@/hooks/use-stable-user-id";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
  useRef,
} from "react";

import {
  api,
  type HomeConvexChat,
  type HomeConvexProject,
  type KodeConvexChat,
} from "@/lib/convex-api";
import { removeImportContext } from "@/lib/kode-import";

// Projects are LOCAL imported folders (stored on this machine), and the
// chat → folder grouping is kept locally too. Chats themselves live in Convex.
const FOLDERS_KEY = "kontinue:kode-folders:v1";
const CHAT_FOLDER_KEY = "kontinue:kode-chat-folder:v1";
const SHARED_MIGRATED_KEY = "kontinue:kode-shared-workspace:v1";

export type KodeFolder = { id: string; name: string; path: string };

function loadJSON<T>(key: string, fallback: T): T {
  try {
    const raw = deviceStore.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

// View-model message shape used by the chat view. Reasoning / usage / status are
// ephemeral (not persisted in Convex) and only live for the current session.
export type KodeWorkspaceMessage = {
  id: string;
  role: "user" | "assistant";
  content: string;
  modelId: string;
  createdAt?: number;
  reasoning?: string;
  status?: "thinking" | "complete" | "error";
  usage?: LanguageModelUsage;
};

// A project is a local imported folder (or Convex project in Home tab).
export type KodeProject = {
  id: string;
  name: string;
  hue: string;
  path: string;
};

export type KodeChat = {
  id: string;
  title: string;
  projectId: string | null;
  updatedAt: number;
  pinnedAt: number | null;
  archived: boolean;
  /** Where an imported chat came from (synced across devices by Convex). */
  importSource?: KodeConvexChat["importSource"];
  /** Made here and never written in. */
  unused?: boolean;
};

/** Every screen on the rail. */
export type KodeTab =
  | "kode"
  | "notifications"
  | "automations"
  | "plugins"
  | "design"
  | "home"
  | "canvas"
  | "tasks"
  | "assistant";

/** Screens about your code: they use local project folders and Kode threads.
 *  The others use your Kontinue chats and cloud projects. */
const CODE_TABS: ReadonlySet<KodeTab> = new Set<KodeTab>(["kode", "notifications", "automations", "plugins", "design"]);

const LAST_TAB_KEY = "kontinue.last-tab";
const ALL_TABS: readonly string[] = ["kode", "notifications", "automations", "plugins", "design", "home", "canvas", "tasks", "assistant"];

function lastTab(): KodeTab {
  try {
    const saved = deviceStore.getItem(LAST_TAB_KEY);
    return saved && ALL_TABS.includes(saved) ? (saved as KodeTab) : "kode";
  } catch {
    return "kode";
  }
}

export type KodeImportInput = {
  title: string;
  provider: string;
  sessionId: string;
  projectPath?: string | null;
  lastActivity?: number | null;
  model?: string | null;
  messages: {
    role: "user" | "assistant" | "system";
    content: string;
    timestamp?: number | null;
  }[];
  folderId?: string | null;
};

export type SettingsNavTab =
  | "general"
  | "providers"
  | "agents"
  | "personalization"
  | "remote"
  | "source-control"
  | "storage"
  | "terminal"
  | "snapshots"
  | "appearance"
  | "notifications"
  | "shortcuts"
  | "usage"
  | "account"
  | "data";

type KodeWorkspaceContextValue = {
  activeTab: KodeTab;
  setActiveTab: (tab: KodeTab) => void;
  isSettingsOpen: boolean;
  settingsTab: SettingsNavTab;
  openSettings: (tab?: string) => void;
  closeSettings: () => void;
  projects: KodeProject[];
  chats: KodeChat[];
  chatsLoading: boolean;
  activeChatId: string | null;
  draftProjectId: string | null;
  /** Counts Kode threads being opened or started, so a pane showing a file returns to the chat. */
  chatOpens: number;
  /** Point at the thread (or new thread) the pane in focus holds, without bringing it to the front. */
  followThread: (chatId: string | null, draftProjectId: string | null) => void;
  /** This is the chat you are looking at: the pane in focus, on screen. */
  inFront: boolean;
  importFolder: () => Promise<void>;
  removeFolder: (folderId: string) => void;
  /** Reuse a folder for `path`, or add it and return its new local id. */
  ensureFolder: (path: string) => string;
  /** Persist a normalized imported coding session as a Kode chat. */
  importKodeSession: (input: KodeImportInput) => Promise<string>;
  /** Append new turns from a previously imported coding session. */
  appendImportedMessages: (input: {
    chatId: string;
    expectedMessageCount: number;
    model?: string | null;
    messages: KodeImportInput["messages"];
  }) => Promise<number>;
  /** Without an id, Kode keeps the current project; null means no project. */
  newChat: (projectId?: string | null) => void;
  selectChat: (chatId: string) => void;
  createProjectRecord: (input: {
    name: string;
    description?: string;
  }) => Promise<string>;
  renameProjectRecord: (
    projectId: string,
    name: string,
    description?: string,
  ) => Promise<void>;
  createChatRecord: (input: {
    title: string;
    projectId?: string | null;
  }) => Promise<string>;
  createKodeChatRecord: (input: {
    title: string;
    projectId?: string | null;
  }) => Promise<string>;
  /** Put these chats under a local folder (project moved from another machine). */
  assignChatsToFolder: (chatIds: string[], folderId: string) => void;
  /** Local project folders (independent of the active tab). */
  folders: { id: string; name: string; path: string }[];
  /** Kode chats (independent of the active tab). */
  kodeChats: KodeChat[];
  /** False until your account's Kode threads have arrived: `kodeChats` is empty, not known to be. */
  kodeChatsLoaded: boolean;
  /** A message in a Kode chat, whatever screen is open. */
  addKodeMessageRecord: KodeWorkspaceContextValue["addMessageRecord"];
  addMessageRecord: (input: {
    chatId: string;
    role: "user" | "assistant";
    content: string;
    model?: string;
    tokens?: number;
    sources?: { title: string; url: string; snippet?: string }[];
    /** Home: how the answer was looked up on the web. */
    research?: "search" | "deep" | "research";
    todos?: { title: string; description?: string; status: string }[];
  }) => Promise<string>;
  togglePinChat: (chatId: string, pinned: boolean) => Promise<void>;
  archiveChat: (chatId: string, archived: boolean) => Promise<void>;
  archiveKodeChat: (chatId: string, archived: boolean) => Promise<void>;
  /** `confirm: false` skips Settings' delete confirmation (temporary chats). */
  deleteChat: (chatId: string, kind?: "home" | "kode", options?: { confirm?: boolean }) => Promise<void>;
  /** Archived chats from both Chat and Kode (Settings → Data). */
  archivedChats: { id: string; title: string; updatedAt: number; kind: "home" | "kode" }[];
  setChatArchived: (chatId: string, kind: "home" | "kode", archived: boolean) => Promise<void>;
  renameChat: (chatId: string, title: string, kind?: "home" | "kode") => Promise<void>;
  rewindAfter: (messageId: string) => Promise<void>;
};

const KodeWorkspaceContext = createContext<KodeWorkspaceContextValue | null>(
  null,
);

export function KodeWorkspaceProvider({ children }: { children: ReactNode }) {
  const [activeTab, setTab] = useState<KodeTab>(lastTab);
  const inCode = CODE_TABS.has(activeTab);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  // Settings covers the screen you were on, so going to a screen closes it.
  const tabRef = useRef(activeTab);
  const setActiveTab = useCallback((tab: KodeTab) => {
    // Right away, so "go to Kode, then open this chat" works in one click.
    tabRef.current = tab;
    setTab(tab);
    setIsSettingsOpen(false);
    try {
      deviceStore.setItem(LAST_TAB_KEY, tab);
    } catch {
      // It opens on Kode next time.
    }
  }, []);
  const [settingsTab, setSettingsTab] = useState<SettingsNavTab>("general");

  const openSettings = useCallback((tab?: string) => {
    if (tab) {
      // These have screens of their own on the rail.
      const plugins: Record<string, PluginsTabId> = { connectors: "connectors", integrations: "connectors", mcp: "connectors", customize: "plugins", plugins: "plugins", skills: "skills" };
      if (plugins[tab]) {
        setPluginsTab(plugins[tab]);
        setActiveTab("plugins");
        return;
      }
      if (tab === "scheduled" || tab === "schedule" || tab === "webhooks") {
        setActiveTab("automations");
        return;
      }
      setSettingsTab(tab as SettingsNavTab);
    }
    setIsSettingsOpen(true);
  }, [setActiveTab]);

  const closeSettings = useCallback(() => {
    setIsSettingsOpen(false);
  }, []);

  const [activeHomeChatId, setActiveHomeChatId] = useState<string | null>(null);
  const [activeKodeChatId, setActiveKodeChatId] = useState<string | null>(null);
  const activeChatId = activeTab === "home" ? activeHomeChatId : activeKodeChatId;
  const [draftProjectId, setDraftProjectId] = useState<string | null>(null);
  const [chatOpens, setChatOpens] = useState(0);
  const chatOpened = useCallback(() => setChatOpens((count) => count + 1), []);
  const foldersRef = useRef<KodeFolder[]>([]);
  const [folders, setFolders] = useState<KodeFolder[]>(() =>
    loadJSON<KodeFolder[]>(FOLDERS_KEY, []),
  );
  foldersRef.current = folders;
  const chatFolderRef = useRef<Record<string, string>>({});
  // chatId → local folder id
  const [chatFolder, setChatFolder] = useState<Record<string, string>>(() =>
    loadJSON<Record<string, string>>(CHAT_FOLDER_KEY, {}),
  );
  chatFolderRef.current = chatFolder;

  // Queries: Home tab uses `chats` table + `projects` table; Kode tab uses `kodeChats` table + local folders
  const homeChatsQuery = useQuery(api.chats.getUserChats, {});
  const kodeChatsQuery = useQuery(api.kode.getUserChats, {});
  const homeProjectsQuery = useQuery(api.projects.listProjects, {});
  const userId = useStableUserId();
  const { isAuthenticated } = useConvexAuth();
  const { isWebSocketConnected } = useConvexConnectionState();
  const [lastLists, setLastLists] = useState<{ userId: string; home?: typeof homeChatsQuery; kode?: typeof kodeChatsQuery; projects?: typeof homeProjectsQuery } | null>(null);
  const live = isAuthenticated && isWebSocketConnected;
  useEffect(() => {
    if (!userId) {
      setLastLists(null);
      return;
    }
    if (!live) return;
    setLastLists((previous) => {
      const last = previous?.userId === userId ? previous : { userId };
      const home = homeChatsQuery ?? last.home;
      const kode = kodeChatsQuery ?? last.kode;
      const projects = homeProjectsQuery ?? last.projects;
      if (last === previous && home === last.home && kode === last.kode && projects === last.projects) return previous;
      return { userId, home, kode, projects };
    });
  }, [userId, live, homeChatsQuery, kodeChatsQuery, homeProjectsQuery]);
  const fallbackLists = userId === lastLists?.userId ? lastLists : null;
  const convexHomeChats = live ? (homeChatsQuery ?? fallbackLists?.home) : fallbackLists?.home;
  const convexKodeChats = live ? (kodeChatsQuery ?? fallbackLists?.kode) : fallbackLists?.kode;
  const convexHomeProjects = live ? (homeProjectsQuery ?? fallbackLists?.projects) : fallbackLists?.projects;

  // Mutations for Home tab (chats / messages / projects)
  const createHomeChat = useMutation(api.chats.createChat);
  const createHomeProject = useMutation(api.projects.createProject);
  const updateHomeProject = useMutation(api.projects.updateProject);
  const addHomeMessage = useMutation(api.messages.addMessage);
  const toggleHomeChatPin = useMutation(api.chats.toggleChatPin);
  const setHomeChatArchived = useMutation(api.chats.setChatArchived);
  const updateHomeChatTitle = useMutation(api.chats.updateChatTitle);
  const deleteHomeChatMutation = useMutation(api.chats.deleteChat);

  // Mutations for Kode tab (kodeChats / kodeMessages)
  const createKodeChat = useMutation(api.kode.createChat);
  const importKodeSessionMutation = useMutation(api.kode.importSession);
  const appendImportedMessagesMutation = useMutation(
    api.kode.appendImportedMessages,
  );
  const addKodeMessage = useMutation(api.kode.addMessage);
  const toggleKodeChatPin = useMutation(api.kode.toggleChatPin);
  const setKodeChatArchived = useMutation(api.kode.setChatArchived);
  const updateKodeChatTitle = useMutation(api.kode.updateChatTitle);
  const deleteKodeChatMutation = useMutation(api.kode.deleteChat);
  const deleteKodeMessagesAfter = useMutation(api.kode.deleteMessagesAfter);

  // Shared project list (every copy of the app): merge this copy's list in
  // once, then the shared file is the source of truth for both.
  const sharedLoaded = useRef(false);
  useEffect(() => {
    let cancelled = false;
    void readSharedWorkspace().then((shared) => {
      if (cancelled) return;
      const local = { folders: foldersRef.current, chatFolder: chatFolderRef.current };
      const migrated = deviceStore.getItem(SHARED_MIGRATED_KEY) === "1";
      const next = shared ? (migrated ? mergeWorkspaces(shared, { folders: [], chatFolder: {} }) : mergeWorkspaces(shared, local)) : local;
      deviceStore.setItem(SHARED_MIGRATED_KEY, "1");
      sharedLoaded.current = true;
      setFolders(next.folders);
      setChatFolder(next.chatFolder);
      void writeSharedWorkspace(next);
    });
    return () => {
      cancelled = true;
    };
  }, []);
  useEffect(() => {
    if (sharedLoaded.current) void writeSharedWorkspace({ folders, chatFolder });
  }, [folders, chatFolder]);

  useEffect(() => {
    deviceStore.setItem(FOLDERS_KEY, JSON.stringify(folders));
  }, [folders]);
  useEffect(() => {
    deviceStore.setItem(CHAT_FOLDER_KEY, JSON.stringify(chatFolder));
  }, [chatFolder]);

  // Projects list: Home tab (and Canvas) shows Convex projects, Kode tab shows local imported folders
  const projects = useMemo<KodeProject[]>(() => {
    if (!inCode) {
      return (convexHomeProjects ?? []).map((project: HomeConvexProject) => ({
        id: project._id,
        name: project.name,
        hue: project.color ?? "var(--brand)",
        path: "",
      }));
    }
    return folders.map(folderProject);
  }, [inCode, convexHomeProjects, folders]);

  const kodeChats = useMemo<KodeChat[]>(() => {
    return (convexKodeChats ?? [])
      .filter((chat: KodeConvexChat) => !chat.archived)
      .map((chat: KodeConvexChat) => ({
        id: chat._id,
        title: chat.title,
        // On another device an imported chat has no local folder yet: match
        // the folder by path, then by name (cross-device project context).
        projectId:
          chatFolder[chat._id] ??
          resolveFolderForPath(chat.importSource?.projectPath, folders)?.id ??
          null,
        importSource: chat.importSource,
        updatedAt: chat.lastMessageAt ?? chat.updatedAt,
        pinnedAt:
          typeof chat.pinnedAt === "number" && chat.pinnedAt > 0
            ? chat.pinnedAt
            : null,
        archived: Boolean(chat.archived),
        unused: !chat.importSource && chat.createdAt === chat.lastMessageAt,
      }));
  }, [convexKodeChats, chatFolder, folders]);

  // Chats list: Home tab (and Canvas) shows `chats` table, Kode tab shows `kodeChats` table
  const chats = useMemo<KodeChat[]>(() => {
    if (!inCode) {
      return (convexHomeChats ?? [])
        .filter((chat: HomeConvexChat) => !chat.archived)
        .map((chat: HomeConvexChat) => ({
          id: chat._id,
          title: chat.title,
          projectId: chat.projectId ?? null,
          updatedAt: chat.lastMessageAt ?? chat.updatedAt,
          pinnedAt:
            typeof chat.pinnedAt === "number" && chat.pinnedAt > 0
              ? chat.pinnedAt
              : null,
          archived: Boolean(chat.archived),
        }));
    }
    return kodeChats;
  }, [inCode, convexHomeChats, kodeChats]);

  const importFolder = useCallback(async () => {
    // Settings → General → Add project starts in ("~/" when empty).
    const startDir = getSettings().addProjectDir.trim();
    const home = await homeDir().catch(() => "");
    const defaultPath = startDir ? startDir.replace(/^~(?=\/|$)/, home.replace(/\/$/, "")) : home || undefined;
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Import folder",
      defaultPath,
    });

    if (typeof selected !== "string") return;

    const path = selected;
    const name = path.split(/[\\/]/).filter(Boolean).pop() ?? path;

    // Pick the folder for the next chat outside the state updater, so it
    // can't be lost (updaters may run twice and must not set other state).
    const existing = foldersRef.current.find((folder) => folder.path === path);
    const folder: KodeFolder = existing ?? { id: `folder-${Date.now()}`, name, path };
    if (!existing) {
      setFolders((current) => (current.some((entry) => entry.path === path) ? current : [...current, folder]));
    }
    setActiveKodeChatId(null);
    setDraftProjectId(folder.id);
    chatOpened();
  }, [chatOpened]);

  const removeFolder = useCallback((folderId: string) => {
    setFolders((current) => current.filter((folder) => folder.id !== folderId));
    setChatFolder((current) => {
      const next = { ...current };
      for (const [chatId, fId] of Object.entries(next)) {
        if (fId === folderId) delete next[chatId];
      }
      return next;
    });
    setDraftProjectId((current) => (current === folderId ? null : current));
  }, []);

  // Importing a coding session may point at a folder that is not in the local
  // project list yet. Add it (idempotently) so the imported chat has a real
  // project root for file tools, and return the id to attach to the chat.
  const ensureFolder = useCallback(
    (path: string) => {
      const existing = folders.find((folder) => folder.path === path);
      if (existing) return existing.id;

      const name = path.split(/[\\/]/).filter(Boolean).pop() ?? path;
      const folder: KodeFolder = {
        id: `folder-${hashPath(path)}`,
        name,
        path,
      };
      setFolders((current) =>
        current.some((entry) => entry.path === path)
          ? current
          : [...current, folder],
      );
      return folder.id;
    },
    [folders],
  );

  const importKodeSession = useCallback(
    async (input: KodeImportInput) => {
      const chatId = await importKodeSessionMutation({
        title: toChatTitle(input.title),
        provider: input.provider,
        sessionId: input.sessionId,
        projectPath: input.projectPath ?? undefined,
        lastActivity: input.lastActivity ?? undefined,
        model: input.model ?? undefined,
        messages: input.messages.map((message) => ({
          role: message.role,
          content: message.content,
          timestamp: message.timestamp ?? undefined,
        })),
      });

      if (input.folderId) {
        const folderId = input.folderId;
        setChatFolder((current) => ({ ...current, [chatId]: folderId }));
      }

      setActiveKodeChatId(chatId);
      setDraftProjectId(null);
      setActiveTab("kode");
      chatOpened();
      return chatId;
    },
    [importKodeSessionMutation, chatOpened],
  );

  const appendImportedMessages = useCallback(
    async (input: {
      chatId: string;
      expectedMessageCount: number;
      model?: string | null;
      messages: KodeImportInput["messages"];
    }) => {
      return await appendImportedMessagesMutation({
        chatId: input.chatId as any,
        expectedMessageCount: input.expectedMessageCount,
        model: input.model ?? undefined,
        messages: input.messages.map((message) => ({
          role: message.role,
          content: message.content,
          timestamp: message.timestamp ?? undefined,
        })),
      });
    },
    [appendImportedMessagesMutation],
  );

  // In Kode, a new chat stays in the project you're in unless told otherwise.
  const currentKodeProject = useRef<string | null>(null);
  currentKodeProject.current = activeKodeChatId ? (chatFolder[activeKodeChatId] ?? null) : draftProjectId;
  const newChat = useCallback((projectId?: string | null) => {
    focusMessageBox();
    if (CODE_TABS.has(tabRef.current)) {
      setActiveKodeChatId(null);
      setDraftProjectId(projectId === undefined ? currentKodeProject.current : projectId);
      setActiveTab("kode");
      chatOpened();
    } else {
      setActiveHomeChatId(null);
      setDraftProjectId(projectId ?? null);
      setActiveTab("home");
    }
  }, [chatOpened, setActiveTab]);

  const followThread = useCallback((chatId: string | null, projectId: string | null) => {
    setActiveKodeChatId(chatId);
    setDraftProjectId(projectId);
  }, []);

  // A Kode thread always opens in Kode and a chat in Chat, wherever you are.
  const kodeChatsRef = useRef<KodeChat[]>([]);
  kodeChatsRef.current = kodeChats;
  const selectChat = useCallback((chatId: string) => {
    focusMessageBox();
    if (CODE_TABS.has(tabRef.current) || kodeChatsRef.current.some((chat) => chat.id === chatId)) {
      setActiveKodeChatId(chatId);
      setActiveTab("kode");
      chatOpened();
    } else {
      setActiveHomeChatId(chatId);
      setActiveTab("home");
    }
    setDraftProjectId(null);
  }, [chatOpened, setActiveTab]);

  const createProjectRecord = useCallback(
    async ({ name, description }: { name: string; description?: string }) => {
      const id = await createHomeProject({
        name,
        description: description?.trim() || undefined,
      });
      setDraftProjectId(id);
      return id;
    },
    [createHomeProject],
  );

  const renameProjectRecord = useCallback(
    async (projectId: string, name: string, description?: string) => {
      if (!inCode) {
        await updateHomeProject({
          projectId,
          name: name.trim(),
          description: description?.trim() || undefined,
        });
      } else {
        setFolders((current) =>
          current.map((f) => (f.id === projectId ? { ...f, name: name.trim() } : f)),
        );
      }
    },
    [inCode, updateHomeProject],
  );

  const assignChatsToFolder = useCallback((chatIds: string[], folderId: string) => {
    setChatFolder((current) => {
      const next = { ...current };
      for (const chatId of chatIds) next[chatId] = folderId;
      return next;
    });
  }, []);

  // Always a Kode chat, whatever tab is open (used by the orchestration MCP).
  const createKodeChatRecord = useCallback(
    async ({ title, projectId }: { title: string; projectId?: string | null }) => {
      const chatId = await createKodeChat({ title: toChatTitle(title) });
      if (projectId) setChatFolder((current) => ({ ...current, [chatId]: projectId }));
      return chatId as string;
    },
    [createKodeChat],
  );

  const createChatRecord = useCallback(
    async ({
      title,
      projectId,
    }: {
      title: string;
      projectId?: string | null;
    }) => {
      const chatTitle = toChatTitle(title);
      let chatId: string;

      if (!inCode) {
        chatId = await createHomeChat({
          title: chatTitle,
          provider: "manual",
          importMethod: "manual",
          messages: [],
        });
      } else {
        chatId = await createKodeChat({
          title: chatTitle,
        });
        if (projectId) {
          setChatFolder((current) => ({ ...current, [chatId]: projectId }));
        }
      }

      return chatId;
    },
    [inCode, createHomeChat, createKodeChat],
  );

  const addKodeMessageRecord = useCallback<KodeWorkspaceContextValue["addMessageRecord"]>(
    ({ chatId, role, content, model, tokens, sources, todos }) => addKodeMessage({ chatId: chatId as any, role, content, model, tokens, sources, todos }),
    [addKodeMessage],
  );

  const addMessageRecord = useCallback<KodeWorkspaceContextValue["addMessageRecord"]>(
    async (input) => {
      if (inCode) return await addKodeMessageRecord(input);
      const { chatId, role, content, model, sources, research, todos } = input;
      return await addHomeMessage({ chatId: chatId as any, role, content, model, sources, research, todos });
    },
    [inCode, addHomeMessage, addKodeMessageRecord],
  );

  const togglePinChat = useCallback(
    async (chatId: string, pinned: boolean) => {
      // Settings → General → Confirmations → Unpin confirmation.
      if (!pinned && getSettings().confirmUnpin) {
        if (!(await confirm({ title: inCode ? "Unpin this thread?" : "Unpin this chat?", action: "Unpin" }))) return;
      }
      if (!inCode) {
        await toggleHomeChatPin({ chatId: chatId as any, pinned });
      } else {
        await toggleKodeChatPin({ chatId: chatId as any, pinned });
      }
    },
    [inCode, toggleHomeChatPin, toggleKodeChatPin],
  );

  const archivedChats = useMemo(() => {
    type Raw = { _id: string; title?: string; updatedAt?: number; _creationTime?: number; archived?: boolean };
    const pick = (list: Raw[] | undefined, kind: "home" | "kode") =>
      (list ?? [])
        .filter((chat) => chat.archived)
        .map((chat) => ({ id: chat._id, title: chat.title ?? "Untitled", updatedAt: chat.updatedAt ?? chat._creationTime ?? 0, kind }));
    return [...pick(convexHomeChats as Raw[] | undefined, "home"), ...pick(convexKodeChats as Raw[] | undefined, "kode")].sort(
      (a, b) => b.updatedAt - a.updatedAt,
    );
  }, [convexHomeChats, convexKodeChats]);

  const setChatArchived = useCallback(
    async (chatId: string, kind: "home" | "kode", archived: boolean) => {
      if (kind === "home") await setHomeChatArchived({ chatId: chatId as any, archived });
      else await setKodeChatArchived({ chatId: chatId as any, archived });
    },
    [setHomeChatArchived, setKodeChatArchived],
  );

  /** Archive a Kode chat whatever tab is open (auto-archive). */
  const archiveKodeChat = useCallback(
    async (chatId: string, archived: boolean) => {
      await setKodeChatArchived({ chatId: chatId as any, archived });
    },
    [setKodeChatArchived],
  );

  const archiveChat = useCallback(
    async (chatId: string, archived: boolean) => {
      if (!inCode) {
        await setHomeChatArchived({ chatId: chatId as any, archived });
      } else {
        await setKodeChatArchived({ chatId: chatId as any, archived });
      }
    },
    [inCode, setHomeChatArchived, setKodeChatArchived],
  );

  const deleteChat = useCallback(
    async (chatId: string, kind?: "home" | "kode", options?: { confirm?: boolean }) => {
      // Settings → General → Confirmations.
      if (getSettings().confirmDelete && options?.confirm !== false) {
        if (!(await confirm({ title: (kind ?? (inCode ? "kode" : "home")) === "home" ? "Delete this chat?" : "Delete this thread?", body: "Its history goes too. This can't be undone.", action: "Delete", danger: true }))) return;
      }
      if ((kind ?? (inCode ? "kode" : "home")) === "home") {
        await deleteHomeChatMutation({ chatId: chatId as any });
        setActiveHomeChatId((current) => (current === chatId ? null : current));
      } else {
        await deleteKodeChatMutation({ chatId: chatId as any });
        setActiveKodeChatId((current) => (current === chatId ? null : current));
      }
      setChatFolder((current) => {
        if (!(chatId in current)) return current;
        const next = { ...current };
        delete next[chatId];
        return next;
      });
      removeImportContext(chatId);
    },
    [inCode, deleteHomeChatMutation, deleteKodeChatMutation],
  );

  const renameChat = useCallback(
    async (chatId: string, title: string, kind?: "home" | "kode") => {
      const clean = title.trim();
      if (!clean) return;
      if ((kind ?? (inCode ? "kode" : "home")) === "home") {
        await updateHomeChatTitle({ chatId: chatId as any, title: clean });
      } else {
        await updateKodeChatTitle({ chatId: chatId as any, title: clean });
      }
    },
    [inCode, updateHomeChatTitle, updateKodeChatTitle],
  );

  const rewindAfter = useCallback(
    async (messageId: string) => {
      await deleteKodeMessagesAfter({ messageId: messageId as any, inclusive: true });
    },
    [deleteKodeMessagesAfter],
  );

  const value = useMemo<KodeWorkspaceContextValue>(
    () => ({
      activeTab,
      setActiveTab,
      isSettingsOpen,
      settingsTab,
      openSettings,
      closeSettings,
      projects,
      chats,
      chatsLoading:
        !inCode
          ? convexHomeChats === undefined
          : convexKodeChats === undefined,
      activeChatId,
      draftProjectId,
      chatOpens,
      followThread,
      inFront: true,
      importFolder,
      removeFolder,
      ensureFolder,
      importKodeSession,
      appendImportedMessages,
      newChat,
      selectChat,
      createProjectRecord,
      renameProjectRecord,
      createChatRecord,
      createKodeChatRecord,
      assignChatsToFolder,
      folders,
      kodeChats,
      kodeChatsLoaded: convexKodeChats !== undefined,
      addMessageRecord,
      addKodeMessageRecord,
      togglePinChat,
      archiveChat,
      archiveKodeChat,
      archivedChats,
      setChatArchived,
      deleteChat,
      renameChat,
      rewindAfter,
    }),
    [
      activeTab,
      isSettingsOpen,
      settingsTab,
      openSettings,
      closeSettings,
      activeChatId,
      addMessageRecord,
      addKodeMessageRecord,
      followThread,
      archiveChat,
      archiveKodeChat,
      archivedChats,
      setChatArchived,
      chats,
      convexHomeChats,
      convexKodeChats,
      createChatRecord,
      createKodeChatRecord,
      assignChatsToFolder,
      folders,
      kodeChats,
      createProjectRecord,
      renameProjectRecord,
      deleteChat,
      draftProjectId,
      chatOpens,
      importFolder,
      ensureFolder,
      importKodeSession,
      appendImportedMessages,
      newChat,
      projects,
      removeFolder,
      renameChat,
      rewindAfter,
      selectChat,
      togglePinChat,
    ],
  );

  return (
    <KodeWorkspaceContext.Provider value={value}>
      {children}
    </KodeWorkspaceContext.Provider>
  );
}

/** One pane's chat: its own thread, and always Kode's lists, even while another screen is open. */
export function KodePaneScope({
  chatId,
  draftProjectId,
  inFront,
  onSelectChat,
  children,
}: {
  chatId: string | null;
  draftProjectId: string | null;
  inFront: boolean;
  onSelectChat: (chatId: string) => void;
  children: ReactNode;
}) {
  const outer = useKodeWorkspace();
  const { folders, kodeChats, createKodeChatRecord, addKodeMessageRecord } = outer;
  const projects = useMemo(() => folders.map(folderProject), [folders]);
  const value = useMemo<KodeWorkspaceContextValue>(
    () => ({
      ...outer,
      activeTab: "kode",
      projects,
      chats: kodeChats,
      activeChatId: chatId,
      draftProjectId,
      inFront,
      selectChat: onSelectChat,
      createChatRecord: createKodeChatRecord,
      addMessageRecord: addKodeMessageRecord,
    }),
    [outer, projects, kodeChats, chatId, draftProjectId, inFront, onSelectChat, createKodeChatRecord, addKodeMessageRecord],
  );
  return <KodeWorkspaceContext.Provider value={value}>{children}</KodeWorkspaceContext.Provider>;
}

const folderProject = ({ id, name, path }: KodeFolder): KodeProject => ({ id, name, path, hue: "var(--brand)" });

export function useKodeWorkspace() {
  const context = useContext(KodeWorkspaceContext);

  if (!context) {
    throw new Error("useKodeWorkspace must be used within KodeWorkspaceProvider");
  }

  return context;
}

// The first sentence of the message, cut at a word (see kode-chat-title.ts).
const toChatTitle = quickTitle;

/** Stable local folder id for a path (folder may not exist in the list yet). */
function hashPath(path: string) {
  let hash = 0;
  for (let index = 0; index < path.length; index += 1) {
    hash = (hash * 31 + path.charCodeAt(index)) | 0;
  }
  return `${Math.abs(hash).toString(36)}-${path.length.toString(36)}`;
}
