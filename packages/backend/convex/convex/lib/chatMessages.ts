import { internal } from "../_generated/api";
import type { Doc, Id } from "../_generated/dataModel";
import type { MutationCtx } from "../_generated/server";

type Metadata = NonNullable<Doc<"messages">["metadata"]>;

/** Add a message at the end of a chat, with its title, memory and search work.
 *  The caller has already checked that the chat is the user's. */
export async function insertChatMessage(
	ctx: MutationCtx,
	chat: Doc<"chats">,
	message: Pick<Metadata, "model" | "sources" | "todos" | "research" | "researchRunId"> & {
		role: "user" | "assistant";
		content: string;
	},
): Promise<Id<"messages">> {
	const { role, content, ...details } = message;
	const last = await ctx.db
		.query("messages")
		.withIndex("by_chat_order", (q) => q.eq("chatId", chat._id))
		.order("desc")
		.first();
	const order = last ? last.order + 1 : 0;
	const now = Date.now();

	if (role === "user" && order === 0 && chat.title === "New Conversation") {
		await ctx.scheduler.runAfter(0, internal.titleGenerator.generateAndUpdateTitle, {
			chatId: chat._id,
			firstMessage: content,
		});
	}

	const tokenCount = Math.ceil(content.length / 4);
	const messageId = await ctx.db.insert("messages", {
		chatId: chat._id,
		ownerId: chat.ownerId,
		role,
		content,
		tokenCount,
		createdAt: now,
		order,
		metadata: { ...details, tokenCount, isImported: false },
	});
	await ctx.db.patch(chat._id, { lastMessageAt: now, updatedAt: now });

	// Temporary chats never feed memory or search.
	if (!chat.temporary) {
		await ctx.scheduler.runAfter(0, internal.memoryWorkers.processMessageForMemory, { chatId: chat._id, messageId });
		await ctx.scheduler.runAfter(0, internal.memoryWorkers.processMessageEmbedding, { messageId });
	}
	return messageId;
}
