import { runWebSearch } from "../../chat/lib/web-search/pipeline";
import { callerFrom, readBody, textField } from "../../research/lib/caller";
import { jsonError } from "../lib/gateway-stream";

// Web search for the Kode agent's `web_search` tool, in every desktop version.
// Same search and the same monthly allowance as chat; returns text + sources.

export const maxDuration = 60;

export async function POST(request: Request) {
	const caller = await callerFrom("desktop");
	if (!caller)
		return jsonError(401, "unauthorized", "Sign in to search the web.");
	const query = textField((await readBody(request))?.query, 400);
	if (!query) return jsonError(400, "bad_request", "Missing search query.");

	const result = await runWebSearch({
		query,
		caller,
		trigger: "manual",
		operationId: crypto.randomUUID(),
	});
	if (!result) return Response.json({ results: "", sources: [] });
	if (result.limited) return jsonError(429, "search_limit", result.message);
	return Response.json({
		results: result.contextText,
		sources: result.sources,
	});
}
