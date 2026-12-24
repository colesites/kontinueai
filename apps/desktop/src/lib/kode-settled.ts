// Threads nothing has happened in for a few days settle at the bottom of the
// sidebar, so projects show what you are working on.

import type { Attention } from "./kode-attention";
import type { KodeChat } from "./kode-workspace";

export const SETTLED_AFTER_MS = 3 * 86_400_000;

export function isSettled(chat: KodeChat, { now, attention, activeChatId }: { now: number; attention: Attention; activeChatId: string | null }): boolean {
  return chat.pinnedAt === null && attention === null && chat.id !== activeChatId && now - chat.updatedAt > SETTLED_AFTER_MS;
}
