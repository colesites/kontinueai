import { MAX_QUERY_CHARS, webDenialMessage, type WebDenial } from "@repo/core/web-research";
import { v } from "convex/values";
import { internal } from "./_generated/api";
import type { Doc, Id } from "./_generated/dataModel";
import { internalAction, internalMutation, internalQuery, mutation, type MutationCtx, query, type QueryCtx } from "./_generated/server";
import { insertChatMessage } from "./lib/chatMessages";
import { type AgentRun, ExaError, exaCancelAgent, exaConfigured, exaGetAgent, exaStartAgent } from "./lib/exa";
import { requireServerSecret } from "./lib/serverSecret";
import { currentUser, denialFor, loadConfig, readAllowance, settleUsage, startedLastMinute, takeUsage, verifiedTier } from "./lib/webResearch";
import { messageSource } from "./lib/validators";
import { serverArgs } from "./webResearch";

// ─────────────────────────────────────────────────────────────────────────────
// Deep research: one Exa Agent run, followed here until it is done. Convex does
// the waiting, so a report arrives even if every window was closed, and shows
// up in the chat on all of a person's devices.
// ─────────────────────────────────────────────────────────────────────────────

const POLL_MS = 4_000;
const DEADLINE_MS = 20 * 60_000;
const ACTIVE = ["queued", "running"] as const;

async function activeRuns(ctx: { db: MutationCtx["db"] }, ownerId: Id<"users">) {
	const lists = await Promise.all(
		ACTIVE.map((status) => ctx.db.query("webResearchRuns").withIndex("by_ownerId_and_status", (q) => q.eq("ownerId", ownerId).eq("status", status)).take(20)),
	);
	return lists.flat();
}

async function lastMessage(ctx: { db: QueryCtx["db"] }, chatId: Id<"chats">) {
	return await ctx.db.query("messages").withIndex("by_chat_order", (q) => q.eq("chatId", chatId)).order("desc").first();
}

export type StartReply = { ok: true; runId: Id<"webResearchRuns"> } | { ok: false; reason: WebDenial; message: string };

export const start = mutation({
	args: { ...serverArgs, chatId: v.optional(v.id("chats")), query: v.string() },
	handler: async (ctx, args): Promise<StartReply> => {
		requireServerSecret(args.secret);
		const no = (reason: WebDenial): StartReply => ({ ok: false, reason, message: webDenialMessage(reason, "agent") });
		const text = args.query.trim().slice(0, MAX_QUERY_CHARS);
		if (!text) return no("bad_request");
		if (!exaConfigured()) return no("not_configured");
		const user = await currentUser(ctx);
		if (!user) return no("unauthenticated");
		const chat = args.chatId ? await ctx.db.get(args.chatId) : null;
		if (args.chatId && chat?.ownerId !== user._id) return no("bad_request");

		// Sent twice (a double click, a retry after a lost reply): same run.
		const operationId = `agent:${args.operationId}`;
		const earlier = await ctx.db
			.query("webResearchUsage")
			.withIndex("by_ownerId_and_operationId", (q) => q.eq("ownerId", user._id).eq("operationId", operationId))
			.first();
		if (earlier) {
			const run = await ctx.db.query("webResearchRuns").withIndex("by_usageId", (q) => q.eq("usageId", earlier._id)).first();
			return run ? { ok: true, runId: run._id } : no("in_progress");
		}

		const config = await loadConfig(ctx);
		const tier = await verifiedTier(ctx, args.billedTier, args.email);
		const allowance = await readAllowance(ctx, user._id, tier, config, Date.now());
		const denial = denialFor(allowance, config, tier, "agent", 1);
		if (denial) return no(denial);
		if ((await activeRuns(ctx, user._id)).length >= config.policy.maxActiveRuns) return no("too_many_runs");
		if ((await startedLastMinute(ctx, user._id, config.policy.perMinute)) >= config.policy.perMinute) return no("rate_limited");

		const usageId = await takeUsage(
			ctx,
			{ ownerId: user._id, tier, capability: "agent", surface: args.surface, automatic: args.automatic, chatId: args.chatId, operationId },
			1,
			null,
		);
		const runId = await ctx.db.insert("webResearchRuns", { ownerId: user._id, usageId, chatId: args.chatId, query: text, status: "queued", createdAt: Date.now() });
		if (chat) {
			// Trying again after a failed run: the question is already there.
			const last = await lastMessage(ctx, chat._id);
			if (last?.role !== "user" || last.content !== text) await insertChatMessage(ctx, chat, { role: "user", content: text, researchRunId: runId });
		}
		await ctx.scheduler.runAfter(0, internal.webResearchRuns.launch, { runId });
		return { ok: true, runId };
	},
});

export const load = internalQuery({
	args: { runId: v.id("webResearchRuns") },
	handler: async (ctx, { runId }) => await ctx.db.get(runId),
});

export const launch = internalAction({
	args: { runId: v.id("webResearchRuns") },
	handler: async (ctx, { runId }) => {
		const run: Doc<"webResearchRuns"> | null = await ctx.runQuery(internal.webResearchRuns.load, { runId });
		if (!run || run.status !== "queued" || run.exaRunId) return null;
		try {
			const started = await exaStartAgent(run.query);
			if (!started.id) throw new ExaError("Exa gave no run id", 0);
			const kept: boolean = await ctx.runMutation(internal.webResearchRuns.started, { runId, exaRunId: started.id });
			// Stopped while it was starting.
			if (!kept) await exaCancelAgent(started.id).catch(() => null);
		} catch (error) {
			console.error("[web-research] agent start failed", error);
			await ctx.runMutation(internal.webResearchRuns.finish, { runId, status: "failed", costMicros: 0, error: String(error) });
		}
		return null;
	},
});

export const started = internalMutation({
	args: { runId: v.id("webResearchRuns"), exaRunId: v.string() },
	handler: async (ctx, { runId, exaRunId }): Promise<boolean> => {
		const run = await ctx.db.get(runId);
		if (!run || run.status !== "queued") return false;
		await ctx.db.patch(runId, { exaRunId, status: "running" });
		await ctx.scheduler.runAfter(POLL_MS, internal.webResearchRuns.poll, { runId });
		return true;
	},
});

export const poll = internalAction({
	args: { runId: v.id("webResearchRuns") },
	handler: async (ctx, { runId }) => {
		const run: Doc<"webResearchRuns"> | null = await ctx.runQuery(internal.webResearchRuns.load, { runId });
		if (!run?.exaRunId || run.status !== "running") return null;
		let state: AgentRun | null = null;
		try {
			state = await exaGetAgent(run.exaRunId);
		} catch (error) {
			// One missed look is fine; the deadline catches a run that is gone.
			console.warn("[web-research] poll failed", error);
		}
		if (state?.status === "completed" && state.report) {
			await ctx.runMutation(internal.webResearchRuns.finish, { runId, status: "completed", costMicros: state.costMicros, report: state.report, sources: state.sources });
		} else if (state && ["completed", "failed", "cancelled"].includes(state.status)) {
			await ctx.runMutation(internal.webResearchRuns.finish, { runId, status: "failed", costMicros: state.costMicros ?? 0, error: state.error || "No report came back" });
		} else if (Date.now() - run.createdAt > DEADLINE_MS) {
			const cancelled = await exaCancelAgent(run.exaRunId).catch(() => null);
			await ctx.runMutation(internal.webResearchRuns.finish, { runId, status: "failed", costMicros: cancelled?.costMicros ?? 0, error: "Took too long" });
		} else {
			await ctx.runMutation(internal.webResearchRuns.keepGoing, { runId, searches: state?.searches ?? run.searches ?? 0 });
		}
		return null;
	},
});

export const keepGoing = internalMutation({
	args: { runId: v.id("webResearchRuns"), searches: v.number() },
	handler: async (ctx, { runId, searches }) => {
		const run = await ctx.db.get(runId);
		if (run?.status !== "running") return null;
		if (run.searches !== searches) await ctx.db.patch(runId, { searches });
		await ctx.scheduler.runAfter(POLL_MS, internal.webResearchRuns.poll, { runId });
		return null;
	},
});

export const finish = internalMutation({
	args: {
		runId: v.id("webResearchRuns"),
		status: v.union(v.literal("completed"), v.literal("failed")),
		costMicros: v.union(v.number(), v.null()),
		report: v.optional(v.string()),
		sources: v.optional(v.array(messageSource)),
		error: v.optional(v.string()),
	},
	handler: async (ctx, { runId, status, costMicros, report, sources, error }) => {
		const run = await ctx.db.get(runId);
		if (!run || !(ACTIVE as readonly string[]).includes(run.status)) return null;
		// A failed report costs the person nothing, even where Exa charged us.
		await settleUsage(ctx, run.usageId, { unitsUsed: status === "completed" ? 1 : 0, costMicros, requestId: run.exaRunId, error });
		await ctx.db.patch(runId, { status, report, sources, error: error?.slice(0, 300), completedAt: Date.now() });
		const chat = status === "completed" && run.chatId ? await ctx.db.get(run.chatId) : null;
		if (chat && report) await insertChatMessage(ctx, chat, { role: "assistant", content: report, sources, research: "research", researchRunId: runId });
		return null;
	},
});

/** Stop a run. Exa bills a run once it starts, and it starts within moments, so
 *  a stopped run always counts. Otherwise start-and-stop would be free for the
 *  person and not for us. */
export const cancel = mutation({
	args: { runId: v.id("webResearchRuns") },
	handler: async (ctx, { runId }) => {
		const user = await currentUser(ctx);
		const run = await ctx.db.get(runId);
		if (!user || run?.ownerId !== user._id) throw new Error("Research not found");
		if (!(ACTIVE as readonly string[]).includes(run.status)) return null;
		await ctx.db.patch(runId, { status: "cancelled", completedAt: Date.now() });
		await settleUsage(ctx, run.usageId, { unitsUsed: 1, costMicros: null, requestId: run.exaRunId, error: "Stopped" });
		if (run.exaRunId) await ctx.scheduler.runAfter(0, internal.webResearchRuns.stopRemote, { exaRunId: run.exaRunId });
		return null;
	},
});

export const stopRemote = internalAction({
	args: { exaRunId: v.string() },
	handler: async (_ctx, { exaRunId }) => {
		await exaCancelAgent(exaRunId).catch((error) => console.warn("[web-research] cancel failed", error));
		return null;
	},
});

/** The newest run in a chat, while it is running. One that failed or was stopped
 *  stays until the conversation moves on. */
export const forChat = query({
	args: { chatId: v.id("chats") },
	handler: async (ctx, { chatId }) => {
		const user = await currentUser(ctx);
		if (!user) return null;
		const run = await ctx.db.query("webResearchRuns").withIndex("by_chatId", (q) => q.eq("chatId", chatId)).order("desc").first();
		if (!run || run.ownerId !== user._id || run.status === "completed") return null;
		if (run.completedAt && ((await lastMessage(ctx, chatId))?.createdAt ?? 0) > run.completedAt) return null;
		const { _id, query: text, status, searches, createdAt } = run;
		return { _id, query: text, status, searches: searches ?? 0, createdAt };
	},
});
