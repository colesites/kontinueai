// Counting and limits for web research. Everything here runs inside a mutation,
// so two requests at once can't both take the last one.

import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import { planTierFromPersisted, isPlanAtLeast, type PlanTier } from "@repo/core/plan-tier";
import {
	resolveWebConfig,
	WEB_CAPABILITY_INFO,
	type WebCapability,
	type WebConfig,
	type WebDenial,
} from "@repo/core/web-research";
import type { Doc, Id } from "../_generated/dataModel";
import type { MutationCtx, QueryCtx } from "../_generated/server";
import { whitelistPlanForEmail } from "../whitelist";
import { utcMonthStart } from "./aiUsageCredits";


type Ctx = QueryCtx | MutationCtx;
type Bucket = "month_web_search" | "month_ai_credits";
const DAY_MS = 86_400_000;

export async function currentUser(ctx: Ctx): Promise<Doc<"users"> | null> {
	const identity = await ctx.auth.getUserIdentity();
	if (!identity) return null;
	return await ctx.db
		.query("users")
		.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
		.unique();
}

export async function loadConfig(ctx: Ctx): Promise<WebConfig> {
	return resolveWebConfig(await ctx.db.query("webResearchConfig").first());
}

/** The plan Clerk confirmed, or a higher one we granted to that verified email.
 *  `users.plan` is not used: the client writes it. */
export async function verifiedTier(ctx: Ctx, billed: PlanTier, email: string | undefined): Promise<PlanTier> {
	const granted = email ? planTierFromPersisted(await whitelistPlanForEmail(ctx, email)) : "free";
	return isPlanAtLeast(granted, billed) ? granted : billed;
}

export async function monthlyRow(ctx: Ctx, ownerId: Id<"users">, periodStartMs: number) {
	return await ctx.db
		.query("webResearchMonthly")
		.withIndex("by_ownerId_and_periodStartMs", (q) => q.eq("ownerId", ownerId).eq("periodStartMs", periodStartMs))
		.unique();
}

async function bucketRow(ctx: Ctx, ownerId: Id<"users">, bucketType: Bucket, bucketStartMs: number) {
	return await ctx.db
		.query("usage")
		.withIndex("by_owner_bucket", (q) => q.eq("ownerId", ownerId).eq("bucketType", bucketType).eq("bucketStartMs", bucketStartMs))
		.unique();
}

async function addToBucket(ctx: MutationCtx, ownerId: Id<"users">, bucketType: Bucket, bucketStartMs: number, amount: number) {
	if (amount === 0) return;
	const row = await bucketRow(ctx, ownerId, bucketType, bucketStartMs);
	const updatedAt = Date.now();
	if (row) await ctx.db.patch(row._id, { requestCount: Math.max(0, row.requestCount + amount), updatedAt });
	else if (amount > 0) await ctx.db.insert("usage", { ownerId, bucketType, bucketStartMs, requestCount: amount, updatedAt });
}

export type Allowance = { used: number; limit: number; remaining: number };

/** What is left of each capability this month, credits and the plan's shared
 *  web searches included. */
export async function readAllowance(ctx: Ctx, ownerId: Id<"users">, tier: PlanTier, config: WebConfig, now: number) {
	const periodStartMs = utcMonthStart(now);
	const plan = PLAN_DEFINITIONS[tier];
	const [month, searches, credits] = await Promise.all([
		monthlyRow(ctx, ownerId, periodStartMs),
		bucketRow(ctx, ownerId, "month_web_search", periodStartMs),
		bucketRow(ctx, ownerId, "month_ai_credits", periodStartMs),
	]);
	const left = (used: number, limit: number): Allowance => ({ used, limit, remaining: Math.max(0, limit - used) });
	const pool = left(searches?.requestCount ?? 0, plan.webSearches);
	const creditsLeft = left(credits?.requestCount ?? 0, plan.aiUsageCredits);
	const capability = (name: WebCapability): Allowance => {
		const own = left(month?.used[name] ?? 0, config.disabled.includes(name) ? 0 : config.limits[tier][name]);
		return WEB_CAPABILITY_INFO[name].countsAsWebSearch ? { ...own, remaining: Math.min(own.remaining, pool.remaining) } : own;
	};
	return { periodStartMs, month, pool, credits: creditsLeft, capability };
}

export function denialFor(
	allowance: Awaited<ReturnType<typeof readAllowance>>,
	config: WebConfig,
	tier: PlanTier,
	capability: WebCapability,
	units: number,
): WebDenial | null {
	if (config.disabled.includes(capability)) return "disabled";
	if (config.limits[tier][capability] === 0) return "not_in_plan";
	if (allowance.capability(capability).remaining < units) return "limit";
	if (allowance.credits.remaining < units * WEB_CAPABILITY_INFO[capability].credits) return "credits";
	return null;
}

export type UsageDetails = Pick<Doc<"webResearchUsage">, "ownerId" | "tier" | "capability" | "surface" | "automatic" | "chatId" | "operationId">;

/** Move a person's totals by `units` (negative gives them back). */
async function count(ctx: MutationCtx, usage: Pick<Doc<"webResearchUsage">, "ownerId" | "tier" | "capability" | "periodStartMs">, units: number, requests: number, costMicros: number) {
	const { ownerId, tier, capability, periodStartMs } = usage;
	const info = WEB_CAPABILITY_INFO[capability];
	if (info.countsAsWebSearch) await addToBucket(ctx, ownerId, "month_web_search", periodStartMs, units);
	await addToBucket(ctx, ownerId, "month_ai_credits", periodStartMs, units * info.credits);
	const row = await monthlyRow(ctx, ownerId, periodStartMs);
	const updatedAt = Date.now();
	if (row) {
		await ctx.db.patch(row._id, {
			tier,
			used: { ...row.used, [capability]: Math.max(0, (row.used[capability] ?? 0) + units) },
			requests: Math.max(0, row.requests + requests),
			costMicros: Math.max(0, row.costMicros + costMicros),
			updatedAt,
		});
	} else {
		await ctx.db.insert("webResearchMonthly", {
			ownerId,
			periodStartMs,
			tier,
			used: { [capability]: Math.max(0, units) },
			requests: Math.max(0, requests),
			costMicros: Math.max(0, costMicros),
			updatedAt,
		});
	}
}

async function addToDay(ctx: MutationCtx, usage: Pick<Doc<"webResearchUsage">, "tier" | "capability">, status: "succeeded" | "cached" | "failed", units: number, costMicros: number) {
	const dayMs = Math.floor(Date.now() / DAY_MS) * DAY_MS;
	const { tier, capability } = usage;
	const row = await ctx.db
		.query("webResearchDaily")
		.withIndex("by_dayMs_and_tier_and_capability", (q) => q.eq("dayMs", dayMs).eq("tier", tier).eq("capability", capability))
		.unique();
	const add = { requests: 1, cached: status === "cached" ? 1 : 0, failed: status === "failed" ? 1 : 0, units, costMicros };
	if (!row) {
		await ctx.db.insert("webResearchDaily", { dayMs, tier, capability, ...add });
		return;
	}
	await ctx.db.patch(row._id, {
		requests: row.requests + add.requests,
		cached: row.cached + add.cached,
		failed: row.failed + add.failed,
		units: row.units + units,
		costMicros: row.costMicros + costMicros,
	});
}

/** Take the units now, before Exa is called, so nothing can overspend. */
export async function takeUsage(ctx: MutationCtx, details: UsageDetails, units: number, retryOf: Doc<"webResearchUsage"> | null): Promise<Id<"webResearchUsage">> {
	const now = Date.now();
	const info = WEB_CAPABILITY_INFO[details.capability];
	const row = {
		...details,
		endpoint: info.endpoint,
		status: "pending" as const,
		units,
		credits: units * info.credits,
		costMicros: 0,
		periodStartMs: utcMonthStart(now),
		createdAt: now,
	};
	await count(ctx, row, units, 1, 0);
	if (retryOf) {
		await ctx.db.replace(retryOf._id, row);
		return retryOf._id;
	}
	return await ctx.db.insert("webResearchUsage", row);
}

export async function recordCached(ctx: MutationCtx, details: UsageDetails, units: number) {
	const now = Date.now();
	await ctx.db.insert("webResearchUsage", {
		...details,
		endpoint: WEB_CAPABILITY_INFO[details.capability].endpoint,
		status: "cached",
		units: 0,
		credits: 0,
		costMicros: 0,
		periodStartMs: utcMonthStart(now),
		createdAt: now,
		completedAt: now,
	});
	await addToDay(ctx, details, "cached", units, 0);
}

/** Close a request. Units that gave nothing go back. Closing twice is a no-op. */
export async function settleUsage(
	ctx: MutationCtx,
	usageId: Id<"webResearchUsage">,
	result: { unitsUsed: number; costMicros: number | null; requestId?: string; error?: string },
) {
	const usage = await ctx.db.get(usageId);
	if (!usage || usage.status !== "pending") return;
	const info = WEB_CAPABILITY_INFO[usage.capability];
	const units = Math.min(usage.units, Math.max(0, result.unitsUsed));
	const costMicros = result.costMicros ?? units * info.priceMicros;
	const failed = units === 0;
	await count(ctx, usage, units - usage.units, failed ? -1 : 0, costMicros);
	await addToDay(ctx, usage, failed ? "failed" : "succeeded", units, costMicros);
	await ctx.db.patch(usageId, {
		status: failed ? "failed" : "succeeded",
		units,
		credits: units * info.credits,
		costMicros,
		requestId: result.requestId || undefined,
		error: result.error?.slice(0, 300),
		completedAt: Date.now(),
	});
}

/** Requests this person started in the last minute, up to `max`. */
export async function startedLastMinute(ctx: Ctx, ownerId: Id<"users">, max: number): Promise<number> {
	const rows = await ctx.db
		.query("webResearchUsage")
		.withIndex("by_ownerId_and_createdAt", (q) => q.eq("ownerId", ownerId).gt("createdAt", Date.now() - 60_000))
		.take(max);
	return rows.length;
}
