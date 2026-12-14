// Ultra and Token saver: two switches that work the same whatever runs the chat.
//
// Ultra (per chat, in the reasoning menu) is Kode's general take on Claude
// Code's "ultracode" (standing workflow orchestration) and Codex's /goal (keep
// going until the objective is done). Claude Code gets its own `ultracode`
// keyword, which it ignores where its workflows aren't available. Every runner
// gets the same working rules: plan first, split independent work across
// sub-agents, verify, review the change, and don't stop early. It also runs at
// the model's highest reasoning level, and Kode's own loop gets more steps.
//
// Token saver (Settings → General, on by default) cuts what a turn costs
// without changing the answer: older tool output in a long turn is collapsed
// in batches (batches, so the provider's prompt cache survives between
// steps), one huge tool result is cut to its head and tail, and every agent
// is asked to read narrowly and reply briefly.
import type { KodeEffort } from "@repo/ai/lib/kode";
import type { ProviderKind } from "@/lib/app-settings";

/** Kode's own loop: steps per turn normally / with Ultra. */
export const KODE_STEPS = 80;
export const KODE_ULTRA_STEPS = 200;

/** The highest level a model offers (Ultra runs there). */
export function highestEffort(efforts: KodeEffort[]): KodeEffort | null {
  const order: KodeEffort[] = ["low", "medium", "high", "xhigh", "max"];
  return [...efforts].sort((a, b) => order.indexOf(b) - order.indexOf(a))[0] ?? null;
}

const ULTRA_RULES = [
  "Ultra is on: the user wants this done completely and well, not quickly.",
  "Before changing anything, read enough of the code to understand it, then write the plan as your checklist.",
  "When parts of the work are independent (separate files, areas or questions), hand them to sub-agents in parallel and combine their results, instead of doing everything one by one.",
  "Verify as you go: run the project's typecheck, tests, linter or build where it has them, and fix what fails.",
  "Before finishing, review your whole change once as a reviewer would: bugs, edge cases, leftovers, anything the user asked for that is missing.",
  "Do not stop at a partial or 'good enough' result and do not ask whether to continue: keep working until every checklist item is done, or until you are truly blocked on something only the user can decide.",
];

/** Kode's own models: system prompt addition. */
export const KODE_ULTRA_PROMPT = `ULTRA MODE\n${ULTRA_RULES.map((r) => `- ${r}`).join("\n")}\n- Your sub-agent tool is run_subagents.`;

const SAVER_RULES = [
  "Keep token use low without cutting corners on the result.",
  "Search before you read: find the place with a search, then read only the lines you need, not whole large files.",
  "Don't read the same file twice unless it changed, and don't print whole files or long logs back to the user.",
  "Show changes as short summaries or small excerpts, not full listings.",
  "Keep progress notes and the final report short: what changed, what was checked, what is left.",
];

/** Kode's own models: system prompt addition. */
export const KODE_SAVER_PROMPT = `TOKEN SAVER\n${SAVER_RULES.map((r) => `- ${r}`).join("\n")}`;

/** Agents from Settings → Providers: rules for the <kontinue-instructions> block. */
export function agentRules(kind: ProviderKind, options: { ultra?: boolean; tokenSaver?: boolean }): string[] {
  const rules: string[] = [];
  if (options.ultra) {
    rules.push(...ULTRA_RULES);
    rules.push(
      kind === "claude"
        ? "Use your Task/Agent tool (or workflows, where available) for the parallel parts."
        : "Use your own sub-agent or task tool for the parallel parts when you have one; otherwise work through them in order.",
    );
  }
  if (options.tokenSaver) rules.push(...SAVER_RULES);
  return rules;
}

/**
 * Claude Code: its own trigger. A prompt containing "ultracode" turns that
 * turn into a workflow run; Claude Code ignores it where workflows aren't on.
 */
export function withUltraKeyword(kind: ProviderKind, prompt: string): string {
  return kind === "claude" ? `${prompt}\n\nultracode` : prompt;
}

/** One tool result larger than this is cut to its head and tail (token saver). */
export const SAVER_MAX_TOOL_CHARS = 24_000;

export function capToolResult(text: string, max = SAVER_MAX_TOOL_CHARS): string {
  if (text.length <= max) return text;
  const head = Math.floor(max * 0.7);
  const tail = max - head;
  const cut = text.length - head - tail;
  return `${text.slice(0, head)}\n…[${cut.toLocaleString("en-US")} characters left out to save tokens. Read a narrower range or search if you need them.]…\n${text.slice(-tail)}`;
}
