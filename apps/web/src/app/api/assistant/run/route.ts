import { gateway } from "@ai-sdk/gateway";
import { generateText, type LanguageModel, stepCountIs } from "ai";
import { ownerConnectorTokens } from "../../chat/lib/connector-tokens";
import { buildPersonalizationContext } from "../../chat/lib/prompt";
import { sharedSecretMatches } from "../../lib/shared-secret";
import { appOrigin } from "../../mcp/lib/provider";
import { loadMcpTools } from "../../mcp/lib/session";
import {
	type Alert,
	assistantTools,
	connectorTools,
	type ProposedAction,
} from "../lib";

export const maxDuration = 300;

// Briefs need several tool calls in a row; the light K-AI model skips them.
// Claude Haiku 5.5: reliable tool use for multi-step app checks, and cheaper
// per token than Gemini 2.5 Flash. Override with ASSISTANT_MODEL.
const ASSISTANT_DEFAULT_MODEL = "anthropic/claude-haiku-5.5";

type RunContext = {
	timezone: string;
	connected?: string[];
	sources: string[];
	notes: string;
	personalization: {
		name: string;
		about: string;
		instructions: string;
		style: string;
	} | null;
	seen: Array<{ key: string; title: string }>;
	openTasks: Array<{ title: string; due: number | null; priority: string }>;
};

function localNow(timezone: string) {
	const now = new Date();
	const format = (options: Intl.DateTimeFormatOptions) => {
		try {
			return new Intl.DateTimeFormat("en-GB", {
				timeZone: timezone,
				...options,
			}).format(now);
		} catch {
			return new Intl.DateTimeFormat("en-GB", {
				timeZone: "UTC",
				...options,
			}).format(now);
		}
	};
	return {
		full: format({
			weekday: "long",
			day: "numeric",
			month: "long",
			year: "numeric",
			hour: "2-digit",
			minute: "2-digit",
		}),
		short: format({ weekday: "short", day: "numeric", month: "short" }),
	};
}

const BRIEF_RULES = [
	"Prepare the user's morning brief from their connected apps. Read, using the tools: today's calendar (Google or Outlook); important email from the last day (Gmail or Outlook) (people asking them for something, not newsletters); GitHub pull requests and issues waiting on them (use the github waiting_on_me action, which covers every repo); Todoist tasks due today or overdue; failed Vercel deployments; anything else connected that matters today.",
	"Only write about what the tools returned. Never invent anything, and never mention apps you have no tool for. If a tool returns an error, retry once with corrected input; if it still fails, say in one line that you couldn't read that app.",
	"Write the brief in markdown: one short line on the day, then short sections only for apps with something worth saying, most urgent first. Plain, specific, no filler, under 250 words. No greeting beyond the user's name if you know it.",
	"Use flag for anything urgent that needs them today, and propose_action for a change that would clearly help (for example a Todoist task for an email asking for something by a date). Proposals run only after the user approves; never say they're done.",
].join("\n");

const WATCH_RULES = [
	"Check the user's connected apps for NEW things that need them: direct requests by email, meetings in the next day that were added, moved or cancelled, review requests and failing checks on GitHub (github waiting_on_me covers every repo), failed deployments, overdue tasks.",
	"Call flag once for each thing worth interrupting them for. Skip anything in the already-told list and anything minor. Use propose_action for a change that would clearly help.",
	"If nothing is worth it, call nothing and reply with the single word: nothing.",
].join("\n");

export async function POST(req: Request) {
	const secret = process.env.AGENT_TASK_SECRET;
	if (!secret)
		return Response.json({ error: "Not configured" }, { status: 500 });
	if (!sharedSecretMatches(secret, req.headers.get("x-agent-secret"))) {
		return Response.json({ error: "Forbidden" }, { status: 403 });
	}
	const aiGatewayKey =
		process.env.VERCEL_AI_GATEWAY_API_KEY ??
		process.env.AI_GATEWAY_API_KEY ??
		process.env.AI_GATEWAY_TOKEN;
	if (!aiGatewayKey)
		return Response.json({ error: "AI not configured" }, { status: 500 });
	if (!process.env.AI_GATEWAY_API_KEY)
		process.env.AI_GATEWAY_API_KEY = aiGatewayKey;

	let body: {
		ownerId?: string;
		mode?: "brief" | "watch";
		context?: RunContext;
	};
	try {
		body = await req.json();
	} catch {
		return Response.json({ error: "Bad request" }, { status: 400 });
	}
	const { ownerId, mode, context } = body;
	if (!ownerId || (mode !== "brief" && mode !== "watch") || !context) {
		return Response.json(
			{ error: "Missing ownerId/mode/context" },
			{ status: 400 },
		);
	}

	const now = localNow(context.timezone);
	const collected: { alerts: Alert[]; actions: ProposedAction[] } = {
		alerts: [],
		actions: [],
	};
	const connector = connectorTools(
		ownerConnectorTokens(ownerId, secret),
		context.timezone,
		context.sources,
		context.connected,
	);
	// Hosted MCP apps (Linear, Stripe, …): read-only tools run, the rest are proposals.
	const mcp = await loadMcpTools(
		{ kind: "owner", ownerId, secret },
		appOrigin(req),
	);
	Object.assign(connector, mcp.tools);
	const apps = [
		...Object.keys(connector).filter(
			(name) => name !== "get_current_time" && !(name in mcp.tools),
		),
		...mcp.apps.map((app) => app.name),
	];
	if (!apps.length) {
		void mcp.close();
		return Response.json({
			brief:
				mode === "brief"
					? {
							title: `Your brief · ${now.short}`,
							body: "No apps are connected yet, so there's nothing to brief you on. Connect Gmail, Calendar, GitHub or others in Settings → Connectors.",
						}
					: null,
			alerts: [],
			actions: [],
		});
	}
	const tools = assistantTools(connector, collected, mcp.readOnly);

	const tasks = context.openTasks.length
		? `\n\nThe user's open Kontinue tasks:\n${context.openTasks
				.map(
					(task) =>
						`- ${task.title}${task.due ? ` (due ${new Date(task.due).toISOString().slice(0, 10)})` : ""} [${task.priority}]`,
				)
				.join("\n")}`
		: "";
	const seen = context.seen.length
		? `\n\nAlready told the user (do not flag again):\n${context.seen
				.slice(0, 50)
				.map((item) => `- ${item.key}: ${item.title}`)
				.join("\n")}`
		: "";
	const notes = context.notes.trim()
		? `\n\nThe user asked you to watch for: ${context.notes.trim()}`
		: "";

	const system = [
		"You are Kontinue's assistant, working in the background for the user while they're away. They can't answer questions right now.",
		`It is ${now.full} in ${context.timezone}.`,
		`The user's connected apps (your tools): ${apps.join(", ")}.`,
		mode === "brief" ? BRIEF_RULES : WATCH_RULES,
		buildPersonalizationContext(context.personalization),
		notes,
		tasks,
		seen,
	].join("\n");

	try {
		const { text, steps } = await generateText({
			model: gateway(
				process.env.ASSISTANT_MODEL ?? ASSISTANT_DEFAULT_MODEL,
			) as unknown as LanguageModel,
			system,
			prompt:
				mode === "brief"
					? "Prepare my morning brief."
					: "Check for anything new that needs me.",
			tools,
			stopWhen: stepCountIs(mode === "brief" ? 14 : 10),
			maxOutputTokens: 2500,
		});
		const failures = steps.flatMap((step) =>
			step.toolResults
				.filter((result) => {
					const output = result.output as { error?: unknown } | null;
					return (
						typeof output === "object" && output !== null && "error" in output
					);
				})
				.map(
					(result) =>
						`${result.toolName}: ${String((result.output as { error?: unknown }).error).slice(0, 160)}`,
				),
		);
		console.info(
			`[assistant] ${mode}: ${steps.length} steps, tools ${steps.flatMap((step) => step.toolCalls.map((call) => call.toolName)).join(",") || "none"}${failures.length ? `; errors: ${failures.join(" | ")}` : ""}`,
		);
		const brief =
			mode === "brief" && text.trim()
				? { title: `Your brief · ${now.short}`, body: text.trim() }
				: null;
		return Response.json({
			brief,
			alerts: collected.alerts,
			actions: collected.actions,
		});
	} catch (error) {
		console.error("[assistant] run failed", error);
		return Response.json({ error: "Run failed" }, { status: 500 });
	} finally {
		void mcp.close();
	}
}
