import {
	callerFrom,
	denialResponse,
	readBody,
	startResearch,
	surfaceOf,
	textField,
} from "../lib/caller";

/** Start a deep research report. Convex runs it and puts it in the chat; the
 *  apps follow it with `webResearchRuns.forChat`. */
export async function POST(request: Request) {
	const body = await readBody(request);
	const query = textField(body?.query, 2_000);
	const caller = await callerFrom(
		surfaceOf(request),
		textField(body?.chatId, 64) || null,
	);
	if (!caller) {
		return denialResponse({
			ok: false,
			reason: "unauthenticated",
			message: "Sign in to use Deep research.",
		});
	}
	const reply = await startResearch(caller, {
		query,
		operationId: textField(body?.operationId, 120) || crypto.randomUUID(),
	});
	return reply.ok
		? Response.json({ runId: reply.runId })
		: denialResponse(reply);
}
