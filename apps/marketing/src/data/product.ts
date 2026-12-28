import {
	getPlanCardHighlights,
	PLAN_CARD_PRESENTATION,
	PLAN_DEFINITIONS,
	type PlanAudience,
} from "@repo/core/plan-config";
import {
	getImportUploadLimitBytes,
	PLAN_TIERS,
	type PlanTier,
} from "@repo/core/plan-tier";
import {
	assistantSummary,
	kodeDesktopSummary,
} from "@repo/core/pricing-comparison";

export type ProductPlanId = PlanTier;

export interface ProductPlan {
	id: ProductPlanId;
	name: string;
	monthlyPriceUsd: number;
	annualPriceUsd: number;
	annualMonthlyPriceUsd: number;
	audience: PlanAudience;
	bestFor: string;
	description: string;
	cta: string;
	highlighted?: boolean;
	limits: {
		kaiRequests: number | null;
		basicModelRequests: number;
		proModelRequests: number;
		frontierModelRequests: number;
		aiUsageCredits: number;
		automaticImports: number | null;
		importFairUseCap: number | null;
		importUploadBytes: number;
		realtimeVoiceMinutes: number;
		webSearches: number;
		webSearchAvailability: "K-AI only" | "All available models";
		kImageGenerations: number;
		kVideoSeconds: number;
		chatFileUploadsPerDay: number;
		maxChatFileBytes: number;
		storedFileBytes: number;
		memoryBytes: number;
		kodeDesktop: string;
		assistant: string | false;
		canvas: boolean;
	};
	features: string[];
}

export interface ImportSource {
	id:
		| "chatgpt"
		| "claude"
		| "gemini"
		| "grok"
		| "perplexity"
		| "deepseek"
		| "kontinue";
	name: string;
	status: "Available";
	methods: Array<"Shared conversation link" | "Data export file">;
	preserves: string[];
	limitations: string;
	guidePath?: string;
	logo?: string;
}

export const product = {
	company: {
		name: "Kontinue AI",
		website: "https://kontinueai.com",
		appUrl: "https://chat.kontinueai.com",
		productCategory: "Agentic development environment and AI workspace",
		// founder: {
		// 	name: "Aderibigbe Adedamola",
		// 	role: "Founder",
		// 	bio: null,
		// },
		market: "Global",
		foundedDate: null,
		headquarters: null,
		email: {
			general: "hello@kontinueai.com",
			support: "support@kontinueai.com",
			press: "support@kontinueai.com",
			privacy: "privacy@kontinueai.com",
			legal: "legal@kontinueai.com",
		},
		socialLinks: [
			{ name: "X", href: "https://x.com/kontinueai", icon: "/x.svg" },
			{
				name: "LinkedIn",
				href: "https://www.linkedin.com/company/kontinue-ai/",
				icon: "/linkedin.svg",
			},
			{
				name: "Instagram",
				href: "https://www.instagram.com/kontinueai/",
				icon: "/instagram-icon.svg",
			},
			{
				name: "TikTok",
				href: "https://www.tiktok.com/@kontinue_ai",
				icon: "/tiktok-icon-light.svg",
			},
		],
		/** Other official profiles, for search engines to tell this Kontinue AI apart. */
		profiles: [
			"https://www.producthunt.com/products/kontinue-ai",
			"https://github.com/colesites/kontinueai",
		],
	},
	positioning: {
		short:
			"Kontinue AI is an agentic development environment (ADE) and workspace for continuing AI work across models and platforms.",
		long: "Kontinue AI is an agentic development environment (ADE) and workspace for continuing AI work across models and platforms. On desktop it runs coding agents such as Claude Code, Codex and Cursor side by side with the plans you already pay for, and picks up their sessions when one hits a limit. On the web it brings in shared conversations from ChatGPT, Claude, Gemini and others so you can continue with another model.",
	},
	nativeModel: {
		name: "K-AI 1.0",
		version: "1.0",
		releaseDate: "1 June 2026",
		description:
			"Kontinue AI’s proprietary intelligence and orchestration layer, available as the native option inside the platform.",
		transparency:
			"We built K-AI 1.0 as an orchestration layer that works with underlying open-source models and Kontinue product capabilities such as memory, retrieval, projects, tasks, connectors, and specialised agents. We do not present it as a foundation model trained from scratch.",
		supportedTasks: [
			"Everyday questions",
			"Writing and rewriting",
			"Brainstorming",
			"Summarisation",
			"Research assistance",
			"Reasoning",
			"Coding assistance",
		],
		supportedLanguages:
			"More than 140 languages through the primary Gemini 2.5 runtime",
		primaryLanguageModel: "Gemini 2.5 Flash Lite",
		fallbackLanguageModel: "Qwen 3.7 Flash",
		primaryModelCard: "https://ai.google.dev/gemini-api/docs/models/gemini",
		publishedBenchmarks: [
			{ name: "MMLU Pro", score: "86.4%" },
			{ name: "MATH 500", score: "91.8%" },
			{ name: "LiveCodeBench", score: "82.5%" },
			{ name: "GPQA Diamond", score: "68.2%" },
		],
		knownLimitations: [
			"Responses can be incomplete or incorrect and should be checked for important decisions.",
			"Availability and underlying routing can change as the product evolves.",
			"Published base-model results measure the base model, not the complete K-AI experience with Kontinue tools, memory, retrieval, and routing.",
		],
		dataAndPrivacy:
			"We handle conversations under our Privacy Policy. We do not use personal conversations or imported chat data to train AI models.",
	},
} as const;

function productPlan(id: ProductPlanId): ProductPlan {
	const definition = PLAN_DEFINITIONS[id];
	const copy = PLAN_CARD_PRESENTATION[id];
	return {
		id,
		name: definition.name,
		monthlyPriceUsd: definition.priceMonthlyCents / 100,
		annualPriceUsd: definition.priceAnnualCents / 100,
		annualMonthlyPriceUsd: definition.priceAnnualMonthlyCents / 100,
		...copy,
		features: getPlanCardHighlights(id),
		limits: {
			kaiRequests: definition.monthlyRequests.kai,
			basicModelRequests: definition.monthlyRequests.basic,
			proModelRequests: definition.monthlyRequests.pro,
			frontierModelRequests: definition.monthlyRequests.frontier,
			aiUsageCredits: definition.aiUsageCredits,
			automaticImports: definition.chatImports,
			importFairUseCap: definition.importFairUseSoftLimit,
			importUploadBytes: getImportUploadLimitBytes(id),
			realtimeVoiceMinutes: definition.liveVoiceMinutes,
			webSearches: definition.webSearches,
			webSearchAvailability: definition.webSearchAllModels
				? "All available models"
				: "K-AI only",
			kImageGenerations: definition.imageGenerations,
			kVideoSeconds: definition.videoGenerationSeconds,
			chatFileUploadsPerDay: definition.chatUploadsPerDay,
			maxChatFileBytes: definition.maxChatUploadBytes,
			storedFileBytes: definition.storedFilesBytes,
			memoryBytes: definition.memoryBytes,
			kodeDesktop: kodeDesktopSummary(id),
			assistant: assistantSummary(id),
			canvas: definition.canvas,
		},
	};
}

export const plans: ProductPlan[] = PLAN_TIERS.map(productPlan);

export const importSources: ImportSource[] = [
	{
		id: "chatgpt",
		name: "ChatGPT",
		status: "Available",
		methods: ["Shared conversation link", "Data export file"],
		preserves: ["Message text", "Speaker order", "Conversation sequence"],
		limitations:
			"Data-export imports use conversations.json. Content types beyond supported message text may not transfer completely.",
		guidePath: "/import-chatgpt-conversations",
		logo: "/openai.svg",
	},
	{
		id: "claude",
		name: "Claude",
		status: "Available",
		methods: ["Shared conversation link"],
		preserves: [
			"Extracted message text",
			"Speaker order",
			"Conversation sequence",
		],
		limitations:
			"The shared page must be publicly reachable. Provider page changes or access controls can prevent extraction.",
		guidePath: "/import-claude-conversations",
		logo: "/claude-ai-icon.svg",
	},
	{
		id: "gemini",
		name: "Gemini",
		status: "Available",
		methods: ["Shared conversation link"],
		preserves: [
			"Extracted message text",
			"Speaker order",
			"Conversation sequence",
		],
		limitations:
			"The shared page must be publicly reachable. Some rich content may not transfer with the text conversation.",
		guidePath: "/import-gemini-conversations",
		logo: "/gemini.svg",
	},
	{
		id: "grok",
		name: "Grok",
		status: "Available",
		methods: ["Shared conversation link"],
		preserves: [
			"Extracted message text",
			"Speaker order",
			"Conversation sequence",
		],
		limitations:
			"The shared page must be publicly reachable. Images and tool output may not transfer.",
		logo: "/grok-light.svg",
	},
	{
		id: "perplexity",
		name: "Perplexity",
		status: "Available",
		methods: ["Shared conversation link"],
		preserves: [
			"Extracted questions",
			"Extracted answers",
			"Conversation sequence",
		],
		limitations:
			"The shared page must be publicly reachable. Source presentation and rich content can vary by page.",
		logo: "/perplexity.svg",
	},
	{
		id: "deepseek",
		name: "DeepSeek",
		status: "Available",
		methods: ["Shared conversation link"],
		preserves: [
			"Extracted message text",
			"Speaker order",
			"Conversation sequence",
		],
		limitations:
			"The shared page must be publicly reachable. Images and tool output may not transfer.",
		logo: "/logos/deepseek.svg",
	},
	{
		id: "kontinue",
		name: "Kontinue AI",
		status: "Available",
		methods: ["Data export file"],
		preserves: ["Message text", "Speaker order", "Conversation sequence"],
		limitations: "Use a JSON export previously created in Kontinue AI.",
		logo: "/kontinueai-icon.png",
	},
];

/** Shared links that also import, without a guide or a tested list of limits. */
export const moreImportSources = [
	"Microsoft Copilot",
	"Qwen",
	"Kimi",
	"Meta AI",
	"T3 Chat",
	"Manus",
] as const;

export const blogCategories = [
	"Product",
	"Engineering",
	"AI Models",
	"Tutorials",
	"Research",
	"Company",
] as const;

export const appLinks = {
	signUp: `${product.company.appUrl}/sign-up`,
	signIn: `${product.company.appUrl}/sign-in`,
	import: product.company.appUrl,
	pricing: `${product.company.appUrl}/pricing`,
	feedback: `${product.company.appUrl}/feedback`,
} as const;

export function getImportSource(id: ImportSource["id"]): ImportSource {
	const source = importSources.find((item) => item.id === id);
	if (!source) {
		throw new Error(`Import source configuration is missing: ${id}`);
	}
	return source;
}

export function formatUsd(value: number): string {
	return value === 0 ? "$0" : `$${value.toFixed(value % 1 === 0 ? 0 : 2)}`;
}

export function formatFileSize(bytes: number): string {
	if (bytes >= 1024 * 1024 * 1024) {
		return `${bytes / (1024 * 1024 * 1024)} GB`;
	}
	return `${bytes / (1024 * 1024)} MB`;
}
