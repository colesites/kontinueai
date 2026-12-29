// Writes one answer in the conversation with the assistant. The app that sent
// the message asks for it; the words go into Convex as they come, so every
// device shows them, and it goes on when the one that asked is closed.
import { gateway } from "@ai-sdk/gateway";
import { K_AI_MODEL_ID } from "@repo/ai/lib/kai";
import { api } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import { type LanguageModel, stepCountIs, streamText } from "ai";
import { fetchMutation, fetchQuery } from "convex/nextjs";
import { after } from "next/server";
import { userConnectorTokens } from "../../chat/lib/connector-tokens";
import { buildPersonalizationContext } from "../../chat/lib/prompt";
import { getAuthContext } from "../../chat/lib/route-input";
import { appOrigin } from "../../mcp/lib/provider";
import { loadMcpTools } from "../../mcp/lib/session";
import { makeCaller, surfaceOf } from "../../research/lib/caller";
import { makeResearchTools } from "../../research/lib/tools";
import {
	type Alert,
	assistantTools,
	connectorTools,
	type ProposedAction,
} from "../lib";
import {
	ASSISTANT_DEFAULT_MODEL,
	localNow,
	TALK_RULES,
	talkTools,
	workingOn,
} from "../talk";

export const maxDuration = 300;

/** How often what is written so far is saved. */
const SAVE_EVERY_MS = 300;
/** Ends well before the server is stopped, so that what is there is kept. */
const TIME_MS = 270_000;

const messageOf = (error: unknown): string => {
	const data = (error as { data?: { message?: string } } | null)?.data;
	return data?.message ?? "Something went wrong. Try again.";
};

export async function POST(req: Request) {
	const { userId, hasPlan, getToken } = await getAuthContext();
	if (!userId) return new Response("Unauthorized", { status: 401 });
	const convexToken = await getToken?.({ template: "convex" });
	if (!convexToken) {
		return new Response(
			"Your account could not be verified. Please try again.",
			{ status: 503 },
		);
	}
	const gatewayKey =
		process.env.VERCEL_AI_GATEWAY_API_KEY ??
		process.env.AI_GATEWAY_API_KEY ??
		process.env.AI_GATEWAY_TOKEN;
	if (!gatewayKey) {
		return new Response("AI is not configured. Please try again later.", {
			status: 500,
		});
	}
	process.env.AI_GATEWAY_API_KEY ??= gatewayKey;

	const body = (await req.json().catch(() => null)) as {
		replyId?: string;
	} | null;
	if (!body?.replyId) return new Response("Missing replyId", { status: 400 });
	const replyId = body.replyId as Id<"assistantItems">;
	const as = { token: convexToken };

	let given: Awaited<
		ReturnType<typeof fetchMutation<typeof api.assistantChat.begin>>
	>;
	try {
		given = await fetchMutation(api.assistantChat.begin, { replyId }, as);
	} catch (error) {
		return new Response(messageOf(error), { status: 400 });
	}
	// Someone else is writing it already, or it isn't wanted any more.
	if (!given) return Response.json({ ok: true, started: false });

	const caller = makeCaller({
		userId,
		hasPlan,
		convexToken,
		surface: surfaceOf(req),
	});
	const origin = appOrigin(req);
	const { context, turns, settings, canWatch, minWatchHours } = given;

	after(async () => {
		const collected: { alerts: Alert[]; actions: ProposedAction[] } = {
			alerts: [],
			actions: [],
		};
		let text = "";
		let mcp: Awaited<ReturnType<typeof loadMcpTools>> | null = null;
		const finish = (error?: string) =>
			fetchMutation(
				api.assistantChat.finish,
				{
					replyId,
					body: text,
					actions: collected.actions,
					...(error ? { error } : {}),
				},
				as,
			).catch((problem) =>
				console.error("[assistant] reply not kept", problem),
			);
		try {
			// An answer counts as one message, like any chat with K-AI.
			await fetchMutation(
				api.messages.consumeChatRequest,
				{ model: K_AI_MODEL_ID },
				as,
			);
			const [hosted, usage] = await Promise.all([
				loadMcpTools({ kind: "user", convexToken }, origin),
				fetchQuery(api.webResearch.getUsage, {}, as).catch(() => null),
			]);
			mcp = hosted;
			const connector = connectorTools(
				userConnectorTokens(convexToken),
				context.timezone,
				context.sources,
				context.connected,
			);
			Object.assign(connector, hosted.tools);
			// It talks to you here, so it has nothing to flag.
			const { flag: _, ...reads } = assistantTools(
				connector,
				collected,
				hosted.readOnly,
			);
			const web = makeResearchTools({
				caller,
				turnId: `assistant:${replyId}`,
				available: new Set(
					usage?.capabilities.flatMap((one) =>
						one.remaining > 0 ? [one.id] : [],
					) ?? [],
				),
			});
			const own = talkTools({
				timezone: context.timezone,
				canWatch,
				minWatchHours,
				notes: context.notes,
				adjust: (change) => fetchMutation(api.assistantChat.adjust, change, as),
				addTask: (task) => fetchMutation(api.tasks.createTask, task, as),
			});

			const apps = [
				...Object.keys(connector).filter(
					(name) => name !== "get_current_time" && !(name in hosted.tools),
				),
				...hosted.apps.map((app) => app.name),
			];
			const now = localNow(context.timezone);
			const days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
			const system = [
				"You are Kontinue's assistant.",
				TALK_RULES,
				`It is ${now.full} in ${context.timezone}.`,
				apps.length
					? `Their connected apps (your tools): ${apps.join(", ")}.`
					: "No apps are connected yet. They can connect Gmail, Calendar, GitHub and others in Kontinue under Plugins, Apps. Without them you can still answer, search the web, keep tasks and take on scheduled work.",
				settings.enabled
					? `Your background work is on. Morning brief: ${settings.briefEnabled ? `${settings.briefTime} on ${settings.briefDays.map((day) => days[day]).join(", ")}` : "off"}. Checks through the day: ${settings.watchEnabled ? `every ${settings.watchEveryHours} hours` : "off"}.`
					: "Your background work (morning brief, checks through the day) is off. Turn it on when they ask for a brief or to be told about something.",
				context.notes.trim()
					? `They asked you to watch for: ${context.notes.trim()}`
					: "They haven't said what to watch for.",
				buildPersonalizationContext(context.personalization),
				context.openTasks.length
					? `Their open Kontinue tasks:\n${context.openTasks
							.map(
								(task) =>
									`- ${task.title}${task.due ? ` (due ${new Date(task.due).toISOString().slice(0, 10)})` : ""} [${task.priority}]`,
							)
							.join("\n")}`
					: "",
			]
				.filter(Boolean)
				.join("\n\n");

			const abort = new AbortController();
			const clock = setTimeout(() => abort.abort(), TIME_MS);
			let working = "Thinking";
			let dirty = false;
			let saving = false;
			let wanted = true;
			const beat = setInterval(async () => {
				if (!dirty || saving) return;
				dirty = false;
				saving = true;
				try {
					wanted = await fetchMutation(
						api.assistantChat.write,
						{ replyId, body: text, working },
						as,
					);
					// You stopped it.
					if (!wanted) abort.abort();
				} catch (error) {
					console.warn("[assistant] couldn't save what is written", error);
				} finally {
					saving = false;
				}
			}, SAVE_EVERY_MS);
			try {
				const result = streamText({
					model: gateway(
						process.env.ASSISTANT_MODEL ?? ASSISTANT_DEFAULT_MODEL,
					) as unknown as LanguageModel,
					system,
					messages: turnsAsMessages(turns),
					tools: { ...reads, ...web, ...own },
					stopWhen: stepCountIs(16),
					maxOutputTokens: 3000,
					abortSignal: abort.signal,
				});
				for await (const part of result.fullStream) {
					if (part.type === "text-start" && text.trim())
						text = `${text.trimEnd()}\n\n`;
					else if (part.type === "text-delta") text += part.text;
					else if (part.type === "tool-call")
						working = workingOn(part.toolName, hosted.apps);
					else if (part.type === "tool-result") working = "Thinking";
					else if (part.type === "error") throw part.error;
					else continue;
					dirty = true;
				}
			} finally {
				clearTimeout(clock);
				clearInterval(beat);
			}
			if (!wanted) return;
			if (!text.trim() && !collected.actions.length)
				await finish("The answer came back empty. Try again.");
			else await finish();
		} catch (error) {
			console.error("[assistant] reply failed", error);
			await finish(messageOf(error));
		} finally {
			void mcp?.close();
		}
	});
	return Response.json({ ok: true, started: true });
}

/** Neighbours from the same side become one message, and the user begins. */
function turnsAsMessages(turns: Array<{ who: "user" | "you"; text: string }>) {
	const messages: Array<{ role: "user" | "assistant"; content: string }> = [];
	for (const turn of turns) {
		const role = turn.who === "user" ? "user" : "assistant";
		const last = messages.at(-1);
		if (last?.role === role) last.content += `\n\n${turn.text}`;
		else messages.push({ role, content: turn.text });
	}
	if (messages[0]?.role === "assistant")
		messages.unshift({ role: "user", content: "(The conversation so far.)" });
	return messages;
}
