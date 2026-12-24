// What Kode knows about you and your project before a turn starts:
//
// - Project instructions: KODE.md, AGENTS.md, CLAUDE.md (and .kode/
//   instructions.md) at the project root, for Kode's own models. Claude Code,
//   Codex, Cursor and OpenCode already read their own files, so agents from
//   Settings → Providers don't get them twice.
// - Personalization (Settings → Personalization): your name, about you, how
//   Kode should respond, and a response style. Every model and agent.
// - Memory (kode-memory.ts). Every model and agent; not in temporary chats.
import { invoke } from "@tauri-apps/api/core";
import { getSettings, type AppSettings } from "@/lib/app-settings";
import { botPrompt } from "@/lib/kode-bots";
import { memoryPrompt } from "@/lib/kode-memory";

export type ResponseStyle = "default" | "concise" | "explanatory" | "learning" | "formal";

export const RESPONSE_STYLES: { value: ResponseStyle; label: string; hint: string; rule: string }[] = [
  { value: "default", label: "Default", hint: "Kode's usual answers", rule: "" },
  {
    value: "concise",
    label: "Concise",
    hint: "Short and direct",
    rule: "Answer briefly and directly. Skip preamble, recaps and pleasantries; use short bullet points over paragraphs.",
  },
  {
    value: "explanatory",
    label: "Explanatory",
    hint: "Explains the why",
    rule: "Explain your reasoning and the trade-offs behind your choices, and point out how the pieces of code fit together, so the user understands the change, not just what changed.",
  },
  {
    value: "learning",
    label: "Learning",
    hint: "Teaches as it goes",
    rule: "The user wants to learn. Explain concepts as you use them, and where it helps, leave a small, clearly marked piece of the work (a TODO) for the user to write themselves, with a hint.",
  },
  {
    value: "formal",
    label: "Formal",
    hint: "Clear and professional",
    rule: "Write in a clear, professional, well-structured tone with complete sentences.",
  },
];

/** Files read for Kode's own models, in this order; duplicates are skipped. */
export const PROJECT_INSTRUCTION_FILES = ["KODE.md", "AGENTS.md", "CLAUDE.md", ".kode/instructions.md"];
/** Longest instructions file taken whole. */
const MAX_FILE_CHARS = 20_000;

async function readProjectFile(root: string, path: string): Promise<string | null> {
  try {
    return await invoke<string>("kode_read_file", { root, path });
  } catch {
    return null;
  }
}

/**
 * The project's instruction files as one block, or "". A line that is only
 * "@OTHER.md" (Claude Code's import syntax, e.g. CLAUDE.md → @AGENTS.md) pulls
 * that file in place, once.
 */
export async function loadProjectInstructions(root: string): Promise<string> {
  const seen = new Set<string>();
  const parts: string[] = [];
  const expand = async (text: string, depth: number): Promise<string> => {
    if (depth > 2) return text;
    const out: string[] = [];
    for (const line of text.split("\n")) {
      const ref = line.trim().match(/^@([\w./-]+\.md)$/)?.[1];
      if (ref && !ref.startsWith("/") && !ref.includes("..")) {
        if (seen.has(ref)) continue;
        const body = await readProjectFile(root, ref);
        if (body !== null) {
          seen.add(ref);
          out.push(await expand(body, depth + 1));
          continue;
        }
      }
      out.push(line);
    }
    return out.join("\n");
  };
  const bodies = new Set<string>();
  for (const name of PROJECT_INSTRUCTION_FILES) {
    if (seen.has(name)) continue;
    const raw = await readProjectFile(root, name);
    if (raw === null || !raw.trim()) continue;
    seen.add(name);
    const body = (await expand(raw, 0)).trim();
    // CLAUDE.md is often a copy or symlink of AGENTS.md.
    if (!body || bodies.has(body)) continue;
    bodies.add(body);
    const clipped = body.length > MAX_FILE_CHARS ? `${body.slice(0, MAX_FILE_CHARS)}\n…(rest of ${name} left out)` : body;
    parts.push(`<file path="${name}">\n${clipped}\n</file>`);
  }
  if (!parts.length) return "";
  return `PROJECT INSTRUCTIONS: the project's own rules for agents. Follow them; they override generic habits.\n${parts.join("\n\n")}`;
}

/** Personalization as prompt text, or "" when nothing is set. */
export function personalizationPrompt(settings: AppSettings = getSettings()): string {
  const lines: string[] = [];
  if (settings.personalName.trim()) lines.push(`The user's name: ${settings.personalName.trim()}.`);
  if (settings.personalAbout.trim()) lines.push(`About the user: ${settings.personalAbout.trim()}`);
  if (settings.personalInstructions.trim()) lines.push(`How the user wants you to respond: ${settings.personalInstructions.trim()}`);
  const style = RESPONSE_STYLES.find((s) => s.value === settings.responseStyle);
  if (style?.rule) lines.push(`Response style (${style.label}): ${style.rule}`);
  return lines.length ? `PERSONALIZATION\n${lines.join("\n")}` : "";
}

export type PersonalContextOptions = {
  root: string | null;
  /** The thread it is for: a bot's thread says who the bot is. */
  chatId: string | null;
  /** Temporary chat: no memory, nothing saved. */
  temporary?: boolean;
  /** Kode's own models read project instruction files; agents read their own. */
  includeProjectInstructions: boolean;
  /** The model can save memories (Kode tool or the Kontinue MCP server). */
  canSaveMemory: boolean;
};

/** Everything above, as one block for the system prompt ("" when empty). */
export async function buildPersonalContext(options: PersonalContextOptions): Promise<string> {
  const settings = getSettings();
  const blocks: string[] = [botPrompt(options.chatId)];
  if (options.includeProjectInstructions && settings.kodeProjectInstructions && options.root) {
    blocks.push(await loadProjectInstructions(options.root));
  }
  blocks.push(personalizationPrompt(settings));
  if (settings.kodeMemory && !options.temporary) {
    blocks.push(memoryPrompt(options.root, { canSave: options.canSaveMemory && settings.kodeMemorySave }));
  }
  if (options.temporary) blocks.push("This is a temporary chat: it is deleted when the user leaves it. Don't save anything to memory.");
  return blocks.filter(Boolean).join("\n\n");
}
