// Web search for models that can't call tools: search first, then put what was
// found in the prompt.
//
// Exa answers when it is set up (Convex webResearch.ts does its own counting).
// If it isn't, or it is down, the older chain takes over: cache, monthly quota,
// Tavily then Serper. Both count against the same monthly searches. Any failure
// returns null and the model answers on its own.

import { api as convexApi } from "@repo/convex/convex/_generated/api";
import {
	type ResearchKind,
	type SearchCapability,
	searchCapabilityFor,
	type WebDenial,
	webDenialMessage,
} from "@repo/core/web-research";
import { fetchMutation, fetchQuery } from "convex/nextjs";
import { searchWeb, type WebCaller } from "../../../research/lib/caller";
import type { WebSearchTrigger } from "./policy";
import { isAnyProviderConfigured, searchWithFallback } from "./providers";
import type { WebSearchOutcome, WebSearchSource } from "./types";

const PER_SOURCE_CHARS = 1200;
const MAX_CONTEXT_CHARS = 6000;
const CACHE_TTL_MS = 24 * 60 * 60 * 1000; // 24h

// Stable, length-bounded cache key from a normalized query (djb2).
function queryKeyFor(query: string): string {
	const normalized = query.toLowerCase().replace(/\s+/g, " ").trim();
	let hash = 5381;
	for (let i = 0; i < normalized.length; i++) {
		hash = (hash * 33) ^ normalized.charCodeAt(i);
	}
	return `q_${(hash >>> 0).toString(16)}`;
}

// Build the structured context block + citation list from a provider response.
//
// The budget is shared EVENLY across results rather than first-come-first-served.
// The old loop filled each source to PER_SOURCE_CHARS until the cap ran out,
// which always starved the last source — and the last source is regularly the
// one carrying the answer. (Real case: "chelsea next epl match" put the only
// result containing the actual next fixture in position 5, where it was dropped
// entirely, leaving the model four sources that could not answer the question.)
export function buildContext(
	answer: string | null | undefined,
	results: Array<{ title: string; url: string; content: string }>,
): { contextText: string; sources: WebSearchSource[] } {
	const sources: WebSearchSource[] = [];
	const lines: string[] = [];

	// A provider's own synthesized answer is a hint, not the answer. Tavily's is
	// frequently wrong on "next X" questions — it reads the first row of a
	// fixture/schedule table without checking it is still in the future — and a
	// smaller model will repeat it verbatim if we present it as settled fact.
	if (answer?.trim()) {
		lines.push(
			`Unverified provider summary (often wrong about dates and "next"/"latest" questions — check it against the numbered sources below and against the current date, and trust the sources when they disagree): ${answer.trim()}`,
			"",
		);
	}

	const headroom = MAX_CONTEXT_CHARS - lines.join("\n").length;
	// Reserve the title + URL lines for each result before splitting the rest of
	// the budget between them.
	const overhead = results.reduce(
		(sum, r) => sum + r.title.length + r.url.length + 16,
		0,
	);
	const perSource =
		results.length > 0
			? Math.max(
					200,
					Math.min(
						PER_SOURCE_CHARS,
						Math.floor((headroom - overhead) / results.length),
					),
				)
			: 0;

	results.forEach((r, i) => {
		const idx = i + 1;
		const snippet = r.content.slice(0, perSource).trim();
		lines.push(`[${idx}] ${r.title}\nURL: ${r.url}\n${snippet}`, "");
		sources.push({
			title: r.title,
			url: r.url,
			snippet: snippet.slice(0, 300),
		});
	});
	return { contextText: lines.join("\n").trim(), sources };
}

export interface RunWebSearchArgs {
	query: string;
	caller: WebCaller;
	// Whether the user asked for this search (toggle on) or we decided the query
	// needed live data. Both are charged the same.
	trigger?: WebSearchTrigger;
	// Defaults to what suits the trigger.
	capability?: SearchCapability;
	// The message being answered: sending it again isn't counted twice.
	operationId: string;
}

export type RunWebSearchResult =
	| (WebSearchOutcome & { limited?: false; kind: ResearchKind })
	| { limited: true; reason: WebDenial; message: string }
	| null; // no providers / no results / error

export async function runWebSearch(
	args: RunWebSearchArgs,
): Promise<RunWebSearchResult> {
	const query = args.query.trim();
	if (!query) return null;
	const trigger = args.trigger ?? "manual";
	const reply = await searchWeb(args.caller, {
		query,
		capability: args.capability ?? searchCapabilityFor(trigger === "manual"),
		operationId: args.operationId,
		automatic: trigger === "auto",
	});
	if (reply.ok) {
		const { contextText, sources } = buildContext(
			null,
			reply.results.map(({ title, url, text, publishedDate }) => ({
				title,
				url,
				content: publishedDate ? `Published ${publishedDate}. ${text}` : text,
			})),
		);
		if (!contextText) return null;
		return {
			contextText,
			sources,
			provider: "exa",
			cached: reply.cached,
			kind: reply.capability === "deep" ? "deep" : "search",
		};
	}
	// Nothing was counted for these, so another provider may try.
	if (reply.reason === "not_configured" || reply.reason === "provider_error") {
		return await searchWithoutExa(query, args.caller.convexToken, trigger);
	}
	return { limited: true, reason: reply.reason, message: reply.message };
}

async function searchWithoutExa(
	trimmed: string,
	convexToken: string,
	trigger: WebSearchTrigger,
): Promise<RunWebSearchResult> {
	if (!isAnyProviderConfigured()) return null;

	const queryKey = queryKeyFor(trimmed);

	// 1) Cache hit — free, no quota consumed.
	try {
		const cached = await fetchQuery(
			convexApi.webSearch.getCached,
			{ queryKey },
			{ token: convexToken },
		);
		if (cached) {
			return {
				contextText: cached.contextText,
				sources: cached.sources,
				provider: cached.provider,
				cached: true,
				kind: "search",
			};
		}
	} catch (error) {
		console.error("[web-search] cache read failed", error);
	}

	// 2) Monthly quota. Consumed only on a real provider hit — a cache hit above
	// is free — and consumed the same whether the search was asked for or
	// auto-triggered, so an auto search can never slip past the counter.
	try {
		const quota = await fetchMutation(
			convexApi.webSearch.consumeSearchQuota,
			{ source: trigger },
			{ token: convexToken },
		);
		if (!quota.allowed) {
			const reason: WebDenial =
				quota.reason === "credits_exhausted"
					? "credits"
					: quota.reason === "unauthenticated"
						? "unauthenticated"
						: "limit";
			return {
				limited: true,
				reason,
				message: webDenialMessage(reason, "auto"),
			};
		}
	} catch (error) {
		console.error("[web-search] quota check failed", error);
		return null;
	}

	// 3) Provider search with fallback.
	const response = await searchWithFallback(trimmed);
	if (!response) return null;

	// 4) Process + build context.
	const { contextText, sources } = buildContext(
		response.answer,
		response.results,
	);
	if (!contextText) return null;

	// 5) Cache store (best-effort).
	const secret = process.env.KODE_SERVER_SECRET;
	try {
		if (secret)
			await fetchMutation(
				convexApi.webSearch.store,
				{
					secret,
					queryKey,
					query: trimmed,
					contextText,
					sources,
					provider: response.provider,
					ttlMs: CACHE_TTL_MS,
				},
				{ token: convexToken },
			);
	} catch (error) {
		console.error("[web-search] cache store failed", error);
	}

	return {
		contextText,
		sources,
		provider: response.provider,
		cached: false,
		kind: "search",
	};
}
