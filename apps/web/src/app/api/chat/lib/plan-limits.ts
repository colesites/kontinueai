import { clerkClient } from "@clerk/nextjs/server";
import { api as convexApi } from "@repo/convex/convex/_generated/api";
import type { ModelAccessClass } from "@repo/core/model-pricing";
import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import {
	type BillingUserLike,
	MAX_PLAN_ID,
	PLUS_PLAN_ID,
	type PlanTier,
	persistedPlanForTier,
	planTierFromPersisted,
	PRO_PLAN_ID,
	resolvePlanTierFromBillingSignals,
	STARTER_PLAN_ID,
} from "@repo/core/plan-tier";
import { fetchMutation } from "convex/nextjs";

type HasPlan = (args: { plan: string }) => boolean;

/** The plan Clerk vouches for, and the email address it verified. */
export async function getVerifiedBilling(
	clerkUserId: string,
	hasPlan?: HasPlan,
): Promise<{ tier: PlanTier; email?: string }> {
	const client = await clerkClient();
	const user = await client.users.getUser(clerkUserId);
	const primary = user.primaryEmailAddress;
	return {
		tier: resolvePlanTierFromBillingSignals({
			hasStarterPlan: hasPlan?.({ plan: STARTER_PLAN_ID }) ?? false,
			hasPlusPlan: hasPlan?.({ plan: PLUS_PLAN_ID }) ?? false,
			hasProPlan: hasPlan?.({ plan: PRO_PLAN_ID }) ?? false,
			hasMaxPlan: hasPlan?.({ plan: MAX_PLAN_ID }) ?? false,
			billingUser: user as unknown as BillingUserLike,
		}),
		...(primary?.verification?.status === "verified"
			? { email: primary.emailAddress }
			: {}),
	};
}

/**
 * The plan that applies to this person: what Clerk vouches for, or a whitelist
 * grant. It is saved in Convex on the way, which is how the limits Convex
 * checks itself stay right even for apps that never ask for a sync.
 */
export async function getUserPlanTier(
	clerkUserId: string,
	hasPlan?: HasPlan,
	convexToken?: string,
): Promise<PlanTier> {
	const { tier, email } = await getVerifiedBilling(clerkUserId, hasPlan);
	const secret = process.env.KODE_SERVER_SECRET;
	if (!convexToken || !secret) return tier;
	try {
		const { plan } = await fetchMutation(
			convexApi.users.syncBilling,
			{ secret, plan: persistedPlanForTier(tier), ...(email ? { email } : {}) },
			{ token: convexToken },
		);
		return planTierFromPersisted(plan);
	} catch (error) {
		console.error("[billing] could not save the plan", error);
		return tier;
	}
}

export function getTokenLimitsByTier(options: {
	planTier: PlanTier;
	modelClass: "kai" | ModelAccessClass;
}): { maxInputTokens: number; maxOutputTokens: number; tierLabel: string } {
	const { planTier, modelClass } = options;
	const plan = PLAN_DEFINITIONS[planTier];
	return {
		maxInputTokens: plan.contextTokens[modelClass],
		maxOutputTokens: plan.maxOutputTokens[modelClass],
		tierLabel: `${plan.name} users on ${modelClass === "kai" ? "K-AI" : `${modelClass} models`}`,
	};
}
