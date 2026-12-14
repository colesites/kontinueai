// Context auto-compaction. When a conversation approaches the model's window, we
// summarize the older turns into a compact summary and keep the recent ones, so
// the chat can continue without overflowing. Original messages are NOT deleted
// (they stay in the chat/Convex); we only change what gets SENT to the model.
//
// Summarization is incremental and cached per chat: once we've summarized up to
// message N, later sends only fold in the few new "older" messages, so it's cheap.

import { sendKodeChat, type KodeChatMessage } from "./kode-chat";

// Compact when the conversation exceeds this fraction of the model's window.
const THRESHOLD = 0.85;
// How many of the most recent messages to always keep verbatim.
const KEEP_RECENT = 6;

export type CompactionState = { summary: string; covered: number };

export type CompactionCache = {
  get: () => CompactionState | null;
  set: (state: CompactionState) => void;
};

type HistoryMessage = { role: "user" | "assistant"; content: string };

// Rough token estimate (chars/4). Good enough to decide when to compact; the real
// count comes from provider usage after the turn.
export function estimateTokens(messages: { content?: string | null }[]): number {
  let chars = 0;
  for (const m of messages) chars += m.content?.length ?? 0;
  return Math.ceil(chars / 4);
}

/** Whether `history` is large enough to trigger compaction for the given window. */
export function needsCompaction(
  history: { content?: string | null }[],
  window: number,
): boolean {
  return estimateTokens(history) >= window * THRESHOLD;
}

const SUMMARY_INSTRUCTION =
  "Summarize the conversation into compact but complete context for continuing the work. Preserve: decisions made, important facts, file paths and names, code and architecture choices, the user's preferences, and any unfinished tasks. Output only the summary.";

async function summarize(
  modelId: string,
  priorSummary: string | null,
  messages: HistoryMessage[],
): Promise<string> {
  const convo = messages
    .map((m) => `${m.role}: ${m.content}`)
    .join("\n\n");
  const prefix = priorSummary
    ? `Existing summary so far:\n${priorSummary}\n\nNew messages to fold into it:\n`
    : `Conversation to summarize:\n`;
  const response = await sendKodeChat({
    kontinueServer: true,
    modelId,
    messages: [{ role: "user", content: `${SUMMARY_INSTRUCTION}\n\n${prefix}${convo}` }],
  });
  return response.content || priorSummary || "";
}

/**
 * Summarize a (possibly huge) span of messages without ever sending more than the
 * model's window in one call. This matters when the user grows a chat on a large
 * window model, then switches BACK to a smaller-window model (e.g. Kode 1.0): the
 * older history can exceed that window, so we fold it in window-sized chunks.
 */
async function summarizeChunked(
  modelId: string,
  priorSummary: string | null,
  messages: HistoryMessage[],
  window: number,
): Promise<string> {
  // Leave headroom for the instruction + running summary + the model's reply.
  const budget = Math.max(2000, Math.floor(window * 0.5));
  let summary = priorSummary;
  let chunk: HistoryMessage[] = [];
  let chunkTokens = 0;

  const flush = async () => {
    if (chunk.length === 0) return;
    summary = await summarize(modelId, summary, chunk);
    chunk = [];
    chunkTokens = 0;
  };

  for (const message of messages) {
    // A single message larger than the budget is truncated for the summary only
    // (the original stays intact in the chat); otherwise it could never fit.
    const tokens = estimateTokens([message]);
    const safe =
      tokens > budget
        ? { role: message.role, content: message.content.slice(0, budget * 4) }
        : message;

    if (chunkTokens > 0 && chunkTokens + Math.min(tokens, budget) > budget) {
      await flush();
    }
    chunk.push(safe);
    chunkTokens += Math.min(tokens, budget);
  }
  await flush();

  return summary ?? "";
}

export type CompactResult = {
  messages: KodeChatMessage[];
  compacted: boolean;
};

/**
 * Return the message list to actually send to the model. If the conversation is
 * under the threshold, returns it unchanged. Otherwise returns
 * [summary-of-older, ...recent] and updates the per-chat cache.
 */
export async function compactHistory(
  history: HistoryMessage[],
  window: number,
  modelId: string,
  cache: CompactionCache,
): Promise<CompactResult> {
  const used = estimateTokens(history);
  if (used < window * THRESHOLD) {
    return { messages: history, compacted: false };
  }

  const olderEnd = Math.max(0, history.length - KEEP_RECENT);
  if (olderEnd === 0) {
    // Too few messages to compact (a single huge message) — send as-is.
    return { messages: history, compacted: false };
  }

  const recent = history.slice(olderEnd);
  const prior = cache.get();

  let summary: string;
  if (prior && prior.covered <= olderEnd) {
    const delta = history.slice(prior.covered, olderEnd);
    summary =
      delta.length === 0
        ? prior.summary
        : await summarizeChunked(modelId, prior.summary, delta, window);
  } else {
    summary = await summarizeChunked(
      modelId,
      null,
      history.slice(0, olderEnd),
      window,
    );
  }

  cache.set({ summary, covered: olderEnd });

  return {
    messages: [
      { role: "user", content: `[Summary of earlier conversation]\n${summary}` },
      ...recent,
    ],
    compacted: true,
  };
}

/** Tool results kept whole however full the context gets (the latest ones). */
const KEEP_RECENT_TOOL_RESULTS = 8;
const TRIMMED_HEAD = 400;
/** Token saver: results kept whole, and how many older ones are cut at once. */
const SAVER_KEEP_RECENT = 4;
const SAVER_BATCH = 6;
const TRIM_NOTE = "\n…[earlier tool output trimmed to keep the conversation within its context budget. Run the tool again if you need it.]";

/**
 * Keep one long turn inside the context budget. Compaction runs between turns,
 * but inside a turn every file read and command output is added to the
 * request, so a long run could grow to several times the budget: slower and
 * pricier calls, and eventually a request the model refuses. Once the turn
 * passes 70% of the budget, the oldest tool results (beyond the latest few)
 * are cut to their first lines, oldest first, until it is back under 60%.
 * Returns how many were trimmed; `messages` is changed in place.
 */
export function trimToolResults(
  messages: { role: string; content?: unknown }[],
  budget: number,
  options: { saver?: boolean } = {},
): number {
  // Token saver: don't wait for the budget. Once SAVER_BATCH results have
  // piled up beyond the latest few, collapse all of them at once. In batches,
  // not one per step: each trim changes earlier messages, and the provider's
  // prompt cache only survives up to the first changed message.
  if (options.saver) {
    const toolIndexes = messages.flatMap((m, i) => (m.role === "tool" ? [i] : []));
    const older = toolIndexes.slice(0, Math.max(0, toolIndexes.length - SAVER_KEEP_RECENT));
    const pending = older.filter((i) => {
      const c = messages[i].content;
      return typeof c === "string" && c.length > TRIMMED_HEAD + TRIM_NOTE.length && !c.endsWith(TRIM_NOTE);
    });
    if (pending.length >= SAVER_BATCH) {
      for (const index of pending) {
        const message = messages[index];
        message.content = (message.content as string).slice(0, TRIMMED_HEAD) + TRIM_NOTE;
      }
      return pending.length + trimToolResults(messages, budget);
    }
  }
  const size = () => {
    let chars = 0;
    for (const m of messages) chars += typeof m.content === "string" ? m.content.length : JSON.stringify(m.content ?? "").length;
    return Math.ceil(chars / 4);
  };
  if (!budget || size() < budget * 0.7) return 0;
  const toolIndexes = messages.flatMap((m, i) => (m.role === "tool" ? [i] : []));
  const trimmable = toolIndexes.slice(0, Math.max(0, toolIndexes.length - KEEP_RECENT_TOOL_RESULTS));
  let trimmed = 0;
  for (const index of trimmable) {
    const message = messages[index];
    if (typeof message.content !== "string" || message.content.length <= TRIMMED_HEAD + TRIM_NOTE.length) continue;
    if (message.content.endsWith(TRIM_NOTE)) continue;
    message.content = message.content.slice(0, TRIMMED_HEAD) + TRIM_NOTE;
    trimmed += 1;
    if (size() < budget * 0.6) break;
  }
  return trimmed;
}
