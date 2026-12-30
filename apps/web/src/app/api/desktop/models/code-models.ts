import {
	canUseKodeModel,
	getDefaultKodeModel,
	KODE_MODELS,
	type KodePlan,
	minimumKodePlan,
} from "@repo/ai/lib/kode";
import { kodeUsageMultiplier } from "@repo/ai/lib/kode-usage";

/** Models for Workspaces' own agent. /api/kode/chat checks the plan itself. */
export function codeModels(plan: KodePlan) {
	const base = getDefaultKodeModel();
	return KODE_MODELS.map((model) => ({
		id: model.id,
		name: model.name,
		provider: model.provider,
		description: model.description,
		included: canUseKodeModel(model.id, plan),
		needs: minimumKodePlan(model),
		efforts: model.reasoning.efforts,
		canDisable: model.reasoning.canDisable,
		contextWindow: model.contextWindow,
		fast: Boolean(model.fast),
		isDefault: Boolean(model.isDefault),
		tier: model.tier,
		uses: model.id === base.id ? null : kodeUsageMultiplier(model, base),
	}));
}
