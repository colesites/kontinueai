import {
	MAX_PAGES_PER_READ,
	type WebCapability,
	type WebSource,
} from "@repo/core/web-research";
import { type ToolSet, tool } from "ai";
import { z } from "zod";
import { readPages, searchWeb, type WebCaller, type WebReply } from "./caller";

// Web research as tools, for any chat model that can call tools. K-AI and the
// desktop's Home chat can't, so the server searches for them before they answer
// (web-search/pipeline.ts).

/** How often one answer may use each tool, whatever the model asks for. */
const PER_ANSWER = { web_search: 3, deep_search: 1, read_page: 3 } as const;
type ToolName = keyof typeof PER_ANSWER;

export type ResearchToolOutput = {
	results: (WebSource & { text: string; publishedDate?: string })[];
	error?: string;
};

function toOutput(reply: WebReply): ResearchToolOutput {
	if (!reply.ok) return { results: [], error: reply.message };
	return {
		results: reply.results.map((result) => ({
			...result,
			snippet: result.text.replace(/\s+/g, " ").slice(0, 240),
		})),
		...(reply.results.length ? {} : { error: "Nothing was found." }),
	};
}

export function makeResearchTools(options: {
	caller: WebCaller;
	/** The message being answered: a resend of it isn't counted twice. */
	turnId: string;
	/** What this person has left. */
	available: ReadonlySet<WebCapability>;
}): ToolSet {
	const { caller, turnId, available } = options;
	const uses: Record<ToolName, number> = {
		web_search: 0,
		deep_search: 0,
		read_page: 0,
	};
	const once = async (
		name: ToolName,
		run: () => Promise<WebReply>,
	): Promise<ResearchToolOutput> => {
		if (uses[name] >= PER_ANSWER[name]) {
			return {
				results: [],
				error: `${name} was already used ${PER_ANSWER[name]} time(s) for this answer. Answer with what you have.`,
			};
		}
		uses[name] += 1;
		return toOutput(await run());
	};

	const tools: ToolSet = {};
	if (available.has("auto") || available.has("lite")) {
		tools.web_search = tool({
			description:
				"Search the web for current information. Returns pages with the passages that match. Write a specific query.",
			inputSchema: z.object({
				query: z.string().min(1).max(400).describe("What to search for"),
			}),
			execute: ({ query }) =>
				once("web_search", () =>
					searchWeb(caller, {
						query,
						capability: "auto",
						operationId: `${turnId}:search`,
					}),
				),
		});
	}
	if (available.has("deep")) {
		tools.deep_search = tool({
			description:
				"A slower search that runs several searches at once. Only for a question with several parts, or to compare many things. Otherwise use web_search.",
			inputSchema: z.object({
				query: z
					.string()
					.min(1)
					.max(1_000)
					.describe("The whole question, with everything it must cover"),
			}),
			execute: ({ query }) =>
				once("deep_search", () =>
					searchWeb(caller, {
						query,
						capability: "deep",
						operationId: `${turnId}:deep`,
					}),
				),
		});
	}
	if (available.has("contents")) {
		tools.read_page = tool({
			description:
				"Read the full text of web pages: a link the user gave, or a search result whose passages aren't enough.",
			inputSchema: z.object({
				urls: z
					.array(z.string().url())
					.min(1)
					.max(MAX_PAGES_PER_READ)
					.describe("Full page addresses"),
			}),
			execute: ({ urls }) =>
				once("read_page", () =>
					readPages(caller, { urls, operationId: `${turnId}:read` }),
				),
		});
	}
	return tools;
}
