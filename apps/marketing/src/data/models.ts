import { KODE_MODELS, minimumKodePlan } from "@repo/ai/lib/kode";
import { AVAILABLE_MODELS, type ModelOption } from "@repo/ai/models";
import type { ProductPlanId } from "@/data/product";

/**
 * The /models page reads the same catalogue as the app's model picker, so a
 * model added or removed there shows up here on the next deploy.
 */
export type ModelKind = "chat" | "image" | "voice";

export interface CatalogueModel {
	id: string;
	name: string;
	description: string;
	kind: ModelKind;
	/** A faster edition of the same model is also in the picker. */
	hasFast: boolean;
}

export interface CatalogueProvider {
	id: ModelOption["provider"];
	name: string;
	logo: string;
	models: CatalogueModel[];
}

const PROVIDERS: Array<Omit<CatalogueProvider, "models">> = [
	{ id: "kontinue", name: "Kontinue AI", logo: "/kontinueai-icon.png" },
	{ id: "openai", name: "OpenAI", logo: "/openai.svg" },
	{ id: "anthropic", name: "Anthropic", logo: "/claude-ai-icon.svg" },
	{ id: "google", name: "Google", logo: "/gemini.svg" },
	{ id: "xai", name: "xAI", logo: "/grok-light.svg" },
	{ id: "deepseek", name: "DeepSeek", logo: "/logos/deepseek.svg" },
	{ id: "alibaba", name: "Qwen", logo: "/qwen_light.svg" },
	{ id: "mistral", name: "Mistral", logo: "/mistral-ai_logo.svg" },
	{ id: "moonshotai", name: "Moonshot AI", logo: "/logos/moonshotai.svg" },
	{ id: "zai", name: "Z.ai", logo: "/logos/zai.svg" },
	{ id: "minimax", name: "MiniMax", logo: "/logos/minimax.svg" },
	{ id: "perplexity", name: "Perplexity", logo: "/perplexity.svg" },
];

const FAST = / Fast$/;

function kindOf(model: ModelOption): ModelKind {
	if (model.modality === "realtime") return "voice";
	return /image|banana/i.test(`${model.id} ${model.name}`) ? "image" : "chat";
}

const names = new Set(AVAILABLE_MODELS.map((model) => model.name));

export const modelProviders: CatalogueProvider[] = PROVIDERS.map(
	(provider) => ({
		...provider,
		models: AVAILABLE_MODELS.filter(
			(model) =>
				model.provider === provider.id &&
				// "X Fast" is folded into X rather than listed twice.
				!(FAST.test(model.name) && names.has(model.name.replace(FAST, ""))),
		).map((model) => ({
			id: model.id,
			name: model.name,
			description: model.description,
			kind: kindOf(model),
			hasFast: names.has(`${model.name} Fast`),
		})),
	}),
).filter((provider) => provider.models.length > 0);

export const modelCount = modelProviders.reduce(
	(total, provider) => total + provider.models.length,
	0,
);

const PLAN_ORDER: ProductPlanId[] = ["free", "starter", "plus", "pro", "max"];

/** Coding models Kontinue includes in the desktop app, by the first plan with them. */
export const codingModelsByPlan = PLAN_ORDER.map((plan) => ({
	plan,
	models: KODE_MODELS.filter((model) => minimumKodePlan(model) === plan).map(
		(model) => model.name,
	),
})).filter((group) => group.models.length > 0);
