"use client";

// Temporary chats (started with the Temporary toggle on the home screen):
// kept out of history, search and memory, and deleted when you leave.
import { api } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import { useMutation } from "convex/react";
import { Ghost } from "lucide-react";
import { useEffect } from "react";

// A quick remount (React's development double mount, or a re-render that
// swaps the tree) cancels the delete; leaving the chat lets it run.
const pendingDeletes = new Map<string, ReturnType<typeof setTimeout>>();

export function useTemporaryChatCleanup(
	chatId: Id<"chats"> | undefined,
	isTemporary: boolean,
) {
	const deleteChat = useMutation(api.chats.deleteChat);
	useEffect(() => {
		if (!chatId || !isTemporary) return;
		const pending = pendingDeletes.get(chatId);
		if (pending) {
			clearTimeout(pending);
			pendingDeletes.delete(chatId);
		}
		return () => {
			pendingDeletes.set(
				chatId,
				setTimeout(() => {
					pendingDeletes.delete(chatId);
					// The hourly server cleanup catches anything this misses.
					void deleteChat({ chatId }).catch(() => undefined);
				}, 600),
			);
		};
	}, [chatId, isTemporary, deleteChat]);
}

export function TemporaryChatNotice() {
	return (
		<div className="sticky top-0 z-30 flex justify-center px-4 pt-3">
			<span className="surface-inset inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs text-muted-foreground">
				<Ghost className="size-3.5" />
				Temporary chat. Not saved to history or memory, and deleted when you
				leave.
			</span>
		</div>
	);
}
