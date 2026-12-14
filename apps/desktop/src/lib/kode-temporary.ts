// Temporary chats: a chat marked temporary (toggle on the new-chat screen)
// doesn't read or save memory, and is deleted once you leave it. A chat still
// running when you leave is deleted at the next sweep (the next chat switch or
// app start), so a turn is never cut off.
import { useEffect } from "react";
import { forgetChatPrefs, temporaryChatIds } from "@/lib/kode-chat-prefs";

export function useTemporaryChatCleanup({
  activeChatId,
  draftKey,
  isRunning,
  deleteChat,
}: {
  activeChatId: string | null;
  draftKey: string;
  isRunning: (chatId: string) => boolean;
  deleteChat: (chatId: string) => Promise<void>;
}) {
  useEffect(() => {
    for (const id of temporaryChatIds(draftKey)) {
      if (id === activeChatId || isRunning(id)) continue;
      void deleteChat(id)
        .then(() => forgetChatPrefs(id))
        .catch(() => {
          // Offline: tried again at the next sweep.
        });
    }
    // Sweeps on every chat switch (and at start); isRunning/deleteChat change often.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeChatId, draftKey]);
}
