import type { SearchCapability } from "@repo/core/web-research";
import { buildWebSearchResultsContext } from "../../chat/lib/prompt";
import { detectSearchIntent } from "../../chat/lib/web-search/intent";
import { runWebSearch } from "../../chat/lib/web-search/pipeline";
import {
	callerFrom,
	denialResponse,
	readBody,
	surfaceOf,
	textField,
} from "../lib/caller";

export const maxDuration = 60;

// Search the web for a chat whose model can't do it itself (the desktop app).
//   mode "auto":   only if the question needs something current
//   mode "forced": the person turned Web Search on
//   mode "deep":   several searches at once
export async function POST(request: Request) {
	const body = await readBody(request);
	const query = textField(body?.query, 2_000);
	if (!query) {
		return denialResponse({
			ok: false,
			reason: "bad_request",
			message: "Missing search query.",
		});
	}
	const mode =
		body?.mode === "forced" || body?.mode === "deep" ? body.mode : "auto";
	if (mode === "auto" && !detectSearchIntent(query).shouldSearch) {
		return Response.json({ searched: false });
	}
	const caller = await callerFrom(
		surfaceOf(request),
		textField(body?.chatId, 64) || null,
	);
	if (!caller) {
		return denialResponse({
			ok: false,
			reason: "unauthenticated",
			message: "Sign in to search the web.",
		});
	}
	const capability: SearchCapability | undefined =
		mode === "deep" ? "deep" : undefined;
	const outcome = await runWebSearch({
		query,
		caller,
		trigger: mode === "auto" ? "auto" : "manual",
		capability,
		operationId: textField(body?.operationId, 120) || crypto.randomUUID(),
	});
	if (!outcome) return Response.json({ searched: false });
	if (outcome.limited) return denialResponse({ ok: false, ...outcome });
	return Response.json({
		searched: true,
		kind: outcome.kind,
		results: outcome.contextText,
		// The same, framed for a system prompt like the web chat does it.
		context: buildWebSearchResultsContext(outcome.contextText),
		sources: outcome.sources,
	});
}
