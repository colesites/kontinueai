// Kode's permission modes and checklist, as the window shows them. The tools and
// the rules for when to ask live in Rust (src-tauri/src/agent/rules.rs).

import { invoke } from "@tauri-apps/api/core";

// Agent permission & execution modes:
//   supervised       – Ask before commands and file changes.
//   auto_edits       – Auto-approve edits, ask before commands.
//   auto             – Supported providers approve routine actions, others still ask.
//   full_access      – Allow commands and edits without prompts.
//   design           – Design-first mode, prioritize visual UI/UX layout and styles.
export type KodeAgentMode =
  | "supervised"
  | "auto_edits"
  | "auto"
  | "full_access"
  | "design"
  | "ask"  // backward-compat alias for supervised
  | "plan"; // read-only: investigate, then propose a plan

export const KODE_AGENT_MODES: {
  id: KodeAgentMode;
  label: string;
  description: string;
  icon: "Lock" | "FileEdit" | "Sparkles" | "Zap" | "ClipboardList";
}[] = [
  {
    id: "plan",
    label: "Plan",
    description: "Explores read-only, then proposes a plan",
    icon: "ClipboardList",
  },
  {
    id: "supervised",
    label: "Ask first",
    description: "Asks before edits and commands",
    icon: "Lock",
  },
  {
    id: "auto_edits",
    label: "Edit files",
    description: "Edits freely, asks before commands",
    icon: "FileEdit",
  },
  {
    id: "auto",
    label: "Auto",
    description: "Approves routine actions, asks for risky ones",
    icon: "Sparkles",
  },
  {
    id: "full_access",
    label: "Full access",
    description: "Never asks. Use in trusted projects",
    icon: "Zap",
  },
];

export type KodeTodoStatus = "pending" | "in_progress" | "completed" | "cancelled";
export type KodeTodo = {
  title: string;
  description?: string;
  status: KodeTodoStatus;
};

export type ToolArgs = Record<string, unknown>;

/** Whether a step that is waiting for you would still ask in this mode. */
export const stillNeedsApproval = (name: string, mode: KodeAgentMode, args: ToolArgs) =>
  invoke<boolean>("agent_needs_approval", { name, mode, args });
