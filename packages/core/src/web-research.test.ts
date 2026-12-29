import { describe, expect, test } from "bun:test";
import { AI_USAGE_CREDIT_COSTS } from "./ai-usage-credits";
import { PLAN_DEFINITIONS } from "./plan-config";
import { PLAN_TIERS } from "./plan-tier";
import {
	DEFAULT_WEB_LIMITS,
	resolveWebConfig,
	WEB_CAPABILITIES,
	WEB_CAPABILITY_INFO,
	worstCaseCostMicros,
} from "./web-research";

describe("web research allowances", () => {
	const config = resolveWebConfig();

	test("someone who uses everything costs at most a fifth of the lowest price they can pay", () => {
		for (const tier of PLAN_TIERS) {
			const cost = worstCaseCostMicros(tier, config);
			if (tier === "free") {
				expect(cost).toBeLessThanOrEqual(150_000);
				continue;
			}
			const price = PLAN_DEFINITIONS[tier].priceAnnualMonthlyCents * 10_000;
			expect(cost / price).toBeLessThanOrEqual(0.21);
		}
	});

	test("the whole allowance fits in the plan's credits", () => {
		for (const tier of PLAN_TIERS) {
			const limits = DEFAULT_WEB_LIMITS[tier];
			const credits =
				PLAN_DEFINITIONS[tier].webSearches * AI_USAGE_CREDIT_COSTS.webSearch +
				(["deep", "agent", "contents"] as const).reduce(
					(sum, name) => sum + limits[name] * WEB_CAPABILITY_INFO[name].credits,
					0,
				);
			expect(credits).toBeLessThanOrEqual(PLAN_DEFINITIONS[tier].aiUsageCredits);
		}
	});

	test("a higher plan never gets less", () => {
		for (const capability of WEB_CAPABILITIES) {
			const across = PLAN_TIERS.map((t) => DEFAULT_WEB_LIMITS[t][capability]);
			expect(across).toEqual([...across].sort((a, b) => a - b));
		}
	});

	test("an admin's numbers win, and nonsense is ignored", () => {
		const changed = resolveWebConfig({
			limits: { plus: { agent: 9, deep: -4 }, nope: { lite: 1 } },
			disabled: ["agent", "made-up"],
			policy: { perMinute: 0, cacheMinutes: 0 },
		});
		expect(changed.limits.plus.agent).toBe(9);
		expect(changed.limits.plus.deep).toBe(DEFAULT_WEB_LIMITS.plus.deep);
		expect(changed.disabled).toEqual(["agent"]);
		expect(changed.policy).toMatchObject({ perMinute: 1, cacheMinutes: 0 });
	});
});
