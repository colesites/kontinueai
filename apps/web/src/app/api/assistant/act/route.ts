import type { Tool } from "ai";
import { ownerConnectorTokens } from "../../chat/lib/connector-tokens";
import { sharedSecretMatches } from "../../lib/shared-secret";
import { appOrigin } from "../../mcp/lib/provider";
import { loadMcpTools } from "../../mcp/lib/session";
import { connectorTools, validateProposal } from "../lib";

export const maxDuration = 60;

// Runs one action the user approved in the Assistant inbox: exactly the tool
// and input they saw, nothing chosen by a model at this point.
export async function POST(req: Request) {
	const secret = process.env.AGENT_TASK_SECRET;
	if (!secret)
		return Response.json({ error: "Not configured" }, { status: 500 });
	if (!sharedSecretMatches(secret, req.headers.get("x-agent-secret"))) {
		return Response.json({ error: "Forbidden" }, { status: 403 });
	}
	let body: { ownerId?: string; tool?: string; input?: string };
	try {
		body = await req.json();
	} catch {
		return Response.json({ error: "Bad request" }, { status: 400 });
	}
	const { ownerId, tool: toolName, input } = body;
	if (!ownerId || !toolName || typeof input !== "string") {
		return Response.json(
			{ error: "Missing ownerId/tool/input" },
			{ status: 400 },
		);
	}

	let parsedInput: unknown;
	try {
		parsedInput = JSON.parse(input);
	} catch {
		return Response.json(
			{ ok: false, error: "The saved action is unreadable." },
			{ status: 400 },
		);
	}

	const tools = connectorTools(ownerConnectorTokens(ownerId, secret), null, []);
	// An approved action in a hosted MCP app ("<app>__<tool>").
	const mcp = toolName.includes("__")
		? await loadMcpTools({ kind: "owner", ownerId, secret }, appOrigin(req))
		: null;
	if (mcp) Object.assign(tools, mcp.tools);
	const checked = validateProposal(tools, toolName, parsedInput, mcp?.readOnly);
	if (!checked.ok)
		return Response.json({ ok: false, error: checked.error }, { status: 400 });

	try {
		const execute = (tools[toolName] as Tool).execute;
		if (!execute)
			return Response.json(
				{ ok: false, error: "That tool can't run." },
				{ status: 400 },
			);
		const output = await execute(checked.input, {
			toolCallId: `assistant-${Date.now()}`,
			messages: [],
		});
		const failed =
			typeof output === "object" &&
			output !== null &&
			("error" in output || (output as { ok?: unknown }).ok === false);
		const result = typeof output === "string" ? output : JSON.stringify(output);
		return Response.json({
			ok: !failed,
			result: failed ? `Didn't work: ${result.slice(0, 600)}` : "Done.",
		});
	} catch (error) {
		console.error("[assistant] action failed", error);
		return Response.json(
			{
				ok: false,
				error: error instanceof Error ? error.message : "Run failed",
			},
			{ status: 500 },
		);
	} finally {
		void mcp?.close();
	}
}
