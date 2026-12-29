import { describe, expect, test } from "bun:test";
import { momentOf, talkTools, workingOn } from "./talk";

const options = { toolCallId: "t", messages: [] };

describe("the assistant in the conversation", () => {
	test("a time on the user's clock", () => {
		const iso = (local: string, zone: string) =>
			new Date(momentOf(local, zone) ?? 0).toISOString();
		expect(iso("2026-12-30T09:00", "Africa/Lagos")).toBe(
			"2026-12-30T08:00:00.000Z",
		);
		expect(iso("2026-07-01T09:30", "America/New_York")).toBe(
			"2026-07-01T13:30:00.000Z",
		);
		// The day the clocks change, before and after it.
		expect(iso("2026-03-08T01:30", "America/New_York")).toBe(
			"2026-03-08T06:30:00.000Z",
		);
		expect(iso("2026-03-08T03:30", "America/New_York")).toBe(
			"2026-03-08T07:30:00.000Z",
		);
		// Only a day: in the morning.
		expect(iso("2026-12-30", "UTC")).toBe("2026-12-30T09:00:00.000Z");
		expect(momentOf("next friday", "UTC")).toBeNull();
	});

	test("says what it is doing", () => {
		expect(workingOn("gmail")).toBe("Reading Gmail");
		expect(
			workingOn("linear__list_issues", [{ id: "linear", name: "Linear" }]),
		).toBe("Checking Linear");
		expect(workingOn("something")).toBe("Working");
	});

	test("changes only what was asked for, and plans work ahead", async () => {
		const changes: unknown[] = [];
		const tasks: Array<Record<string, unknown>> = [];
		const tools = talkTools({
			timezone: "UTC",
			canWatch: true,
			minWatchHours: 2,
			notes: "",
			adjust: async (change) => changes.push(change),
			addTask: async (task) => tasks.push(task),
		});
		await tools.change_schedule?.execute?.({ brief_time: "08:00" }, options);
		await tools.watch_for?.execute?.({ notes: "failing deploys" }, options);
		expect(changes).toEqual([
			{ briefTime: "08:00" },
			{ notes: "failing deploys" },
		]);
		const late = await tools.schedule_work?.execute?.(
			{ title: "x", instruction: "y", at: "2020-01-01T09:00" },
			options,
		);
		expect(late).toMatchObject({ ok: false });
		await tools.schedule_work?.execute?.(
			{
				title: "Merged this week",
				instruction: "Sum up merged pull requests.",
				at: "2099-01-02T16:00",
				repeat: "weekly",
			},
			options,
		);
		expect(tasks).toHaveLength(1);
		expect(tasks[0]).toMatchObject({
			isAgentTask: true,
			recurring: true,
			recurrenceRule: "FREQ=WEEKLY",
			dueDate: Date.UTC(2099, 0, 2, 16),
		});
	});

	test("a refused change is told, not hidden", async () => {
		const tools = talkTools({
			timezone: "UTC",
			canWatch: false,
			minWatchHours: null,
			notes: "",
			adjust: async () => {
				throw { data: { message: "Upgrade to turn it on." } };
			},
			addTask: async () => null,
		});
		expect(
			await tools.change_schedule?.execute?.({ on: true }, options),
		).toEqual({ ok: false, error: "Upgrade to turn it on." });
	});
});
