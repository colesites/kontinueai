// Pure safety rules for the assistant (no connector imports, so it tests alone).
// Shared by /api/assistant/run and /api/assistant/act. The assistant works
// while the user is away, so it may only READ their apps. Anything that would
// change something becomes a proposal; the user approves it in the Assistant
// inbox and /act runs exactly that call.
import { type Tool, type ToolSet, tool } from "ai";
import { z } from "zod";

/** Tool actions that only read. Every other action of a tool is a change. */
const READ_ACTIONS: Record<string, readonly (string | undefined)[]> = {
	get_current_time: [undefined],
	github: [
		"list_repos",
		"get_repo",
		"list_issues",
		"list_pull_requests",
		"list_branches",
		"list_commits",
		"get_file",
		"search_code",
		"waiting_on_me",
	],
	notion: ["search", "read", "get_database", "query_database"],
	vercel: [undefined, "list_deployments"],
	gmail: ["search", "read"],
	google_calendar: ["list"],
	google_drive: ["search", "read"],
	google_sheets: ["list_spreadsheets", "get_spreadsheet", "read_range"],
	todoist: ["list_tasks", "list_projects"],
	outlook_mail: ["search", "read"],
	outlook_calendar: ["list"],
	onedrive: ["search", "read"],
};

type ActionInput = { action?: string } & Record<string, unknown>;

export function isReadCall(
	toolName: string,
	input: unknown,
	readOnlyTools?: ReadonlySet<string>,
): boolean {
	// MCP apps mark their own read-only tools.
	if (readOnlyTools?.has(toolName)) return true;
	const reads = READ_ACTIONS[toolName];
	if (!reads) return false;
	const action = (input as ActionInput | null)?.action;
	return reads.includes(action);
}

/** Check a proposed call against the real tool's schema before showing it. */
export function validateProposal(
	tools: ToolSet,
	toolName: string,
	input: unknown,
	readOnlyTools?: ReadonlySet<string>,
): { ok: true; input: ActionInput } | { ok: false; error: string } {
	const target = tools[toolName] as Tool | undefined;
	if (!target?.execute)
		return { ok: false, error: `Unknown tool "${toolName}".` };
	if (isReadCall(toolName, input, readOnlyTools)) {
		return {
			ok: false,
			error:
				"That only reads. Just call the tool yourself; proposals are for changes.",
		};
	}
	const schema = target.inputSchema as {
		safeParse?: (value: unknown) => {
			success: boolean;
			data?: unknown;
			error?: unknown;
		};
	};
	if (schema?.safeParse) {
		const parsed = schema.safeParse(input);
		if (!parsed.success)
			return {
				ok: false,
				error: `Invalid input: ${String(parsed.error).slice(0, 400)}`,
			};
		return { ok: true, input: parsed.data as ActionInput };
	}
	return { ok: true, input: input as ActionInput };
}

export type Alert = {
	title: string;
	body: string;
	source?: string;
	url?: string;
	dedupeKey?: string;
};
export type ProposedAction = {
	title: string;
	body: string;
	source?: string;
	dedupeKey?: string;
	tool: string;
	input: string;
	summary: string;
};

/**
 * The tool set an assistant run gets: connector tools that refuse changes,
 * plus `flag` (tell the user something) and `propose_action` (ask to change).
 */
export function assistantTools(
	connector: ToolSet,
	collected: { alerts: Alert[]; actions: ProposedAction[] },
	readOnlyTools?: ReadonlySet<string>,
): ToolSet {
	const readOnly: ToolSet = {};
	for (const [name, original] of Object.entries(connector)) {
		const execute = (original as Tool).execute;
		if (!execute) continue;
		readOnly[name] = {
			...original,
			execute: async (
				input: unknown,
				options: Parameters<typeof execute>[1],
			) => {
				if (!isReadCall(name, input, readOnlyTools)) {
					return {
						blocked: true,
						note: "You can't change the user's apps on your own. Call propose_action with this exact call so they can approve it.",
					};
				}
				return execute(input, options);
			},
		} as Tool;
	}

	const toolNames = Object.keys(connector).filter(
		(name) => name !== "get_current_time",
	);

	return {
		...readOnly,
		flag: tool({
			description:
				"Tell the user about one thing that needs them (an email asking for something, a meeting that moved, a failing deploy, a review request). One call per thing.",
			inputSchema: z.object({
				title: z.string().max(120).describe("Short, specific headline."),
				body: z
					.string()
					.max(1200)
					.describe(
						"Two or three sentences: what happened and what they may want to do. Markdown allowed.",
					),
				source: z
					.string()
					.optional()
					.describe("Which app, e.g. gmail, github, google_calendar."),
				url: z
					.string()
					.optional()
					.describe("https link to the item, if the tool gave one."),
				dedupeKey: z
					.string()
					.describe(
						"Stable id for this exact item so it's never flagged twice, e.g. gmail:<messageId> or github:pr:owner/repo#12:review.",
					),
			}),
			execute: async (alert) => {
				collected.alerts.push(alert);
				return { ok: true };
			},
		}),
		...(toolNames.length
			? {
					propose_action: tool({
						description:
							"Propose a change in the user's apps (create a task, add a calendar event, comment on an issue…). It does NOT run now: the user sees it in their inbox and runs it with one tap. Give the exact tool input.",
						inputSchema: z.object({
							tool: z
								.enum(toolNames as [string, ...string[]])
								.describe("The tool that would make the change."),
							input: z
								.record(z.string(), z.unknown())
								.describe(
									"The exact input for that tool, including its action.",
								),
							title: z
								.string()
								.max(120)
								.describe(
									"What it does, e.g. 'Add “Send Q4 numbers” to Todoist, due Friday'.",
								),
							why: z
								.string()
								.max(800)
								.describe("Why this helps, in a sentence or two."),
							summary: z
								.string()
								.max(300)
								.describe("Exactly what will happen when approved, plainly."),
							source: z.string().optional(),
							dedupeKey: z
								.string()
								.describe("Stable id so the same proposal isn't made twice."),
						}),
						execute: async (proposal) => {
							const checked = validateProposal(
								connector,
								proposal.tool,
								proposal.input,
								readOnlyTools,
							);
							if (!checked.ok) return { ok: false, error: checked.error };
							collected.actions.push({
								title: proposal.title,
								body: proposal.why,
								source: proposal.source ?? proposal.tool,
								dedupeKey: proposal.dedupeKey,
								tool: proposal.tool,
								input: JSON.stringify(checked.input),
								summary: proposal.summary,
							});
							return {
								ok: true,
								note: "Proposed. The user will approve or dismiss it.",
							};
						},
					}),
				}
			: {}),
	};
}
