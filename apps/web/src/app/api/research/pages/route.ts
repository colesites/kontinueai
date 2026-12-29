import {
	callerFrom,
	denialResponse,
	readBody,
	readPages,
	surfaceOf,
	textField,
} from "../lib/caller";

export const maxDuration = 60;

/** Read pages that a plain download can't (they are built in the browser). */
export async function POST(request: Request) {
	const body = await readBody(request);
	const urls = Array.isArray(body?.urls)
		? body.urls.filter((url): url is string => typeof url === "string")
		: [];
	const caller = await callerFrom(surfaceOf(request));
	if (!caller) {
		return denialResponse({
			ok: false,
			reason: "unauthenticated",
			message: "Sign in to read pages.",
		});
	}
	const reply = await readPages(caller, {
		urls,
		operationId: textField(body?.operationId, 120) || crypto.randomUUID(),
	});
	return reply.ok
		? Response.json({ pages: reply.results })
		: denialResponse(reply);
}
