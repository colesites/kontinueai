// The conversation with the assistant: one lasting thread per person. Its
// briefs, heads-ups and suggestions (assistant.ts) are messages in it, and you
// can answer them, ask for something, or tell it what to watch for.
//
// `say` keeps your message and an empty reply. The app that sent it then asks
// the web app (/api/assistant/reply) to write that reply; the web app writes it
// here as it goes, so every device shows the same words at the same time, also
// when the one that asked is closed.
import { ConvexError, v } from "convex/values";
import { internal } from "./_generated/api";
import type { Doc, Id } from "./_generated/dataModel";
import { internalMutation, mutation, type MutationCtx, query } from "./_generated/server";
import {
	actionInput,
	assistantAccess,
	assistantFor,
	currentUser,
	defaults,
	ownedItem,
	PLAN_REQUIRED,
	requireUser,
	runContext,
	settingsOf,
	startAction,
	storeSettings,
} from "./assistant";
import { isValidTimeZone } from "./lib/assistantSchedule";
import { answerTo } from "./lib/assistantAnswers";

const MESSAGE_MAX = 8_000;
const REPLY_MAX = 16_000;
/** Replies that may be written at the same time. */
const AT_ONCE = 3;
const MAX_ACTIONS = 5;
/** The web app has 5 minutes for a reply; after that it isn't coming. */
const TOO_LONG_MS = 5.5 * 60_000;
/** A reply you haven't seen by then is sent to your phone. */
const UNSEEN_MS = 25_000;
/** How much of the conversation a reply is written from. */
const TURNS = 40;
const TURNS_CHARS = 24_000;

const turnValidator = v.object({
	_id: v.id("assistantItems"),
	kind: v.union(v.literal("brief"), v.literal("alert"), v.literal("action"), v.literal("user"), v.literal("reply")),
	status: v.union(
		v.literal("new"),
		v.literal("seen"),
		v.literal("pending"),
		v.literal("running"),
		v.literal("done"),
		v.literal("failed"),
		v.literal("dismissed"),
	),
	title: v.string(),
	body: v.string(),
	source: v.union(v.string(), v.null()),
	url: v.union(v.string(), v.null()),
	actionSummary: v.union(v.string(), v.null()),
	/** What came of an action, or why a reply failed. */
	result: v.union(v.string(), v.null()),
	/** What a reply is doing right now. */
	working: v.union(v.string(), v.null()),
	/** The message this one answers. */
	about: v.union(v.null(), v.object({ _id: v.id("assistantItems"), title: v.string() })),
	createdAt: v.number(),
});

/** A line that says which message is meant. */
function named(item: Doc<"assistantItems">): string {
	return (item.title || item.body.replace(/[#*_`>[\]]/g, "").replace(/\s+/g, " ").trim()).slice(0, 120);
}

/** The newest messages, oldest first. */
export const list = query({
	args: { limit: v.optional(v.number()) },
	returns: v.object({ items: v.array(turnValidator), more: v.boolean() }),
	handler: async (ctx, args) => {
		const user = await currentUser(ctx);
		if (!user) return { items: [], more: false };
		const limit = Math.min(Math.max(Math.floor(args.limit ?? 60), 1), 400);
		const rows = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_created", (q) => q.eq("ownerId", user._id))
			.order("desc")
			.take(limit + 1);
		const shown = rows
			.slice(0, limit)
			.reverse()
			// A heads-up you put away is gone; a suggestion you passed on stays as a line.
			.filter((row) => row.status !== "dismissed" || row.kind === "action");
		const items = await Promise.all(
			shown.map(async (row) => {
				const about = row.about ? await ctx.db.get(row.about) : null;
				return {
					_id: row._id,
					kind: row.kind,
					status: row.status,
					title: row.title,
					body: row.body,
					source: row.source ?? null,
					url: row.url ?? null,
					actionSummary: row.proposal?.summary ?? null,
					result: row.result ?? null,
					working: row.working ?? null,
					about: about && about.ownerId === user._id ? { _id: about._id, title: named(about) } : null,
					createdAt: row.createdAt,
				};
			}),
		);
		return { items, more: rows.length > limit };
	},
});

async function allowed(ctx: MutationCtx): Promise<Doc<"users">> {
	const user = await requireUser(ctx);
	if (!assistantAccess(user.plan).canUse) throw new ConvexError(PLAN_REQUIRED);
	return user;
}

/** Suggestions that still wait and were made since you last wrote. */
async function waiting(ctx: MutationCtx, ownerId: Id<"users">): Promise<Doc<"assistantItems">[]> {
	const recent = await ctx.db
		.query("assistantItems")
		.withIndex("by_owner_created", (q) => q.eq("ownerId", ownerId))
		.order("desc")
		.take(20);
	const last = recent.findIndex((item) => item.kind === "user");
	return (last < 0 ? recent : recent.slice(0, last)).filter((item) => item.kind === "action" && item.status === "pending");
}

export const say = mutation({
	args: {
		text: v.string(),
		/** The message you answer. */
		about: v.optional(v.id("assistantItems")),
		timezone: v.optional(v.string()),
	},
	/** The reply to have written, or null when your words already did it. */
	returns: v.object({ replyId: v.union(v.id("assistantItems"), v.null()) }),
	handler: async (ctx, args) => {
		const user = await allowed(ctx);
		const text = args.text.trim().slice(0, MESSAGE_MAX);
		if (!text) throw new ConvexError({ code: "EMPTY", message: "Write something first." });
		const about = args.about ? await ownedItem(ctx, args.about) : null;
		const running = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_status", (q) => q.eq("ownerId", user._id).eq("status", "running"))
			.take(20);
		if (running.filter((item) => item.kind === "reply").length >= AT_ONCE) {
			throw new ConvexError({ code: "BUSY", message: "It is still answering your last messages. Give it a moment." });
		}
		// It can be talked to before the background work is turned on.
		if (!(await assistantFor(ctx, user._id))) {
			const timezone = args.timezone && isValidTimeZone(args.timezone) ? args.timezone : "UTC";
			await storeSettings(ctx, user, defaults(timezone));
		}

		// A plain yes or no to what it suggested needs no model: it is about
		// exactly the suggestions on your screen, and runs or drops them.
		const open = about?.kind === "action" ? (about.status === "pending" ? [about] : []) : await waiting(ctx, user._id);
		const answer = answerTo(text, open.length);

		const now = Date.now();
		await ctx.db.insert("assistantItems", {
			ownerId: user._id,
			kind: "user",
			status: "seen",
			title: "",
			body: text,
			about: about?._id,
			createdAt: now,
			updatedAt: now,
		});
		if (answer) {
			for (const item of open) {
				if (answer === "yes") await startAction(ctx, item);
				else await ctx.db.patch(item._id, { status: "dismissed", updatedAt: now });
			}
			return { replyId: null };
		}
		const replyId = await ctx.db.insert("assistantItems", {
			ownerId: user._id,
			kind: "reply",
			status: "running",
			title: "",
			body: "",
			askedAt: now,
			createdAt: now + 1,
			updatedAt: now,
		});
		await ctx.scheduler.runAfter(TOO_LONG_MS, internal.assistantChat.giveUp, { replyId, askedAt: now });
		return { replyId };
	},
});

/** Has a reply that failed or was stopped written again. */
export const retry = mutation({
	args: { replyId: v.id("assistantItems") },
	returns: v.null(),
	handler: async (ctx, { replyId }) => {
		await allowed(ctx);
		const item = await ownedItem(ctx, replyId);
		if (item.kind !== "reply" || item.status === "running") return null;
		const now = Date.now();
		await ctx.db.patch(replyId, { status: "running", body: "", result: undefined, working: undefined, askedAt: now, updatedAt: now });
		await ctx.scheduler.runAfter(TOO_LONG_MS, internal.assistantChat.giveUp, { replyId, askedAt: now });
		return null;
	},
});

export const stop = mutation({
	args: { replyId: v.id("assistantItems") },
	returns: v.null(),
	handler: async (ctx, { replyId }) => {
		const item = await ownedItem(ctx, replyId);
		if (item.kind !== "reply" || item.status !== "running") return null;
		await ctx.db.patch(replyId, { status: "seen", working: undefined, result: "Stopped", updatedAt: Date.now() });
		return null;
	},
});

/** The app that sent the message couldn't get the reply started. */
export const fail = mutation({
	args: { replyId: v.id("assistantItems"), why: v.string() },
	returns: v.null(),
	handler: async (ctx, { replyId, why }) => {
		const item = await ownedItem(ctx, replyId);
		// Once the web app has it, only the web app says how it went.
		if (item.kind !== "reply" || item.status !== "running" || item.working !== undefined) return null;
		await ctx.db.patch(replyId, { status: "failed", result: why.slice(0, 300), updatedAt: Date.now() });
		return null;
	},
});

export const giveUp = internalMutation({
	args: { replyId: v.id("assistantItems"), askedAt: v.number() },
	returns: v.null(),
	handler: async (ctx, { replyId, askedAt }) => {
		const item = await ctx.db.get(replyId);
		if (!item || item.kind !== "reply" || item.status !== "running" || item.askedAt !== askedAt) return null;
		await ctx.db.patch(replyId, {
			status: "failed",
			working: undefined,
			result: "The answer didn't come. Try again.",
			updatedAt: Date.now(),
		});
		return null;
	},
});

// ── Writing the reply (called by the web app, as the user) ────────────────────

/** Takes a reply on, once, and gives what it is to be written from. */
export const begin = mutation({
	args: { replyId: v.id("assistantItems") },
	handler: async (ctx, { replyId }) => {
		const user = await allowed(ctx);
		const item = await ownedItem(ctx, replyId);
		if (item.kind !== "reply" || item.status !== "running" || item.working !== undefined) return null;
		const [context, row] = [await runContext(ctx, user._id), await assistantFor(ctx, user._id)];
		if (!context || !row) return null;
		await ctx.db.patch(replyId, { working: "Thinking", updatedAt: Date.now() });

		const before = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_created", (q) => q.eq("ownerId", user._id).lt("createdAt", item.createdAt))
			.order("desc")
			.take(TURNS);
		const turns: Array<{ who: "user" | "you"; text: string }> = [];
		let room = TURNS_CHARS;
		for (const one of before) {
			const about = one.about ? await ctx.db.get(one.about) : null;
			const text = told(one, about);
			if (!text) continue;
			room -= text.length;
			if (room < 0 && turns.length > 0) break;
			turns.push({ who: one.kind === "user" ? "user" : "you", text });
		}
		const access = assistantAccess(user.plan);
		return {
			context,
			turns: turns.reverse(),
			settings: settingsOf(row),
			canWatch: access.minWatchHours !== null,
			minWatchHours: access.minWatchHours,
		};
	},
});

/** One message as the model reads it back. */
function told(item: Doc<"assistantItems">, about: Doc<"assistantItems"> | null): string {
	switch (item.kind) {
		case "user":
			return about ? `(About "${named(about)}")\n${item.body}` : item.body;
		case "reply":
			return item.body || (item.status === "running" ? "(still writing this answer)" : "");
		case "brief":
			return `(Brief you sent) ${item.title}\n${item.body}`;
		case "alert":
			return item.status === "dismissed" ? "" : `(Heads-up you sent) ${item.title}\n${item.body}${item.url ? `\n${item.url}` : ""}`;
		case "action": {
			const now =
				item.status === "done"
					? "they said yes and it is done"
					: item.status === "failed"
						? `they said yes, but it failed: ${item.result ?? ""}`
						: item.status === "dismissed"
							? "they said no"
							: item.status === "running"
								? "they said yes, it is running"
								: "waiting for their yes";
			return `(Suggestion you made, ${now}) ${item.title}\n${item.proposal?.summary ?? ""}`;
		}
	}
}

/** What is written so far. Says whether it is still wanted. */
export const write = mutation({
	args: { replyId: v.id("assistantItems"), body: v.string(), working: v.string() },
	returns: v.boolean(),
	handler: async (ctx, { replyId, body, working }) => {
		const item = await ownedItem(ctx, replyId);
		if (item.kind !== "reply" || item.status !== "running") return false;
		await ctx.db.patch(replyId, { body: body.slice(0, REPLY_MAX), working: working.slice(0, 80), updatedAt: Date.now() });
		return true;
	},
});

export const finish = mutation({
	args: {
		replyId: v.id("assistantItems"),
		body: v.string(),
		error: v.optional(v.string()),
		actions: v.array(actionInput),
	},
	returns: v.null(),
	handler: async (ctx, args) => {
		const user = await requireUser(ctx);
		const item = await ownedItem(ctx, args.replyId);
		if (item.kind !== "reply" || item.status !== "running") return null;
		const now = Date.now();
		await ctx.db.patch(item._id, {
			status: args.error ? "failed" : "new",
			body: args.body.trim().slice(0, REPLY_MAX),
			result: args.error?.slice(0, 300),
			working: undefined,
			updatedAt: now,
		});
		// What it wants to change stands under its words, and waits for a yes.
		for (const [at, action] of args.actions.slice(0, MAX_ACTIONS).entries()) {
			await ctx.db.insert("assistantItems", {
				ownerId: user._id,
				kind: "action",
				status: "pending",
				title: action.title.trim().slice(0, 160),
				body: action.body.trim().slice(0, 4_000),
				source: action.source?.slice(0, 40),
				proposal: {
					tool: action.tool.slice(0, 40),
					input: action.input.slice(0, 20_000),
					summary: action.summary.trim().slice(0, 600),
				},
				dedupeKey: action.dedupeKey?.trim().slice(0, 200) || undefined,
				createdAt: now + at,
				updatedAt: now,
			});
		}
		if (!args.error) await ctx.scheduler.runAfter(UNSEEN_MS, internal.assistantChat.reach, { replyId: item._id });
		return null;
	},
});

/** You left before it was done: the answer comes to your phone. */
export const reach = internalMutation({
	args: { replyId: v.id("assistantItems") },
	returns: v.null(),
	handler: async (ctx, { replyId }) => {
		const item = await ctx.db.get(replyId);
		if (!item || item.status !== "new") return null;
		const row = await assistantFor(ctx, item.ownerId);
		if (!row?.deliverPush) return null;
		await ctx.scheduler.runAfter(0, internal.reminderDelivery.deliver, {
			userId: item.ownerId,
			title: "Your assistant answered",
			body: item.body.replace(/[#*_`>]/g, "").slice(0, 240),
			url: "/assistant",
			email: false,
			push: true,
		});
		return null;
	},
});

/** Changes only what you asked for: when it writes, how often it checks, what it looks for. */
export const adjust = mutation({
	args: {
		enabled: v.optional(v.boolean()),
		briefEnabled: v.optional(v.boolean()),
		briefTime: v.optional(v.string()),
		briefDays: v.optional(v.array(v.number())),
		watchEnabled: v.optional(v.boolean()),
		watchEveryHours: v.optional(v.number()),
		notes: v.optional(v.string()),
	},
	returns: v.object({
		enabled: v.boolean(),
		briefEnabled: v.boolean(),
		briefTime: v.string(),
		briefDays: v.array(v.number()),
		watchEnabled: v.boolean(),
		watchEveryHours: v.number(),
		notes: v.string(),
	}),
	handler: async (ctx, args) => {
		const user = await allowed(ctx);
		const row = await assistantFor(ctx, user._id);
		const given = Object.fromEntries(Object.entries(args).filter(([, value]) => value !== undefined));
		await storeSettings(ctx, user, { ...(row ? settingsOf(row) : defaults()), ...given });
		const now = await assistantFor(ctx, user._id);
		if (!now) throw new ConvexError({ code: "NOT_SET_UP", message: "The settings couldn't be saved." });
		const { enabled, briefEnabled, briefTime, briefDays, watchEnabled, watchEveryHours, notes } = settingsOf(now);
		return { enabled, briefEnabled, briefTime, briefDays, watchEnabled, watchEveryHours, notes: notes ?? "" };
	},
});

/** Empties the conversation. What is being done right now stays. */
export const clear = mutation({
	args: {},
	returns: v.null(),
	handler: async (ctx) => {
		const user = await requireUser(ctx);
		await sweep(ctx, user._id, Date.now());
		return null;
	},
});

async function sweep(ctx: MutationCtx, ownerId: Id<"users">, before: number) {
	const rows = await ctx.db
		.query("assistantItems")
		.withIndex("by_owner_created", (q) => q.eq("ownerId", ownerId).lte("createdAt", before))
		.take(200);
	let left = 0;
	for (const row of rows) {
		if (row.status === "running") left += 1;
		else await ctx.db.delete(row._id);
	}
	if (rows.length === 200 && left < 200) await ctx.scheduler.runAfter(0, internal.assistantChat.sweepOn, { ownerId, before });
}

export const sweepOn = internalMutation({
	args: { ownerId: v.id("users"), before: v.number() },
	returns: v.null(),
	handler: async (ctx, { ownerId, before }) => {
		await sweep(ctx, ownerId, before);
		return null;
	},
});
