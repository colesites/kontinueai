"use client";

import type { Id } from "@repo/convex/convex/_generated/dataModel";
import type { UIMessage } from "ai";
import { useEffect } from "react";
import { savedResearchPart } from "../lib/message-transformer";
import type { DisplayMessage } from "./useChatMessageTransformer";

type SavedMessage = {
	_id: string;
	role: "user" | "assistant" | "system";
	content: string;
	metadata?: Parameters<typeof savedResearchPart>[0] & {
		researchRunId?: string;
	};
};

function toUiMessage(message: SavedMessage): UIMessage {
	const research = savedResearchPart(message.metadata);
	return {
		id: message._id,
		role: message.role,
		parts: [
			{ type: "text", text: message.content },
			...(research ? [research] : []),
		],
	};
}

interface UseChatLifecycleProps {
	chat: { title?: string } | null | undefined;
	chatId: Id<"chats">;
	setChatInfo: (id: Id<"chats">, title: string) => void;
	clearChatInfo: () => void;
	dbMessages: SavedMessage[] | undefined;
	aiMessages: UIMessage[];
	setMessages: (
		messages: UIMessage[] | ((prev: UIMessage[]) => UIMessage[]),
	) => void;
	status: string;
	consumeDraft: (
		onSend: (text: string) => void,
		onResearch: (text: string) => void,
	) => void;
	handleSend: (content: string, files?: File[]) => Promise<void>;
	startResearch: (question: string) => void;
	displayMessages: DisplayMessage[];
	selectedModel: string;
	persistAssistantTurn: (args: {
		lastMessage: UIMessage;
		displayMessage: DisplayMessage;
		selectedModel: string;
		onImagesPersisted: (urls: string[]) => void;
	}) => void;
	setPersistedImageUrlsByMessageId: (
		update: (prev: Record<string, string[]>) => Record<string, string[]>,
	) => void;
}

export function useChatLifecycle({
	chat,
	chatId,
	setChatInfo,
	clearChatInfo,
	dbMessages,
	aiMessages,
	setMessages,
	status,
	consumeDraft,
	handleSend,
	startResearch,
	displayMessages,
	selectedModel,
	persistAssistantTurn,
	setPersistedImageUrlsByMessageId,
}: UseChatLifecycleProps) {
	useEffect(() => {
		if (chat && chatId) setChatInfo(chatId, chat.title || "Untitled Chat");
		return () => clearChatInfo();
	}, [chat, chatId, setChatInfo, clearChatInfo]);

	useEffect(() => {
		if (dbMessages && aiMessages.length === 0) {
			setMessages(dbMessages.map(toUiMessage));
		}
	}, [dbMessages, aiMessages.length, setMessages]);

	// Deep research runs on the server, which writes its question and its report
	// into the chat. Add them here when they arrive.
	useEffect(() => {
		if (!dbMessages || aiMessages.length === 0) return;
		if (status === "submitted" || status === "streaming") return;
		const shown = new Set(aiMessages.map((message) => message.id));
		const arrived = dbMessages.filter(
			(message) => message.metadata?.researchRunId && !shown.has(message._id),
		);
		if (arrived.length) {
			setMessages((current) => [...current, ...arrived.map(toUiMessage)]);
		}
	}, [dbMessages, aiMessages, status, setMessages]);

	useEffect(() => {
		if (status === "ready") consumeDraft(handleSend, startResearch);
	}, [status, consumeDraft, handleSend, startResearch]);

	useEffect(() => {
		if (status !== "ready" || aiMessages.length === 0) return;
		const last = aiMessages[aiMessages.length - 1];
		if (!last || last.role !== "assistant") return;

		const display = displayMessages.find((m) => m.id === last.id);
		if (display) {
			persistAssistantTurn({
				lastMessage: last,
				displayMessage: display,
				selectedModel,
				onImagesPersisted: (urls: string[]) =>
					setPersistedImageUrlsByMessageId((p) => ({
						...p,
						[last.id]: urls,
					})),
			});
		}
	}, [
		status,
		aiMessages,
		displayMessages,
		selectedModel,
		persistAssistantTurn,
		setPersistedImageUrlsByMessageId,
	]);
}
