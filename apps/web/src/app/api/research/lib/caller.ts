import { api as convexApi } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import type { PlanTier } from "@repo/core/plan-tier";
import {
	type SearchCapability,
	type WebCapability,
	type WebDenial,
	webDenialMessage,
} from "@repo/core/web-research";
import { fetchAction, fetchMutation } from "convex/nextjs";
import { getVerifiedBilling } from "../../chat/lib/plan-limits";
import { getAuthContext } from "../../chat/lib/route-input";

// The one way from our web server to web research (Convex webResearch.ts). The
// chat routes, the desktop app and the phone app all come through here. Convex
// holds the Exa key, the limits and the ledger; this side proves who is asking
// and what they pay for.

export type Surface = "web" | "desktop" | "mobile";
type Billing = { tier: PlanTier; email?: string };

export type WebCaller = {
	convexToken: string;
	surface: Surface;
	chatId?: string;
	/** Looked up once, and only when something is about to be spent. */
	billing: () => Promise<Billing>;
};

export function surfaceOf(request: Request): Surface {
	if (request.headers.get("x-kontinue-surface") === "desktop") return "desktop";
	const agent = request.headers.get("user-agent") ?? "";
	return /okhttp|CFNetwork|Expo|ReactNative/i.test(agent) ? "mobile" : "web";
}

export function makeCaller(options: {
	userId: string;
	hasPlan?: (args: { plan: string }) => boolean;
	convexToken: string;
	surface: Surface;
	chatId?: string | null;
}): WebCaller {
	let billing: Promise<Billing> | undefined;
	return {
		convexToken: options.convexToken,
		surface: options.surface,
		...(options.chatId ? { chatId: options.chatId } : {}),
		billing: () => {
			billing ??= getVerifiedBilling(options.userId, options.hasPlan);
			return billing;
		},
	};
}

/** The signed-in person behind a research request, or null. */
export async function callerFrom(
	surface: Surface,
	chatId?: string | null,
): Promise<WebCaller | null> {
	const { userId, hasPlan, getToken } = await getAuthContext();
	if (!userId) return null;
	const convexToken = await getToken?.({ template: "convex" });
	if (!convexToken) return null;
	return makeCaller({ userId, hasPlan, convexToken, surface, chatId });
}

type Denied = { ok: false; reason: WebDenial; message: string };
export type WebResult = {
	title: string;
	url: string;
	text: string;
	publishedDate?: string;
};
export type WebReply =
	| {
			ok: true;
			capability: WebCapability;
			cached: boolean;
			results: WebResult[];
	  }
	| Denied;

const unavailable = (reason: WebDenial, capability: WebCapability): Denied => ({
	ok: false,
	reason,
	message: webDenialMessage(reason, capability),
});

/** What Convex needs with every call, or null when the server isn't set up. */
async function credentials(
	caller: WebCaller,
	operationId: string,
	automatic: boolean,
) {
	const secret = process.env.KODE_SERVER_SECRET;
	if (!secret) return null;
	const { tier, email } = await caller.billing();
	return {
		secret,
		billedTier: tier,
		...(email ? { email } : {}),
		surface: caller.surface,
		automatic,
		operationId: operationId.slice(0, 200),
	};
}

async function guarded<T>(
	capability: WebCapability,
	run: () => Promise<T | null>,
): Promise<T | Denied> {
	try {
		return (await run()) ?? unavailable("not_configured", capability);
	} catch (error) {
		console.error("[web-research] call failed", capability, error);
		return unavailable("provider_error", capability);
	}
}

export function searchWeb(
	caller: WebCaller,
	args: {
		query: string;
		capability: SearchCapability;
		operationId: string;
		automatic?: boolean;
	},
): Promise<WebReply> {
	return guarded<WebReply>(args.capability, async () => {
		const auth = await credentials(
			caller,
			args.operationId,
			args.automatic ?? false,
		);
		if (!auth) return null;
		return await fetchAction(
			convexApi.webResearch.search,
			{
				...auth,
				chatId: caller.chatId,
				query: args.query,
				capability: args.capability,
			},
			{ token: caller.convexToken },
		);
	});
}

export function readPages(
	caller: WebCaller,
	args: { urls: string[]; operationId: string },
): Promise<WebReply> {
	return guarded<WebReply>("contents", async () => {
		const auth = await credentials(caller, args.operationId, false);
		if (!auth) return null;
		return await fetchAction(
			convexApi.webResearch.readPages,
			{ ...auth, chatId: caller.chatId, urls: args.urls },
			{ token: caller.convexToken },
		);
	});
}

export function startResearch(
	caller: WebCaller,
	args: { query: string; operationId: string },
): Promise<{ ok: true; runId: string } | Denied> {
	return guarded<{ ok: true; runId: string } | Denied>("agent", async () => {
		const auth = await credentials(caller, args.operationId, false);
		if (!auth) return null;
		return await fetchMutation(
			convexApi.webResearchRuns.start,
			{
				...auth,
				...(caller.chatId ? { chatId: caller.chatId as Id<"chats"> } : {}),
				query: args.query,
			},
			{ token: caller.convexToken },
		);
	});
}

/** The HTTP status for a refusal. */
export function denialStatus(reason: WebDenial): number {
	switch (reason) {
		case "unauthenticated":
			return 401;
		case "not_in_plan":
		case "disabled":
			return 403;
		case "bad_request":
			return 400;
		case "in_progress":
		case "too_many_runs":
			return 409;
		case "limit":
		case "credits":
		case "rate_limited":
			return 429;
		default:
			return 503;
	}
}

export function denialResponse(denied: Denied): Response {
	return Response.json(
		{ error: { code: denied.reason, message: denied.message } },
		{ status: denialStatus(denied.reason) },
	);
}

/** The JSON body as a plain object, or null. */
export async function readBody(
	request: Request,
): Promise<Record<string, unknown> | null> {
	try {
		const body: unknown = await request.json();
		return body && typeof body === "object" && !Array.isArray(body)
			? (body as Record<string, unknown>)
			: null;
	} catch {
		return null;
	}
}

export const textField = (value: unknown, max: number): string =>
	typeof value === "string" ? value.trim().slice(0, max) : "";
