// Hosted MCP apps: storage for the web app's OAuth flow and tool calls.
// The web app (apps/web/src/app/api/mcp) talks to the MCP servers; this file
// keeps the OAuth client, PKCE verifier and tokens, encrypted at rest.
//
// Two ways in: the signed-in user (chat, settings), or the assistant running
// for a user while they're away (ownerId + AGENT_TASK_SECRET), like
// connectors.getAccessTokenForOwner.
import { sharedSecretMatches } from "@repo/core/shared-secret";
import { ConvexError, v } from "convex/values";
import { internal } from "./_generated/api";
import type { Id } from "./_generated/dataModel";
import {
	type ActionCtx,
	action,
	internalMutation,
	internalQuery,
	mutation,
	type MutationCtx,
	query,
	type QueryCtx,
} from "./_generated/server";
import { decryptToken, encryptToken } from "./lib/encryption";

const MAX_CONNECTIONS = 30;

async function userFromIdentity(ctx: QueryCtx | MutationCtx) {
	const identity = await ctx.auth.getUserIdentity();
	if (!identity) return null;
	return await ctx.db
		.query("users")
		.withIndex("by_clerk_id", (q) => q.eq("clerkUserId", identity.subject))
		.unique();
}

const ownerArgs = {
	ownerId: v.optional(v.id("users")),
	secret: v.optional(v.string()),
};

/** The signed-in user, or (with the agent secret) the owner the assistant runs for. */
async function resolveOwner(
	ctx: ActionCtx,
	args: { ownerId?: Id<"users">; secret?: string },
): Promise<Id<"users">> {
	if (args.secret !== undefined || args.ownerId !== undefined) {
		if (!args.ownerId || !sharedSecretMatches(process.env.AGENT_TASK_SECRET, args.secret ?? "")) {
			throw new ConvexError({ code: "FORBIDDEN", message: "Invalid agent secret." });
		}
		return args.ownerId;
	}
	const identity = await ctx.auth.getUserIdentity();
	if (!identity) throw new ConvexError({ code: "UNAUTHENTICATED", message: "Sign in first." });
	const ownerId: Id<"users"> | null = await ctx.runQuery(internal.connectors.getUserIdForIdentity, {
		clerkUserId: identity.subject,
	});
	if (!ownerId) throw new ConvexError({ code: "UNAUTHENTICATED", message: "Sign in first." });
	return ownerId;
}

const listItem = v.object({
	_id: v.id("mcpConnections"),
	server: v.string(),
	name: v.string(),
	url: v.string(),
	status: v.union(v.literal("pending"), v.literal("connected"), v.literal("error")),
	toolCount: v.union(v.number(), v.null()),
	lastError: v.union(v.string(), v.null()),
	updatedAt: v.number(),
});

// ── For the settings UI ───────────────────────────────────────────────────────

export const list = query({
	args: {},
	returns: v.array(listItem),
	handler: async (ctx) => {
		const user = await userFromIdentity(ctx);
		if (!user) return [];
		const rows = await ctx.db
			.query("mcpConnections")
			.withIndex("by_owner", (q) => q.eq("ownerId", user._id))
			.take(MAX_CONNECTIONS);
		return rows
			.filter((row) => row.status !== "pending")
			.map((row) => ({
				_id: row._id,
				server: row.server,
				name: row.name,
				url: row.url,
				status: row.status,
				toolCount: row.toolCount ?? null,
				lastError: row.lastError ?? null,
				updatedAt: row.updatedAt,
			}));
	},
});

export const disconnect = mutation({
	args: { id: v.id("mcpConnections") },
	returns: v.null(),
	handler: async (ctx, { id }) => {
		const user = await userFromIdentity(ctx);
		const row = await ctx.db.get(id);
		if (!user || !row || row.ownerId !== user._id) return null;
		await ctx.db.delete(id);
		return null;
	},
});

// ── Internal storage ──────────────────────────────────────────────────────────

export const upsertPending = internalMutation({
	args: {
		ownerId: v.id("users"),
		server: v.string(),
		name: v.string(),
		url: v.string(),
		state: v.string(),
		clientEncrypted: v.optional(v.string()),
		verifierEncrypted: v.optional(v.string()),
	},
	returns: v.id("mcpConnections"),
	handler: async (ctx, args) => {
		const now = Date.now();
		const existing = await ctx.db
			.query("mcpConnections")
			.withIndex("by_owner_url", (q) => q.eq("ownerId", args.ownerId).eq("url", args.url))
			.unique();
		const fields = {
			server: args.server,
			name: args.name,
			state: args.state,
			clientEncrypted: args.clientEncrypted,
			verifierEncrypted: args.verifierEncrypted,
			updatedAt: now,
		};
		if (existing) {
			// Reconnecting keeps a working connection usable until the new sign-in finishes.
			await ctx.db.patch(existing._id, fields);
			return existing._id;
		}
		// Unfinished sign-ins don't count; the oldest of them make room.
		const rows = await ctx.db
			.query("mcpConnections")
			.withIndex("by_owner", (q) => q.eq("ownerId", args.ownerId))
			.take(MAX_CONNECTIONS * 3);
		const count = rows.filter((row) => row.status !== "pending").length;
		const stale = rows
			.filter((row) => row.status === "pending")
			.sort((a, b) => a.updatedAt - b.updatedAt);
		for (const row of stale.slice(0, Math.max(0, rows.length - MAX_CONNECTIONS * 2))) {
			await ctx.db.delete(row._id);
		}
		if (count >= MAX_CONNECTIONS) {
			throw new ConvexError({ code: "TOO_MANY", message: "You've connected the most apps allowed." });
		}
		return await ctx.db.insert("mcpConnections", {
			ownerId: args.ownerId,
			url: args.url,
			status: "pending",
			createdAt: now,
			...fields,
		});
	},
});

export const getByState = internalQuery({
	args: { state: v.string() },
	handler: async (ctx, { state }) => {
		return await ctx.db
			.query("mcpConnections")
			.withIndex("by_state", (q) => q.eq("state", state))
			.unique();
	},
});

export const listForOwner = internalQuery({
	args: { ownerId: v.id("users") },
	handler: async (ctx, { ownerId }) => {
		return await ctx.db
			.query("mcpConnections")
			.withIndex("by_owner", (q) => q.eq("ownerId", ownerId))
			.take(MAX_CONNECTIONS);
	},
});

export const patchConnection = internalMutation({
	args: {
		id: v.id("mcpConnections"),
		status: v.optional(v.union(v.literal("pending"), v.literal("connected"), v.literal("error"))),
		clientEncrypted: v.optional(v.string()),
		tokensEncrypted: v.optional(v.string()),
		toolCount: v.optional(v.number()),
		lastError: v.optional(v.string()),
		clearPending: v.optional(v.boolean()),
	},
	returns: v.null(),
	handler: async (ctx, { id, clearPending, ...patch }) => {
		const row = await ctx.db.get(id);
		if (!row) return null;
		const fields: Record<string, unknown> = { updatedAt: Date.now() };
		for (const [key, value] of Object.entries(patch)) if (value !== undefined) fields[key] = value;
		if (patch.status === "connected") fields.lastError = undefined;
		if (clearPending) {
			fields.state = undefined;
			fields.verifierEncrypted = undefined;
		}
		await ctx.db.patch(id, fields);
		return null;
	},
});

// ── Actions used by the web app (they encrypt and decrypt) ────────────────────

const decrypt = async (value: string | undefined) => (value ? await decryptToken(value) : null);

/** Start (or restart) sign-in: remember the OAuth client and PKCE verifier. */
export const savePending = action({
	args: {
		server: v.string(),
		name: v.string(),
		url: v.string(),
		state: v.string(),
		client: v.optional(v.string()),
		verifier: v.optional(v.string()),
	},
	returns: v.null(),
	handler: async (ctx, args): Promise<null> => {
		const ownerId = await resolveOwner(ctx, {});
		await ctx.runMutation(internal.mcp.upsertPending, {
			ownerId,
			server: args.server.slice(0, 60),
			name: args.name.slice(0, 80),
			url: args.url.slice(0, 500),
			state: args.state,
			clientEncrypted: args.client ? await encryptToken(args.client) : undefined,
			verifierEncrypted: args.verifier ? await encryptToken(args.verifier) : undefined,
		});
		return null;
	},
});

type Secrets = {
	id: Id<"mcpConnections">;
	server: string;
	name: string;
	url: string;
	status: "pending" | "connected" | "error";
	client: string | null;
	verifier: string | null;
	tokens: string | null;
};

const secretsValidator = v.object({
	id: v.id("mcpConnections"),
	server: v.string(),
	name: v.string(),
	url: v.string(),
	status: v.union(v.literal("pending"), v.literal("connected"), v.literal("error")),
	client: v.union(v.string(), v.null()),
	verifier: v.union(v.string(), v.null()),
	tokens: v.union(v.string(), v.null()),
});

/** The pending sign-in for an OAuth callback; only for the user who started it. */
export const getPending = action({
	args: { state: v.string() },
	returns: v.union(secretsValidator, v.null()),
	handler: async (ctx, { state }): Promise<Secrets | null> => {
		const ownerId = await resolveOwner(ctx, {});
		const row = await ctx.runQuery(internal.mcp.getByState, { state });
		if (!row || row.ownerId !== ownerId) return null;
		return {
			id: row._id,
			server: row.server,
			name: row.name,
			url: row.url,
			status: row.status,
			client: await decrypt(row.clientEncrypted),
			verifier: await decrypt(row.verifierEncrypted),
			tokens: await decrypt(row.tokensEncrypted),
		};
	},
});

/** Every connected app with its credentials, to open MCP sessions for a chat or assistant run. */
export const getConnected = action({
	args: ownerArgs,
	returns: v.array(secretsValidator),
	handler: async (ctx, args): Promise<Secrets[]> => {
		const ownerId = await resolveOwner(ctx, args);
		const rows = await ctx.runQuery(internal.mcp.listForOwner, { ownerId });
		return await Promise.all(
			rows
				.filter((row) => row.status === "connected" && row.tokensEncrypted)
				.map(async (row) => ({
					id: row._id,
					server: row.server,
					name: row.name,
					url: row.url,
					status: row.status,
					client: await decrypt(row.clientEncrypted),
					verifier: null,
					tokens: await decrypt(row.tokensEncrypted),
				})),
		);
	},
});

/** Save new tokens (after sign-in or a refresh), and optionally mark it connected. */
export const saveTokens = action({
	args: {
		...ownerArgs,
		id: v.id("mcpConnections"),
		tokens: v.optional(v.string()),
		client: v.optional(v.string()),
		toolCount: v.optional(v.number()),
		connected: v.optional(v.boolean()),
		error: v.optional(v.string()),
	},
	returns: v.null(),
	handler: async (ctx, args): Promise<null> => {
		const ownerId = await resolveOwner(ctx, args);
		const rows = await ctx.runQuery(internal.mcp.listForOwner, { ownerId });
		if (!rows.some((row) => row._id === args.id)) {
			throw new ConvexError({ code: "NOT_FOUND", message: "That app connection is gone." });
		}
		await ctx.runMutation(internal.mcp.patchConnection, {
			id: args.id,
			tokensEncrypted: args.tokens ? await encryptToken(args.tokens) : undefined,
			clientEncrypted: args.client ? await encryptToken(args.client) : undefined,
			toolCount: args.toolCount,
			status: args.error ? "error" : args.connected ? "connected" : undefined,
			lastError: args.error?.slice(0, 300),
			clearPending: args.connected || undefined,
		});
		return null;
	},
});
