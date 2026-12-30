import { describe, expect, test } from "bun:test";
import { collectResearch, savedResearchPart } from "./chat-search-results";

const A = { title: "A", url: "https://a.test", text: "long text", snippet: "sn" };
const done = (type: string, output: unknown) => ({ type, state: "output-available", output });

describe("collectResearch", () => {
	test("an answer from the model alone has none", () => {
		expect(collectResearch([{ type: "text" }, { type: "tool-github" }])).toBeNull();
	});

	test("says what is being looked up, then lists each source once", () => {
		const input = { query: "tauri 3 release" };
		expect(collectResearch([{ type: "tool-web_search", state: "input-available", input } as never])).toEqual({
			kind: "search",
			sources: [],
			activity: "Searching the web for “tauri 3 release”",
		});
		expect(collectResearch([done("tool-web_search", { results: [A] }), done("tool-deep_search", { results: [A, { url: "javascript:alert(1)" }] })])).toEqual({
			kind: "deep",
			sources: [{ title: "A", url: "https://a.test", snippet: "sn" }],
		});
	});

	test("shows an error only when nothing was found", () => {
		const failed = done("tool-web_search", { results: [], error: "Used up." });
		expect(collectResearch([failed])?.error).toBe("Used up.");
		expect(collectResearch([done("tool-web_search", { results: [A] }), failed])?.error).toBeUndefined();
	});

	test("a saved message reads the same", () => {
		const part = savedResearchPart({ research: "research", sources: [{ title: "A", url: "https://a.test" }] });
		expect(collectResearch(part ? [part] : [])).toEqual({ kind: "research", sources: [{ title: "A", url: "https://a.test" }] });
		expect(savedResearchPart({ sources: [] })).toBeNull();
	});
});
