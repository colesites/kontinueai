import { FREE_DEFAULT_MODEL_ID } from "@repo/ai/lib/models";
import { getAiGatewayModelsCached } from "../../chat/lib/model-utils";
import { getUserPlanTier } from "../../chat/lib/plan-limits";
import { getAuthContext } from "../../chat/lib/route-input";
import { jsonError } from "../../kode/lib/gateway-stream";
import { canvasModels } from "./canvas-models";
import { chatModels } from "./chat-models";
import { codeModels } from "./code-models";

// The chat models the native desktop app offers, so none are built into it.
// `included` is only for showing; /api/desktop/chat checks the plan itself.

export async function GET() {
	const { userId, hasPlan, getToken } = await getAuthContext();
	if (!userId)
		return jsonError(401, "unauthorized", "Sign in to see the models.");

	const convexToken = (await getToken?.({ template: "convex" })) ?? undefined;
	const [plan, gateway] = await Promise.all([
		getUserPlanTier(userId, hasPlan, convexToken),
		getAiGatewayModelsCached().catch(() => null),
	]);
	if (!gateway)
		return jsonError(
			502,
			"models_unavailable",
			"The model list couldn't be loaded. Try again.",
		);

	return Response.json(
		{
			plan,
			defaultModel: FREE_DEFAULT_MODEL_ID,
			models: chatModels(plan, gateway),
			coding: codeModels(plan),
			canvas: canvasModels(plan),
		},
		{ headers: { "Cache-Control": "private, no-store" } },
	);
}
