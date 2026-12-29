// Fails when a model we offer is no longer on the AI Gateway: `bun run check:models`.
import { IMAGE_MODELS, VIDEO_MODELS } from "../packages/ai/src/lib/canvas-models";
import { isKaiModel } from "../packages/ai/src/lib/kai";
import { AVAILABLE_MODELS } from "../packages/ai/src/lib/models";

const response = await fetch("https://ai-gateway.vercel.sh/v1/models");
if (!response.ok) throw new Error(`The gateway answered ${response.status}`);
const { data } = (await response.json()) as { data: Array<{ id: string }> };
const live = new Set(data.map((model) => model.id));

const offered = [...AVAILABLE_MODELS, ...IMAGE_MODELS, ...VIDEO_MODELS].map((model) => model.id);
const gone = offered.filter((id) => !live.has(id) && !isKaiModel(id) && !id.startsWith("kontinue/"));
if (gone.length) {
	console.error(`Not on the gateway any more:\n${gone.join("\n")}`);
	process.exit(1);
}
console.log(`All ${offered.length} models are live.`);
