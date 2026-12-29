import type { KodeRemotePending, KodeRemoteRunStatus, KodeRemoteStep } from "@repo/core/kode-remote";
import { anyApi, type FunctionReference } from "convex/server";

type PaginationOpts = {
  numItems: number;
  cursor: string | null;
  endCursor?: string | null;
  id?: number;
  maximumRowsRead?: number;
  maximumBytesRead?: number;
};

type Paginated<T> = {
  page: T[];
  isDone: boolean;
  continueCursor: string;
  splitCursor?: string | null;
  pageStatus?: "SplitRecommended" | "SplitRequired" | null;
};

type CurrentUser = {
  _id: string;
  clerkUserId: string;
  email: string;
  name?: string;
  imageUrl?: string;
  subscriptionStatus?: string;
  plan?: string;
} | null;

type GetOrCreateUserArgs = {
  email: string;
  name?: string;
  imageUrl?: string;
};

export type HomeConvexChat = {
  _id: string;
  title: string;
  projectId?: string;
  archived?: boolean;
  lastMessageAt?: number;
  pinnedAt?: number;
  createdAt: number;
  updatedAt: number;
};

export type HomeConvexProject = {
  _id: string;
  name: string;
  color?: string;
  icon?: string;
  status: "active" | "on_hold" | "completed";
  archived: boolean;
  createdAt: number;
  updatedAt: number;
};

export type KodeConvexChat = {
  _id: string;
  title: string;
  archived?: boolean;
  lastMessageAt?: number;
  pinnedAt?: number;
  createdAt: number;
  updatedAt: number;
  importSource?: {
    provider: string;
    sessionId: string;
    projectPath?: string;
    lastActivity?: number;
    importedAt: number;
    syncedMessageCount?: number;
    syncedAt?: number;
  };
};

export type KodeConvexMessage = {
  _id: string;
  chatId: string;
  role: "system" | "user" | "assistant";
  content: string;
  order: number;
  createdAt: number;
  metadata?: {
    model?: string;
    sources?: { title: string; url: string; snippet?: string }[];
    research?: "search" | "deep" | "research";
    todos?: { title: string; description?: string; status: string }[];
  };
};

type KodeMessageMetadataArgs = {
  sources?: { title: string; url: string; snippet?: string }[];
  research?: "search" | "deep" | "research";
  todos?: { title: string; description?: string; status: string }[];
};

// Kode usage in micro-dollars of model cost (see convex/kodeUsage.ts).
export type KodeUsageWindow = {
  used: number;
  limit: number;
  resetAt: number | null;
};
export type KodeUsage = {
  plan: "free" | "starter" | "plus" | "pro" | "max";
  session: KodeUsageWindow;
  weekly: { used: number; limit: number; resetAt: number };
  relaxed: { used: number; limit: number };
  creditsMicros: number;
  credits: {
    balance: number;
    autoUse: boolean;
    monthlyLimit: number;
    monthSpent: number;
    monthResetAt: number;
  };
} | null;

export type KodeUsageHistory = {
  weekStartMs: number;
  hours: { hourStartMs: number; micros: number; requests: number }[];
  models: { modelId: string; micros: number; requests: number }[];
} | null;

export type ResponseStyleValue = "default" | "concise" | "explanatory" | "learning" | "formal";
export type ServerPersonalization = {
  name: string;
  about: string;
  instructions: string;
  style: ResponseStyleValue;
  updatedAt: number;
};
export type ServerMemory = {
  _id: string;
  content: string;
  type: string;
  /** Kode project folder; null = every chat. */
  scope: string | null;
  pinned: boolean;
  manuallySaved: boolean;
  savedBy: "user" | "kode" | null;
  updatedAt: number;
};
type MemoryType = "preference" | "personal_fact" | "project" | "long_term" | "summary" | "workflow" | "relationship" | "context";

type KodeConvexApi = {
  users: {
    getCurrentUser: FunctionReference<"query", "public", Record<string, never>, CurrentUser>;
    getOrCreateUser: FunctionReference<"mutation", "public", GetOrCreateUserArgs, string>;
    getPersonalization: FunctionReference<"query", "public", Record<string, never>, ServerPersonalization | null>;
    setPersonalization: FunctionReference<
      "mutation",
      "public",
      { personalization: Omit<ServerPersonalization, "updatedAt"> },
      ServerPersonalization
    >;
  };
  memories: {
    listKodeMemories: FunctionReference<"query", "public", { limit?: number }, ServerMemory[] | null>;
    deleteMemory: FunctionReference<"mutation", "public", { memoryId: string }, null>;
    forgetMemories: FunctionReference<"mutation", "public", { scope?: string }, { deleted: number; more: boolean }>;
  };
  memoryWorkers: {
    createManualMemory: FunctionReference<
      "action",
      "public",
      { type: MemoryType; content: string; pinned?: boolean; scope?: string; savedBy?: "user" | "kode" },
      { storedCount: number; skippedDuplicates: number; skippedForQuota: boolean }
    >;
    updateManualMemory: FunctionReference<"action", "public", { memoryId: string; content: string }, null>;
  };
  chats: {
    getUserChats: FunctionReference<"query", "public", Record<string, never>, HomeConvexChat[]>;
    createChat: FunctionReference<
      "mutation",
      "public",
      {
        title: string;
        provider: string;
        sourceUrl?: string;
        importMethod: "automatic" | "manual";
        messages: { role: "system" | "user" | "assistant"; content: string }[];
      },
      string
    >;
    toggleChatPin: FunctionReference<"mutation", "public", { chatId: string; pinned: boolean }, { pinned: boolean }>;
    setChatArchived: FunctionReference<"mutation", "public", { chatId: string; archived: boolean }, { archived: boolean }>;
    deleteChat: FunctionReference<"mutation", "public", { chatId: string }, unknown>;
    updateChatTitle: FunctionReference<"mutation", "public", { chatId: string; title: string }, unknown>;
    appendImportedMessagesToChat: FunctionReference<
      "mutation",
      "public",
      { chatId: string; title: string; messages: { role: "system" | "user" | "assistant"; content: string }[] },
      unknown
    >;
    appendImportFailureMessageToChat: FunctionReference<"mutation", "public", { chatId: string; errorMessage: string }, unknown>;
  };
  firecrawl: {
    /** Scrape a shared chat link into an existing (empty) chat. */
    importIntoChat: FunctionReference<"action", "public", { chatId: string; url: string }, { success: boolean; error?: string }>;
  };
  projects: {
    listProjects: FunctionReference<"query", "public", { includeArchived?: boolean }, HomeConvexProject[]>;
    createProject: FunctionReference<"mutation", "public", { name: string; description?: string; color?: string; icon?: string }, string>;
    updateProject: FunctionReference<"mutation", "public", { projectId: string; name?: string; description?: string }, unknown>;
  };
  connectors: {
    listConnectors: FunctionReference<
      "query",
      "public",
      Record<string, never>,
      {
        _id: string;
        provider: string;
        connected: boolean;
        accountLabel?: string;
        tokenExpiresAt?: number;
      }[]
    >;
    /** Deletes the stored tokens for one provider. */
    disconnect: FunctionReference<"mutation", "public", { provider: string }, unknown>;
  };
  messages: {
    addMessage: FunctionReference<
      "mutation",
      "public",
      {
        chatId: string;
        role: "user" | "assistant";
        content: string;
        model?: string;
      } & KodeMessageMetadataArgs,
      string
    >;
    getMessages: FunctionReference<
      "query",
      "public",
      { chatId: string },
      {
        _id: string;
        chatId: string;
        role: "user" | "assistant" | "system";
        content: string;
        model?: string;
        createdAt?: number;
        metadata?: Pick<NonNullable<KodeConvexMessage["metadata"]>, "sources" | "research">;
      }[]
    >;
    deleteMessagesAfter: FunctionReference<"mutation", "public", { messageId: string; inclusive?: boolean }, null>;
  };
  kode: {
    getUserChats: FunctionReference<"query", "public", Record<string, never>, KodeConvexChat[]>;
    createChat: FunctionReference<"mutation", "public", { title: string }, string>;
    importSession: FunctionReference<
      "mutation",
      "public",
      {
        title: string;
        provider: string;
        sessionId: string;
        projectPath?: string;
        lastActivity?: number;
        model?: string;
        messages: {
          role: "user" | "assistant" | "system";
          content: string;
          timestamp?: number;
        }[];
      },
      string
    >;
    appendImportedMessages: FunctionReference<
      "mutation",
      "public",
      {
        chatId: string;
        expectedMessageCount: number;
        model?: string;
        messages: {
          role: "user" | "assistant" | "system";
          content: string;
          timestamp?: number;
        }[];
      },
      number
    >;
    saveImportContext: FunctionReference<
      "mutation",
      "public",
      { chatId: string; contextPrompt: string; summary?: string; projectName?: string },
      null
    >;
    getImportContext: FunctionReference<
      "query",
      "public",
      { chatId: string },
      { contextPrompt: string; summary: string | null; projectName: string | null; updatedAt: number } | null
    >;
    getMessages: FunctionReference<"query", "public", { chatId: string }, KodeConvexMessage[]>;
    /** Newest `limit` messages (oldest first) and whether older ones exist. */
    getRecentMessages: FunctionReference<"query", "public", { chatId: string; limit: number }, { messages: KodeConvexMessage[]; hasMore: boolean }>;
    addMessage: FunctionReference<
      "mutation",
      "public",
      {
        chatId: string;
        role: "user" | "assistant";
        content: string;
        model?: string;
        tokens?: number;
      } & KodeMessageMetadataArgs,
      string
    >;
    deleteMessagesAfter: FunctionReference<"mutation", "public", { messageId: string; inclusive?: boolean }, null>;
    toggleChatPin: FunctionReference<"mutation", "public", { chatId: string; pinned: boolean }, { pinned: boolean }>;
    setChatArchived: FunctionReference<"mutation", "public", { chatId: string; archived: boolean }, { archived: boolean }>;
    updateChatTitle: FunctionReference<"mutation", "public", { chatId: string; title: string }, null>;
    deleteChat: FunctionReference<"mutation", "public", { chatId: string }, unknown>;
  };
  kodeUsage: {
    getUsage: FunctionReference<"query", "public", Record<string, never>, KodeUsage>;
    getUsageHistory: FunctionReference<"query", "public", Record<string, never>, KodeUsageHistory>;
    setCreditSettings: FunctionReference<"mutation", "public", { autoUse?: boolean; monthlyLimitMicros?: number }, null>;
  };
  canvas: {
    getCredits: FunctionReference<"query", "public", Record<string, never>, CanvasCredits>;
    listPublished: FunctionReference<"query", "public", { paginationOpts: PaginationOpts; sortBy?: "likes" | "recent" }, Paginated<CanvasCreation>>;
    listMyCreations: FunctionReference<"query", "public", { paginationOpts: PaginationOpts }, Paginated<CanvasCreation>>;
    getMyLikes: FunctionReference<"query", "public", Record<string, never>, string[]>;
    toggleLike: FunctionReference<"mutation", "public", { creationId: string }, { liked: boolean }>;
    publishCreation: FunctionReference<"mutation", "public", { creationId: string }, { isPublished: boolean }>;
    createCreation: FunctionReference<
      "mutation",
      "public",
      {
        mediaType: "image" | "video";
        mediaUrl: string;
        pathname: string;
        prompt: string;
        modelId: string;
        aspectRatio: string;
        duration?: number;
        quality?: string;
        audio?: boolean;
        referenceImageUrl?: string;
        resolution?: string;
      },
      string
    >;
  };
};

export type CanvasCreation = {
  _id: string;
  ownerId?: string;
  ownerName?: string;
  ownerImageUrl?: string;
  mediaType: "image" | "video";
  mediaUrl: string;
  pathname?: string;
  prompt: string;
  modelId: string;
  aspectRatio: string;
  duration?: number;
  quality?: string;
  audio?: boolean;
  resolution?: string;
  isPublished: boolean;
  likeCount: number;
  createdAt: number;
};

export type CanvasCredits = {
  total: number;
  used: number;
  remaining: number;
  monthKey: string;
  isPro: boolean;
  monthly: { total: number; used: number; remaining: number };
  bonus: { total: number; used: number; remaining: number };
  available: number;
} | null;

export type KodeWebhook = {
  id: string;
  name: string;
  token: string;
  projectPath: string | null;
  projectName: string | null;
  instructions: string | null;
  enabled: boolean;
  lastEventAt: number | null;
  /** GitHub/GitLab webhook secret (null on webhooks made before signing). */
  signingSecret: string | null;
  requireSignature: boolean;
  filters: KodeWebhookFilters;
};

/** Event kinds a webhook can react to (backend lib/kodeWebhookSummary.ts). */
export type KodeWebhookKind = "ci" | "pull_request" | "review" | "issue" | "comment" | "push" | "other";

export type KodeWebhookFilters = { kinds: KodeWebhookKind[]; branches: string[]; authors: string[] };

export type KodeWebhookEvent = {
  id: string;
  webhookName: string;
  projectPath: string | null;
  projectName: string | null;
  instructions: string | null;
  source: string;
  event: string;
  summary: string;
  payload: string;
  createdAt: number;
};

export type KodeWebhooksApi = {
  kodeWebhooks: {
    createWebhook: FunctionReference<
      "mutation",
      "public",
      { name: string; projectPath?: string; projectName?: string; instructions?: string; requireSignature?: boolean; filters?: Partial<KodeWebhookFilters> },
      { id: string; token: string }
    >;
    listWebhooks: FunctionReference<"query", "public", Record<string, never>, KodeWebhook[]>;
    updateWebhook: FunctionReference<
      "mutation",
      "public",
      {
        id: string;
        enabled?: boolean;
        instructions?: string;
        rotateToken?: boolean;
        rotateSecret?: boolean;
        requireSignature?: boolean;
        filters?: Partial<KodeWebhookFilters>;
      },
      null
    >;
    deleteWebhook: FunctionReference<"mutation", "public", { id: string }, null>;
    pendingWebhookEvents: FunctionReference<"query", "public", Record<string, never>, KodeWebhookEvent[]>;
    claimWebhookEvent: FunctionReference<"mutation", "public", { eventId: string; deviceId: string }, boolean>;
  };
};

/** Kontinue tasks (packages/backend/convex/convex/tasks.ts). */
export type KontinueTask = {
  _id: string;
  title: string;
  description?: string;
  dueDate?: number;
  priority: "low" | "medium" | "high" | "urgent";
  status: "todo" | "in_progress" | "done";
  recurring: boolean;
  /** RRULE-ish ("FREQ=DAILY"); unset for a one-off task. */
  recurrenceRule?: string;
  isAgentTask?: boolean;
  aiInstruction?: string;
  reminderMinutesBefore?: number;
  completedAt?: number;
  createdAt: number;
  updatedAt: number;
};

type TaskFields = {
  title: string;
  description?: string;
  dueDate?: number;
  priority?: KontinueTask["priority"];
  status?: KontinueTask["status"];
  recurring?: boolean;
  recurrenceRule?: string;
  isAgentTask?: boolean;
  aiInstruction?: string;
  reminderMinutesBefore?: number;
};

/** updateTask clears a field when it is passed as null. */
type TaskPatch = {
  taskId: string;
  title?: string;
  description?: string;
  dueDate?: number | null;
  priority?: KontinueTask["priority"];
  status?: KontinueTask["status"];
  recurring?: boolean;
  recurrenceRule?: string | null;
  isAgentTask?: boolean;
  aiInstruction?: string | null;
  reminderMinutesBefore?: number | null;
};

export type KontinueTasksApi = {
  tasks: {
    listTasks: FunctionReference<"query", "public", { status?: KontinueTask["status"] }, KontinueTask[]>;
    createTask: FunctionReference<"mutation", "public", TaskFields, string>;
    updateTask: FunctionReference<"mutation", "public", TaskPatch, null>;
    toggleTaskComplete: FunctionReference<"mutation", "public", { taskId: string }, { done: boolean }>;
    deleteTask: FunctionReference<"mutation", "public", { taskId: string }, null>;
  };
};

export type ProjectBundle = {
  name: string;
  remoteUrl: string | null;
  branch: string | null;
  headSha: string | null;
  headPushed: boolean;
  patch: string;
  changedFiles: string[];
};

export type KodeProjectMovesApi = {
  kodeProjectMoves: {
    sendProjectMove: FunctionReference<"mutation", "public", { name: string; remoteUrl?: string; branch?: string; headSha?: string; headPushed: boolean; patch: string; changedFiles: string[]; chatIds: string[]; fromDevice: string }, string>;
    listProjectMoves: FunctionReference<"query", "public", Record<string, never>, { id: string; name: string; remoteUrl: string | null; branch: string | null; headPushed: boolean; changedFiles: number; chats: number; fromDevice: string; createdAt: number }[]>;
    claimProjectMove: FunctionReference<"mutation", "public", { id: string; deviceId: string }, (ProjectBundle & { chatIds: string[] }) | null>;
    releaseProjectMove: FunctionReference<"mutation", "public", { id: string; cancel?: boolean }, null>;
  };
};

/** A scheduled prompt as Convex keeps it (attachments stay on the device). */
export type MirroredScheduledPrompt = {
  localId: string;
  chatId: string;
  chatTitle?: string;
  text: string;
  modelId: string;
  mode: string;
  reason: string;
  fireAt: number;
  createdAt: number;
};

export const api = anyApi as unknown as KodeConvexApi;
export const projectMovesApi = anyApi as unknown as KodeProjectMovesApi;

export type KodeContinuityApi = {
  /** Continuity the desktop mirrors to Convex (kodeContinuity.ts). */
  kodeContinuity: {
    saveCliSession: FunctionReference<"mutation", "public", { chatId: string; instanceId: string; sessionId: string; device: string }, null>;
    listCliSessions: FunctionReference<
      "query",
      "public",
      Record<string, never>,
      { chatId: string; instanceId: string; sessionId: string; device: string; updatedAt: number }[]
    >;
    upsertScheduledPrompt: FunctionReference<"mutation", "public", MirroredScheduledPrompt, null>;
    removeScheduledPrompt: FunctionReference<"mutation", "public", { localId: string }, null>;
    claimScheduledPrompt: FunctionReference<
      "mutation",
      "public",
      { localId: string; device: string },
      "claimed" | "taken" | "missing"
    >;
    listScheduledPrompts: FunctionReference<"query", "public", Record<string, never>, MirroredScheduledPrompt[]>;
  };
};

export const continuityApi = anyApi as unknown as KodeContinuityApi;
export const webhooksApi = anyApi as unknown as KodeWebhooksApi;
export const tasksApi = anyApi as unknown as KontinueTasksApi;

/** Kontinue chat (web and mobile) monthly usage: messages.getMonthlyUsage. */
export type KontinueChatUsage = {
  planTier: string;
  isPaid: boolean;
  kaiUsed: number;
  kaiLimit: number;
  paidPremiumUsed: number;
  paidPremiumLimit: number;
  paidStandardUsed: number;
  paidStandardLimit: number;
  frontierUsed: number;
  frontierLimit: number;
  monthlyImportUsed: number;
  monthlyImportLimit: number;
};

export const chatUsageApi = anyApi as unknown as {
  messages: { getMonthlyUsage: FunctionReference<"query", "public", Record<string, never>, KontinueChatUsage | null> };
};

// ── Kode remote control (convex/kodeRemote.ts) ─────────────────────────────

export type RemoteCommand = {
  id: string;
  kind: "send" | "approve" | "answer" | "stop";
  chatId: string;
  projectKey: string | null;
  newChat: boolean;
  text?: string;
  modelId?: string;
  mode?: string;
  stepId?: string;
  approved?: boolean;
  values?: string[];
  createdAt: number;
  expiresAt: number;
};

export type RemoteHostState = {
  enabled: boolean;
  commands: RemoteCommand[];
  watchers: { chatId: string; until: number }[];
} | null;

export type RemoteRunSnapshot = {
  status: KodeRemoteRunStatus;
  text: string;
  steps: KodeRemoteStep[];
  pending: KodeRemotePending[];
  modelId?: string;
};

type KodeRemoteApi = {
  kodeRemote: {
    registerDevice: FunctionReference<
      "mutation",
      "public",
      {
        deviceId: string;
        name: string;
        platform: string;
        appVersion?: string;
        enabled: boolean;
        models: { id: string; name: string }[];
        defaultModelId?: string;
      },
      null
    >;
    heartbeat: FunctionReference<"mutation", "public", { deviceId: string }, null>;
    syncWorkspace: FunctionReference<
      "mutation",
      "public",
      {
        deviceId: string;
        projects: { key: string; name: string }[];
        chats: { chatId: string; projectKey: string | null }[];
      },
      null
    >;
    hostState: FunctionReference<"query", "public", { deviceId: string }, RemoteHostState>;
    completeCommand: FunctionReference<"mutation", "public", { commandId: string; ok: boolean; error?: string }, boolean>;
    publishRun: FunctionReference<
      "mutation",
      "public",
      RemoteRunSnapshot & { deviceId: string; chatId: string; notify?: { title: string; body: string } },
      null
    >;
    resetRuns: FunctionReference<"mutation", "public", { deviceId: string }, null>;
    listDevices: FunctionReference<"query", "public", Record<string, never>, RemoteDevice[]>;
    forgetDevice: FunctionReference<"mutation", "public", { deviceId: string }, null>;
  };
};

export type RemoteDevice = {
  deviceId: string;
  name: string;
  platform: string;
  appVersion: string | null;
  enabled: boolean;
  lastSeenAt: number | null;
  running: number;
  awaiting: number;
};

export const remoteApi = anyApi as unknown as KodeRemoteApi;

/** Assistant: morning brief, watch runs and approvals (convex/assistant.ts). */
export type AssistantSettings = {
  enabled: boolean;
  timezone: string;
  briefEnabled: boolean;
  briefTime: string;
  briefDays: number[];
  watchEnabled: boolean;
  watchEveryHours: number;
  sources: string[];
  notes?: string;
  deliverEmail: boolean;
  deliverPush: boolean;
};

export type AssistantItem = {
  _id: string;
  kind: "brief" | "alert" | "action";
  status: "new" | "seen" | "pending" | "running" | "done" | "failed" | "dismissed";
  title: string;
  body: string;
  source: string | null;
  url: string | null;
  actionSummary: string | null;
  result: string | null;
  createdAt: number;
};

export type AssistantApi = {
  assistant: {
    get: FunctionReference<
      "query",
      "public",
      Record<string, never>,
      {
        settings: AssistantSettings;
        canUse: boolean;
        canWatch: boolean;
        minWatchHours: number | null;
        nextBriefAt: number | null;
        nextWatchAt: number | null;
        lastBriefAt: number | null;
      } | null
    >;
    save: FunctionReference<"mutation", "public", { settings: AssistantSettings }, null>;
    inbox: FunctionReference<"query", "public", { limit?: number }, AssistantItem[]>;
    attentionCount: FunctionReference<"query", "public", Record<string, never>, number>;
    markAllSeen: FunctionReference<"mutation", "public", Record<string, never>, null>;
    dismiss: FunctionReference<"mutation", "public", { itemId: string }, null>;
    approve: FunctionReference<"mutation", "public", { itemId: string }, null>;
    runNow: FunctionReference<"mutation", "public", { mode: "brief" | "watch" }, null>;
  };
  connectors: {
    listConnectors: FunctionReference<
      "query",
      "public",
      Record<string, never>,
      { provider: string; connected: boolean; accountLabel?: string }[]
    >;
  };
};

export const assistantApi = anyApi as unknown as AssistantApi;
