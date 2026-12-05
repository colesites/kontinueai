import type { RouteHandlerContext } from "swift-rust";
import { writeClient } from "@/sanity/lib/writeClient";

// Increments a post's view counter. Deduped per browser via a short-lived
// cookie so a refresh doesn't inflate the count. No-ops without a write token.
export async function POST({ request, body: payload }: RouteHandlerContext) {
	if (!process.env.SANITY_API_WRITE_TOKEN) {
		return Response.json({ ok: false, reason: "no-write-token" });
	}

	const body = (payload && typeof payload === "object" ? payload : null) as {
		slug?: string;
	} | null;
	const slug = body?.slug;
	if (!slug || typeof slug !== "string") {
		return Response.json(
			{ ok: false, reason: "missing-slug" },
			{
				status: 400,
			},
		);
	}

	const cookieName = `kv_${slug}`.slice(0, 60);
	if (readCookie(request, cookieName)) {
		return Response.json({ ok: true, deduped: true });
	}

	try {
		await writeClient
			.patch({
				query: '*[_type == "post" && slug.current == $slug]',
				params: { slug },
			})
			.setIfMissing({ views: 0 })
			.inc({ views: 1 })
			.commit();
	} catch {
		return Response.json(
			{ ok: false, reason: "write-failed" },
			{
				status: 500,
			},
		);
	}

	// Dedupe cookie: 6 hours, this browser only.
	return Response.json(
		{ ok: true },
		{
			headers: {
				"Set-Cookie": `${cookieName}=1; Max-Age=${60 * 60 * 6}; Path=/; HttpOnly; SameSite=Lax`,
			},
		},
	);
}

function readCookie(request: Request, name: string): string | undefined {
	for (const part of (request.headers.get("cookie") ?? "").split(";")) {
		const at = part.indexOf("=");
		if (at > 0 && part.slice(0, at).trim() === name) {
			return part.slice(at + 1).trim();
		}
	}
	return undefined;
}
