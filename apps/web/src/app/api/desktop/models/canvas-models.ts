import {
	ASPECT_RATIOS,
	type CanvasModel,
	type CanvasPlanTier,
	IMAGE_MODELS,
	isDurationSupported,
	isRatioSupported,
	K_VIDEO_MODEL_ID,
	kVideoDurationsForTier,
	VIDEO_DURATIONS,
	VIDEO_MODELS,
} from "@repo/ai/lib/canvas-models";

function durations(model: CanvasModel, plan: CanvasPlanTier): number[] {
	if (model.capability !== "video") return [];
	if (model.id === K_VIDEO_MODEL_ID) {
		const allowed = kVideoDurationsForTier(plan);
		// Shown on every plan; making one is what needs Pro.
		return allowed.length ? allowed : kVideoDurationsForTier("pro");
	}
	return VIDEO_DURATIONS.filter((seconds) =>
		isDurationSupported(model.id, seconds),
	);
}

/** Models for Canvas. /api/canvas/* checks the plan and credits itself. */
export function canvasModels(plan: CanvasPlanTier) {
	return [...IMAGE_MODELS, ...VIDEO_MODELS].map((model) => ({
		id: model.id,
		name: model.name,
		provider: model.provider,
		description: model.description,
		kind: model.capability,
		ratios: ASPECT_RATIOS.map((ratio) => ratio.value).filter((ratio) =>
			isRatioSupported(model.provider, ratio),
		),
		durations: durations(model, plan),
	}));
}
