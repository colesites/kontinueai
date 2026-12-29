// What other agents can see and ask of Kontinue through its MCP server.
//
// Rust answers them and carries out what they ask (src-tauri/src/inbox.rs,
// src-tauri/src/subagents). The window tells it which projects, threads and
// models there are, and does the parts that need your account: saving a chat
// or a memory, and the sign-in token.

import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { getSessionToken } from "./kode-chat";
import { recordAgentRun } from "./agent-ledger";
import { ensureKontinueServer } from "./desktop-auth";
import { useKodeAgentRuntime } from "./kode-agent-runtime";
import { useBotThreads } from "./kode-bots";
import { saveCliSession } from "./kode-cli";
import { useSubagentModels } from "./kode-fanout";
import { addMemory } from "./kode-memory";
import { getPanes, threadsOnScreen } from "./kode-panes";
import { withSteps } from "./kode-steps";
import { linkSubagentChat } from "./kode-subagent-links";
import { useKodeWorkspace } from "./kode-workspace";
import type { KodeToolStep } from "./kode-agent";
import type { KodeTodo } from "./kode-tools";
import { followRun } from "./rust-run";

export async function mcpServerCommand(): Promise<{ command: string; args: string[] } | null> {
  try {
    return await invoke<{ command: string; args: string[] }>("kode_mcp_server_command");
  } catch {
    return null;
  }
}

/** A finished sub-agent, to keep as a chat (Record in src-tauri/src/subagents). */
export type SubagentRecord = {
  title: string;
  prompt: string;
  modelId: string;
  modelName: string;
  parentChatId: string | null;
  root: string;
  reply: string;
  steps: KodeToolStep[];
  todos: KodeTodo[];
  /** The agent's own session: [instance id, session id]. */
  session: [string, string] | null;
};

type Account = Pick<ReturnType<typeof useKodeWorkspace>, "ensureFolder" | "createKodeChatRecord" | "addMessageRecord">;
type Workspace = ReturnType<typeof useKodeWorkspace> &
  Pick<ReturnType<typeof useBotThreads>, "assign"> &
  Pick<ReturnType<typeof useKodeAgentRuntime>, "statusByChat">;

/** Its chat can be read and continued. It shows inside the parent chat, not the sidebar. */
export async function saveSubagentRun(record: SubagentRecord, workspace: Account): Promise<string> {
  const { title, prompt, modelId: model, root } = record;
  const chatId = await workspace.createKodeChatRecord({ title, projectId: workspace.ensureFolder(root) });
  linkSubagentChat(chatId, { parentChatId: record.parentChatId, model: record.modelName, root });
  if (record.session) saveCliSession(chatId, ...record.session);
  await workspace.addMessageRecord({ chatId, role: "user", content: prompt, model });
  await workspace.addMessageRecord({
    chatId,
    role: "assistant",
    content: withSteps(record.reply, record.steps),
    model,
    todos: record.todos.length ? record.todos : undefined,
  });
  return chatId;
}

type Question =
  | { kind: "token"; payload: { fresh: boolean } }
  | { kind: "saveRun"; payload: SubagentRecord }
  | { kind: "newThread"; payload: { projectPath: string; title: string } }
  | { kind: "remember"; payload: { text: string; scope: string } }
  | { kind: "workspace" }
  | { kind: "openThread"; payload: { projectPath: string | null; title: string } }
  | { kind: "assign"; payload: { botId: string; text: string } }
  | { kind: "archive"; payload: { chatId: string } }
  | { kind: "removeFolders"; payload: { ids: string[] } };

/** Projects and threads (src-tauri/src/desk.rs); null while they load, so nothing is decided on an empty list. */
function snapshot({ folders, kodeChats, kodeChatsLoaded, statusByChat, activeChatId }: Workspace) {
  if (!kodeChatsLoaded) return null;
  const onScreen = new Set([activeChatId, ...threadsOnScreen(getPanes())]);
  return {
    folders: folders.map(({ id, path }) => ({ id, path })),
    chats: kodeChats.map(({ id, title, projectId, updatedAt }) => ({
      id,
      title,
      projectId,
      updatedAt,
      busy: onScreen.has(id) || (statusByChat[id] ?? "idle") !== "idle",
    })),
  };
}

async function answer(question: Question, workspace: Workspace): Promise<unknown> {
  switch (question.kind) {
    case "token":
      await ensureKontinueServer();
      return getSessionToken(question.payload);
    case "saveRun":
      return saveSubagentRun(question.payload, workspace);
    case "newThread": {
      const { projectPath, title } = question.payload;
      return workspace.createKodeChatRecord({ title, projectId: workspace.ensureFolder(projectPath) });
    }
    case "remember":
      return addMemory(question.payload.text, question.payload.scope, "kode");
    case "workspace":
      return snapshot(workspace);
    case "openThread": {
      const { projectPath, title } = question.payload;
      const folder = workspace.folders.find((item) => item.path === projectPath);
      return workspace.createKodeChatRecord({ title, projectId: folder?.id ?? null });
    }
    case "assign":
      return workspace.assign(question.payload.botId, question.payload.text);
    case "archive": {
      const { chatId } = question.payload;
      // Not one you're looking at.
      if (workspace.activeChatId !== chatId && !threadsOnScreen(getPanes()).includes(chatId)) await workspace.archiveKodeChat(chatId, true);
      return null;
    }
    case "removeFolders":
      for (const id of question.payload.ids) workspace.removeFolder(id);
      return null;
  }
}

/** Mount once (ViewLayout): say what there is, and answer Rust's questions. */
export function useOrchestrationBridge() {
  const workspace = { ...useKodeWorkspace(), assign: useBotThreads().assign, statusByChat: useKodeAgentRuntime().statusByChat };
  const { folders, kodeChats } = workspace;
  const models = useSubagentModels();
  const latest = useRef(workspace);
  latest.current = workspace;

  // Published (debounced) whenever projects, threads or models change.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      const state = {
        folders: folders.map(({ id, name, path }) => ({ id, name, path })),
        threads: kodeChats.map((chat) => ({
          id: chat.id,
          title: chat.title,
          projectId: chat.projectId ?? null,
          updatedAt: chat.updatedAt,
          importedFrom: chat.importSource?.provider ?? null,
          importedPath: chat.importSource?.projectPath ?? null,
        })),
        models,
        defaultModel: KODE_MODEL_ID,
      };
      void invoke("inbox_publish", { state }).catch((error) => console.error("Could not publish threads", error));
    }, 1_500);
    return () => window.clearTimeout(timer);
  }, [folders, kodeChats, models]);

  useEffect(() => {
    const closed = new AbortController();
    void followRun<{ type: "ask"; callId: number } & Question>("desk_open", (runId) => ({ runId }), {
      signal: closed.signal,
      onEvent: () => false,
      answer: (question) => answer(question, latest.current),
    }).catch((error) => console.error("Background work can't reach your account", error));
    const spent = listen<{ instance: string; tokens: number }>("agent-spent", ({ payload }) => recordAgentRun(payload.instance, payload.tokens));
    return () => {
      closed.abort();
      void spent.then((stop) => stop());
    };
  }, []);
}
