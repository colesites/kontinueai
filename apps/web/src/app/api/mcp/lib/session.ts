// Open sessions to the user's connected MCP apps and expose their tools to
// the AI SDK. Used by chat (signed-in user) and the assistant (owner + secret).

import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { SSEClientTransport } from "@modelcontextprotocol/sdk/client/sse.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { api as convexApi } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import { type JSONSchema7, jsonSchema, type ToolSet, tool } from "ai";
import { fetchAction } from "convex/nextjs";
import { mcpRedirectUrl, StoredOAuthProvider } from "./provider";

const CONNECT_TIMEOUT_MS = 10_000;
const MAX_TOOLS_PER_APP = 40;
const MAX_TOOLS = 90;
const MAX_RESULT_CHARS = 20_000;

export type McpSource =
	| { kind: "user"; convexToken: string }
	| { kind: "owner"; ownerId: string; secret: string };

type Connection = {
	id: Id<"mcpConnections">;
	server: string;
	name: string;
	url: string;
	client: string | null;
	tokens: string | null;
};

function ownerArgs(source: McpSource) {
	return source.kind === "owner"
		? { ownerId: source.ownerId as Id<"users">, secret: source.secret }
		: {};
}

function convexOptions(source: McpSource) {
	return source.kind === "user" ? { token: source.convexToken } : undefined;
}

export function saveConnection(
	source: McpSource,
	id: Id<"mcpConnections">,
	patch: {
		tokens?: string;
		client?: string;
		toolCount?: number;
		connected?: boolean;
		error?: string;
	},
) {
	return fetchAction(
		convexApi.mcp.saveTokens,
		{ ...ownerArgs(source), id, ...patch },
		convexOptions(source),
	);
}

const withTimeout = <T>(promise: Promise<T>, ms: number, what: string) =>
	Promise.race([
		promise,
		new Promise<never>((_, reject) =>
			setTimeout(() => reject(new Error(`${what} timed out`)), ms),
		),
	]);

const hasAccessToken = (tokens: string | null | undefined) => {
	if (!tokens) return false;
	try {
		return Boolean(
			(JSON.parse(tokens) as { access_token?: string }).access_token,
		);
	} catch {
		return false;
	}
};

/** Connect to one MCP server: streamable HTTP first, then the older SSE transport. */
export async function connectMcp(
	url: string,
	provider?: StoredOAuthProvider,
): Promise<Client> {
	const client = new Client({ name: "kontinue-ai", version: "1.0.0" });
	try {
		await withTimeout(
			client.connect(
				new StreamableHTTPClientTransport(new URL(url), {
					authProvider: provider,
				}),
			),
			CONNECT_TIMEOUT_MS,
			"Connecting",
		);
		return client;
	} catch (error) {
		// 401s mean sign-in, not a transport mismatch: don't retry over SSE.
		if (String(error).includes("Unauthorized")) throw error;
		const fallback = new Client({ name: "kontinue-ai", version: "1.0.0" });
		await withTimeout(
			fallback.connect(
				new SSEClientTransport(new URL(url), { authProvider: provider }),
			),
			CONNECT_TIMEOUT_MS,
			"Connecting",
		);
		return fallback;
	}
}

const slug = (value: string) =>
	value
		.toLowerCase()
		.replace(/[^a-z0-9]+/g, "_")
		.replace(/^_+|_+$/g, "");

function prefixFor(connection: Connection): string {
	if (connection.server !== "custom") return slug(connection.server);
	try {
		return slug(new URL(connection.url).hostname.replace(/^mcp\./, "")).slice(
			0,
			20,
		);
	} catch {
		return "app";
	}
}

type ToolContent = {
	type: string;
	text?: string;
	resource?: { text?: string; uri?: string };
};

function simplifyResult(result: {
	content?: unknown;
	isError?: boolean;
	structuredContent?: unknown;
}) {
	const parts = Array.isArray(result.content)
		? (result.content as ToolContent[])
		: [];
	let text = parts
		.map((part) =>
			part.type === "text"
				? (part.text ?? "")
				: part.type === "resource"
					? (part.resource?.text ?? part.resource?.uri ?? "")
					: `[${part.type}]`,
		)
		.join("\n")
		.trim();
	if (!text && result.structuredContent)
		text = JSON.stringify(result.structuredContent);
	const truncated = text.length > MAX_RESULT_CHARS;
	text = text.slice(0, MAX_RESULT_CHARS);
	return result.isError
		? { error: text || "The app returned an error." }
		: { result: text || "Done.", ...(truncated ? { truncated: true } : {}) };
}

export type McpTools = {
	tools: ToolSet;
	/** Tool names the app marked read-only (safe for the assistant to call alone). */
	readOnly: Set<string>;
	/** Which app each tool belongs to, for prompts and labels. */
	apps: Array<{ name: string; prefix: string; toolCount: number }>;
	close: () => Promise<void>;
};

const EMPTY: McpTools = {
	tools: {},
	readOnly: new Set(),
	apps: [],
	close: () => Promise.resolve(),
};

/** Open every connected app and return its tools, namespaced as `<app>__<tool>`. */
export async function loadMcpTools(
	source: McpSource,
	origin: string,
): Promise<McpTools> {
	let connections: Connection[];
	try {
		connections = await fetchAction(
			convexApi.mcp.getConnected,
			ownerArgs(source),
			convexOptions(source),
		);
	} catch (error) {
		console.error("[mcp] couldn't load connections", error);
		return EMPTY;
	}
	if (!connections.length) return EMPTY;

	const clients: Client[] = [];
	const tools: ToolSet = {};
	const readOnly = new Set<string>();
	const apps: McpTools["apps"] = [];

	const opened = await Promise.all(
		connections.map(async (connection) => {
			const provider = hasAccessToken(connection.tokens)
				? new StoredOAuthProvider(mcpRedirectUrl(origin), {
						client: connection.client,
						tokens: connection.tokens,
						onTokens: async (tokens) => {
							await saveConnection(source, connection.id, { tokens }).catch(
								(error) =>
									console.error("[mcp] couldn't save refreshed tokens", error),
							);
						},
					})
				: undefined;
			try {
				const client = await connectMcp(connection.url, provider);
				const listed = await withTimeout(
					client.listTools(),
					CONNECT_TIMEOUT_MS,
					"Listing tools",
				);
				return { connection, client, listed: listed.tools };
			} catch (error) {
				console.warn(
					`[mcp] ${connection.name} unavailable`,
					String(error).slice(0, 200),
				);
				if (String(error).includes("Unauthorized")) {
					await saveConnection(source, connection.id, {
						error: "Sign-in expired. Reconnect this app.",
					}).catch(() => undefined);
				}
				return null;
			}
		}),
	);

	for (const entry of opened) {
		if (!entry) continue;
		const { connection, client, listed } = entry;
		clients.push(client);
		const prefix = prefixFor(connection);
		let count = 0;
		for (const definition of listed.slice(0, MAX_TOOLS_PER_APP)) {
			if (Object.keys(tools).length >= MAX_TOOLS) break;
			const name = `${prefix}__${slug(definition.name)}`.slice(0, 64);
			tools[name] = tool({
				description:
					`[${connection.name}] ${definition.description ?? definition.title ?? definition.name}`.slice(
						0,
						1000,
					),
				inputSchema: jsonSchema(
					(definition.inputSchema ?? { type: "object" }) as JSONSchema7,
				),
				execute: async (input) => {
					try {
						const result = await client.callTool({
							name: definition.name,
							arguments: (input ?? {}) as Record<string, unknown>,
						});
						return simplifyResult(
							result as Parameters<typeof simplifyResult>[0],
						);
					} catch (error) {
						return {
							error: `${connection.name} failed: ${String(error).slice(0, 300)}`,
						};
					}
				},
			});
			if (definition.annotations?.readOnlyHint === true) readOnly.add(name);
			count += 1;
		}
		apps.push({ name: connection.name, prefix, toolCount: count });
	}

	return {
		tools,
		readOnly,
		apps,
		close: async () => {
			await Promise.all(
				clients.map((client) => client.close().catch(() => undefined)),
			);
		},
	};
}
