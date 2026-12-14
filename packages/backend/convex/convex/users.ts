import { v } from "convex/values";
import { internalMutation, mutation, query } from "./_generated/server";
import type { MutationCtx } from "./_generated/server";
import type { Id } from "./_generated/dataModel";
import { FREE_DEFAULT_MODEL_ID } from "@repo/ai/models";
import { getMemoryLimitBytesForPlan } from "@repo/core/memory";
import { isPaidPersistedPlan } from "@repo/core/plan-tier";
import { grantBonusCredits, REFERRAL_REWARD_CREDITS } from "./lib/videoCredits";
import { whitelistPlanForEmail } from "./whitelist";

// ── Referral helpers ──────────────────────────────────────

// Record that a new user (B) was invited by the owner of `code`. Only runs at
// account creation, so existing users can never be retro-attributed. Silently
// ignores unknown codes, self-referrals, and already-referred users.
async function attributeReferralOnSignup(
	ctx: MutationCtx,
	refereeUserId: Id<"users">,
	code?: string,
) {
	const normalized = code?.trim();
	if (!normalized) return;

	const referrer = await ctx.db
		.query("users")
		.withIndex("by_referral_code", (q) => q.eq("referralCode", normalized))
		.first();
	if (!referrer || referrer._id === refereeUserId) return;

	const existingReferral = await ctx.db
		.query("referrals")
		.withIndex("by_referee", (q) => q.eq("refereeUserId", refereeUserId))
		.first();
	if (existingReferral) return;

	await ctx.db.insert("referrals", {
		referrerUserId: referrer._id,
		refereeUserId,
		code: normalized,
		status: "pending",
		createdAt: Date.now(),
	});
}

// When an invited user becomes a paying customer, grant their referrer the
// bonus video credits. Idempotent: the pending → rewarded status flip ensures
// the reward is only ever granted once per invited user.
async function maybeRewardReferral(
	ctx: MutationCtx,
	refereeUserId: Id<"users">,
	refereePlan?: string | null,
) {
	if (!isPaidPersistedPlan(refereePlan)) return;

	const referral = await ctx.db
		.query("referrals")
		.withIndex("by_referee", (q) => q.eq("refereeUserId", refereeUserId))
		.first();
	if (!referral || referral.status !== "pending") return;

	await ctx.db.patch(referral._id, {
		status: "rewarded",
		rewardCredits: REFERRAL_REWARD_CREDITS,
		rewardedAt: Date.now(),
	});
	await grantBonusCredits(
		ctx,
		referral.referrerUserId,
		REFERRAL_REWARD_CREDITS,
	);
}

export const getOrCreateUser = mutation({
	args: {
		email: v.string(),
		name: v.optional(v.string()),
		imageUrl: v.optional(v.string()),
		subscriptionStatus: v.optional(v.string()),
		plan: v.optional(v.string()),
		// Referral code captured from an invite link, applied only on first signup.
		referralCode: v.optional(v.string()),
	},
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) throw new Error("Not authenticated");
		const clerkUserId = identity.subject;
		const now = Date.now();
		// A whitelist row with a plan beats the plan the client synced from billing.
		const plan =
			(await whitelistPlanForEmail(ctx, args.email)) ?? args.plan;
		const memoryLimitBytes = getMemoryLimitBytesForPlan(plan);
		const existing = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", clerkUserId))
			.unique();

		if (existing) {
			// Update if needed
			const patches: Partial<
				Pick<
					typeof existing,
					| "name"
					| "imageUrl"
					| "subscriptionStatus"
					| "plan"
					| "memoryLimitBytes"
					| "updatedAt"
				>
			> = {};
			if (existing.name !== args.name) patches.name = args.name;
			if (existing.imageUrl !== args.imageUrl) patches.imageUrl = args.imageUrl;
			if (existing.subscriptionStatus !== args.subscriptionStatus)
				patches.subscriptionStatus = args.subscriptionStatus;
			if (existing.plan !== plan) patches.plan = plan;
			if (existing.memoryLimitBytes !== memoryLimitBytes) {
				patches.memoryLimitBytes = memoryLimitBytes;
			}
			patches.updatedAt = now;

			if (Object.keys(patches).length > 0) {
				await ctx.db.patch(existing._id, patches);
			}
			// Reward a pending referral if this sync reflects the user becoming paid.
			await maybeRewardReferral(ctx, existing._id, plan);
			return existing._id;
		}

		const newUserId = await ctx.db.insert("users", {
			clerkUserId,
			email: args.email,
			name: args.name,
			imageUrl: args.imageUrl,
			subscriptionStatus: args.subscriptionStatus,
			plan,
			memoryUsedBytes: 0,
			memoryLimitBytes,
			fileStorageUsedBytes: 0,
			createdAt: now,
			updatedAt: now,
		});

		// Attribute the invite (if any) at creation time, then reward immediately in
		// the rare case the account is already on a paid plan.
		await attributeReferralOnSignup(ctx, newUserId, args.referralCode);
		await maybeRewardReferral(ctx, newUserId, plan);

		return newUserId;
	},
});

export const getCurrentUser = query({
	args: {},
	handler: async (ctx) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			return null;
		}

		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();
		if (!user?.email) return user;

		const granted = await whitelistPlanForEmail(ctx, user.email);
		if (!granted || granted === user.plan) return user;
		return { ...user, plan: granted };
	},
});

export const getDefaultModel = query({
	args: {},
	handler: async (ctx) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			return null;
		}

		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();

		if (!user) {
			return null;
		}

		const settings = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.collect();

		return settings[0]?.defaultModel ?? null;
	},
});

// The Web Search toggle. Persisted per user (not per chat, not per tab) so the
// state a person picks follows them into the next chat, survives closing the
// tab, and shows up the same on their phone. Absent = off.
export const getWebSearchEnabled = query({
	args: {},
	handler: async (ctx): Promise<boolean | null> => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			return null;
		}

		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();

		if (!user) {
			return null;
		}

		const settings = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.collect();

		return settings[0]?.webSearchEnabled ?? false;
	},
});

export const setWebSearchEnabled = mutation({
	args: { enabled: v.boolean() },
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error("Not authenticated");
		}

		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();

		if (!user) {
			throw new Error("User not found");
		}

		const settings = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.collect();

		const [existing, ...duplicates] = settings;
		if (existing) {
			if (
				existing.webSearchEnabled !== args.enabled ||
				existing.webSearchMode !== undefined
			) {
				await ctx.db.patch(existing._id, {
					webSearchEnabled: args.enabled,
					// Drop the pre-rename field on the way past.
					webSearchMode: undefined,
				});
			}
		} else {
			// userSettings requires a defaultModel, and this row may not exist yet if
			// the user has never changed models. Seed it with the plan default.
			await ctx.db.insert("userSettings", {
				ownerId: user._id,
				defaultModel: FREE_DEFAULT_MODEL_ID,
				webSearchEnabled: args.enabled,
			});
		}

		await Promise.all(duplicates.map((setting) => ctx.db.delete(setting._id)));

		return args.enabled;
	},
});

// One-shot cleanup for rows written before webSearchMode was renamed to
// webSearchEnabled. Carries the old value over, then removes the field. Safe to
// run repeatedly; once it reports 0 the deprecated field can leave the schema.
export const clearLegacyWebSearchMode = internalMutation({
	args: {},
	handler: async (ctx): Promise<{ migrated: number }> => {
		const rows = await ctx.db.query("userSettings").collect();
		let migrated = 0;
		for (const row of rows) {
			if (row.webSearchMode === undefined) continue;
			await ctx.db.patch(row._id, {
				webSearchEnabled: row.webSearchEnabled ?? row.webSearchMode === "always",
				webSearchMode: undefined,
			});
			migrated += 1;
		}
		return { migrated };
	},
});

export const setDefaultModel = mutation({
	args: { modelId: v.string() },
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error("Not authenticated");
		}

		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();

		if (!user) {
			throw new Error("User not found");
		}

		const settings = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.collect();

		const [existing, ...duplicates] = settings;
		if (existing) {
			if (existing.defaultModel !== args.modelId) {
				await ctx.db.patch(existing._id, { defaultModel: args.modelId });
			}
		} else {
			await ctx.db.insert("userSettings", {
				ownerId: user._id,
				defaultModel: args.modelId,
			});
		}

		await Promise.all(duplicates.map((setting) => ctx.db.delete(setting._id)));

		return args.modelId;
	},
});

const personalizationValidator = v.object({
	name: v.string(),
	about: v.string(),
	instructions: v.string(),
	style: v.union(
		v.literal("default"),
		v.literal("concise"),
		v.literal("explanatory"),
		v.literal("learning"),
		v.literal("formal"),
	),
});

/** Settings → Personalization, shared by web, mobile and desktop. Null when unset or signed out. */
export const getPersonalization = query({
	args: {},
	handler: async (ctx) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) return null;
		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();
		if (!user) return null;
		const settings = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.first();
		return settings?.personalization ?? null;
	},
});

const PERSONALIZATION_MAX = { name: 80, about: 2000, instructions: 2000 };

export const setPersonalization = mutation({
	args: { personalization: personalizationValidator },
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) throw new Error("Not authenticated");
		const user = await ctx.db
			.query("users")
			.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
			.unique();
		if (!user) throw new Error("User not found");
		const { name, about, instructions, style } = args.personalization;
		const personalization = {
			name: name.slice(0, PERSONALIZATION_MAX.name),
			about: about.slice(0, PERSONALIZATION_MAX.about),
			instructions: instructions.slice(0, PERSONALIZATION_MAX.instructions),
			style,
			updatedAt: Date.now(),
		};
		const existing = await ctx.db
			.query("userSettings")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.first();
		if (existing) {
			await ctx.db.patch(existing._id, { personalization });
		} else {
			await ctx.db.insert("userSettings", {
				ownerId: user._id,
				defaultModel: FREE_DEFAULT_MODEL_ID,
				personalization,
			});
		}
		return personalization;
	},
});
