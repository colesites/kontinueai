import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import {
	MAX_PAGES_PER_READ,
	MAX_QUERY_CHARS,
	WEB_CAPABILITIES,
	WEB_CAPABILITY_INFO,
	WEB_RESULTS,
	type WebCapability,
	type WebDenial,
	webDenialMessage,
} from "@repo/core/web-research";
import { v } from "convex/values";
import { getPersistedPlanTier } from "../lib/plan";
import { internal } from "./_generated/api";
import type { Id } from "./_generated/dataModel";
import { action, type ActionCtx, internalMutation, query } from "./_generated/server";
import { ExaError, exaConfigured, exaContents, type ExaReply, exaSearch, type ExaResult } from "./lib/exa";
import { requireServerSecret } from "./lib/serverSecret";
import {
	currentUser,
	denialFor,
	loadConfig,
	readAllowance,
	recordCached,
	settleUsage,
	startedLastMinute,
	takeUsage,
	verifiedTier,
} from "./lib/webResearch";
import { webCapability, webSurface, webTier } from "./lib/validators";
import { whitelistPlanForEmail } from "./whitelist";

// ─────────────────────────────────────────────────────────────────────────────
// Web research with Exa, for every client and every model.
//
// The web server calls these with its secret and the plan Clerk confirmed; the
// signed-in person comes from their own token. A request takes its units first
// (`reserve`), then calls Exa, then settles with Exa's real cost. Anything that
// failed goes back. Research reports are in webResearchRuns.ts.
// ─────────────────────────────────────────────────────────────────────────────

/** Sent by the web server with every call. */
export const serverArgs = {
	secret: v.string(),
	billedTier: webTier,
	email: v.optional(v.string()),
	surface: webSurface,
	automatic: v.boolean(),
	chatId: v.optional(v.string()),
	operationId: v.string(),
};

export type WebReply =
	| { ok: true; capability: WebCapability; cached: boolean; results: ExaResult[] }
	| { ok: false; reason: WebDenial; message: string };

const denied = (reason: WebDenial, capability: WebCapability): WebReply => ({ ok: false, reason, message: webDenialMessage(reason, capability) });

async function sha256(value: string): Promise<string> {
	const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
	return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

type Reservation =
	| { status: "ok"; capability: WebCapability; usageId: Id<"webResearchUsage">; cacheKey: string }
	| { status: "cached"; capability: WebCapability; results: ExaResult[] }
	| { status: "denied"; capability: WebCapability; reason: WebDenial };

/** Decide, count and look in the cache, all in one transaction. The first of
 *  `choices` this person still has is the one that runs. */
export const reserve = internalMutation({
	args: {
		choices: v.array(v.object({ capability: webCapability, cacheKey: v.string() })),
		units: v.number(),
		billedTier: webTier,
		email: v.optional(v.string()),
		surface: webSurface,
		automatic: v.boolean(),
		chatId: v.optional(v.string()),
		operationId: v.string(),
	},
	handler: async (ctx, args): Promise<Reservation> => {
		const first = args.choices[0]?.capability ?? "auto";
		const user = await currentUser(ctx);
		if (!user) return { status: "denied", capability: first, reason: "unauthenticated" };
		const now = Date.now();
		const [config, tier, earlier] = await Promise.all([
			loadConfig(ctx),
			verifiedTier(ctx, args.billedTier, args.email),
			ctx.db
				.query("webResearchUsage")
				.withIndex("by_ownerId_and_operationId", (q) => q.eq("ownerId", user._id).eq("operationId", args.operationId))
				.order("desc")
				.first(),
		]);
		if (earlier?.status === "pending") return { status: "denied", capability: first, reason: "in_progress" };
		if ((await startedLastMinute(ctx, user._id, config.policy.perMinute)) >= config.policy.perMinute) {
			return { status: "denied", capability: first, reason: "rate_limited" };
		}

		const allowance = await readAllowance(ctx, user._id, tier, config, now);
		let reason: WebDenial = "bad_request";
		for (const [index, { capability, cacheKey }] of args.choices.entries()) {
			const details = { ownerId: user._id, tier, capability, surface: args.surface, automatic: args.automatic, chatId: args.chatId, operationId: args.operationId };
			// A plan without a capability doesn't get it from the cache either.
			const included = !config.disabled.includes(capability) && config.limits[tier][capability] > 0;
			// Deep search and pages are cached per person (the owner is in the key).
			const key = WEB_CAPABILITY_INFO[capability].countsAsWebSearch ? cacheKey : `${user._id}:${cacheKey}`;
			if (included) {
				const hit = await ctx.db.query("webResearchCache").withIndex("by_key", (q) => q.eq("key", key)).first();
				if (hit && hit.expiresAt > now) {
					if (!earlier) await recordCached(ctx, details, args.units);
					return { status: "cached", capability, results: hit.results };
				}
			}
			const denial = denialFor(allowance, config, tier, capability, args.units);
			if (!denial) {
				// Only a failed try is reopened; a finished one keeps its record.
				const failed = earlier?.status === "failed" ? earlier : null;
				return { status: "ok", capability, usageId: await takeUsage(ctx, details, args.units, failed), cacheKey: key };
			}
			// Say why the one they asked for was refused, not the fallback.
			if (index === 0) reason = denial;
		}
		return { status: "denied", capability: first, reason };
	},
});

export const settle = internalMutation({
	args: {
		usageId: v.id("webResearchUsage"),
		unitsUsed: v.number(),
		costMicros: v.union(v.number(), v.null()),
		requestId: v.optional(v.string()),
		error: v.optional(v.string()),
		cache: v.optional(
			v.object({
				key: v.string(),
				results: v.array(v.object({ title: v.string(), url: v.string(), text: v.string(), publishedDate: v.optional(v.string()) })),
			}),
		),
	},
	handler: async (ctx, { usageId, cache, ...result }) => {
		await settleUsage(ctx, usageId, result);
		const minutes = (await loadConfig(ctx)).policy.cacheMinutes;
		if (!cache || minutes === 0) return null;
		const expiresAt = Date.now() + minutes * 60_000;
		const existing = await ctx.db.query("webResearchCache").withIndex("by_key", (q) => q.eq("key", cache.key)).first();
		if (existing) await ctx.db.patch(existing._id, { results: cache.results, expiresAt });
		else await ctx.db.insert("webResearchCache", { ...cache, expiresAt });
		return null;
	},
});

type Request = {
	args: { billedTier: "free" | "starter" | "plus" | "pro" | "max"; email?: string; surface: "web" | "desktop" | "mobile"; automatic: boolean; chatId?: string; operationId: string };
	choices: WebCapability[];
	units: number;
	/** What makes two requests the same. */
	identity: string;
	run: (capability: WebCapability) => Promise<ExaReply>;
	unitsUsed: (reply: ExaReply) => number;
};

async function perform(ctx: ActionCtx, request: Request): Promise<WebReply> {
	const first = request.choices[0] ?? "auto";
	if (!exaConfigured()) return denied("not_configured", first);
	const { billedTier, email, surface, automatic, chatId, operationId } = request.args;
	const reservation: Reservation = await ctx.runMutation(internal.webResearch.reserve, {
		choices: await Promise.all(request.choices.map(async (capability) => ({ capability, cacheKey: await sha256(`${capability}:${request.identity}`) }))),
		units: request.units,
		billedTier,
		email,
		surface,
		automatic,
		chatId,
		// The content is part of the id, so reusing an id for something new can't
		// get it for free.
		operationId: await sha256(`${operationId}:${first}:${request.identity}`),
	});
	if (reservation.status === "denied") return denied(reservation.reason, reservation.capability);
	const { capability } = reservation;
	if (reservation.status === "cached") return { ok: true, capability, cached: true, results: reservation.results };

	try {
		const reply = await request.run(capability);
		await ctx.runMutation(internal.webResearch.settle, {
			usageId: reservation.usageId,
			unitsUsed: request.unitsUsed(reply),
			costMicros: reply.costMicros,
			requestId: reply.requestId,
			...(reply.results.length ? { cache: { key: reservation.cacheKey, results: reply.results } } : {}),
		});
		return { ok: true, capability, cached: false, results: reply.results };
	} catch (error) {
		const status = error instanceof ExaError ? error.status : 0;
		const message = error instanceof Error ? error.message : String(error);
		console.error("[web-research] exa failed", { capability, status, message });
		await ctx.runMutation(internal.webResearch.settle, { usageId: reservation.usageId, unitsUsed: 0, costMicros: 0, error: `${status} ${message}` });
		return denied(status === 400 || status === 422 ? "bad_request" : "provider_error", capability);
	}
}

export const search = action({
	args: { ...serverArgs, query: v.string(), capability: v.union(v.literal("lite"), v.literal("auto"), v.literal("deep")) },
	handler: async (ctx, args): Promise<WebReply> => {
		requireServerSecret(args.secret);
		const text = args.query.replace(/\s+/g, " ").trim().slice(0, MAX_QUERY_CHARS);
		if (!text) return denied("bad_request", args.capability);
		return await perform(ctx, {
			args,
			// Out of the better one? A cheaper search still answers the question.
			choices: args.capability === "deep" ? ["deep", "auto", "lite"] : args.capability === "auto" ? ["auto", "lite"] : ["lite", "auto"],
			units: 1,
			identity: text.toLowerCase(),
			run: (capability) => exaSearch({ type: capability as "lite" | "auto" | "deep", query: text, numResults: WEB_RESULTS[capability as "lite" | "auto" | "deep"] }),
			// No results is still an answer, and Exa bills it.
			unitsUsed: () => 1,
		});
	},
});

/** A public web address: no sign-in details in it and not on a private network. */
export function publicUrl(value: string): string | null {
	try {
		const url = new URL(value.trim());
		const host = url.hostname.toLowerCase();
		const local = !host.includes(".") || /^[\d.]+$/.test(host) || /\.(local|internal|localhost|lan|home|corp)$/.test(host);
		if (!/^https?:$/.test(url.protocol) || url.username || url.password || local) return null;
		url.hash = "";
		return url.toString().length <= 2_048 ? url.toString() : null;
	} catch {
		return null;
	}
}

export const readPages = action({
	args: { ...serverArgs, urls: v.array(v.string()) },
	handler: async (ctx, args): Promise<WebReply> => {
		requireServerSecret(args.secret);
		const urls = [...new Set(args.urls.map(publicUrl).filter((url): url is string => url !== null))].slice(0, MAX_PAGES_PER_READ);
		if (!urls.length) return denied("bad_request", "contents");
		return await perform(ctx, {
			args,
			choices: ["contents"],
			units: urls.length,
			identity: [...urls].sort().join("\n"),
			run: () => exaContents(urls),
			unitsUsed: (reply) => reply.results.length,
		});
	},
});

/** What the signed-in person has used and has left. Reads only. */
export const getUsage = query({
	args: {},
	handler: async (ctx) => {
		const user = await currentUser(ctx);
		if (!user) return null;
		const config = await loadConfig(ctx);
		const now = Date.now();
		const tier = getPersistedPlanTier((user.verifiedEmail ? await whitelistPlanForEmail(ctx, user.verifiedEmail) : null) ?? user.plan);
		const allowance = await readAllowance(ctx, user._id, tier, config, now);
		const date = new Date(now);
		return {
			tier,
			configured: exaConfigured(),
			resetAt: Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 1),
			searches: allowance.pool,
			credits: allowance.credits,
			capabilities: WEB_CAPABILITIES.map((id) => ({ id, disabled: config.disabled.includes(id), included: config.limits[tier][id] > 0, ...allowance.capability(id) })),
			planSearches: PLAN_DEFINITIONS[tier].webSearches,
		};
	},
});

/** Give back what a crashed request took, and drop old cached results. */
export const sweep = internalMutation({
	args: {},
	handler: async (ctx) => {
		const now = Date.now();
		const stuck = await ctx.db
			.query("webResearchUsage")
			.withIndex("by_status_and_createdAt", (q) => q.eq("status", "pending").lt("createdAt", now - 5 * 60_000))
			.take(100);
		for (const usage of stuck) {
			// Research runs for minutes and has its own deadline.
			if (usage.capability !== "agent") await settleUsage(ctx, usage._id, { unitsUsed: 0, costMicros: 0, error: "Never finished" });
		}
		const old = await ctx.db.query("webResearchCache").withIndex("by_expiresAt", (q) => q.lt("expiresAt", now)).take(100);
		for (const row of old) await ctx.db.delete(row._id);
		return null;
	},
});
