import { accountGroups } from "@/lib/kode-accounts";
import { kindName } from "@/lib/kode-cli";
import { AGENTS, getAgent } from "@repo/ai/lib/agents";
import { ASPECT_RATIOS, formatDuration } from "@repo/ai/lib/canvas-models";
import { KODE_DEFAULT_MODEL_ID, type KodePlan } from "@repo/ai/lib/kode";
import {
  readCachedReasoningEnabled,
  writeCachedReasoningEnabled,
} from "@repo/core/reasoning-preference";
import { invoke } from "@tauri-apps/api/core";
import type { FileUIPart } from "ai";
import { useQuery } from "convex/react";
import {
  Archive,
  ArrowUp,
  MessageSquarePlus,
  Blocks,
  Bot,
  Brain,
  CalendarCheck,
  Check,
  ChevronDown,
  Clock,
  Code2,
  FileText,
  Folder,
  Box,
  ChevronRight,
  Globe,
  ImageIcon,
  Loader2,
  Megaphone,
  Mic,
  Plug2,
  Paperclip,
  Plus,
  Ratio,
  Search,
  Square,
  Telescope,
  Video,
  X,
} from "lucide-react";
import {
  type ReactNode,
  useCallback,
  useLayoutEffect,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  Attachment,
  AttachmentInfo,
  AttachmentPreview,
  AttachmentRemove,
  Attachments,
} from "@/components/ai-elements/attachments";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useDictation } from "@/components/chat/use-dictation";
import { useAppSettings } from "@/lib/app-settings";
import { api } from "@/lib/convex-api";
import { KODE_AGENT_MODES, type KodeAgentMode } from "@/lib/kode-tools";
import { slashEntries, type SlashEntry, type SlashSkill } from "@/lib/kode-commands";
import { mentionEntries, type MentionEntry } from "@/lib/kode-mentions";
import { loadUserCommands, pluginCommands, usePlugins, type UserCommand } from "@/lib/kode-plugins";
import { removeStashed, stashDraft, useStash } from "@/lib/kode-stash";
import { getDraft, getDraftChips, onDraftReplaced, setDraft, setDraftChips } from "@/lib/kode-drafts";
import { fitImage, formatBytes } from "@/lib/kode-image-fit";
import { annotationTitle, removeAnnotation, useAnnotations } from "@/lib/kode-annotations";
import { cn, isOnScreen } from "@/lib/utils";
import type { KodeEffort } from "@repo/ai/lib/kode";
import { type AnyModelOption, ModelPickerPopover } from "./ModelPickerPopover";
import { KodeModeMenu } from "./KodeModeMenu";
import { keyLabel, useBindings, useKeybinding } from "@/lib/kode-keybindings";
import { FILE_DRAG_TYPE, onAttachFile, onFocusMessageBox } from "@/lib/kode-panel";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { SlashPicker } from "./SlashPicker";
import { keyText } from "@/lib/kode-keybindings";
import { onFilesDropped } from "@/lib/file-drops";
import { linkAt, splitLinks } from "@/lib/links";
import { continueList } from "@/lib/list-continuation";
import { openUrl } from "@tauri-apps/plugin-opener";

// An attachment staged in the input: a file part (image or text) + extracted
// text for text files (sent to the model as context; images go as image_url).
/** Every quiet control in the composer's bottom row. */
export const composerButton =
  "flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground transition-colors select-none row-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground";

export type StagedAttachment = FileUIPart & { id: string; text?: string };

/** Drag data type for a Kode chat dragged from the sidebar. */
export const KODE_CHAT_DRAG_TYPE = "application/x-kode-chat";
export type DroppedChat = { id: string; title: string };
/** A chat offered in + → "Add a chat as context". */
export type ContextChat = DroppedChat & { project?: string | null; updatedAt?: number };

/** `/` with a gentle slope (lucide's Slash leans too far). */
function SlashCommandIcon({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" aria-hidden>
      <path d="M14.5 4 9.5 20" />
    </svg>
  );
}

/** "better-auth-best-practices" → "Better Auth Best Practices"; connectors use their name. */
function tokenLabel(token: SlashEntry): string {
  if (token.kind === "connector") {
    return CONNECTORS_CATALOG.find((c) => c.provider === token.name)?.name ?? token.name;
  }
  if (token.kind === "command") return token.name;
  return token.name
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");
}

function shortAgo(timestamp?: number): string {
  if (!timestamp) return "";
  const minutes = Math.floor((Date.now() - timestamp) / 60_000);
  if (minutes < 60) return `${Math.max(1, minutes)}m`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  return days < 30 ? `${days}d` : `${Math.floor(days / 30)}mo`;
}

/** + menu → searchable list of chats to attach as context. */
function ChatContextMenu({
  chats,
  onPick,
}: {
  chats: ContextChat[];
  onPick: (chat: ContextChat) => void;
}) {
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const matches = (q
    ? chats.filter(
        (chat) =>
          chat.title.toLowerCase().includes(q) ||
          (chat.project ?? "").toLowerCase().includes(q),
      )
    : chats
  ).slice(0, 50);
  return (
    <DropdownMenuSub onOpenChange={(open) => !open && setQuery("")}>
      <DropdownMenuSubTrigger>
        <MessageSquarePlus size={14} strokeWidth={1.25} />
        <span>Add a chat as context</span>
      </DropdownMenuSubTrigger>
      <DropdownMenuSubContent sideOffset={8} className="flex w-72 flex-col p-1.5">
        <div className="flex items-center gap-2 px-2 pt-1 pb-1.5">
          <Search size={13} className="shrink-0 text-muted-foreground" />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            // Keep the menu's type-to-select from eating keystrokes.
            onKeyDown={(e) => e.stopPropagation()}
            placeholder="Search chats"
            className="w-full bg-transparent text-body outline-none placeholder:text-faint"
          />
        </div>
        <DropdownMenuSeparator />
        <div className="max-h-72 overflow-y-auto">
          {matches.map((chat) => (
            <DropdownMenuItem
              key={chat.id}
              onClick={() => onPick(chat)}
              className="flex items-center gap-2 px-2 py-1.5"
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate text-body">{chat.title}</span>
                {chat.project ? (
                  <span className="block truncate text-caption text-muted-foreground">{chat.project}</span>
                ) : null}
              </span>
              <span className="shrink-0 text-caption text-muted-foreground">{shortAgo(chat.updatedAt)}</span>
            </DropdownMenuItem>
          ))}
          {matches.length === 0 ? (
            <p className="px-2 py-2 text-label text-muted-foreground">No chats match.</p>
          ) : null}
        </div>
        <p className="px-2 pt-1.5 text-caption text-faint">
          Tip: you can also drag a chat from the sidebar onto the message box.
        </p>
      </DropdownMenuSubContent>
    </DropdownMenuSub>
  );
}

function readAsDataURL(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = reject;
    reader.readAsDataURL(file);
  });
}

/** Files that aren't images (video, PDFs, archives): saved into the project
 *  for agents to open, so they pass through memory once. Images have no
 *  limit: big ones are scaled down (lib/kode-image-fit). */
const MAX_ATTACHMENT_BYTES = 50 * 1024 * 1024;

/** Text we can show the model as-is: no NUL bytes in the first 8 KB. */
async function looksLikeText(file: File): Promise<boolean> {
  if (file.type.startsWith("text/") || /json|xml|javascript|typescript|yaml|toml|sql|x-sh/.test(file.type)) return true;
  if (/^(application\/pdf|image\/|audio\/|video\/|font\/)/.test(file.type) || /zip|octet-stream|msword|officedocument/.test(file.type) && file.type !== "application/octet-stream") return false;
  const head = new Uint8Array(await file.slice(0, 8192).arrayBuffer());
  return !head.includes(0);
}

function readAsText(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = reject;
    reader.readAsText(file);
  });
}

type ChatInputProps = {
  // `loading` reflects only THIS chat's in-flight send. The textarea stays
  // editable so the user can keep working (and switch to other chats).
  loading?: boolean;
  // Abort the in-flight run for this chat (turns the send button into Stop).
  onStop?: () => void;
  /** While `loading`, still accept messages (the caller queues them). */
  queueWhileLoading?: boolean;
  modelId?: string;
  models?: AnyModelOption[];
  onModelChange?: (modelId: string) => void;
  onSend?: (
    text: string,
    modelId: string,
    attachments?: StagedAttachment[],
    webSearchEnabled?: boolean,
    reasoningEnabled?: boolean,
  ) => void;
  placeholder?: string;
  planTier?: KodePlan;
  // Agent permission mode (Ask / Auto / Plan / Design).
  mode?: KodeAgentMode;
  onModeChange?: (mode: KodeAgentMode) => void;
  /** Which thread this composer is for: each key keeps its own draft (lib/kode-drafts). */
  draftKey?: string;
  hideAgentMode?: boolean;
  /** Footer inside the composer (Kode: project / work in / branch). Hidden by the caller when there is no project. */
  bottomBar?: React.ReactNode;
  /** Header attached on the composer (Kode: allow / question). Same banner as the footer, on top. */
  topBar?: React.ReactNode;
  /** A chat dragged in from the sidebar: return its context as an attachment. */
  onDropChat?: (chat: DroppedChat) => Promise<StagedAttachment | null>;
  /** Recent chats offered under + → "Add a chat as context". */
  contextChats?: ContextChat[];
  /** In a thread: starts one line high. */
  compact?: boolean;
  /** Extra control in the composer toolbar, before dictate and send (Kode: context meter). */
  trailing?: React.ReactNode;
  /** Installed skills, surfaced in the `/` slash picker. */
  skills?: SlashSkill[];
  /** Active project root, for the `@` file mention picker. */
  projectRoot?: string | null;
  onOpenModelModal?: () => void;
  modelDisplayName?: string;
  modelProvider?: string;
  webSearchEnabled?: boolean;
  onWebSearchToggle?: (enabled: boolean) => void;
  /** Kontinue chat: the next message starts a research report. Absent where it isn't offered. */
  deepResearch?: { enabled: boolean; note: string; onToggle: () => void };
  reasoningEnabled?: boolean;
  onReasoningToggle?: (enabled: boolean) => void;
  /** Kode: this chat's reasoning and context window (the strip in the model picker). */
  chatReasoning?: KodeEffort | "off";
  chatContextWindow?: number | null;
  onChatReasoningChange?: (next: KodeEffort | "off") => void;
  onChatContextWindowChange?: (next: number) => void;
  /** Kode: this chat's Ultra switch (see kode-ultra.ts). */
  chatUltra?: boolean;
  onChatUltraChange?: (next: boolean) => void;
  onOpenConnectors?: () => void;
  onOpenAgents?: () => void;
  selectedAgentId?: string | null;
  onAgentChange?: (agentId: string | null) => void;
  canvasControls?: CanvasControlsProps;
};

export type CanvasControlsProps = {
  mode: "image" | "video";
  onModeChange: (mode: "image" | "video") => void;
  aspectRatio: string;
  onAspectRatioChange: (ratio: string) => void;
  duration?: number;
  onDurationChange?: (duration: number) => void;
  credits?: number;
};

function getAgentIcon(
  id: string,
): React.ComponentType<{ size?: number; className?: string }> {
  switch (id) {
    case "research":
      return Telescope;
    case "coding":
      return Code2;
    case "marketing":
      return Megaphone;
    case "assistant":
      return CalendarCheck;
    default:
      return Bot;
  }
}

const CONNECTORS_CATALOG = [
  { provider: "github", name: "GitHub" },
  { provider: "gmail", name: "Gmail" },
  { provider: "google_calendar", name: "Google Calendar" },
  { provider: "google_drive", name: "Google Drive" },
  { provider: "google_sheets", name: "Google Sheets" },
  { provider: "notion", name: "Notion" },
  { provider: "vercel", name: "Vercel" },
  { provider: "todoist", name: "Todoist" },
];

function getConnectorLogoUrl(provider: string): string {
  switch (provider) {
    case "github":
      return "/connectors/GitHub_dark.svg";
    case "vercel":
      return "/connectors/Vercel_dark.svg";
    case "gmail":
      return "/connectors/gmail.svg";
    case "google_calendar":
      return "/connectors/google-calendar.svg";
    case "google_drive":
      return "/connectors/google-drive.svg";
    case "google_sheets":
      return "/connectors/google-sheets.svg";
    case "notion":
      return "/connectors/notion.svg";
    case "todoist":
      return "/connectors/todoist.svg";
    default:
      return "/connectors/gmail.svg";
  }
}

const FUNCTION_KEY_CHARS = /[\uF700-\uF8FF]/;
const FUNCTION_KEY_CHARS_ALL = /[\uF700-\uF8FF]/g;

function renderHighlightedTokens(
  text: string,
  installedConnectors: Set<string>,
  catalogConnectors: Set<string>,
) {
  if (!text) return null;
  // Connectors are referenced as `/github` (start of text or after a space).
  const parts = text.split(/((?:^|(?<=\s))\/[a-zA-Z0-9_-]+)/g);
  const nodes: ReactNode[] = [];
  let offset = 0;
  for (const part of parts) {
    const key = `${offset}:${part}`;
    offset += part.length || 1;
    if (part.startsWith("/")) {
      const provider = part.slice(1).toLowerCase();
      const isInstalled = installedConnectors.has(provider);
      const isCatalog = catalogConnectors.has(provider);
      if (isInstalled || isCatalog) {
        nodes.push(
          <span
            key={key}
            // Colour only: a bolder weight would widen the text and push the
            // mirror out of line with the caret in the textarea underneath.
            className="text-foreground"
          >
            {part}
          </span>,
        );
        continue;
      }
    }
    nodes.push(
      <span key={key} className="text-foreground">
        {splitLinks(part).map((piece, index) =>
          piece.url ? (
            // biome-ignore lint/suspicious/noArrayIndexKey: pieces of one string, in order
            <span key={index} className="link">
              {piece.text}
            </span>
          ) : (
            piece.text
          ),
        )}
      </span>,
    );
  }
  return nodes;
}

export function ChatInput({
  loading = false,
  onStop,
  queueWhileLoading = false,
  models,
  modelId: controlledModelId,
  onModelChange,
  placeholder = "Ask anything, @ to mention files, / for commands",
  onSend,
  planTier = "free",
  mode = "ask",
  onModeChange,
  draftKey,
  hideAgentMode = false,
  bottomBar,
  topBar,
  compact = false,
  trailing,
  skills = [],
  projectRoot = null,
  onDropChat,
  contextChats = [],
  onOpenModelModal: _onOpenModelModal,
  modelDisplayName: _modelDisplayName,
  modelProvider: _modelProvider,
  webSearchEnabled: controlledWebSearchEnabled,
  onWebSearchToggle,
  deepResearch,
  reasoningEnabled: controlledReasoningEnabled,
  onReasoningToggle,
  chatReasoning,
  chatContextWindow,
  onChatReasoningChange,
  onChatContextWindowChange,
  chatUltra,
  onChatUltraChange,
  onOpenConnectors,
  onOpenAgents: _onOpenAgents,
  selectedAgentId: controlledAgentId,
  onAgentChange,
  canvasControls,
}: ChatInputProps) {
  const { sendOnEnter } = useAppSettings();
  // ⌘⇧M (Settings → Keyboard shortcuts) opens the model picker.
  const [modelPickerOpen, setModelPickerOpen] = useState(false);
  const { inFront, openSettings } = useKodeWorkspace();
  useKeybinding("composer.modelPicker", () => (inFront ? setModelPickerOpen(true) : false));
  const [value, setValue] = useState(() => (draftKey ? getDraft<StagedAttachment>(draftKey).text : ""));
  // Why a file wasn't attached (too big, unreadable); clears on the next add.
  const [attachError, setAttachError] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<StagedAttachment[]>(() =>
    draftKey ? getDraft<StagedAttachment>(draftKey).attachments : [],
  );
  // Switching threads swaps in that thread's own draft instead of carrying
  // this one along; every change is saved under the current thread.
  const draftKeyRef = useRef(draftKey);
  useLayoutEffect(() => {
    if (draftKeyRef.current === draftKey) return;
    draftKeyRef.current = draftKey;
    const draft = draftKey ? getDraft<StagedAttachment>(draftKey) : { text: "", attachments: [] };
    setValue(draft.text);
    setAttachments(draft.attachments);
  }, [draftKey]);
  useEffect(() => {
    if (draftKeyRef.current) setDraft(draftKeyRef.current, value, attachments);
  }, [value, attachments]);
  const [internalWebSearchEnabled, setInternalWebSearchEnabled] =
    useState(false);
  const webSearchEnabled =
    controlledWebSearchEnabled ?? internalWebSearchEnabled;

  const [internalReasoningEnabled, setInternalReasoningEnabled] =
    useState<boolean>(() => readCachedReasoningEnabled() ?? true);
  const reasoningEnabled =
    controlledReasoningEnabled ?? internalReasoningEnabled;

  const toggleReasoning = () => {
    const next = !reasoningEnabled;
    setInternalReasoningEnabled(next);
    writeCachedReasoningEnabled(next);
    onReasoningToggle?.(next);
  };

  const [internalAgentId, setInternalAgentId] = useState<string | null>(null);
  const selectedAgentId = controlledAgentId ?? internalAgentId;
  const activeAgent = getAgent(selectedAgentId);

  const setSelectedAgentId = (id: string | null) => {
    setInternalAgentId(id);
    onAgentChange?.(id);
  };

  const connectorsQuery = useQuery(api.connectors.listConnectors, {});

  const installedProviders = useMemo(() => {
    return new Set(
      connectorsQuery
        ?.filter((c) => c.connected)
        .map((c) => c.provider.toLowerCase()) ?? [],
    );
  }, [connectorsQuery]);

  const catalogProviders = useMemo(() => {
    return new Set(CONNECTORS_CATALOG.map((c) => c.provider.toLowerCase()));
  }, []);

  // Project files for the `@` mention picker (loaded once per project).
  const [projectFiles, setProjectFiles] = useState<string[]>([]);
  useEffect(() => {
    if (!projectRoot) {
      setProjectFiles([]);
      return;
    }
    let cancelled = false;
    invoke<string[]>("kode_list_project_files", { root: projectRoot })
      .then((files) => {
        if (!cancelled) setProjectFiles(files);
      })
      .catch(() => {
        if (!cancelled) setProjectFiles([]);
      });
    return () => {
      cancelled = true;
    };
  }, [projectRoot]);

  const [mentionQuery, setMentionQuery] = useState<string | null>(null);
  const [mentionStartIndex, setMentionStartIndex] = useState<number | null>(
    null,
  );
  const [mentionActiveIndex, setMentionActiveIndex] = useState(0);

  const [slashQuery, setSlashQuery] = useState<string | null>(null);
  const [slashActiveIndex, setSlashActiveIndex] = useState(0);

  // Where the `/` being completed starts (0 = start of the message, where
  // commands and skills apply; later only connectors make sense).
  const [slashStart, setSlashStart] = useState(0);
  const plugins = usePlugins();
  // Your own commands (~/.claude/commands, <project>/.claude/commands).
  const [ownCommands, setOwnCommands] = useState<UserCommand[]>([]);
  useEffect(() => {
    let cancelled = false;
    const load = () =>
      void loadUserCommands(projectRoot).then((list) => {
        if (!cancelled) setOwnCommands(list);
      });
    load();
    window.addEventListener("focus", load);
    return () => {
      cancelled = true;
      window.removeEventListener("focus", load);
    };
  }, [projectRoot]);
  const appSettingsForSlash = useAppSettings();
  const slashAll = useMemo(
    () =>
      slashEntries(
        skills,
        CONNECTORS_CATALOG.filter((c) =>
          installedProviders.has(c.provider.toLowerCase()),
        ).map((c) => ({ provider: c.provider, name: c.name, connected: true })),
        [
          ...ownCommands.map((c) => ({ ...c, plugin: c.scope === "project" ? "project" : "you" })),
          ...pluginCommands(plugins),
        ],
        // Several accounts of a provider: /switch and /switch-<account>.
        accountGroups(appSettingsForSlash).flatMap((group) =>
          group.accounts.filter((a) => a.enabled).map((a) => ({ id: a.id, label: a.label, provider: kindName(a) })),
        ),
      ),
    [skills, installedProviders, plugins, ownCommands, appSettingsForSlash],
  );
  const slashCandidates = useMemo(() => {
    if (slashQuery === null) return [];
    const q = slashQuery.toLowerCase();
    return slashAll.filter(
      (entry) =>
        (slashStart === 0 || entry.kind === "connector") &&
        (entry.name.toLowerCase().startsWith(q) ||
          entry.description.toLowerCase().includes(q)),
    );
  }, [slashAll, slashQuery, slashStart]);

  // Root folders and files first; `@src/` goes into src; typing searches all.
  const mentionCandidates = useMemo(
    () => (mentionQuery === null ? [] : mentionEntries(projectFiles, mentionQuery)),
    [mentionQuery, projectFiles],
  );
  const mentionFolder =
    mentionQuery && mentionQuery.includes("/")
      ? mentionQuery.slice(0, mentionQuery.lastIndexOf("/"))
      : null;

  const toggleWebSearch = () => {
    const next = !webSearchEnabled;
    setInternalWebSearchEnabled(next);
    onWebSearchToggle?.(next);
  };

  const [uncontrolledModelId, setUncontrolledModelId] = useState(
    KODE_DEFAULT_MODEL_ID,
  );
  const modelId = controlledModelId ?? uncontrolledModelId;
  const ref = useRef<HTMLTextAreaElement>(null);
  // Anything else that tries to type a macOS function-key character (U+F700–
  // U+F8FF) is refused before it lands, so no box glyph flashes in.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const refuse = (event: InputEvent) => {
      if (event.data && FUNCTION_KEY_CHARS.test(event.data)) event.preventDefault();
    };
    el.addEventListener("beforeinput", refuse);
    return () => el.removeEventListener("beforeinput", refuse);
  }, []);
  const mirrorRef = useRef<HTMLDivElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [dropActive, setDropActive] = useState(false);
  // Notes from Annotate (selected text, browser elements); sent with the message.
  const annotations = useAnnotations(draftKey);
  /** Attach another chat's context (dragged in, or picked from the + menu). */
  const attachChat = async (chat: DroppedChat) => {
    if (!onDropChat) return;
    try {
      const attachment = await onDropChat(chat);
      if (attachment) setAttachments((current) => [...current, attachment]);
    } catch {
      // Couldn't load that chat: nothing to attach.
    }
    requestAnimationFrame(() => ref.current?.focus());
  };
  /** Add a project file's contents as context; false when it isn't text. */
  const attachProjectFile = async (path: string) => {
    if (!projectRoot) return false;
    try {
      const content = await invoke<string>("kode_read_file", { root: projectRoot, path });
      const id = `att-${Date.now()}-${Math.random().toString(36).slice(2)}`;
      setAttachments((current) => [...current.filter((item) => item.filename !== path), { type: "file", id, mediaType: "text/plain", filename: path, url: "", text: content }]);
      return true;
    } catch {
      return false;
    }
  };
  /** From the file tree, dragged or by its menu. A folder or picture goes in by name; the agent opens it itself. */
  const addProjectPath = async (path: string, isDir: boolean) => {
    if (isDir || !(await attachProjectFile(path))) setValue(`${value}${value && !/\s$/.test(value) ? " " : ""}${path}${isDir ? "/" : ""} `);
    requestAnimationFrame(() => ref.current?.focus());
  };
  const latestAdd = useRef(addProjectPath);
  latestAdd.current = addProjectPath;
  useEffect(() => (inFront && projectRoot ? onAttachFile((path, isDir) => void latestAdd.current(path, isDir)) : undefined), [inFront, projectRoot]);
  useEffect(() => {
    if (!inFront) return;
    return onFocusMessageBox(() => {
      if (!isOnScreen(ref.current)) return false;
      ref.current.focus();
      return true;
    });
  }, [inFront]);
  const canDrop = (types: readonly string[]) =>
    types.includes("Files") || (!!projectRoot && types.includes(FILE_DRAG_TYPE)) || (!!onDropChat && types.includes(KODE_CHAT_DRAG_TYPE));
  const handleDrop = async (e: React.DragEvent) => {
    setDropActive(false);
    const fileData = e.dataTransfer.getData(FILE_DRAG_TYPE);
    if (fileData && projectRoot) {
      e.preventDefault();
      const { path, isDir } = JSON.parse(fileData) as { path: string; isDir: boolean };
      return addProjectPath(path, isDir);
    }
    const chatData = e.dataTransfer.getData(KODE_CHAT_DRAG_TYPE);
    if (chatData && onDropChat) {
      e.preventDefault();
      try {
        await attachChat(JSON.parse(chatData) as DroppedChat);
      } catch {
        // Not a chat we can read: nothing to attach.
      }
      return;
    }
    if (e.dataTransfer.files.length > 0) {
      e.preventDefault();
      await addFiles(e.dataTransfer.files);
    }
  };

  const addFiles = async (files: FileList | File[] | null) => {
    if (!files || files.length === 0) return;
    const staged: StagedAttachment[] = [];
    const refused: string[] = [];
    for (const file of Array.from(files)) {
      const id = `att-${Date.now()}-${Math.random().toString(36).slice(2)}`;
      const mediaType = file.type || "application/octet-stream";
      // Pasted screenshots arrive as "image.png"; give them a unique name.
      const filename = mediaType.startsWith("image/") && /^image\.\w+$/.test(file.name)
        ? `screenshot-${new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19)}.${file.name.split(".").pop()}`
        : file.name || "attachment";
      if (mediaType.startsWith("image/")) {
        try {
          const fitted = await fitImage(file, readAsDataURL);
          staged.push({ type: "file", id, mediaType: fitted.mediaType, filename, url: fitted.url });
        } catch {
          refused.push(`${filename} couldn't be read as an image.`);
        }
        continue;
      }
      if (file.size > MAX_ATTACHMENT_BYTES) {
        refused.push(`${filename} is ${formatBytes(file.size)}; files can be up to ${formatBytes(MAX_ATTACHMENT_BYTES)}.`);
        continue;
      }
      let isText: boolean;
      try {
        isText = await looksLikeText(file);
      } catch {
        // A folder dragged in from Finder arrives as a file nobody can read.
        refused.push(`${filename} couldn't be read. To point to a folder, type @ and its name.`);
        continue;
      }
      if (isText) {
        // Text-like file: keep its text to send to the model as context.
        const text = await readAsText(file).catch(() => "");
        staged.push({
          type: "file",
          id,
          mediaType: mediaType.startsWith("text/") ? mediaType : "text/plain",
          filename,
          url: "",
          text,
        });
      } else {
        // PDF or other binary: saved into the project for agents to open by
        // path (Claude Code and Codex read PDFs), never inlined as text.
        staged.push({
          type: "file",
          id,
          mediaType,
          filename,
          url: await readAsDataURL(file),
        });
      }
    }
    setAttachments((current) => [...current, ...staged]);
    setAttachError(refused.length ? refused.join(" ") : null);
  };
  // Files let go anywhere else in the window come here too.
  const latestFiles = useRef(addFiles);
  latestFiles.current = addFiles;
  useEffect(
    () =>
      onFilesDropped({
        ready: () => isOnScreen(ref.current),
        hover: setDropActive,
        drop: (files) => {
          void latestFiles.current(files);
          ref.current?.focus();
        },
      }),
    [],
  );

  const resize = useCallback(() => {
    const el = ref.current;
    if (!el) return;
    // Measuring at height 0 resets the scroll position, so put it back
    // afterwards: typing at the end follows the caret down, editing higher up
    // stays where it was. Otherwise new lines land below the visible area.
    const previousScroll = el.scrollTop;
    el.style.height = "0px";
    const full = el.scrollHeight;
    const nextH = `${Math.min(full, compact ? 180 : 280)}px`;
    el.style.height = nextH;
    el.scrollTop = el.selectionEnd >= el.value.length ? el.scrollHeight : previousScroll;
    if (mirrorRef.current) {
      mirrorRef.current.style.height = nextH;
      mirrorRef.current.scrollTop = el.scrollTop;
    }
  }, [compact]);

  // The mirror re-renders after the textarea; keep their scroll in step.
  useLayoutEffect(() => {
    if (mirrorRef.current && ref.current) mirrorRef.current.scrollTop = ref.current.scrollTop;
  }, [value]);

  // Text put in this thread's draft from outside (rewind, a review, a design).
  useEffect(
    () =>
      onDraftReplaced((key) => {
        if (key !== draftKeyRef.current) return;
        setValue(getDraft(key).text);
        requestAnimationFrame(() => {
          ref.current?.focus();
          resize();
        });
      }),
    [resize],
  );

  // Another thread's draft can be a different height.
  useEffect(() => {
    requestAnimationFrame(resize);
  }, [draftKey, resize]);

  const dictation = useDictation({ value, setValue, field: ref, onWritten: () => requestAnimationFrame(resize) });
  useKeybinding("composer.dictate", () => (inFront ? dictation.toggle() : false));
  // A dictation belongs to the thread it was started in.
  const stopDictation = dictation.cancel;
  useEffect(() => stopDictation, [draftKey, stopDictation]);
  // Sending while you talk waits for the last words.
  const sendAfterDictation = useRef(false);
  useEffect(() => {
    if (dictation.state !== "idle" || !sendAfterDictation.current) return;
    sendAfterDictation.current = false;
    latestSubmit.current();
  }, [dictation.state]);

  const submit = () => {
    if (dictation.state !== "idle") {
      sendAfterDictation.current = true;
      void dictation.stop();
      return;
    }
    const typed = value.trim();
    const hasNotes = !canvasControls && annotations.length > 0;
    if ((!typed && attachments.length === 0 && !hasNotes && tokens.length === 0) || (loading && !queueWhileLoading)) return;
    const text = [tokenPrefix(), typed].filter(Boolean).join(" ");
    setTokens([]);
    onSend?.(
      text,
      modelId,
      attachments.length > 0 ? attachments : undefined,
      webSearchEnabled,
      reasoningEnabled,
    );
    setValue("");
    setAttachments([]);
    setMentionQuery(null);
    setMentionStartIndex(null);
    setSlashQuery(null);
    requestAnimationFrame(resize);
  };
  const latestSubmit = useRef(submit);
  latestSubmit.current = submit;

  /** Picking a folder opens it in the picker (`@src/`); a file is attached. */
  const handlePickMention = (entry: MentionEntry) => {
    if (!entry.isDir) {
      void handleSelectMention(entry.path);
      return;
    }
    if (mentionStartIndex === null) return;
    const queryLen = mentionQuery?.length ?? 0;
    const prefix = value.slice(0, mentionStartIndex);
    const suffix = value.slice(mentionStartIndex + 1 + queryLen);
    const query = `${entry.path}/`;
    setValue(`${prefix}@${query}${suffix}`);
    setMentionQuery(query);
    setMentionActiveIndex(0);
    requestAnimationFrame(() => {
      const el = ref.current;
      if (el) {
        const pos = prefix.length + 1 + query.length;
        el.focus();
        el.setSelectionRange(pos, pos);
      }
    });
  };

  const handleSelectMention = async (path: string) => {
    if (mentionStartIndex === null) return;
    const queryLen = mentionQuery?.length ?? 0;
    const prefix = value.slice(0, mentionStartIndex);
    const suffix = value.slice(mentionStartIndex + 1 + queryLen);
    setValue(`${prefix}${suffix}`);
    setMentionQuery(null);
    setMentionStartIndex(null);

    await attachProjectFile(path);
    requestAnimationFrame(() => {
      const el = ref.current;
      if (el) {
        const newPos = prefix.length;
        el.focus();
        el.setSelectionRange(newPos, newPos);
        resize();
      }
    });
  };

  // Picked commands, skills and connectors show as chips, not text. On send
  // they go in front of the message (`/review /github …`), command first.
  const [tokens, setTokens] = useState<SlashEntry[]>(() => (draftKey ? getDraftChips<SlashEntry>(draftKey) : []));
  // Chips belong to the thread too; an open @ or / menu doesn't follow you.
  const chipsKeyRef = useRef(draftKey);
  useLayoutEffect(() => {
    if (chipsKeyRef.current === draftKey) return;
    chipsKeyRef.current = draftKey;
    setTokens(draftKey ? getDraftChips<SlashEntry>(draftKey) : []);
    setMentionQuery(null);
    setMentionStartIndex(null);
    setSlashQuery(null);
  }, [draftKey]);
  useEffect(() => {
    if (chipsKeyRef.current) setDraftChips(chipsKeyRef.current, tokens);
  }, [tokens]);
  const addToken = (entry: SlashEntry) =>
    setTokens((current) =>
      entry.kind === "connector"
        ? current.some((t) => t.id === entry.id)
          ? current
          : [...current, entry]
        : [entry, ...current.filter((t) => t.kind === "connector")],
    );
  const tokenPrefix = () => {
    const ordered = [
      ...tokens.filter((t) => t.kind !== "connector"),
      ...tokens.filter((t) => t.kind === "connector"),
    ];
    return ordered.map((t) => `/${t.name}`).join(" ");
  };

  const handleSelectSlash = (entry: SlashEntry) => {
    // Remove the `/query` being typed; the pick becomes a chip.
    const typedEnd = slashStart + 1 + (slashQuery?.length ?? 0);
    const before = value.slice(0, slashStart);
    const after = value.slice(typedEnd).replace(/^ /, "");
    const text = `${before}${after}`;
    addToken(entry);
    setValue(text);
    setSlashQuery(null);
    setSlashActiveIndex(0);
    requestAnimationFrame(() => {
      const el = ref.current;
      if (el) {
        const pos = before.length;
        el.focus();
        el.setSelectionRange(pos, pos);
        resize();
      }
    });
  };

  const handleInputChange = (e: React.ChangeEvent<HTMLTextAreaElement>) => {
    let nextVal = e.target.value;
    // macOS sends arrow and function keys as private-use characters
    // (U+F700–U+F8FF); the web view sometimes types them in as a box glyph.
    if (FUNCTION_KEY_CHARS.test(nextVal)) {
      const el = e.target;
      const caret = el.selectionStart - (el.value.slice(0, el.selectionStart).match(FUNCTION_KEY_CHARS_ALL)?.length ?? 0);
      nextVal = nextVal.replace(FUNCTION_KEY_CHARS_ALL, "");
      el.value = nextVal;
      el.setSelectionRange(caret, caret);
    }
    setValue(nextVal);
    resize();

    syncPickers(nextVal, e.target.selectionStart);
  };

  /** Open, update or close the @file and /command pickers for the text
   *  before the caret. Runs on every edit and caret move, so a picker never
   *  stays open for a spot the caret has left (picking from it then edited
   *  the wrong part of the text). */
  const syncPickers = (text: string, caret: number) => {
    const before = text.slice(0, caret);
    const mention = before.match(/(?:^|\s)@([^\s@]*)$/);
    if (mention) {
      const query = mention[1];
      if (query !== mentionQuery) setMentionActiveIndex(0);
      setMentionQuery(query);
      setMentionStartIndex(caret - query.length - 1);
    } else if (mentionQuery !== null) {
      setMentionQuery(null);
      setMentionStartIndex(null);
    }

    // Slash picker: a leading `/name` (commands, skills, connectors), or a
    // `/name` after a space anywhere else (connectors only).
    const slash = before.match(/(?:^|\s)\/([a-z0-9_-]*)$/i);
    if (slash) {
      const query = slash[1] ?? "";
      if (query !== slashQuery) setSlashActiveIndex(0);
      setSlashQuery(query);
      setSlashStart(caret - query.length - 1);
    } else if (slashQuery !== null) {
      setSlashQuery(null);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    // Enter / arrows confirm an IME composition (Chinese, Japanese, Korean,
    // the accent popup); they must not send the message or pick from a menu.
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    // An arrow that can't move the caret (→ at the end, ← at the start) is
    // handed to macOS text input, which types its private-use character in
    // as a box glyph. There's nothing for it to do, so stop it here.
    const el = e.currentTarget;
    const collapsed = el.selectionStart === el.selectionEnd;
    if (
      collapsed &&
      !e.shiftKey &&
      ((e.key === "ArrowRight" && el.selectionEnd === el.value.length) ||
        (e.key === "ArrowLeft" && el.selectionStart === 0))
    ) {
      e.preventDefault();
      return;
    }
    if (slashQuery !== null && slashCandidates.length > 0) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSlashActiveIndex((i) => (i + 1) % slashCandidates.length);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setSlashActiveIndex((i) => (i - 1 + slashCandidates.length) % slashCandidates.length);
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        const selected = slashCandidates[slashActiveIndex] ?? slashCandidates[0];
        if (selected) handleSelectSlash(selected);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        // Opened from + → Commands and closed untouched: take the "/ " back out.
        if (slashStart === 0 && slashQuery === "" && value.startsWith("/ ")) {
          setValue(value.slice(2));
          requestAnimationFrame(() => ref.current?.setSelectionRange(0, 0));
        }
        setSlashQuery(null);
        return;
      }
    }
    if (mentionQuery !== null && mentionCandidates.length > 0) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setMentionActiveIndex((i) => (i + 1) % mentionCandidates.length);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setMentionActiveIndex(
          (i) => (i - 1 + mentionCandidates.length) % mentionCandidates.length,
        );
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        const selected =
          mentionCandidates[mentionActiveIndex] ?? mentionCandidates[0];
        if (selected) {
          handlePickMention(selected);
        }
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        setMentionQuery(null);
        return;
      }
    }
    // Backspace at the very start removes the last chip.
    if (
      e.key === "Backspace" &&
      tokens.length > 0 &&
      e.currentTarget.selectionStart === 0 &&
      e.currentTarget.selectionEnd === 0
    ) {
      e.preventDefault();
      setTokens((current) => current.slice(0, -1));
      return;
    }
    if (e.key === "Escape" && dictation.state !== "idle") {
      e.preventDefault();
      e.stopPropagation();
      dictation.toggle();
      return;
    }
    // ⌘S / Ctrl+S puts the draft aside for another chat.
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") {
      e.preventDefault();
      if (!canvasControls && value.trim()) {
        stashDraft(value);
        setValue("");
        requestAnimationFrame(resize);
      }
      return;
    }
    // ⇧Tab cycles the Kode permission mode (like Claude Code).
    if (e.key === "Tab" && e.shiftKey && !hideAgentMode && onModeChange) {
      e.preventDefault();
      const cycle = KODE_AGENT_MODES.map((m) => m.id);
      const index = mode ? cycle.indexOf(mode) : -1;
      onModeChange(cycle[(index + 1) % cycle.length] ?? cycle[0]);
      return;
    }
    if (e.key === "Enter" && !e.shiftKey) {
      // Settings → General: Enter sends, or only ⌘/Ctrl+Enter sends (plain
      // Enter then inserts a new line).
      if (sendOnEnter || e.metaKey || e.ctrlKey) {
        e.preventDefault();
        submit();
        return;
      }
    }
    // A new line inside a list brings the next number or bullet.
    if (e.key === "Enter" && !e.metaKey && !e.ctrlKey && !e.altKey) {
      const edit = continueList(el.value, el.selectionStart, el.selectionEnd);
      if (!edit) return;
      e.preventDefault();
      el.setSelectionRange(edit.from, edit.to);
      // As if typed, so ⌘Z takes it back.
      document.execCommand(edit.insert ? "insertText" : "delete", false, edit.insert);
      el.setSelectionRange(edit.caret, edit.caret);
    }
  };

  const canSend =
    (value.trim().length > 0 ||
      attachments.length > 0 ||
      tokens.length > 0 ||
      (!canvasControls && annotations.length > 0)) &&
    (!loading || queueWhileLoading);
  const setModel = (nextModelId: string) => {
    setUncontrolledModelId(nextModelId);
    onModelChange?.(nextModelId);
  };

  const focusField = () =>
    requestAnimationFrame(() => {
      ref.current?.focus();
      resize();
    });

  // The mirror and the field must wrap alike, so they share every text class.
  const fieldText = cn("px-1.5 py-1 text-lead leading-[1.55] font-sans", compact ? "min-h-8 max-h-[180px]" : "min-h-[72px] max-h-[280px]");

  return (
    <div className="@container/composer w-full">
      <div
        onDragOver={(e) => {
          if (!canDrop(e.dataTransfer.types)) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
          if (!dropActive) setDropActive(true);
        }}
        onDragLeave={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDropActive(false);
        }}
        onDrop={(e) => void handleDrop(e)}
        className={cn("surface-composer relative z-10 rounded-3xl", dropActive && "border-ring")}
      >
        {/* Waiting for you: an approval, a question, a sign-in. */}
        {topBar ? <div className="flex items-start gap-2 border-b border-edge px-4 py-3">{topBar}</div> : null}
        <div className={compact ? "px-3 pt-2 pb-2.5" : "px-3.5 pt-3 pb-3"}>
          <input
            ref={fileInputRef}
            type="file"
            multiple
            className="hidden"
            onChange={(e) => {
              void addFiles(e.target.files);
              e.target.value = "";
            }}
          />

          {tokens.length > 0 || (!canvasControls && annotations.length > 0) || webSearchEnabled || deepResearch?.enabled || activeAgent ? (
            <div className="mb-2 flex flex-wrap gap-1.5">
              {tokens.map((token) => (
                <Chip key={token.id} title={token.description} label={`Remove ${tokenLabel(token)}`} onRemove={() => setTokens((current) => current.filter((t) => t.id !== token.id))}>
                  {token.kind === "connector" ? (
                    <img src={getConnectorLogoUrl(token.name)} alt="" className="size-3.5 shrink-0 object-contain" />
                  ) : token.kind === "skill" ? (
                    <Box size={12} className="shrink-0" />
                  ) : (
                    <SlashCommandIcon size={12} />
                  )}
                  <span className="truncate">{tokenLabel(token)}</span>
                </Chip>
              ))}
              {canvasControls
                ? null
                : annotations.map((note) => (
                    <Chip key={note.id} title={note.note || "No note"} label="Remove note" onRemove={() => removeAnnotation(note.id)}>
                      {note.kind === "element" && note.picture ? (
                        <img src={note.picture} alt="" className="size-4 shrink-0 rounded-sm object-cover" />
                      ) : (
                        <MessageSquarePlus size={12} className="shrink-0" />
                      )}
                      <span className="truncate">{annotationTitle(note)}</span>
                      {note.note ? <span className="max-w-40 truncate text-muted-foreground">{note.note}</span> : null}
                    </Chip>
                  ))}
              {activeAgent ? (
                <Chip title={activeAgent.description} label={`Stop using ${activeAgent.name}`} onRemove={() => setSelectedAgentId(null)}>
                  <Bot size={12} className="shrink-0" />
                  <span className="truncate">{activeAgent.name}</span>
                </Chip>
              ) : null}
              {webSearchEnabled ? (
                <Chip label="Turn off web search" onRemove={toggleWebSearch}>
                  <Globe size={12} className="shrink-0" />
                  <span>Web search</span>
                </Chip>
              ) : null}
              {deepResearch?.enabled ? (
                <Chip label="Turn off deep research" onRemove={deepResearch.onToggle}>
                  <Telescope size={12} className="shrink-0" />
                  <span>Deep research</span>
                </Chip>
              ) : null}
            </div>
          ) : null}
          {attachments.length > 0 ? (
            <Attachments variant="inline" className="mb-2">
              {attachments.map((att) => (
                <Attachment key={att.id} data={att} onRemove={() => setAttachments((cur) => cur.filter((a) => a.id !== att.id))}>
                  <AttachmentPreview />
                  <AttachmentInfo />
                  <AttachmentRemove />
                </Attachment>
              ))}
            </Attachments>
          ) : null}
          {attachError || dictation.error ? (
            <div role="alert" className="mb-2 flex items-start gap-2 px-1.5 text-label text-danger">
              <span className="min-w-0 flex-1">{[attachError, dictation.error].filter(Boolean).join(" ")}</span>
              <button
                type="button"
                onClick={() => {
                  setAttachError(null);
                  dictation.clearError();
                }}
                className="shrink-0 text-muted-foreground hover:text-foreground" aria-label="Dismiss">
                <X size={12} />
              </button>
            </div>
          ) : null}

          {/* Only with matches: typing a path like " /usr" shouldn't open an empty box. */}
          {slashQuery !== null && slashCandidates.length > 0 ? (
            <SlashPicker entries={slashCandidates} activeIndex={slashActiveIndex} onHoverIndex={setSlashActiveIndex} onSelect={handleSelectSlash} />
          ) : null}
          {mentionQuery !== null && mentionCandidates.length > 0 ? (
            <div className="surface-overlay absolute bottom-full left-0 z-50 mb-2 w-96 p-1.5">
              {mentionFolder ? <p className="truncate px-2.5 py-1 font-mono text-caption text-faint">{mentionFolder}/</p> : null}
              <div className="max-h-72 overflow-y-auto">
                {mentionCandidates.map((entry, idx) => (
                  <button
                    key={entry.path}
                    type="button"
                    onMouseDown={(e) => {
                      e.preventDefault();
                      handlePickMention(entry);
                    }}
                    onMouseEnter={() => setMentionActiveIndex(idx)}
                    className={cn("flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-body", idx === mentionActiveIndex ? "bg-selected" : "text-muted-foreground")}
                  >
                    {entry.isDir ? <Folder size={13} className="shrink-0 text-muted-foreground" /> : <FileText size={13} className="shrink-0 text-muted-foreground" />}
                    <span className="shrink-0 truncate text-foreground">{entry.name}</span>
                    <span className="min-w-0 flex-1 truncate text-label text-faint">{entry.parent !== mentionFolder ? entry.parent : ""}</span>
                    {entry.isDir ? <ChevronRight size={12} className="shrink-0 text-faint" /> : null}
                  </button>
                ))}
              </div>
            </div>
          ) : null}

          <div className={cn("relative w-full", compact ? "max-h-[180px]" : "max-h-[280px]")}>
            <div ref={mirrorRef} aria-hidden="true" className={cn("pointer-events-none absolute inset-0 overflow-hidden break-words whitespace-pre-wrap select-none", fieldText)}>
              {renderHighlightedTokens(value, installedProviders, catalogProviders)}
              {value.endsWith("\n") ? "\n " : ""}
            </div>
            <textarea
              ref={ref}
              value={value}
              rows={1}
              onChange={handleInputChange}
              onPaste={(e) => {
                // ⌘V a screenshot or copied files: attach them instead of pasting text.
                const files = Array.from(e.clipboardData.files);
                if (files.length === 0) return;
                e.preventDefault();
                void addFiles(files);
              }}
              onScroll={(e) => {
                if (mirrorRef.current) mirrorRef.current.scrollTop = e.currentTarget.scrollTop;
              }}
              // Clicks and arrow keys move the caret without an edit.
              onSelect={(e) => syncPickers(e.currentTarget.value, e.currentTarget.selectionStart)}
              onClick={(e) => {
                // ⌘-click opens the address under the pointer; a plain click edits it.
                if (!e.metaKey && !e.ctrlKey) return;
                const url = linkAt(value, e.currentTarget.selectionStart);
                if (url) void openUrl(url).catch(() => {});
              }}
              onKeyDown={handleKeyDown}
              placeholder={placeholder}
              aria-label="Message"
              className={cn(
                // No scrollbar: it would narrow the field but not the mirror.
                "no-scrollbar relative z-10 block w-full resize-none overflow-y-auto bg-transparent outline-none placeholder:text-faint",
                fieldText,
                value.length > 0 ? "text-transparent caret-foreground" : "text-foreground",
              )}
            />
          </div>

          <div className="mt-1.5 flex items-center justify-between gap-2">
            {canvasControls ? (
              <CanvasControls controls={canvasControls} onAttach={() => fileInputRef.current?.click()} />
            ) : (
              <div className="flex min-w-0 items-center gap-0.5">
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <button type="button" aria-label="Add" title="Add files, commands and context" className={cn(composerButton, "w-7 justify-center px-0")}>
                      <Plus size={16} strokeWidth={1.7} />
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="start" side="top" sideOffset={8} className="w-56">
                    <DropdownMenuItem onClick={() => fileInputRef.current?.click()}>
                      <Paperclip size={14} strokeWidth={1.5} />
                      <span>Add files or photos</span>
                    </DropdownMenuItem>
                    <DropdownMenuItem
                      onClick={() => {
                        // Commands go at the start; keep what's already written.
                        setValue(value ? `/ ${value}` : "/");
                        setSlashStart(0);
                        setSlashQuery("");
                        setSlashActiveIndex(0);
                        requestAnimationFrame(() => {
                          ref.current?.focus();
                          ref.current?.setSelectionRange(1, 1);
                          resize();
                        });
                      }}
                    >
                      <SlashCommandIcon size={14} />
                      <span>Commands and skills</span>
                    </DropdownMenuItem>
                    {onDropChat && contextChats.length > 0 ? <ChatContextMenu chats={contextChats} onPick={(chat) => void attachChat(chat)} /> : null}
                    <StashMenu
                      onUse={(text) => {
                        setValue((prev) => (prev.trim() ? `${prev.trimEnd()}\n\n${text}` : text));
                        focusField();
                      }}
                    />
                    <DropdownMenuSub>
                      <DropdownMenuSubTrigger>
                        <Blocks size={14} strokeWidth={1.5} />
                        <span>Connectors</span>
                      </DropdownMenuSubTrigger>
                      <DropdownMenuSubContent sideOffset={8} className="w-56">
                        {/* Only connected apps; connecting more is on the Plugins screen. */}
                        {CONNECTORS_CATALOG.filter((conn) => connectorsQuery?.some((c) => c.provider === conn.provider && c.connected)).map((conn) => (
                          <DropdownMenuItem
                            key={conn.provider}
                            onClick={() => {
                              addToken({ id: `connector:${conn.provider}`, name: conn.provider, description: conn.name, kind: "connector", connected: true });
                              focusField();
                            }}
                          >
                            <img src={getConnectorLogoUrl(conn.provider)} alt="" className="size-4 shrink-0 object-contain" />
                            <span className="min-w-0 flex-1 truncate">{conn.name}</span>
                          </DropdownMenuItem>
                        ))}
                        {connectorsQuery?.some((c) => c.connected) ? <DropdownMenuSeparator /> : null}
                        <DropdownMenuItem onClick={() => onOpenConnectors?.()}>
                          <Plug2 size={14} strokeWidth={1.5} />
                          <span>Manage connectors</span>
                        </DropdownMenuItem>
                      </DropdownMenuSubContent>
                    </DropdownMenuSub>
                    {/* Kode searches the web itself, has its own effort menu, and is one
                        agent, so these three are for the Kontinue chat only. */}
                    {hideAgentMode ? (
                      <>
                        <DropdownMenuItem onClick={toggleWebSearch}>
                          <Globe size={14} strokeWidth={1.5} />
                          <span className="flex-1">Web search</span>
                          {webSearchEnabled ? <Check size={13} /> : null}
                        </DropdownMenuItem>
                        {deepResearch ? (
                          <DropdownMenuItem onClick={deepResearch.onToggle}>
                            <Telescope size={14} strokeWidth={1.5} />
                            <span className="flex-1">Deep research</span>
                            {deepResearch.enabled ? <Check size={13} /> : <span className="tnum text-label text-faint">{deepResearch.note}</span>}
                          </DropdownMenuItem>
                        ) : null}
                        <DropdownMenuSub>
                          <DropdownMenuSubTrigger>
                            <Bot size={14} strokeWidth={1.5} />
                            <span>Agents</span>
                          </DropdownMenuSubTrigger>
                          <DropdownMenuSubContent sideOffset={8} className="w-72">
                            {[{ id: null, name: "No agent", description: "The assistant as it is" }, ...AGENTS].map((agent) => {
                              const Icon = agent.id ? getAgentIcon(agent.id) : Bot;
                              return (
                                <DropdownMenuItem key={agent.id ?? "none"} onClick={() => setSelectedAgentId(agent.id)} className="items-start py-2">
                                  <Icon size={14} className="mt-0.5 shrink-0" />
                                  <span className="min-w-0 flex-1">
                                    <span className="block truncate text-foreground">{agent.name}</span>
                                    <span className="line-clamp-2 text-label text-muted-foreground">{agent.description}</span>
                                  </span>
                                  {selectedAgentId === agent.id ? <Check size={13} className="mt-0.5 shrink-0" /> : null}
                                </DropdownMenuItem>
                              );
                            })}
                          </DropdownMenuSubContent>
                        </DropdownMenuSub>
                      </>
                    ) : null}
                  </DropdownMenuContent>
                </DropdownMenu>
                {hideAgentMode ? (
                  <button
                    type="button"
                    onClick={toggleReasoning}
                    aria-pressed={reasoningEnabled}
                    title={reasoningEnabled ? "Thinks before it answers. Click to turn off." : "Answers right away. Click to let it think first."}
                    className={cn(composerButton, reasoningEnabled && "text-foreground")}
                  >
                    <Brain size={14} strokeWidth={1.6} />
                    <span className="@max-[26rem]/composer:hidden">Thinking {reasoningEnabled ? "on" : "off"}</span>
                  </button>
                ) : (
                  <KodeModeMenu mode={mode} onModeChange={onModeChange} />
                )}
              </div>
            )}

            <div className="flex min-w-0 items-center gap-0.5">
              {canvasControls?.credits !== undefined ? <span className="tnum px-2 text-label text-muted-foreground">{canvasControls.credits} credits</span> : null}
              <ModelPickerPopover
                open={modelPickerOpen}
                onOpenChange={setModelPickerOpen}
                models={models}
                selectedModelId={modelId}
                onSelectModel={(selected) => setModel(selected.id)}
                onOpenSettings={() => openSettings("providers")}
                onClosed={() => ref.current?.focus()}
                align="end"
                // Kode surface: plan locks, usage hints and Fast mode.
                kodePlan={!hideAgentMode && !canvasControls ? planTier : undefined}
                tuning={
                  !hideAgentMode && !canvasControls && chatReasoning && onChatReasoningChange && onChatContextWindowChange
                    ? {
                        reasoning: chatReasoning,
                        contextWindow: chatContextWindow ?? null,
                        onReasoningChange: (next) => {
                          onChatReasoningChange(next);
                          onReasoningToggle?.(next !== "off");
                        },
                        onContextWindowChange: onChatContextWindowChange,
                        ultra: chatUltra,
                        onUltraChange: onChatUltraChange,
                      }
                    : undefined
                }
              />
              {trailing}
              <DictateButton dictation={dictation} />
              {loading && queueWhileLoading && canSend ? (
                <button type="button" onClick={submit} aria-label="Queue message" title="Sends when the agent finishes this step (Enter)" className="btn-quiet ml-1 grid size-7 place-items-center rounded-full">
                  <ArrowUp size={14} strokeWidth={2.2} />
                </button>
              ) : null}
              <button
                type="button"
                onClick={loading ? onStop : submit}
                disabled={loading ? !onStop : !canSend}
                aria-label={loading ? "Stop" : "Send"}
                title={loading ? "Stop" : "Send"}
                className="btn-primary ml-1 grid size-7 shrink-0 place-items-center rounded-full disabled:cursor-default disabled:opacity-30"
              >
                {loading ? <Square size={10} fill="currentColor" strokeWidth={0} /> : <ArrowUp size={15} strokeWidth={2.2} />}
              </button>
            </div>
          </div>
        </div>
      </div>
      {bottomBar ? <div className="flex min-h-7 items-center gap-1 px-2 pt-1.5">{bottomBar}</div> : null}
    </div>
  );
}

/** Something added to the message, with its own remove button. */
function Chip({ children, title, label, onRemove }: { children: ReactNode; title?: string; label: string; onRemove: () => void }) {
  return (
    <span title={title} className="flex h-6 max-w-full items-center gap-1.5 rounded-lg bg-selected pr-1 pl-2 text-label">
      {children}
      <button type="button" aria-label={label} onClick={onRemove} className="grid size-4 shrink-0 place-items-center rounded text-muted-foreground hover:text-foreground">
        <X size={11} />
      </button>
    </span>
  );
}

function CanvasControls({ controls, onAttach }: { controls: CanvasControlsProps; onAttach: () => void }) {
  return (
    <div className="flex flex-wrap items-center gap-0.5">
      <button type="button" onClick={onAttach} title="Add a reference image" aria-label="Add a reference image" className={cn(composerButton, "w-7 justify-center px-0")}>
        <Plus size={16} strokeWidth={1.7} />
      </button>
      {(["image", "video"] as const).map((mode) => (
        <button key={mode} type="button" aria-pressed={controls.mode === mode} onClick={() => controls.onModeChange(mode)} className={cn(composerButton, controls.mode === mode && "bg-selected text-foreground")}>
          {mode === "image" ? <ImageIcon size={13} /> : <Video size={13} />}
          {mode === "image" ? "Image" : "Video"}
        </button>
      ))}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button type="button" className={composerButton} title="Shape">
            <Ratio size={13} />
            {controls.aspectRatio}
            <ChevronDown size={11} />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" side="top" sideOffset={8} className="w-40">
          {ASPECT_RATIOS.map((ratio) => (
            <DropdownMenuItem key={ratio.value} onClick={() => controls.onAspectRatioChange(ratio.value)}>
              <span className="flex-1">{ratio.label}</span>
              {controls.aspectRatio === ratio.value ? <Check size={13} /> : null}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
      {controls.mode === "video" ? (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className={composerButton} title="Length">
              <Clock size={13} />
              {formatDuration(controls.duration ?? 5)}
              <ChevronDown size={11} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" side="top" sideOffset={8} className="w-32">
            {[5, 10, 15, 30].map((seconds) => (
              <DropdownMenuItem key={seconds} onClick={() => controls.onDurationChange?.(seconds)}>
                <span className="flex-1">{formatDuration(seconds)}</span>
                {controls.duration === seconds ? <Check size={13} /> : null}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  );
}

/** + menu → Stashed drafts (⌘S stashes the draft). Hidden when empty. */
function StashMenu({ onUse }: { onUse: (text: string) => void }) {
  const stash = useStash();
  if (stash.length === 0) return null;
  return (
    <DropdownMenuSub>
      <DropdownMenuSubTrigger>
        <Archive size={14} strokeWidth={1.5} />
        <span>Stashed drafts</span>
        <span className="ml-auto text-caption font-medium text-foreground">{stash.length}</span>
      </DropdownMenuSubTrigger>
      <DropdownMenuSubContent sideOffset={8} className="max-h-80 w-72 overflow-y-auto p-1.5">
        <p className="px-2 pt-1 pb-1.5 text-caption text-muted-foreground">{keyText("⌘S")} stashes what you're typing.</p>
        {stash.map((item) => (
          <DropdownMenuItem
            key={item.id}
            onClick={() => {
              onUse(item.text);
              removeStashed(item.id);
            }}
            className="group flex items-start gap-2 px-2 py-1.5"
          >
            <span className="min-w-0 flex-1">
              <span className="line-clamp-2 text-body whitespace-pre-wrap">{item.text}</span>
              <span className="block text-caption text-muted-foreground">
                {new Date(item.createdAt).toLocaleString([], {
                  month: "short",
                  day: "numeric",
                  hour: "numeric",
                  minute: "2-digit",
                })}
              </span>
            </span>
            <button
              type="button"
              aria-label="Delete stashed draft"
              onClick={(e) => {
                e.preventDefault();
                e.stopPropagation();
                removeStashed(item.id);
              }}
              className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground opacity-0 group-hover:opacity-100 hover:text-danger"
            >
              <X size={12} />
            </button>
          </DropdownMenuItem>
        ))}
      </DropdownMenuSubContent>
    </DropdownMenuSub>
  );
}

/** Talk instead of typing: the words appear in the message as you speak. */
function DictateButton({ dictation }: { dictation: ReturnType<typeof useDictation> }) {
  const keys = keyLabel(useBindings()["composer.dictate"] ?? "");
  const { state, live, seconds } = dictation;
  const listening = state === "listening";
  return (
    <button
      ref={dictation.meter}
      type="button"
      title={listening ? `${live ? "Listening" : "Recording, the words appear when you stop"}. Stop (Esc)` : `Dictate${keys ? ` (${keys})` : ""}`}
      aria-label={state === "idle" ? "Dictate" : "Stop dictation"}
      aria-pressed={state !== "idle"}
      disabled={state === "finishing"}
      onClick={dictation.toggle}
      className={cn(
        composerButton,
        state === "idle" || state === "starting" ? "w-7 justify-center px-0 @max-[18rem]/composer:hidden" : "bg-danger/12 text-danger hover:text-danger",
      )}
    >
      {state === "starting" ? (
        <Loader2 size={14} className="animate-spin" />
      ) : state === "idle" ? (
        <Mic size={14} strokeWidth={1.7} />
      ) : (
        <>
          <span className="flex h-3.5 items-center gap-0.5" aria-hidden="true">
            {[0.55, 1, 0.75, 0.4].map((reach) => (
              <span
                key={reach}
                className="w-0.5 rounded-full bg-danger transition-[height] duration-100"
                style={{ height: listening ? `calc(3px + var(--level, 0) * ${reach * 11}px)` : "3px" }}
              />
            ))}
          </span>
          <span className="font-mono text-caption tabular-nums">
            {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
          </span>
        </>
      )}
    </button>
  );
}

export default ChatInput;
