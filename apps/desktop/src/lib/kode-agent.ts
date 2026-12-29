// Kode's agent, seen from the window. The loop, its tools and its permission
// rules run in Rust (src-tauri/src/agent). This starts a run, passes on what
// it reports, and answers what only the window knows: your approvals and
// choices, the sign-in token, and tools and hooks that belong to the app.

import type { LanguageModelUsage } from "ai";
import { ensureKontinueServer } from "./desktop-auth";
import {
  getSessionToken,
  type KodeChatMessage,
  type KodeChatUsageResponse,
  type KodeContentPart,
  type KodeToolDefinition,
  toLanguageModelUsage,
} from "./kode-chat";
import { getMcpPermission, type McpPermission, setMcpPermission } from "./kode-mcp";
import { getDisabledSkills } from "./kode-skills";
import type { KodeAgentMode, KodeTodo, ToolArgs } from "./kode-tools";
import { emitProjectFileChange, type ProjectFileChange } from "./project-file-events";
import { followRun } from "./rust-run";

// "Deny, and tell Kode what to do instead": the note rides along with the denial.
const denialNotes = new Map<string, string>();

/** Attach what the user wants instead to the next denial of this step. */
export function setDenialNote(stepId: string, note: string) {
  if (note.trim()) denialNotes.set(stepId, note.trim());
}

export type KodeToolStepState = "pending-approval" | "pending-options" | "running" | "done" | "error" | "rejected";

// A single tool invocation surfaced to the UI (rendered as a Tool/Confirmation card).
export type KodeToolStep = {
  id: string;
  name: string;
  args: ToolArgs;
  description: string;
  state: KodeToolStepState;
  result?: string;
  /** While it waits for you: what "Always allow" would let through. */
  remember?: string;
};

export type RunKodeAgentParams = {
  /** Fast mode: use the model's fast variant when the plan allows it. */
  fast?: boolean;
  /** Requested reasoning effort (the server maps it to what the model supports). */
  reasoningEffort?: string;
  /** Token saver (kode-ultra.ts): trim old tool output early, cap huge results. */
  tokenSaver?: boolean;
  modelId: string;
  /** Prior user/assistant text turns (no tool messages). */
  history: KodeChatMessage[];
  userText: string;
  /** Multimodal content (text + images) for the user turn; overrides userText when set. */
  userContent?: KodeContentPart[];
  mode: KodeAgentMode;
  /** The permission mode right now. Read before every step, so changing it in
   *  the picker applies to the turn that is already running. */
  getMode?: () => KodeAgentMode;
  /** Messages sent while the turn runs. Read before every step and before the
   *  turn ends, so they join the work instead of stopping it. */
  takeSteered?: () => (string | KodeContentPart[])[];
  /** Absolute on-disk path of the active project, or null if none is open. */
  projectRoot: string | null;
  /** The chat this run belongs to (background tasks are listed per chat). */
  chatId?: string | null;
  /** Extra system guidance (e.g. an imported coding-session continuation brief). */
  extraSystemContext?: string;
  /** One reply in the format `extraSystemContext` asks for: it may read the
   *  project, but keeps no checklist and asks nothing (kode-run-once.ts). */
  answerOnly?: boolean;
  /** Skill names that were loaded/invoked in prior turns — injected upfront so a
   *  model switch keeps the task's active skill context. */
  activeSkills?: string[];
  /** Tools discovered from connected MCP servers, appended to the toolset. */
  mcpTools?: KodeToolDefinition[];
  /** Models it may start sub-agents with (src-tauri/src/subagents). */
  subagents?: { id: string; name: string; provider?: string }[];
  /** App-provided tools, run in the app; not in Plan mode. */
  extraTools?: KodeExtraTool[];
  onText: (delta: string) => void;
  onReasoning: (delta: string) => void;
  /** Upsert a tool step by id (render or update its card). */
  onToolStep: (step: KodeToolStep) => void;
  /** Resolve true to run the tool, false to reject it. */
  requestApproval: (step: KodeToolStep) => Promise<boolean>;
  /** Resolve with the option value(s) the user selected for an ask_options call. */
  requestOptions: (step: KodeToolStep) => Promise<string[]>;
  /** Called when the model updates its plan/todo list. */
  onTodos?: (todos: KodeTodo[]) => void;
  /** Work it all the way through: more steps, stricter rules. */
  ultra?: boolean;
  /** The chat's context budget in tokens; a long turn is kept inside it. */
  contextBudget?: number;
  reasoningEnabled?: boolean;
  /** Abort the run between/within steps (the Stop button). */
  signal?: AbortSignal;
};

/** A tool the app runs itself. `run` returns the text the model sees. */
export type KodeExtraTool = {
  definition: KodeToolDefinition;
  /** Short label for the tool card. */
  describe: (args: Record<string, unknown>) => string;
  /** Ask before running in Supervised mode. */
  needsApproval?: boolean;
  run: (args: Record<string, unknown>, signal?: AbortSignal) => Promise<string>;
};

export type RunKodeAgentResult = {
  content: string;
  /** The LAST model call's usage — represents the current context size (for the
   *  context meter). NOT the whole turn's cost. */
  usage?: LanguageModelUsage;
  /** SUM of tokens across every model call this turn (all agent iterations) — the
   *  real cost of the turn, used to meter token-based usage/billing. */
  tokensConsumed: number;
  /** Skill names loaded via `load_skill` this turn, for active-skill tracking. */
  loadedSkills: string[];
  /** True when the user stopped the run via the Stop button. */
  stopped?: boolean;
};

type AgentEvent =
  | { type: "text"; delta: string }
  | { type: "reasoning"; delta: string }
  | { type: "step"; step: KodeToolStep }
  | { type: "todos"; todos: KodeTodo[] }
  | ({ type: "fileChange" } & ProjectFileChange)
  | { type: "mcpPermission"; name: string; permission: McpPermission }
  | ({ type: "ask"; callId: number } & Question)
  | { type: "done"; result: Omit<RunKodeAgentResult, "usage"> & { usage: KodeChatUsageResponse | null } }
  | { type: "failed"; message: string };

type ToolCall = { name: string; args: Record<string, unknown> };

/** What the loop asks the window (`host.ask` in Rust). */
type Question =
  | { kind: "state"; payload: { take: boolean } }
  | { kind: "token"; payload: { fresh: boolean } }
  | { kind: "approval" | "options"; payload: { step: KodeToolStep } }
  | { kind: "mcpPermission"; payload: { name: string } }
  | { kind: "describe" | "tool" | "hookBefore"; payload: ToolCall };

async function answer(question: Question, params: RunKodeAgentParams): Promise<unknown> {
  const appTool = (name: string) => params.extraTools?.find((tool) => tool.definition.function.name === name);
  switch (question.kind) {
    case "state":
      return {
        mode: params.getMode?.() ?? params.mode,
        sent: question.payload.take ? (params.takeSteered?.() ?? []) : [],
        stopped: params.signal?.aborted ?? false,
      };
    case "token":
      await ensureKontinueServer();
      return getSessionToken(question.payload);
    case "approval": {
      const { step } = question.payload;
      const approved = await params.requestApproval(step);
      const note = denialNotes.get(step.id);
      denialNotes.delete(step.id);
      return { approved, note };
    }
    case "options":
      return params.requestOptions(question.payload.step);
    case "mcpPermission":
      return getMcpPermission(question.payload.name);
    case "describe":
      return appTool(question.payload.name)?.describe(question.payload.args);
    case "tool":
      return appTool(question.payload.name)?.run(question.payload.args, params.signal);
  }
}

/** Run one turn: stream the reply, run the tools it calls, and go on until
 *  the work is done or `signal` stops it. */
export async function runKodeAgent(params: RunKodeAgentParams): Promise<RunKodeAgentResult> {
  let result: RunKodeAgentResult | undefined;
  const request = (runId: string) => ({
    runId,
    modelId: params.modelId,
    history: params.history,
    userText: params.userText,
    userContent: params.userContent,
    mode: params.getMode?.() ?? params.mode,
    projectRoot: params.projectRoot,
    chatId: params.chatId,
    extraSystemContext: params.extraSystemContext,
    answerOnly: params.answerOnly,
    activeSkills: params.activeSkills,
    disabledSkills: getDisabledSkills(),
    mcpTools: params.mcpTools,
    extraTools: params.extraTools?.map(({ definition, needsApproval }) => ({ definition, needsApproval })),
    subagents: params.subagents,
    ultra: params.ultra,
    contextBudget: params.contextBudget && Math.round(params.contextBudget),
    reasoningEnabled: params.reasoningEnabled,
    reasoningEffort: params.reasoningEffort,
    fast: params.fast,
    tokenSaver: params.tokenSaver,
  });
  await followRun<AgentEvent>("agent_run", (runId) => ({ request: request(runId) }), {
    signal: params.signal,
    answer: (question) => answer(question, params),
    onEvent: (event) => {
      switch (event.type) {
        case "text":
          params.onText(event.delta);
          return;
        case "reasoning":
          params.onReasoning(event.delta);
          return;
        case "step":
          params.onToolStep(event.step);
          return;
        case "todos":
          params.onTodos?.(event.todos);
          return;
        case "fileChange":
          emitProjectFileChange({ root: event.root, path: event.path, kind: event.kind });
          return;
        case "mcpPermission":
          setMcpPermission(event.name, event.permission);
          return;
        case "done":
          result = { ...event.result, usage: toLanguageModelUsage(event.result.usage ?? undefined) };
          return true;
        case "failed":
          throw new Error(event.message);
      }
    },
  });
  if (!result) throw new Error("Kode ended without a reply.");
  return result;
}
