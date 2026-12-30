import { describe, expect, test } from "bun:test";
import { convexTest } from "convex-test";
import { api, internal } from "./_generated/api";
import type { Id } from "./_generated/dataModel";
import { answerTo } from "./lib/assistantAnswers";
import schema from "./schema";

const modules = {
	"./_generated/server.ts": () => import("./_generated/server"),
	"./_generated/api.ts": () => import("./_generated/api"),
	"./assistant.ts": () => import("./assistant"),
	"./assistantChat.ts": () => import("./assistantChat"),
};
const who = (subject: string) => ({ subject, issuer: "https://clerk.test", tokenIdentifier: `https://clerk.test|${subject}` });
const ADA = who("ada");
const BO = who("bo");

async function start(plan = "pro") {
	const t = convexTest(schema, modules);
	await t.run(async (ctx) => {
		for (const [id, tier] of [["ada", plan], ["bo", "pro"]] as const) {
			await ctx.db.insert("users", { clerkUserId: id, email: `${id}@example.test`, plan: tier as "pro", createdAt: Date.now() });
		}
	});
	return { t, ada: t.withIdentity(ADA), bo: t.withIdentity(BO) };
}

const suggestion = {
	title: "Add “Send numbers” to Todoist",
	body: "Ada asked for them by Friday.",
	source: "todoist",
	tool: "todoist",
	input: '{"action":"create_task"}',
	summary: "Adds a task, due Friday.",
};

async function ask(ada: Awaited<ReturnType<typeof start>>["ada"], text: string, actions: (typeof suggestion)[] = []) {
	const { replyId } = await ada.mutation(api.assistantChat.say, { text, timezone: "Africa/Lagos" });
	const id = replyId as Id<"assistantItems">;
	expect(await ada.mutation(api.assistantChat.begin, { replyId: id })).not.toBeNull();
	await ada.mutation(api.assistantChat.finish, { replyId: id, body: `Answer to ${text}`, actions });
	return id;
}

describe("a short yes or no", () => {
	test("is only taken when it can mean one thing", () => {
		expect(answerTo("Yes, do it.", 1)).toBe("yes");
		expect(answerTo("ok", 1)).toBe("yes");
		expect(answerTo("Don’t", 1)).toBe("no");
		expect(answerTo("yes", 2)).toBeNull();
		expect(answerTo("both", 2)).toBe("yes");
		expect(answerTo("yes, all of them", 3)).toBe("yes");
		expect(answerTo("yes", 0)).toBeNull();
		expect(answerTo("yes but change the date to Monday", 1)).toBeNull();
	});
});

describe("the conversation", () => {
	test("your message, then an answer that is written as you watch", async () => {
		const { ada } = await start();
		const { replyId } = await ada.mutation(api.assistantChat.say, { text: " What needs me today? ", timezone: "Africa/Lagos" });
		const id = replyId as Id<"assistantItems">;
		let shown = (await ada.query(api.assistantChat.list, {})).items;
		expect(shown.map((one) => [one.kind, one.status, one.body])).toEqual([
			["user", "seen", "What needs me today?"],
			["reply", "running", ""],
		]);
		const given = await ada.mutation(api.assistantChat.begin, { replyId: id });
		expect(given?.turns).toEqual([{ who: "user", text: "What needs me today?" }]);
		expect(given?.context.timezone).toBe("Africa/Lagos");
		// Only one writes it.
		expect(await ada.mutation(api.assistantChat.begin, { replyId: id })).toBeNull();
		expect(await ada.mutation(api.assistantChat.write, { replyId: id, body: "Two things", working: "Reading Gmail" })).toBe(true);
		shown = (await ada.query(api.assistantChat.list, {})).items;
		expect(shown[1]).toMatchObject({ body: "Two things", working: "Reading Gmail" });
		await ada.mutation(api.assistantChat.finish, { replyId: id, body: "Two things need you.", actions: [suggestion] });
		shown = (await ada.query(api.assistantChat.list, {})).items;
		expect(shown.map((one) => [one.kind, one.status])).toEqual([["user", "seen"], ["reply", "new"], ["action", "pending"]]);
		expect(shown[1]?.working).toBeNull();
		// Apps from before the conversation see only what they know.
		expect((await ada.query(api.assistant.inbox, {})).map((one) => one.kind)).toEqual(["action"]);
	});

	test("yes runs the one suggestion on screen, no drops it", async () => {
		const { ada } = await start();
		await ask(ada, "Remind me about the numbers", [suggestion]);
		expect(await ada.mutation(api.assistantChat.say, { text: "yes" })).toEqual({ replyId: null });
		let action = (await ada.query(api.assistantChat.list, {})).items.find((one) => one.kind === "action");
		expect(action?.status).toBe("running");
		await ask(ada, "And one more", [{ ...suggestion, title: "Other" }]);
		await ada.mutation(api.assistantChat.say, { text: "no thanks" });
		action = (await ada.query(api.assistantChat.list, {})).items.filter((one) => one.kind === "action").pop();
		expect(action).toMatchObject({ title: "Other", status: "dismissed" });
	});

	test("an old suggestion isn't run by a later yes", async () => {
		const { ada } = await start();
		await ask(ada, "First", [suggestion]);
		await ask(ada, "Something else entirely");
		const { replyId } = await ada.mutation(api.assistantChat.say, { text: "yes" });
		expect(replyId).not.toBeNull();
		expect((await ada.query(api.assistantChat.list, {})).items.find((one) => one.kind === "action")?.status).toBe("pending");
	});

	test("answering one message says which it was", async () => {
		const { ada } = await start();
		const first = await ask(ada, "First");
		const { replyId } = await ada.mutation(api.assistantChat.say, { text: "Tell me more", about: first });
		const given = await ada.mutation(api.assistantChat.begin, { replyId: replyId as Id<"assistantItems"> });
		expect(given?.turns.at(-1)?.text).toBe('(About "Answer to First")\nTell me more');
		expect((await ada.query(api.assistantChat.list, {})).items.at(-2)?.about?.title).toBe("Answer to First");
	});

	test("stopping keeps what is there, and a try again starts over", async () => {
		const { t, ada } = await start();
		const { replyId } = await ada.mutation(api.assistantChat.say, { text: "Long one" });
		const id = replyId as Id<"assistantItems">;
		await ada.mutation(api.assistantChat.begin, { replyId: id });
		await ada.mutation(api.assistantChat.write, { replyId: id, body: "Half", working: "Thinking" });
		await ada.mutation(api.assistantChat.stop, { replyId: id });
		expect(await ada.mutation(api.assistantChat.write, { replyId: id, body: "Half and more", working: "Thinking" })).toBe(false);
		expect((await ada.query(api.assistantChat.list, {})).items.at(-1)).toMatchObject({ body: "Half", result: "Stopped", status: "seen" });
		const askedAt = await t.run(async (ctx) => (await ctx.db.get(id))?.askedAt);
		await new Promise((done) => setTimeout(done, 3));
		await ada.mutation(api.assistantChat.retry, { replyId: id });
		// The first try's clock says nothing about the second.
		await t.mutation(internal.assistantChat.giveUp, { replyId: id, askedAt: askedAt ?? 0 });
		expect((await ada.query(api.assistantChat.list, {})).items.at(-1)).toMatchObject({ body: "", status: "running" });
		await ada.mutation(api.assistantChat.fail, { replyId: id, why: "No connection." });
		expect((await ada.query(api.assistantChat.list, {})).items.at(-1)).toMatchObject({ status: "failed", result: "No connection." });
	});

	test("only changes the settings it was asked to", async () => {
		const { ada } = await start();
		await ada.mutation(api.assistantChat.say, { text: "hello", timezone: "Africa/Lagos" });
		const now = await ada.mutation(api.assistantChat.adjust, { enabled: true, briefTime: "08:15" });
		expect(now).toMatchObject({ enabled: true, briefTime: "08:15", briefEnabled: true });
		const kept = await ada.query(api.assistant.get, {});
		expect(kept?.settings.timezone).toBe("Africa/Lagos");
		expect(kept?.nextBriefAt).not.toBeNull();
	});

	test("nobody else can read or steer it, and a free plan can't start it", async () => {
		const { ada, bo } = await start();
		const mine = await ask(ada, "Private");
		expect((await bo.query(api.assistantChat.list, {})).items).toEqual([]);
		await expect(bo.mutation(api.assistantChat.retry, { replyId: mine })).rejects.toThrow();
		await expect(bo.mutation(api.assistantChat.say, { text: "yes", about: mine })).rejects.toThrow();
		const { ada: free } = await start("free");
		await expect(free.mutation(api.assistantChat.say, { text: "hi" })).rejects.toThrow();
	});

	test("clearing leaves nothing but what is running", async () => {
		const { ada } = await start();
		await ask(ada, "One", [suggestion]);
		await ada.mutation(api.assistantChat.say, { text: "Two" });
		await new Promise((done) => setTimeout(done, 3));
		await ada.mutation(api.assistantChat.clear, {});
		expect((await ada.query(api.assistantChat.list, {})).items.map((one) => one.status)).toEqual(["running"]);
	});
});
