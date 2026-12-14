import { describe, expect, test } from "bun:test";
import { type ToolSet, tool } from "ai";
import { z } from "zod";
import {
	type Alert,
	assistantTools,
	isReadCall,
	type ProposedAction,
	validateProposal,
} from "./policy";

const calls: unknown[] = [];
const fakeTodoist = tool({
	description: "todoist",
	inputSchema: z.object({
		action: z.enum([
			"list_tasks",
			"create_task",
			"delete_task",
			"list_projects",
		]),
		content: z.string().optional(),
	}),
	execute: async (input) => {
		calls.push(input);
		return { ok: true };
	},
});
const connector: ToolSet = { todoist: fakeTodoist };
const options = { toolCallId: "t", messages: [] };

describe("assistant tool safety", () => {
	test("reads are reads, everything else is a change", () => {
		expect(isReadCall("todoist", { action: "list_tasks" })).toBe(true);
		expect(isReadCall("todoist", { action: "delete_task" })).toBe(false);
		expect(isReadCall("vercel", {})).toBe(true);
		expect(isReadCall("vercel", { action: "redeploy" })).toBe(false);
		expect(isReadCall("unknown_tool", { action: "list" })).toBe(false);
	});

	test("the run can read but never change on its own", async () => {
		calls.length = 0;
		const collected = {
			alerts: [] as Alert[],
			actions: [] as ProposedAction[],
		};
		const tools = assistantTools(connector, collected);
		await tools.todoist?.execute?.({ action: "list_tasks" }, options);
		const blocked = await tools.todoist?.execute?.(
			{ action: "create_task", content: "x" },
			options,
		);
		expect(calls).toEqual([{ action: "list_tasks" }]);
		expect(blocked).toMatchObject({ blocked: true });
	});

	test("proposals are checked against the real tool and only recorded", async () => {
		calls.length = 0;
		const collected = {
			alerts: [] as Alert[],
			actions: [] as ProposedAction[],
		};
		const tools = assistantTools(connector, collected);
		const bad = await tools.propose_action?.execute?.(
			{
				tool: "todoist",
				input: { action: "fly" },
				title: "t",
				why: "w",
				summary: "s",
				dedupeKey: "k",
			},
			options,
		);
		expect(bad).toMatchObject({ ok: false });
		const read = validateProposal(connector, "todoist", {
			action: "list_tasks",
		});
		expect(read.ok).toBe(false);
		await tools.propose_action?.execute?.(
			{
				tool: "todoist",
				input: { action: "create_task", content: "Send Q4 numbers" },
				title: "Add task",
				why: "Asked by email",
				summary: "Creates a task",
				dedupeKey: "gmail:1:task",
			},
			options,
		);
		expect(calls).toEqual([]);
		expect(collected.actions).toHaveLength(1);
		expect(JSON.parse(collected.actions[0]?.input ?? "null")).toEqual({
			action: "create_task",
			content: "Send Q4 numbers",
		});
	});
});
