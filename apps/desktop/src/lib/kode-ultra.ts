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
// is asked to read narrowly and reply briefly. The rules themselves are in
// Rust (src-tauri/src/providers/turn.rs, src-tauri/src/agent).
import type { KodeEffort } from "@repo/ai/lib/kode";

/** The highest level a model offers (Ultra runs there). */
export function highestEffort(efforts: KodeEffort[]): KodeEffort | null {
  const order: KodeEffort[] = ["low", "medium", "high", "xhigh", "max"];
  return [...efforts].sort((a, b) => order.indexOf(b) - order.indexOf(a))[0] ?? null;
}
