import { describe, expect, test } from "bun:test";
import { isKaiModel } from "@repo/ai/lib/kai";
import { AVAILABLE_MODELS } from "@repo/ai/lib/models";
import { chatModels } from "../app/api/desktop/models/chat-models";

// Any model that isn't Kontinue's own.
const id =
	AVAILABLE_MODELS.find(
		(model) => !isKaiModel(model.id) && model.modality !== "realtime",
	)?.id ?? "";
const costly = { input: "0.00005", output: "0.0002" };

describe("models for the desktop app", () => {
	test("only what the gateway has now is offered", () => {
		const list = chatModels("free", []);
		expect(list.length).toBeGreaterThan(0);
		expect(list.every(({ id }) => isKaiModel(id))).toBe(true);
	});

	test("a costly model is shown but not included in the free plan", () => {
		const gateway = [
			{ id, type: "language", pricing: costly, tags: ["vision"] },
		];
		const find = (plan: "free" | "max") =>
			chatModels(plan, gateway).find((model) => model.id === id);
		expect(find("free")).toMatchObject({
			included: false,
			vision: true,
			tools: false,
		});
		expect(find("max")?.included).toBe(true);
	});

	test("models that make pictures are left out", () => {
		const list = chatModels("max", [{ id, type: "image" }]);
		expect(list.some((model) => model.id === id)).toBe(false);
	});
});
