// Web research (Exa): what it can do, what each use costs us, and how much each
// plan includes. Every client and the backend read this one file. An admin can
// override the limits and the policy at runtime (Convex `webResearchConfig`),
// so these are the defaults, not the last word.
//
// Prices: https://exa.ai/pricing. Text for the first 10 results is included in
// the price of a search.

import { PLAN_DEFINITIONS } from "./plan-config";
import { PLAN_TIERS, type PlanTier } from "./plan-tier";

export const WEB_CAPABILITIES = [
	"lite",
	"auto",
	"deep",
	"agent",
	"contents",
] as const;
export type WebCapability = (typeof WEB_CAPABILITIES)[number];
export type SearchCapability = "lite" | "auto" | "deep";
export type WebLimits = Record<WebCapability, number>;

export type WebCapabilityInfo = {
	label: string;
	description: string;
	/** Plural noun for one unit of use. */
	unit: string;
	endpoint: string;
	/** Exa's list price for one unit, in micro-dollars. */
	priceMicros: number;
	/** AI usage credits one unit takes. */
	credits: number;
	/** Also counts as one of the plan's web searches (PLAN_DEFINITIONS). */
	countsAsWebSearch: boolean;
};

export const WEB_CAPABILITY_INFO: Record<WebCapability, WebCapabilityInfo> = {
	lite: {
		label: "Quick search",
		description: "Fast lookups, used when a question needs something recent",
		unit: "searches",
		endpoint: "/search",
		priceMicros: 4_000,
		credits: 4,
		countsAsWebSearch: true,
	},
	auto: {
		label: "Web search",
		description: "Better ranked results, used when you turn Web Search on",
		unit: "searches",
		endpoint: "/search",
		priceMicros: 7_000,
		credits: 4,
		countsAsWebSearch: true,
	},
	deep: {
		label: "Deep search",
		description: "Several searches at once for questions with many parts",
		unit: "searches",
		endpoint: "/search",
		priceMicros: 12_000,
		credits: 10,
		countsAsWebSearch: false,
	},
	agent: {
		label: "Deep research",
		description: "A researched report with its sources, in a few minutes",
		unit: "reports",
		endpoint: "/agent/runs",
		// A fixed price at "medium" effort, whatever the run ends up doing.
		priceMicros: 100_000,
		credits: 60,
		countsAsWebSearch: false,
	},
	contents: {
		label: "Page reading",
		description: "Reads the full text of a page",
		unit: "pages",
		endpoint: "/contents",
		priceMicros: 1_000,
		credits: 1,
		countsAsWebSearch: false,
	},
};

/** Monthly allowance per plan. Quick and web searches share the plan's
 *  `webSearches`, so together they never go over it. */
export const DEFAULT_WEB_LIMITS: Record<PlanTier, WebLimits> = {
	free: { lite: 30, auto: 0, deep: 0, agent: 0, contents: 10 },
	starter: { lite: 100, auto: 50, deep: 5, agent: 1, contents: 50 },
	plus: { lite: 300, auto: 200, deep: 25, agent: 5, contents: 200 },
	pro: { lite: 1_000, auto: 700, deep: 100, agent: 20, contents: 750 },
	max: { lite: 3_000, auto: 2_000, deep: 300, agent: 60, contents: 2_500 },
};

export type WebPolicy = {
	/** Requests one person may start in a minute. */
	perMinute: number;
	/** Research reports one person may have running at once. */
	maxActiveRuns: number;
	/** How long an identical public search is reused, in minutes. 0 is off. */
	cacheMinutes: number;
};

export const DEFAULT_WEB_POLICY: WebPolicy = {
	perMinute: 12,
	maxActiveRuns: 2,
	cacheMinutes: 60,
};

export const WEB_RESULTS: Record<SearchCapability, number> = {
	lite: 5,
	auto: 6,
	deep: 10,
};
export const MAX_PAGES_PER_READ = 5;
export const MAX_QUERY_CHARS = 2_000;

export type WebConfig = {
	limits: Record<PlanTier, WebLimits>;
	disabled: WebCapability[];
	policy: WebPolicy;
};

export type WebConfigOverrides = {
	limits?: Record<string, Record<string, number>>;
	disabled?: string[];
	policy?: Partial<WebPolicy>;
};

export function isWebCapability(value: string): value is WebCapability {
	return (WEB_CAPABILITIES as readonly string[]).includes(value);
}

const wholeNumber = (value: unknown, fallback: number) =>
	typeof value === "number" && Number.isFinite(value) && value >= 0
		? Math.floor(value)
		: fallback;

/** The defaults with an admin's changes on top. Bad values are ignored. */
export function resolveWebConfig(
	overrides?: WebConfigOverrides | null,
): WebConfig {
	const limits = {} as Record<PlanTier, WebLimits>;
	for (const tier of PLAN_TIERS) {
		limits[tier] = { ...DEFAULT_WEB_LIMITS[tier] };
		for (const capability of WEB_CAPABILITIES) {
			limits[tier][capability] = wholeNumber(
				overrides?.limits?.[tier]?.[capability],
				DEFAULT_WEB_LIMITS[tier][capability],
			);
		}
	}
	return {
		limits,
		disabled: (overrides?.disabled ?? []).filter(isWebCapability),
		policy: {
			perMinute: Math.max(
				1,
				wholeNumber(overrides?.policy?.perMinute, DEFAULT_WEB_POLICY.perMinute),
			),
			maxActiveRuns: Math.max(
				1,
				wholeNumber(
					overrides?.policy?.maxActiveRuns,
					DEFAULT_WEB_POLICY.maxActiveRuns,
				),
			),
			cacheMinutes: wholeNumber(
				overrides?.policy?.cacheMinutes,
				DEFAULT_WEB_POLICY.cacheMinutes,
			),
		},
	};
}

/** What Exa would bill for one person who uses up everything in a month. */
export function worstCaseCostMicros(tier: PlanTier, config: WebConfig): number {
	const limit = (capability: WebCapability) =>
		config.disabled.includes(capability) ? 0 : config.limits[tier][capability];
	const price = (capability: WebCapability) =>
		WEB_CAPABILITY_INFO[capability].priceMicros;
	const pool = PLAN_DEFINITIONS[tier].webSearches;
	const auto = Math.min(pool, limit("auto"));
	const lite = Math.min(pool - auto, limit("lite"));
	return (
		auto * price("auto") +
		lite * price("lite") +
		limit("deep") * price("deep") +
		limit("agent") * price("agent") +
		limit("contents") * price("contents")
	);
}

/** Why a request was turned down. */
export type WebDenial =
	| "unauthenticated"
	| "disabled"
	| "not_in_plan"
	| "limit"
	| "credits"
	| "rate_limited"
	| "too_many_runs"
	| "in_progress"
	| "bad_request"
	| "not_configured"
	| "provider_error";

export function webDenialMessage(
	reason: WebDenial,
	capability: WebCapability,
): string {
	const { label } = WEB_CAPABILITY_INFO[capability];
	switch (reason) {
		case "unauthenticated":
			return "Sign in to search the web.";
		case "disabled":
			return `${label} is turned off right now.`;
		case "not_in_plan":
			return `${label} isn't in your plan. Upgrade to use it.`;
		case "limit":
			return `You've used this month's ${label.toLowerCase()} allowance. It resets on the 1st, or you can upgrade.`;
		case "credits":
			return "You've used this month's AI usage credits. They reset on the 1st, or you can upgrade.";
		case "rate_limited":
			return "That's a lot of searches in a minute. Wait a moment and try again.";
		case "too_many_runs":
			return "You already have research running. Wait for it to finish, or stop it.";
		case "in_progress":
			return "This is already running.";
		case "bad_request":
			return "That search couldn't be read. Try rewording it.";
		default:
			return `${label} isn't available right now. Nothing was counted. Try again in a moment.`;
	}
}

/** Denials an upgrade would fix. */
export function upgradeHelps(reason: WebDenial): boolean {
	return reason === "limit" || reason === "credits" || reason === "not_in_plan";
}

/** Which search a chat turn should start with. An automatic search is a quick
 *  lookup; one the person asked for gets the better ranking. */
export function searchCapabilityFor(asked: boolean): SearchCapability {
	return asked ? "auto" : "lite";
}

/** How an answer was made: from the model alone (nothing), from a search, from
 *  a deep search, or as a research report. */
export type ResearchKind = "search" | "deep" | "research";

export const RESEARCH_KIND_LABEL: Record<ResearchKind, string> = {
	search: "Searched the web",
	deep: "Deep search",
	research: "Deep research",
};

export type WebSource = { title: string; url: string; snippet?: string };

export function sourceHost(url: string): string {
	try {
		return new URL(url).hostname.replace(/^www\./, "");
	} catch {
		return url;
	}
}
