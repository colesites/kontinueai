// Forwards browser Sentry events (envelopes) to Sentry, so ad blockers that
// block *.sentry.io don't drop error reports. Only this project's DSN passes.

import type { RouteHandlerContext } from "swift-rust";
import { SENTRY_DSN } from "@/lib/sentry";

const dsn = new URL(SENTRY_DSN);
const projectId = dsn.pathname.replace(/^\//, "");

export async function POST({ body }: RouteHandlerContext) {
	const envelope =
		typeof body === "string" ? body : body == null ? "" : JSON.stringify(body);
	const header = envelope.slice(0, envelope.indexOf("\n"));
	let target: URL;
	try {
		target = new URL((JSON.parse(header) as { dsn?: string }).dsn ?? "");
	} catch {
		return new Response("Invalid envelope", { status: 400 });
	}
	if (
		target.hostname !== dsn.hostname ||
		target.pathname.replace(/^\//, "") !== projectId
	) {
		return new Response("Unknown DSN", { status: 400 });
	}
	const upstream = await fetch(
		`https://${dsn.hostname}/api/${projectId}/envelope/`,
		{
			method: "POST",
			headers: { "Content-Type": "application/x-sentry-envelope" },
			body: envelope,
		},
	);
	return new Response(null, { status: upstream.status });
}
