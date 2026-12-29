// The assistant: works in the background without being asked. A morning brief
// from your connected apps, watch runs through the day that flag what needs
// you, and actions it proposes but only runs after you approve them.
//
// The model work happens in the web app (/api/assistant/run and /act), which
// already holds the connector tools; this file schedules, stores and delivers.
import { ConvexError, type Infer, v } from "convex/values";
import { internal } from "./_generated/api";
import type { Doc, Id } from "./_generated/dataModel";
import {
	internalAction,
	internalMutation,
	internalQuery,
	mutation,
	type MutationCtx,
	query,
	type QueryCtx,
} from "./_generated/server";
import { ASSISTANT_CHECK_HOURS, PLAN_DEFINITIONS } from "@repo/core/plan-config";
import { getPersistedPlanTier } from "../lib/plan";
import { isValidTimeZone, nextDailyAt, nextWatchAt, parseTime } from "./lib/assistantSchedule";

// What the user's plan allows (packages/core plan-config): Free has no
// Assistant, Starter gets briefs, Plus and up also get daytime checks with a
// shortest interval per plan.
export function assistantAccess(plan?: string | null): { canUse: boolean; minWatchHours: number | null } {
	const def = PLAN_DEFINITIONS[getPersistedPlanTier(plan)];
	return { canUse: def.assistant, minWatchHours: def.assistant ? def.assistantCheckEveryHours : null };
}

// The requested interval, raised to the plan's shortest when needed.
function allowedWatchHours(requested: number, minHours: number): number {
	const options = ASSISTANT_CHECK_HOURS.filter((h) => h >= minHours);
	if ((options as readonly number[]).includes(requested)) return requested;
	return options.find((h) => h >= requested) ?? options[options.length - 1] ?? 8;
}

export const PLAN_REQUIRED = {
	code: "PLAN_REQUIRED",
	message: "The Assistant is included with paid plans. Upgrade to turn it on.",
};
const MAX_ALERTS = 8;
const MAX_ACTIONS = 5;
const RUN_COOLDOWN_MS = 2 * 60_000;

export async function currentUser(ctx: QueryCtx | MutationCtx): Promise<Doc<"users"> | null> {
	const identity = await ctx.auth.getUserIdentity();
	if (!identity) return null;
	return await ctx.db
		.query("users")
		.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
		.unique();
}

export async function requireUser(ctx: QueryCtx | MutationCtx): Promise<Doc<"users">> {
	const user = await currentUser(ctx);
	if (!user) throw new ConvexError({ code: "UNAUTHENTICATED", message: "Sign in first." });
	return user;
}

export async function assistantFor(ctx: QueryCtx | MutationCtx, ownerId: Id<"users">) {
	return await ctx.db
		.query("assistants")
		.withIndex("by_owner", (q) => q.eq("ownerId", ownerId))
		.unique();
}

export const settingsFields = {
	enabled: v.boolean(),
	timezone: v.string(),
	briefEnabled: v.boolean(),
	briefTime: v.string(),
	briefDays: v.array(v.number()),
	watchEnabled: v.boolean(),
	watchEveryHours: v.number(),
	sources: v.array(v.string()),
	notes: v.optional(v.string()),
	deliverEmail: v.boolean(),
	deliverPush: v.boolean(),
};
const settingsValidator = v.object(settingsFields);

const itemValidator = v.object({
	_id: v.id("assistantItems"),
	kind: v.union(v.literal("brief"), v.literal("alert"), v.literal("action")),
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
	result: v.union(v.string(), v.null()),
	createdAt: v.number(),
});

export function defaults(timezone = "UTC") {
	return {
		enabled: false,
		timezone,
		briefEnabled: true,
		briefTime: "07:30",
		briefDays: [1, 2, 3, 4, 5],
		watchEnabled: true,
		watchEveryHours: 4,
		sources: [] as string[],
		notes: "",
		deliverEmail: false,
		deliverPush: true,
	};
}

export function settingsOf(row: Doc<"assistants">): Settings {
	return {
		enabled: row.enabled,
		timezone: row.timezone,
		briefEnabled: row.briefEnabled,
		briefTime: row.briefTime,
		briefDays: row.briefDays,
		watchEnabled: row.watchEnabled,
		watchEveryHours: row.watchEveryHours,
		sources: row.sources,
		notes: row.notes ?? "",
		deliverEmail: row.deliverEmail,
		deliverPush: row.deliverPush,
	};
}

// ── Settings ──────────────────────────────────────────────────────────────────

export const get = query({
	args: {},
	returns: v.union(
		v.null(),
		v.object({
			settings: settingsValidator,
			canUse: v.boolean(),
			canWatch: v.boolean(),
			minWatchHours: v.union(v.number(), v.null()),
			nextBriefAt: v.union(v.number(), v.null()),
			nextWatchAt: v.union(v.number(), v.null()),
			lastBriefAt: v.union(v.number(), v.null()),
		}),
	),
	handler: async (ctx) => {
		const user = await currentUser(ctx);
		if (!user) return null;
		const row = await assistantFor(ctx, user._id);
		const settings = row ? settingsOf(row) : defaults();
		return {
			settings,
			...(() => {
				const access = assistantAccess(user.plan);
				return {
					canUse: access.canUse,
					canWatch: access.minWatchHours !== null,
					minWatchHours: access.minWatchHours,
				};
			})(),
			nextBriefAt: row?.nextBriefAt || null,
			nextWatchAt: row?.nextWatchAt || null,
			lastBriefAt: row?.lastBriefAt ?? null,
		};
	},
});

type Settings = Infer<typeof settingsValidator>;

/** Checks settings against the plan, works out what is next, and keeps them. */
export async function storeSettings(ctx: MutationCtx, user: Doc<"users">, settings: Settings) {
		const access = assistantAccess(user.plan);
		if (!access.canUse && settings.enabled) throw new ConvexError(PLAN_REQUIRED);
		if (!isValidTimeZone(settings.timezone)) {
			throw new ConvexError({ code: "BAD_TIMEZONE", message: "Unknown timezone." });
		}
		if (!parseTime(settings.briefTime)) {
			throw new ConvexError({ code: "BAD_TIME", message: "Brief time must look like 07:30." });
		}
		const briefDays = [...new Set(settings.briefDays.filter((d) => Number.isInteger(d) && d >= 0 && d <= 6))].sort();
		const minHours = access.minWatchHours;
		const watchEveryHours = allowedWatchHours(settings.watchEveryHours, minHours ?? 4);
		const watchEnabled = settings.watchEnabled && minHours !== null;
		const now = Date.now();
		const next = {
			nextBriefAt:
				settings.enabled && settings.briefEnabled
					? nextDailyAt(now, settings.briefTime, briefDays, settings.timezone)
					: 0,
			nextWatchAt: settings.enabled && watchEnabled ? nextWatchAt(now, watchEveryHours, settings.timezone) : 0,
		};
		const row = {
			...settings,
			briefDays,
			watchEveryHours,
			watchEnabled,
			sources: settings.sources.slice(0, 20).map((s) => s.slice(0, 40)),
			notes: (settings.notes ?? "").slice(0, 1000),
			...next,
			updatedAt: now,
		};
		const existing = await assistantFor(ctx, user._id);
		if (existing) await ctx.db.patch(existing._id, row);
		else await ctx.db.insert("assistants", { ownerId: user._id, ...row });
}

export const save = mutation({
	args: { settings: settingsValidator },
	returns: v.null(),
	handler: async (ctx, { settings }) => {
		await storeSettings(ctx, await requireUser(ctx), settings);
		return null;
	},
});

// ── Inbox ─────────────────────────────────────────────────────────────────────

export const inbox = query({
	args: { limit: v.optional(v.number()) },
	returns: v.array(itemValidator),
	handler: async (ctx, args) => {
		const user = await currentUser(ctx);
		if (!user) return [];
		const limit = Math.min(Math.max(args.limit ?? 40, 1), 100);
		const rows = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_created", (q) => q.eq("ownerId", user._id))
			.order("desc")
			.take(limit * 2);
		// Apps from before the conversation only know these three.
		return rows
			.flatMap((row) =>
				row.status !== "dismissed" && (row.kind === "brief" || row.kind === "alert" || row.kind === "action")
					? [{ ...row, kind: row.kind }]
					: [],
			)
			.slice(0, limit)
			.map((row) => ({
				_id: row._id,
				kind: row.kind,
				status: row.status,
				title: row.title,
				body: row.body,
				source: row.source ?? null,
				url: row.url ?? null,
				actionSummary: row.proposal?.summary ?? null,
				result: row.result ?? null,
				createdAt: row.createdAt,
			}));
	},
});

/** Unread items plus actions waiting for approval (for badges). */
export const attentionCount = query({
	args: {},
	returns: v.number(),
	handler: async (ctx) => {
		const user = await currentUser(ctx);
		if (!user) return 0;
		const fresh = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_status", (q) => q.eq("ownerId", user._id).eq("status", "new"))
			.take(100);
		const pending = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_status", (q) => q.eq("ownerId", user._id).eq("status", "pending"))
			.take(100);
		return fresh.length + pending.length;
	},
});

export const markAllSeen = mutation({
	args: {},
	returns: v.null(),
	handler: async (ctx) => {
		const user = await requireUser(ctx);
		const fresh = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_status", (q) => q.eq("ownerId", user._id).eq("status", "new"))
			.take(200);
		const now = Date.now();
		await Promise.all(fresh.map((row) => ctx.db.patch(row._id, { status: "seen", updatedAt: now })));
		return null;
	},
});

export async function ownedItem(ctx: MutationCtx, itemId: Id<"assistantItems">) {
	const user = await requireUser(ctx);
	const item = await ctx.db.get(itemId);
	if (!item || item.ownerId !== user._id) {
		throw new ConvexError({ code: "NOT_FOUND", message: "That item is gone." });
	}
	return item;
}

export const dismiss = mutation({
	args: { itemId: v.id("assistantItems") },
	returns: v.null(),
	handler: async (ctx, { itemId }) => {
		const item = await ownedItem(ctx, itemId);
		if (item.status === "running") return null;
		await ctx.db.patch(item._id, { status: "dismissed", updatedAt: Date.now() });
		return null;
	},
});

/** Run exactly the action the user saw. Nothing the assistant proposes runs without this. */
export const approve = mutation({
	args: { itemId: v.id("assistantItems") },
	returns: v.null(),
	handler: async (ctx, { itemId }) => {
		const item = await ownedItem(ctx, itemId);
		if (item.kind !== "action" || !item.proposal) {
			throw new ConvexError({ code: "NOT_AN_ACTION", message: "There's nothing to run here." });
		}
		await startAction(ctx, item);
		return null;
	},
});

/** Runs an action the user said yes to. */
export async function startAction(ctx: MutationCtx, item: Doc<"assistantItems">) {
	if (item.status !== "pending" && item.status !== "failed") return;
	await ctx.db.patch(item._id, { status: "running", updatedAt: Date.now() });
	await ctx.scheduler.runAfter(0, internal.assistant.executeAction, { itemId: item._id });
}

export const runNow = mutation({
	args: { mode: v.union(v.literal("brief"), v.literal("watch")) },
	returns: v.null(),
	handler: async (ctx, { mode }) => {
		const user = await requireUser(ctx);
		const access = assistantAccess(user.plan);
		if (!access.canUse) throw new ConvexError(PLAN_REQUIRED);
		if (mode === "watch" && access.minWatchHours === null) {
			throw new ConvexError({
				code: "PLAN_REQUIRED",
				message: "Checks through the day are included with Plus and up.",
			});
		}
		const row = await assistantFor(ctx, user._id);
		if (!row) throw new ConvexError({ code: "NOT_SET_UP", message: "Turn the assistant on first." });
		const last = mode === "brief" ? row.lastBriefAt : row.lastWatchAt;
		if (last && Date.now() - last < RUN_COOLDOWN_MS) {
			throw new ConvexError({ code: "TOO_SOON", message: "It just ran. Try again in a couple of minutes." });
		}
		await ctx.db.patch(row._id, mode === "brief" ? { lastBriefAt: Date.now() } : { lastWatchAt: Date.now() });
		await ctx.scheduler.runAfter(0, internal.assistant.run, { ownerId: user._id, mode });
		return null;
	},
});

// ── Cron ──────────────────────────────────────────────────────────────────────

export const dispatchDue = internalMutation({
	args: {},
	returns: v.null(),
	handler: async (ctx) => {
		const now = Date.now();
		const briefs = await ctx.db
			.query("assistants")
			.withIndex("by_next_brief", (q) => q.gt("nextBriefAt", 0).lte("nextBriefAt", now))
			.take(50);
		// Plans can change after setup: a downgrade stops runs the plan no
		// longer includes (the settings stay, so upgrading again resumes them).
		const accessFor = async (ownerId: Id<"users">) => assistantAccess((await ctx.db.get(ownerId))?.plan);
		for (const row of briefs) {
			const access = await accessFor(row.ownerId);
			if (!access.canUse) {
				await ctx.db.patch(row._id, { nextBriefAt: 0, nextWatchAt: 0 });
				continue;
			}
			await ctx.db.patch(row._id, {
				nextBriefAt: row.enabled && row.briefEnabled ? nextDailyAt(now, row.briefTime, row.briefDays, row.timezone) : 0,
				lastBriefAt: now,
			});
			if (row.enabled && row.briefEnabled) {
				await ctx.scheduler.runAfter(0, internal.assistant.run, { ownerId: row.ownerId, mode: "brief" });
			}
		}
		const watches = await ctx.db
			.query("assistants")
			.withIndex("by_next_watch", (q) => q.gt("nextWatchAt", 0).lte("nextWatchAt", now))
			.take(50);
		for (const row of watches) {
			const access = await accessFor(row.ownerId);
			const on = row.enabled && row.watchEnabled && access.canUse && access.minWatchHours !== null;
			const every = allowedWatchHours(row.watchEveryHours, access.minWatchHours ?? 8);
			await ctx.db.patch(row._id, {
				nextWatchAt: on ? nextWatchAt(now, every, row.timezone) : 0,
				lastWatchAt: now,
			});
			if (on) await ctx.scheduler.runAfter(0, internal.assistant.run, { ownerId: row.ownerId, mode: "watch" });
		}
		return null;
	},
});

// ── Runs ──────────────────────────────────────────────────────────────────────

export const getRunContext = internalQuery({
	args: { ownerId: v.id("users") },
	handler: async (ctx, { ownerId }) => await runContext(ctx, ownerId),
});

/** What a run needs to know: apps, what to watch for, what was said and told. */
export async function runContext(ctx: QueryCtx | MutationCtx, ownerId: Id<"users">) {
		const row = await assistantFor(ctx, ownerId);
		if (!row) return null;
		const settings = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", ownerId))
			.unique();
		const recent = await ctx.db
			.query("assistantItems")
			.withIndex("by_owner_created", (q) => q.eq("ownerId", ownerId))
			.order("desc")
			.take(60);
		const tasks = await ctx.db
			.query("tasks")
			.withIndex("by_owner", (q) => q.eq("ownerId", ownerId))
			.take(100);
		const connectors = await ctx.db
			.query("connectors")
			.withIndex("by_owner", (q) => q.eq("ownerId", ownerId))
			.take(50);
		return {
			// Only apps that are really connected get tools in the run.
			connected: connectors.filter((c) => c.connected).map((c) => c.provider),
			timezone: row.timezone,
			sources: row.sources,
			notes: row.notes ?? "",
			deliverEmail: row.deliverEmail,
			deliverPush: row.deliverPush,
			personalization: settings?.personalization ?? null,
			// What the two of them said lately, oldest first.
			talk: recent
				.filter((item) => (item.kind === "user" || item.kind === "reply") && item.body.trim())
				.slice(0, 12)
				.reverse()
				.map((item) => ({ who: item.kind === "user" ? ("user" as const) : ("you" as const), text: item.body.slice(0, 600) })),
			// What it already told the user, so watch runs don't repeat themselves.
			seen: recent
				.filter((item) => item.dedupeKey)
				.map((item) => ({ key: item.dedupeKey as string, title: item.title })),
			openTasks: tasks
				.filter((task) => task.status !== "done")
				.slice(0, 25)
				.map((task) => ({ title: task.title, due: task.dueDate ?? null, priority: task.priority })),
		};
}

const alertInput = v.object({
	title: v.string(),
	body: v.string(),
	source: v.optional(v.string()),
	url: v.optional(v.string()),
	dedupeKey: v.optional(v.string()),
});
export const actionInput = v.object({
	title: v.string(),
	body: v.string(),
	source: v.optional(v.string()),
	dedupeKey: v.optional(v.string()),
	tool: v.string(),
	input: v.string(),
	summary: v.string(),
});

export const recordRun = internalMutation({
	args: {
		ownerId: v.id("users"),
		brief: v.optional(v.object({ title: v.string(), body: v.string() })),
		alerts: v.array(alertInput),
		actions: v.array(actionInput),
	},
	returns: v.object({ added: v.number(), titles: v.array(v.string()) }),
	handler: async (ctx, args) => {
		const now = Date.now();
		const titles: string[] = [];
		const isNew = async (key: string | undefined) => {
			if (!key) return true;
			const existing = await ctx.db
				.query("assistantItems")
				.withIndex("by_owner_dedupe", (q) => q.eq("ownerId", args.ownerId).eq("dedupeKey", key))
				.first();
			return !existing;
		};
		const clip = (text: string, max: number) => text.trim().slice(0, max);
		if (args.brief?.body.trim()) {
			await ctx.db.insert("assistantItems", {
				ownerId: args.ownerId,
				kind: "brief",
				status: "new",
				title: clip(args.brief.title || "Your morning brief", 120),
				body: clip(args.brief.body, 12_000),
				createdAt: now,
				updatedAt: now,
			});
			titles.push(args.brief.title || "Your morning brief");
		}
		for (const alert of args.alerts.slice(0, MAX_ALERTS)) {
			const key = alert.dedupeKey ? clip(alert.dedupeKey, 200) : undefined;
			if (!(await isNew(key))) continue;
			await ctx.db.insert("assistantItems", {
				ownerId: args.ownerId,
				kind: "alert",
				status: "new",
				title: clip(alert.title, 160),
				body: clip(alert.body, 4000),
				source: alert.source?.slice(0, 40),
				url: alert.url?.startsWith("https://") ? alert.url.slice(0, 500) : undefined,
				dedupeKey: key,
				createdAt: now,
				updatedAt: now,
			});
			titles.push(alert.title);
		}
		for (const action of args.actions.slice(0, MAX_ACTIONS)) {
			const key = action.dedupeKey ? clip(action.dedupeKey, 200) : undefined;
			if (!(await isNew(key))) continue;
			await ctx.db.insert("assistantItems", {
				ownerId: args.ownerId,
				kind: "action",
				status: "pending",
				title: clip(action.title, 160),
				body: clip(action.body, 4000),
				source: action.source?.slice(0, 40),
				proposal: {
					tool: action.tool.slice(0, 40),
					input: action.input.slice(0, 20_000),
					summary: clip(action.summary, 600),
				},
				dedupeKey: key,
				createdAt: now,
				updatedAt: now,
			});
			titles.push(action.title);
		}
		return { added: titles.length, titles };
	},
});

type RunResponse = {
	brief?: { title: string; body: string } | null;
	alerts?: Array<{ title: string; body: string; source?: string; url?: string; dedupeKey?: string }>;
	actions?: Array<{
		title: string;
		body: string;
		source?: string;
		dedupeKey?: string;
		tool: string;
		input: string;
		summary: string;
	}>;
};

function webEndpoint(path: string): { url: string; secret: string } | null {
	const appUrl = process.env.APP_URL;
	const secret = process.env.AGENT_TASK_SECRET;
	if (!appUrl || !secret) return null;
	return { url: `${appUrl.replace(/\/+$/, "")}${path}`, secret };
}

export const run = internalAction({
	args: { ownerId: v.id("users"), mode: v.union(v.literal("brief"), v.literal("watch")) },
	returns: v.null(),
	handler: async (ctx, { ownerId, mode }) => {
		const context = await ctx.runQuery(internal.assistant.getRunContext, { ownerId });
		if (!context) return null;
		const endpoint = webEndpoint("/api/assistant/run");
		if (!endpoint) {
			console.error("[assistant] APP_URL or AGENT_TASK_SECRET is not set");
			return null;
		}
		let data: RunResponse;
		try {
			const res = await fetch(endpoint.url, {
				method: "POST",
				headers: { "Content-Type": "application/json", "x-agent-secret": endpoint.secret },
				body: JSON.stringify({ ownerId, mode, context }),
			});
			if (!res.ok) throw new Error(`${res.status} ${await res.text().catch(() => "")}`);
			data = (await res.json()) as RunResponse;
		} catch (error) {
			console.error(`[assistant] ${mode} run failed`, error);
			if (mode === "brief") {
				await ctx.runMutation(internal.notifications.create, {
					ownerId,
					type: "system",
					title: "Your morning brief didn't run",
					body: "Kontinue couldn't reach your apps this time. It will try again tomorrow, or run it now from Assistant.",
				});
			}
			return null;
		}
		const recorded = await ctx.runMutation(internal.assistant.recordRun, {
			ownerId,
			brief: mode === "brief" && data.brief ? data.brief : undefined,
			alerts: data.alerts ?? [],
			actions: data.actions ?? [],
		});
		if (recorded.added === 0) return null;

		const title =
			mode === "brief"
				? (data.brief?.title ?? "Your morning brief")
				: recorded.added === 1
					? (recorded.titles[0] ?? "Something needs you")
					: `${recorded.added} things need you`;
		const body =
			mode === "brief"
				? (data.brief?.body ?? "").replace(/[#*_`>]/g, "").slice(0, 240)
				: recorded.titles.slice(0, 3).join(" · ").slice(0, 240);
		await ctx.runMutation(internal.notifications.create, { ownerId, type: "system", title, body });
		await ctx.scheduler.runAfter(0, internal.reminderDelivery.deliver, {
			userId: ownerId,
			title,
			body,
			url: "/assistant",
			email: context.deliverEmail,
			push: context.deliverPush,
		});
		return null;
	},
});

export const getAction = internalQuery({
	args: { itemId: v.id("assistantItems") },
	handler: async (ctx, { itemId }) => {
		const item = await ctx.db.get(itemId);
		if (!item || item.kind !== "action" || !item.proposal || item.status !== "running") return null;
		return { ownerId: item.ownerId, tool: item.proposal.tool, input: item.proposal.input };
	},
});

export const finishAction = internalMutation({
	args: { itemId: v.id("assistantItems"), ok: v.boolean(), result: v.string() },
	returns: v.null(),
	handler: async (ctx, { itemId, ok, result }) => {
		const item = await ctx.db.get(itemId);
		if (!item) return null;
		await ctx.db.patch(itemId, {
			status: ok ? "done" : "failed",
			result: result.slice(0, 4000),
			updatedAt: Date.now(),
		});
		return null;
	},
});

export const executeAction = internalAction({
	args: { itemId: v.id("assistantItems") },
	returns: v.null(),
	handler: async (ctx, { itemId }) => {
		const action = await ctx.runQuery(internal.assistant.getAction, { itemId });
		if (!action) return null;
		const endpoint = webEndpoint("/api/assistant/act");
		if (!endpoint) {
			await ctx.runMutation(internal.assistant.finishAction, {
				itemId,
				ok: false,
				result: "The assistant isn't configured on the server.",
			});
			return null;
		}
		try {
			const res = await fetch(endpoint.url, {
				method: "POST",
				headers: { "Content-Type": "application/json", "x-agent-secret": endpoint.secret },
				body: JSON.stringify(action),
			});
			const json = (await res.json().catch(() => ({}))) as { ok?: boolean; result?: string; error?: string };
			await ctx.runMutation(internal.assistant.finishAction, {
				itemId,
				ok: res.ok && json.ok === true,
				result: json.result ?? json.error ?? `Failed (${res.status}).`,
			});
		} catch (error) {
			await ctx.runMutation(internal.assistant.finishAction, {
				itemId,
				ok: false,
				result: error instanceof Error ? error.message : "Couldn't run it.",
			});
		}
		return null;
	},
});
