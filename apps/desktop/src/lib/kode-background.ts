// Which threads run out of sight: their prompt is due (an automation, a bot, a
// webhook, "send when it resets") and no pane has them open.

export const MAX_BACKGROUND = 3;
/** A prompt leaves the queue a moment before its turn shows as running. */
const GRACE_MS = 30_000;

/** Thread id to when it last had something to do. */
export type Background = Record<string, number>;

export function nextBackground(current: Background, { due, busy, now }: { /** Threads with a due prompt, oldest first. */ due: string[]; busy: (chatId: string) => boolean; now: number }): Background {
  const next: Background = {};
  for (const [chatId, seen] of Object.entries(current)) {
    if (due.includes(chatId) || busy(chatId)) next[chatId] = now;
    else if (now - seen < GRACE_MS) next[chatId] = seen;
  }
  for (const chatId of due) {
    if (chatId in next) continue;
    if (Object.keys(next).length >= MAX_BACKGROUND) break;
    next[chatId] = now;
  }
  return next;
}
