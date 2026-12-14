import { randomBytes } from "node:crypto";
import { auth as clerkAuth } from "@clerk/nextjs/server";
import { auth as mcpAuth } from "@modelcontextprotocol/sdk/client/auth.js";
import { api as convexApi } from "@repo/convex/convex/_generated/api";
import { fetchAction } from "convex/nextjs";
import { findMcpApp } from "../../../../features/connectors/lib/mcp-directory";
import {
	appOrigin,
	mcpRedirectUrl,
	oauthFetch,
	StoredOAuthProvider,
} from "../lib/provider";
import { connectMcp } from "../lib/session";

export const maxDuration = 60;

function customApp(rawUrl: string) {
	let url: URL;
	try {
		url = new URL(rawUrl.trim());
	} catch {
		return null;
	}
	const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
	if (
		url.protocol !== "https:" &&
		!(local && process.env.NODE_ENV !== "production")
	) {
		return null;
	}
	return {
		id: "custom",
		name: url.hostname.replace(/^(mcp|api)\./, ""),
		url: url.toString(),
	};
}

// Start connecting an app: returns where to send the user to sign in, or
// { connected: true } for servers that need no sign-in.
export async function POST(req: Request) {
	const { userId, getToken } = await clerkAuth();
	if (!userId)
		return Response.json({ error: "Sign in first." }, { status: 401 });
	const convexToken = (await getToken({ template: "convex" })) ?? undefined;

	let body: { app?: string; url?: string };
	try {
		body = await req.json();
	} catch {
		return Response.json({ error: "Bad request." }, { status: 400 });
	}
	const app = body.app
		? findMcpApp(body.app)
		: body.url
			? customApp(body.url)
			: null;
	if (!app) {
		return Response.json(
			{
				error: body.url
					? "Use the server's full https:// URL."
					: "Unknown app.",
			},
			{ status: 400 },
		);
	}

	const state = randomBytes(16).toString("hex");
	const origin = appOrigin(req);

	// Your own server may need no sign-in at all. Directory apps always sign in
	// (some allow anonymous access with fewer tools, which isn't what you want).
	if (app.id === "custom")
		try {
			const open = await connectMcp(app.url);
			const { tools } = await open.listTools();
			await open.close().catch(() => undefined);
			await fetchAction(
				convexApi.mcp.savePending,
				{ server: app.id, name: app.name, url: app.url, state },
				{ token: convexToken },
			);
			const pending = await fetchAction(
				convexApi.mcp.getPending,
				{ state },
				{ token: convexToken },
			);
			if (pending) {
				await fetchAction(
					convexApi.mcp.saveTokens,
					{
						id: pending.id,
						tokens: "{}",
						toolCount: tools.length,
						connected: true,
					},
					{ token: convexToken },
				);
			}
			return Response.json({ connected: true });
		} catch (error) {
			if (
				!String(error).includes("Unauthorized") &&
				!String(error).includes("401")
			) {
				// Not an auth problem: the server may still want OAuth on first contact,
				// so fall through, but remember why if OAuth fails too.
				console.warn(
					"[mcp connect] open connect failed",
					String(error).slice(0, 200),
				);
			}
		}

	const provider = new StoredOAuthProvider(mcpRedirectUrl(origin), { state });
	try {
		const result = await mcpAuth(provider, {
			serverUrl: app.url,
			fetchFn: oauthFetch,
		});
		if (result !== "REDIRECT" || !provider.authorizationUrl) {
			return Response.json(
				{ error: `${app.name} didn't ask for sign-in. Try again.` },
				{ status: 502 },
			);
		}
	} catch (error) {
		console.error(
			"[mcp connect] sign-in setup failed",
			app.url,
			String(error).slice(0, 300),
		);
		return Response.json(
			{
				error: `${app.name} doesn't allow connecting from Kontinue right now.`,
			},
			{ status: 502 },
		);
	}

	await fetchAction(
		convexApi.mcp.savePending,
		{
			server: app.id,
			name: app.name,
			url: app.url,
			state,
			client: provider.client ? JSON.stringify(provider.client) : undefined,
			verifier: provider.verifier,
		},
		{ token: convexToken },
	);
	return Response.json({ authorizeUrl: provider.authorizationUrl.toString() });
}
