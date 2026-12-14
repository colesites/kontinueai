import type { PlanTier } from "./plan-tier";

export type ModelAccessClass = "kai" | "basic" | "pro" | "frontier";

export type PlanDefinition = {
	name: string;
	priceMonthlyCents: number;
	priceAnnualCents: number;
	priceAnnualMonthlyCents: number;
	monthlyRequests: Record<ModelAccessClass, number>;
	contextTokens: Record<ModelAccessClass, number>;
	maxOutputTokens: Record<ModelAccessClass, number>;
	aiUsageCredits: number;
	chatImports: number | null;
	importFairUseSoftLimit: number | null;
	chatUploadsPerDay: number;
	maxChatUploadBytes: number;
	storedFilesBytes: number;
	memoryBytes: number;
	webSearches: number;
	webSearchAllModels: boolean;
	imageGenerations: number;
	videoGenerationSeconds: number;
	liveVoiceMinutes: number;
	canvas: boolean;
	// Reference images per Canvas generation. The model's own cap still applies
	// (see `maxReferenceImages` in canvas-models).
	canvasReferenceImages: number;
	// Assistant: morning briefs and approve-to-run suggestions from connected
	// apps. Paid plans only.
	assistant: boolean;
	// Shortest gap between the Assistant's daytime checks, in hours (checks run
	// 7am to 9pm local). null: briefs only, no checks through the day.
	assistantCheckEveryHours: number | null;
};

// Check intervals the Assistant offers (hours). Plans set the shortest allowed.
export const ASSISTANT_CHECK_HOURS = [1, 2, 4, 8] as const;

const MB = 1024 * 1024;
const GB = 1024 * MB;

export const PLAN_DEFINITIONS: Record<PlanTier, PlanDefinition> = {
	free: {
		name: "Free",
		priceMonthlyCents: 0,
		priceAnnualCents: 0,
		priceAnnualMonthlyCents: 0,
		monthlyRequests: { kai: 1_000, basic: 0, pro: 0, frontier: 0 },
		contextTokens: { kai: 32_000, basic: 0, pro: 0, frontier: 0 },
		maxOutputTokens: { kai: 4_000, basic: 0, pro: 0, frontier: 0 },
		aiUsageCredits: 250,
		chatImports: 10,
		importFairUseSoftLimit: null,
		chatUploadsPerDay: 10,
		maxChatUploadBytes: 5 * MB,
		storedFilesBytes: 250 * MB,
		memoryBytes: Math.round(0.5 * MB),
		webSearches: 30,
		webSearchAllModels: false,
		imageGenerations: 0,
		videoGenerationSeconds: 0,
		liveVoiceMinutes: 0,
		canvas: false,
		canvasReferenceImages: 0,
		assistant: false,
		assistantCheckEveryHours: null,
	},
	starter: {
		name: "Starter",
		priceMonthlyCents: 599,
		priceAnnualCents: 6_000,
		priceAnnualMonthlyCents: 500,
		monthlyRequests: { kai: 2_000, basic: 100, pro: 0, frontier: 0 },
		contextTokens: { kai: 64_000, basic: 8_000, pro: 0, frontier: 0 },
		maxOutputTokens: { kai: 6_000, basic: 1_000, pro: 0, frontier: 0 },
		aiUsageCredits: 1_000,
		chatImports: 50,
		importFairUseSoftLimit: null,
		chatUploadsPerDay: 20,
		maxChatUploadBytes: 5 * MB,
		storedFilesBytes: 500 * MB,
		memoryBytes: 5 * MB,
		webSearches: 100,
		webSearchAllModels: false,
		imageGenerations: 10,
		videoGenerationSeconds: 0,
		liveVoiceMinutes: 0,
		canvas: false,
		canvasReferenceImages: 0,
		assistant: true,
		assistantCheckEveryHours: null,
	},
	plus: {
		name: "Plus",
		priceMonthlyCents: 1_999,
		priceAnnualCents: 20_388,
		priceAnnualMonthlyCents: 1_699,
		monthlyRequests: { kai: 3_000, basic: 800, pro: 100, frontier: 0 },
		contextTokens: { kai: 128_000, basic: 16_000, pro: 8_000, frontier: 0 },
		maxOutputTokens: { kai: 8_000, basic: 2_000, pro: 2_000, frontier: 0 },
		aiUsageCredits: 4_000,
		chatImports: 1_000,
		importFairUseSoftLimit: null,
		chatUploadsPerDay: 50,
		maxChatUploadBytes: 20 * MB,
		storedFilesBytes: 2 * GB,
		memoryBytes: 100 * MB,
		webSearches: 300,
		webSearchAllModels: true,
		imageGenerations: 50,
		videoGenerationSeconds: 0,
		liveVoiceMinutes: 0,
		canvas: false,
		canvasReferenceImages: 0,
		assistant: true,
		assistantCheckEveryHours: 4,
	},
	pro: {
		name: "Pro",
		priceMonthlyCents: 5_999,
		priceAnnualCents: 68_388,
		priceAnnualMonthlyCents: 5_699,
		monthlyRequests: { kai: 5_000, basic: 2_000, pro: 300, frontier: 25 },
		contextTokens: { kai: 256_000, basic: 32_000, pro: 16_000, frontier: 8_000 },
		maxOutputTokens: { kai: 12_000, basic: 4_000, pro: 4_000, frontier: 4_000 },
		aiUsageCredits: 20_000,
		chatImports: null,
		importFairUseSoftLimit: 5_000,
		chatUploadsPerDay: 100,
		maxChatUploadBytes: 50 * MB,
		storedFilesBytes: 10 * GB,
		memoryBytes: 500 * MB,
		webSearches: 1_000,
		webSearchAllModels: true,
		imageGenerations: 200,
		videoGenerationSeconds: 60,
		liveVoiceMinutes: 30,
		canvas: true,
		canvasReferenceImages: 4,
		assistant: true,
		assistantCheckEveryHours: 2,
	},
	max: {
		name: "Max",
		priceMonthlyCents: 14_999,
		priceAnnualCents: 176_388,
		priceAnnualMonthlyCents: 14_699,
		monthlyRequests: { kai: 10_000, basic: 4_000, pro: 700, frontier: 100 },
		contextTokens: {
			kai: 512_000,
			basic: 128_000,
			pro: 64_000,
			frontier: 32_000,
		},
		maxOutputTokens: { kai: 16_000, basic: 8_000, pro: 8_000, frontier: 8_000 },
		aiUsageCredits: 45_000,
		chatImports: null,
		importFairUseSoftLimit: 20_000,
		chatUploadsPerDay: 200,
		maxChatUploadBytes: 100 * MB,
		storedFilesBytes: 100 * GB,
		memoryBytes: 2 * GB,
		webSearches: 3_000,
		webSearchAllModels: true,
		imageGenerations: 500,
		videoGenerationSeconds: 180,
		liveVoiceMinutes: 120,
		canvas: true,
		canvasReferenceImages: 8,
		assistant: true,
		assistantCheckEveryHours: 1,
	},
};

export type PlanAudience = "personal" | "professional";

export type PlanCardPresentation = {
	audience: PlanAudience;
	bestFor: string;
	description: string;
	cta: string;
	highlighted?: boolean;
};

export const PLAN_CARD_PRESENTATION: Record<PlanTier, PlanCardPresentation> = {
	free: {
		audience: "personal",
		bestFor: "Best for trying Kontinue AI",
		description: "Explore K-AI and import your first conversations.",
		cta: "Start free",
	},
	starter: {
		audience: "personal",
		bestFor: "Best for casual AI users",
		description: "Affordable access to basic models for everyday questions.",
		cta: "Get Starter",
	},
	plus: {
		audience: "personal",
		bestFor: "Best for regular AI users",
		description: "Use multiple models daily with more requests and imports.",
		cta: "Get Plus",
		highlighted: true,
	},
	pro: {
		audience: "professional",
		bestFor: "Best for developers and creators",
		description:
			"Advanced models, Kode, Canvas and Live for serious workflows.",
		cta: "Get Pro",
	},
	max: {
		audience: "professional",
		bestFor: "Best for AI power users",
		description:
			"Maximum limits, premium models and the complete professional toolset.",
		cta: "Get Max",
	},
};

function count(value: number): string {
	return value.toLocaleString("en-US");
}

export function getPlanCardHighlights(tier: PlanTier): string[] {
	const plan = PLAN_DEFINITIONS[tier];
	switch (tier) {
		case "free":
			return [
				`${count(plan.monthlyRequests.kai)} K-AI requests per month`,
				`${count(plan.chatImports ?? 0)} conversation imports per month`,
				`${count(plan.webSearches)} K-AI web searches per month`,
				"Kode desktop with Kode 1.0",
			];
		case "starter":
			return [
				`${count(plan.monthlyRequests.kai)} K-AI requests per month`,
				`${count(plan.monthlyRequests.basic)} Basic-model requests per month`,
				`${count(plan.aiUsageCredits)} AI usage credits`,
				"Assistant with a daily morning brief",
				"Kode desktop with light models",
			];
		case "plus":
			return [
				`${count(plan.monthlyRequests.kai)} K-AI requests per month`,
				`${count(plan.monthlyRequests.basic)} Basic + ${count(plan.monthlyRequests.pro)} Pro-model requests`,
				`${count(plan.aiUsageCredits)} AI usage credits`,
				`Assistant: morning brief + checks every ${plan.assistantCheckEveryHours} hours`,
				"Kode desktop with more usage",
			];
		case "pro":
			return [
				`${count(plan.monthlyRequests.kai)} K-AI requests per month`,
				"Basic, Pro and Frontier models",
				`${count(plan.aiUsageCredits)} AI usage credits`,
				`Assistant: morning brief + checks every ${plan.assistantCheckEveryHours} hours`,
				"Kode desktop with every model, plus Live and Canvas",
			];
		case "max":
			return [
				`${count(plan.monthlyRequests.kai)} K-AI requests per month`,
				"Our highest model and context limits",
				`${count(plan.aiUsageCredits)} AI usage credits`,
				"Assistant: morning brief + hourly checks",
				`Kode with every model incl. Fable, plus ${plan.liveVoiceMinutes} min of Live`,
			];
	}
}

export function getPlanDefinition(tier: PlanTier): PlanDefinition {
	return PLAN_DEFINITIONS[tier];
}

// Cheapest plan above `tier` that gives more of something, for Upgrade links.
export function nextPlanWithMore(
	tier: PlanTier,
	pick: (plan: PlanDefinition) => number,
): PlanTier | undefined {
	const order: PlanTier[] = ["free", "starter", "plus", "pro", "max"];
	const current = pick(PLAN_DEFINITIONS[tier]);
	return order
		.slice(order.indexOf(tier) + 1)
		.find((t) => pick(PLAN_DEFINITIONS[t]) > current);
}
