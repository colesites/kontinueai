// Memory across chats (Settings → Personalization → Memory).
//
// The same memories the web and mobile apps use (Convex `memories`), so Kode,
// the web chat and the phone all remember the same things. Facts about the
// user have no scope; facts about one Kode project carry its folder as
// `scope` (the web chat leaves those out).
//
// Kode's own models save with the `save_memory` tool; Claude Code, Codex and
// other agents through Kontinue's MCP server (`remember`, from the inbox).
// Temporary chats neither read nor save. <KodeMemorySync/> keeps a cache of
// the list here, so a turn's prompt never waits on the network.
import { deviceStore } from "@/lib/device-store";
import { useSyncExternalStore } from "react";
import type { KodeExtraTool } from "@/lib/kode-agent";
import type { ServerMemory } from "@/lib/convex-api";

export type MemoryEntry = {
  id: string;
  text: string;
  /** "global", or the Kode project folder it belongs to. */
  scope: string;
  /** Who saved it: you, Kode, or the web chat's automatic memory. */
  source: "you" | "kode" | "auto";
  updatedAt: number;
};

/** Longest single memory. */
export const MAX_MEMORY_CHARS = 500;
/** Most memories put in front of the model per turn. */
const MAX_IN_PROMPT = 40;
/** Memories saved on this Mac before they moved to the server. */
const LEGACY_KEY = "kontinue.kode.memory.v1";

let entries: MemoryEntry[] = [];
const listeners = new Set<() => void>();

function emit() {
  for (const listener of listeners) listener();
}

export function fromServer(rows: ServerMemory[]): MemoryEntry[] {
  return rows.map((row) => ({
    id: row._id,
    text: row.content,
    scope: row.scope ?? "global",
    source: row.savedBy === "kode" ? "kode" : row.savedBy === "user" || row.manuallySaved ? "you" : "auto",
    updatedAt: row.updatedAt,
  }));
}

/** Set by <KodeMemorySync/> whenever the server's list changes. */
export function setMemoryCache(next: MemoryEntry[]) {
  entries = next;
  emit();
}

async function client() {
  const { convex } = await import("@/lib/convex");
  if (!convex) throw new Error("Sign in to use memory.");
  const { api } = await import("@/lib/convex-api");
  return { convex, api };
}

const normalize = (text: string) => text.trim().replace(/\s+/g, " ").slice(0, MAX_MEMORY_CHARS);

export async function addMemory(text: string, scope: string, source: "you" | "kode"): Promise<boolean> {
  const clean = normalize(text);
  if (!clean) return false;
  if (entries.some((e) => e.scope === scope && e.text.toLowerCase() === clean.toLowerCase())) return true;
  const { convex, api } = await client();
  const result = await convex.action(api.memoryWorkers.createManualMemory, {
    type: scope === "global" ? "preference" : "project",
    content: clean,
    ...(scope === "global" ? {} : { scope }),
    savedBy: source === "kode" ? "kode" : "user",
  });
  if (result.skippedForQuota) throw new Error("Memory is full. Forget some memories in Settings, Personalization.");
  return true;
}

export async function updateMemory(id: string, text: string) {
  const clean = normalize(text);
  if (!clean) return removeMemory(id);
  const { convex, api } = await client();
  await convex.action(api.memoryWorkers.updateManualMemory, { memoryId: id, content: clean });
}

export async function removeMemory(id: string) {
  setMemoryCache(entries.filter((e) => e.id !== id));
  const { convex, api } = await client();
  await convex.mutation(api.memories.deleteMemory, { memoryId: id });
}

/** Forget every memory, or one Kode project's. */
export async function clearMemories(scope?: string) {
  setMemoryCache(scope ? entries.filter((e) => e.scope !== scope) : []);
  const { convex, api } = await client();
  for (let round = 0; round < 50; round += 1) {
    const { more } = await convex.mutation(api.memories.forgetMemories, scope ? { scope } : {});
    if (!more) break;
  }
}

/** Upload memories saved on this Mac by the first version of this feature, once. */
export async function migrateLocalMemories() {
  let legacy: { text?: unknown; scope?: unknown; source?: unknown }[] = [];
  try {
    legacy = JSON.parse(deviceStore.getItem(LEGACY_KEY) ?? "[]");
  } catch {
    // Unreadable: nothing to move.
  }
  if (!Array.isArray(legacy) || legacy.length === 0) return;
  for (const item of legacy) {
    if (typeof item?.text !== "string") continue;
    const scope = typeof item.scope === "string" ? item.scope : "global";
    await addMemory(item.text, scope, item.source === "kode" ? "kode" : "you").catch(() => {});
  }
  deviceStore.removeItem(LEGACY_KEY);
}

export function getMemories(): MemoryEntry[] {
  return entries;
}

/** Memories for every chat plus this project's. */
export function memoriesFor(root: string | null): MemoryEntry[] {
  return entries.filter((e) => e.scope === "global" || (!!root && e.scope === root));
}

export function useMemories(): MemoryEntry[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => entries,
    () => entries,
  );
}

/** The memory block for a prompt, or "" when there is nothing to say. */
export function memoryPrompt(root: string | null, options: { canSave: boolean }): string {
  const list = memoriesFor(root).slice(0, MAX_IN_PROMPT);
  const lines = list.map((e) => `- ${e.text}${e.scope === "global" ? "" : " (this project)"}`);
  const intro = lines.length
    ? `MEMORY: things the user wants kept in mind across chats. Follow them unless the user says otherwise now.\n${lines.join("\n")}`
    : "";
  const howToSave = options.canSave
    ? "When the user states a lasting preference or a fact about themselves or this project that should apply to future chats (or says \"remember\"), save it with the memory tool, in one short sentence. Don't save secrets, one-off task details or things already in the project's instructions."
    : "";
  return [intro, howToSave].filter(Boolean).join("\n\n");
}

/** Kode's own models: the tool that saves a memory. */
export function buildMemoryTool(root: string | null): KodeExtraTool {
  return {
    definition: {
      type: "function",
      function: {
        name: "save_memory",
        description:
          "Save a short fact for future chats: a lasting preference of the user, or a fact about this project. One sentence. Not for secrets or one-off task details.",
        parameters: {
          type: "object",
          properties: {
            text: { type: "string", description: "The fact, as one short sentence." },
            scope: {
              type: "string",
              enum: ["project", "global"],
              description: "project: only this project. global: every chat (about the user themselves).",
            },
          },
          required: ["text"],
        },
      },
    },
    describe: (args) => `Remember: ${String(args.text ?? "").slice(0, 80)}`,
    run: async (args) => {
      const scope = args.scope === "global" || !root ? "global" : root;
      try {
        const saved = await addMemory(String(args.text ?? ""), scope, "kode");
        return saved ? `Saved to memory (${scope === "global" ? "all chats" : "this project"}).` : "Nothing to save.";
      } catch (error) {
        return `Could not save to memory: ${error instanceof Error ? error.message : String(error)}`;
      }
    },
  };
}
