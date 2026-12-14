import { auth as clerkAuth } from "@clerk/nextjs/server";
import { auth as mcpAuth } from "@modelcontextprotocol/sdk/client/auth.js";
import { api as convexApi } from "@repo/convex/convex/_generated/api";
import { fetchAction } from "convex/nextjs";
import { NextResponse } from "next/server";
import {
	appOrigin,
	mcpRedirectUrl,
	oauthFetch,
	StoredOAuthProvider,
} from "../lib/provider";
import { connectMcp } from "../lib/session";

export const maxDuration = 60;

function back(
	req: Request,
	app: string,
	status: "connected" | "error",
	message?: string,
) {
	const url = new URL("/settings/connectors", appOrigin(req));
	url.searchParams.set("app", app);
	url.searchParams.set("status", status);
	if (message) url.searchParams.set("message", message.slice(0, 160));
	return NextResponse.redirect(url);
}

// The app's sign-in page sends the user back here with ?code&state.
export async function GET(req: Request) {
	const origin = appOrigin(req);
	const { userId, getToken } = await clerkAuth();
	if (!userId) return NextResponse.redirect(new URL("/sign-in", origin));
	const convexToken = (await getToken({ template: "convex" })) ?? undefined;

	const params = new URL(req.url).searchParams;
	const state = params.get("state");
	const code = params.get("code");
	if (!state) return back(req, "app", "error", "Sign-in didn't finish.");

	const pending = await fetchAction(
		convexApi.mcp.getPending,
		{ state },
		{ token: convexToken },
	).catch(() => null);
	if (!pending)
		return back(
			req,
			"app",
			"error",
			"That sign-in expired. Try connecting again.",
		);
	if (!code) {
		const reason =
			params.get("error_description") ??
			params.get("error") ??
			"Sign-in was cancelled.";
		return back(req, pending.server, "error", reason);
	}

	const provider = new StoredOAuthProvider(mcpRedirectUrl(origin), {
		state,
		client: pending.client,
		verifier: pending.verifier,
	});
	try {
		const result = await mcpAuth(provider, {
			serverUrl: pending.url,
			authorizationCode: code,
			fetchFn: oauthFetch,
		});
		if (result !== "AUTHORIZED" || !provider.currentTokens)
			throw new Error(`auth returned ${result}`);
	} catch (error) {
		console.error(
			"[mcp callback] token exchange failed",
			pending.url,
			String(error).slice(0, 300),
		);
		await fetchAction(
			convexApi.mcp.saveTokens,
			{ id: pending.id, error: "Sign-in failed. Try again." },
			{ token: convexToken },
		).catch(() => undefined);
		return back(
			req,
			pending.server,
			"error",
			`Couldn't finish signing in to ${pending.name}.`,
		);
	}

	let toolCount: number | undefined;
	try {
		const client = await connectMcp(pending.url, provider);
		toolCount = (await client.listTools()).tools.length;
		await client.close().catch(() => undefined);
	} catch (error) {
		console.warn(
			"[mcp callback] connected but couldn't list tools",
			String(error).slice(0, 200),
		);
	}

	await fetchAction(
		convexApi.mcp.saveTokens,
		{
			id: pending.id,
			tokens: JSON.stringify(provider.currentTokens),
			client: provider.client ? JSON.stringify(provider.client) : undefined,
			toolCount,
			connected: true,
		},
		{ token: convexToken },
	);
	return back(req, pending.server, "connected");
}
