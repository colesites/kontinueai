import { isKaiModel } from "@repo/ai/lib/kai";
import { AVAILABLE_MODELS } from "@repo/ai/lib/models";
import { getModelAccessClass } from "@repo/core/model-pricing";
import { canAccessModel } from "@repo/core/plan-access";

type Plan = Parameters<typeof canAccessModel>[0];
type GatewayModel = Parameters<typeof getModelAccessClass>[0] & {
	id: string;
	type?: string;
	tags?: string[];
};

/** Kontinue's chat models that the gateway has now, and which the plan includes. */
export function chatModels(plan: Plan, gateway: GatewayModel[]) {
	const known = new Map(gateway.map((model) => [model.id, model]));
	return AVAILABLE_MODELS.flatMap(
		({ id, name, provider, description, modality }) => {
			if (modality === "realtime") return [];
			if (isKaiModel(id)) {
				return [
					{
						id,
						name,
						provider,
						description,
						included: true,
						reasoning: true,
						vision: true,
						tools: true,
					},
				];
			}
			const model = known.get(id);
			// One the chat endpoint would refuse, or that makes pictures or video.
			if (!model || (model.type && model.type !== "language")) return [];
			const tags = Array.isArray(model.tags) ? model.tags : [];
			return [
				{
					id,
					name,
					provider,
					description,
					included: canAccessModel(plan, id, getModelAccessClass(model)),
					reasoning: tags.includes("reasoning"),
					vision: tags.includes("vision"),
					tools: tags.includes("tool-use"),
				},
			];
		},
	);
}
