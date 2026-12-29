import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import { PLAN_TIERS } from "@repo/core/plan-tier";
import { isWebCapability, resolveWebConfig, WEB_CAPABILITIES, worstCaseCostMicros } from "@repo/core/web-research";
import { v } from "convex/values";
import { mutation, type MutationCtx, query, type QueryCtx } from "./_generated/server";
import { utcMonthStart } from "./lib/aiUsageCredits";
import { loadConfig } from "./lib/webResearch";

// Admins are listed by Clerk user id in the Convex variable ADMIN_CLERK_USER_IDS
// (comma separated). Nobody is an admin until it is set.

async function adminId(ctx: QueryCtx | MutationCtx): Promise<string | null> {
	const identity = await ctx.auth.getUserIdentity();
	const admins = (process.env.ADMIN_CLERK_USER_IDS ?? "").split(",").map((id) => id.trim()).filter(Boolean);
	return identity && admins.includes(identity.subject) ? identity.subject : null;
}

const TOP_SPENDERS = 25;
const MOST_PEOPLE = 4_000;

/** This month's use, cost and price, or null for anyone who isn't an admin. */
export const overview = query({
	args: {},
	handler: async (ctx) => {
		if (!(await adminId(ctx))) return null;
		const periodStartMs = utcMonthStart(Date.now());
		const [config, days, people] = await Promise.all([
			loadConfig(ctx),
			ctx.db.query("webResearchDaily").withIndex("by_dayMs_and_tier_and_capability", (q) => q.gte("dayMs", periodStartMs)).take(1_000),
			ctx.db.query("webResearchMonthly").withIndex("by_periodStartMs_and_costMicros", (q) => q.eq("periodStartMs", periodStartMs)).order("desc").take(MOST_PEOPLE),
		]);

		const plans = PLAN_TIERS.map((tier) => {
			const mine = people.filter((row) => row.tier === tier);
			return {
				tier,
				people: mine.length,
				costMicros: mine.reduce((sum, row) => sum + row.costMicros, 0),
				// What those people pay at the monthly price.
				revenueMicros: mine.length * PLAN_DEFINITIONS[tier].priceMonthlyCents * 10_000,
				worstCaseMicros: worstCaseCostMicros(tier, config),
				priceMicros: PLAN_DEFINITIONS[tier].priceMonthlyCents * 10_000,
			};
		});
		const capabilities = WEB_CAPABILITIES.map((id) => {
			const mine = days.filter((row) => row.capability === id);
			const sum = (key: "requests" | "cached" | "failed" | "units" | "costMicros") => mine.reduce((total, row) => total + row[key], 0);
			return { id, requests: sum("requests"), cached: sum("cached"), failed: sum("failed"), units: sum("units"), costMicros: sum("costMicros") };
		});
		const byDay = new Map<number, number>();
		for (const row of days) byDay.set(row.dayMs, (byDay.get(row.dayMs) ?? 0) + row.costMicros);

		const spenders = await Promise.all(
			people.slice(0, TOP_SPENDERS).map(async (row) => {
				const user = await ctx.db.get(row.ownerId);
				const same = people.filter((other) => other.tier === row.tier);
				const average = same.reduce((sum, other) => sum + other.costMicros, 0) / Math.max(1, same.length);
				return {
					userId: row.ownerId,
					email: user?.email ?? "",
					tier: row.tier,
					requests: row.requests,
					used: row.used,
					costMicros: row.costMicros,
					// Far above others on the plan, or eating most of what they pay.
					unusual: (same.length >= 5 && row.costMicros > average * 5) || row.costMicros > Math.max(150_000, PLAN_DEFINITIONS[row.tier].priceMonthlyCents * 10_000 * 0.25),
				};
			}),
		);
		return { periodStartMs, config, plans, capabilities, spenders, days: [...byDay].map(([dayMs, costMicros]) => ({ dayMs, costMicros })), truncated: people.length === MOST_PEOPLE };
	},
});

export const isAdmin = query({ args: {}, handler: async (ctx) => (await adminId(ctx)) !== null });

export const saveConfig = mutation({
	args: {
		limits: v.record(v.string(), v.record(v.string(), v.number())),
		disabled: v.array(v.string()),
		policy: v.object({ perMinute: v.number(), maxActiveRuns: v.number(), cacheMinutes: v.number() }),
	},
	handler: async (ctx, args) => {
		const admin = await adminId(ctx);
		if (!admin) throw new Error("Not allowed");
		// Cleaned the same way it is read, so what is saved is what applies.
		const { limits, policy } = resolveWebConfig(args);
		const row = { limits, policy, disabled: args.disabled.filter(isWebCapability), updatedBy: admin, updatedAt: Date.now() };
		const existing = await ctx.db.query("webResearchConfig").first();
		if (existing) await ctx.db.replace(existing._id, row);
		else await ctx.db.insert("webResearchConfig", row);
		return null;
	},
});
