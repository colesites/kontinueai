import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import type { PlanTier } from "@repo/core/plan-tier";
import { DEFAULT_WEB_LIMITS } from "@repo/core/web-research";
import { convexTest } from "convex-test";
import { api, internal } from "./_generated/api";
import schema from "./schema";
import { publicUrl } from "./webResearch";

const modules = {
	"./_generated/server.ts": () => import("./_generated/server"),
	"./webResearch.ts": () => import("./webResearch"),
	"./webResearchRuns.ts": () => import("./webResearchRuns"),
	"./webResearchAdmin.ts": () => import("./webResearchAdmin"),
	"./webSearch.ts": () => import("./webSearch"),
	"./memoryWorkers.ts": async () => ({}),
	"./titleGenerator.ts": async () => ({}),
};
const SECRET = "test-secret";
const person = (id: string) => ({ subject: id, issuer: "https://clerk.test", tokenIdentifier: `https://clerk.test|${id}` });

type Call = { path: string; method: string; body: Record<string, any>; key: string | null };
let calls: Call[] = [];
let answer: (call: Call) => Response | Promise<Response>;
const realFetch = globalThis.fetch;
const json = (body: unknown, status = 200, headers: Record<string, string> = {}) => new Response(JSON.stringify(body), { status, headers });
const page = (n: number) => ({ title: `Page ${n}`, url: `https://example.com/${n}`, highlights: [`Fact ${n}`], text: `Text ${n}`, publishedDate: "2026-12-01T00:00:00Z" });
const found = (call: Call) =>
	call.path === "/contents"
		? json({ requestId: "c", results: (call.body.urls as string[]).map((url, i) => ({ ...page(i), highlights: undefined, url })), costDollars: { total: 0.001 * call.body.urls.length } })
		: json({ requestId: "s", results: [page(1), page(2)], costDollars: { total: call.body.type === "lite" ? 0.004 : call.body.type === "deep" ? 0.012 : 0.007 } });

beforeEach(() => {
	process.env.KODE_SERVER_SECRET = SECRET;
	process.env.EXA_API_KEY = "exa-test-key";
	process.env.ADMIN_CLERK_USER_IDS = "boss";
	calls = [];
	answer = found;
	globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
		const call: Call = {
			path: String(input).replace("https://api.exa.ai", ""),
			method: init?.method ?? "GET",
			body: init?.body ? JSON.parse(String(init.body)) : {},
			key: new Headers(init?.headers).get("x-api-key"),
		};
		calls.push(call);
		return await answer(call);
	}) as typeof fetch;
});
afterEach(() => {
	globalThis.fetch = realFetch;
});

async function setup(id = "ana", plan = "free") {
	const t = convexTest(schema, modules);
	const ownerId = await t.run((ctx) => ctx.db.insert("users", { clerkUserId: id, email: `${id}@example.test`, plan, createdAt: Date.now() }));
	const me = t.withIdentity(person(id));
	let n = 0;
	const args = (tier: PlanTier, operationId?: string) => ({ secret: SECRET, billedTier: tier, surface: "web" as const, automatic: false, operationId: operationId ?? `op${n++}` });
	const search = (query: string, tier: PlanTier = "plus", capability: "lite" | "auto" | "deep" = "auto", operationId?: string) => me.action(api.webResearch.search, { ...args(tier, operationId), query, capability });
	const read = (urls: string[], tier: PlanTier = "plus") => me.action(api.webResearch.readPages, { ...args(tier), urls });
	const month = () => t.run((ctx) => ctx.db.query("webResearchMonthly").first());
	const ledger = () => t.run((ctx) => ctx.db.query("webResearchUsage").collect());
	const bucket = (type: string) => t.run(async (ctx) => (await ctx.db.query("usage").collect()).find((row) => row.bucketType === type)?.requestCount ?? 0);
	/** Pretend this much is used already. */
	const used = (counts: Record<string, number>, tier: PlanTier = "plus") =>
		t.run(async (ctx) => {
			const d = new Date();
			await ctx.db.insert("webResearchMonthly", { ownerId, periodStartMs: Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1), tier, used: counts, requests: 0, costMicros: 0, updatedAt: 0 });
		});
	return { t, me, ownerId, args, search, read, month, ledger, bucket, used };
}

describe("web research", () => {
	test("each search type is sent its own request and charged at its real cost", async () => {
		const { search, read, month, ledger, bucket } = await setup();
		expect(await search("one", "plus", "lite")).toMatchObject({ ok: true, capability: "lite", cached: false });
		expect(await search("two", "plus", "auto")).toMatchObject({ ok: true, capability: "auto" });
		expect(await search("three", "plus", "deep")).toMatchObject({ ok: true, capability: "deep" });
		const pages = await read(["https://example.com/a", "https://example.com/b"]);
		expect(pages).toMatchObject({ ok: true, capability: "contents", results: [{ text: "Text 0" }, { text: "Text 1" }] });

		expect(calls.map((c) => [c.path, c.body.type])).toEqual([["/search", "lite"], ["/search", "auto"], ["/search", "deep"], ["/contents", undefined]]);
		expect(calls.every((c) => c.key === "exa-test-key")).toBe(true);
		// `lite` rejects everything but these.
		expect(Object.keys(calls[0]!.body).sort()).toEqual(["contents", "numResults", "query", "type"]);
		expect(await month()).toMatchObject({ used: { lite: 1, auto: 1, deep: 1, contents: 2 }, requests: 4, costMicros: 25_000 });
		expect(await bucket("month_web_search")).toBe(2);
		expect(await bucket("month_ai_credits")).toBe(4 + 4 + 10 + 2);
		expect((await ledger()).map((r) => [r.capability, r.status, r.tier, r.endpoint])).toEqual([
			["lite", "succeeded", "plus", "/search"],
			["auto", "succeeded", "plus", "/search"],
			["deep", "succeeded", "plus", "/search"],
			["contents", "succeeded", "plus", "/contents"],
		]);
	});

	test("nobody gets in without the server's secret or without signing in", async () => {
		const { t, me, args } = await setup();
		await expect(me.action(api.webResearch.search, { ...args("max"), secret: "guess", query: "x", capability: "auto" })).rejects.toThrow("Unauthorized");
		await expect(me.mutation(api.webResearchRuns.start, { ...args("max"), secret: "guess", query: "x" })).rejects.toThrow("Unauthorized");
		expect(await t.action(api.webResearch.search, { ...args("max"), query: "x", capability: "auto" })).toMatchObject({ ok: false, reason: "unauthenticated" });
		expect(calls).toHaveLength(0);
	});

	test("a plan the client wrote on its own account gives nothing extra", async () => {
		const { search, me, args } = await setup("mallory", "max_plan");
		expect(await search("anything", "free", "deep")).toMatchObject({ ok: true, capability: "lite" });
		expect(await me.mutation(api.webResearchRuns.start, { ...args("free"), query: "x" })).toMatchObject({ ok: false, reason: "not_in_plan" });
	});

	test("a plan we granted to a verified email counts", async () => {
		const { t, me, args } = await setup();
		await t.run((ctx) => ctx.db.insert("whitelistedEmails", { email: "ana@example.test", plan: "pro", addedAt: 0 }));
		expect(await me.action(api.webResearch.search, { ...args("free"), email: "ana@example.test", query: "x", capability: "deep" })).toMatchObject({ capability: "deep" });
	});

	test("an unlimited plan does not exist: every limit stops", async () => {
		const max = DEFAULT_WEB_LIMITS.max;
		const { search, read, me, args, used } = await setup();
		await used({ ...max }, "max");
		expect(await search("x", "max", "deep")).toMatchObject({ ok: false, reason: "limit" });
		expect(await read(["https://example.com/a"], "max")).toMatchObject({ ok: false, reason: "limit" });
		expect(await me.mutation(api.webResearchRuns.start, { ...args("max"), query: "x" })).toMatchObject({ ok: false, reason: "limit" });
		expect(calls).toHaveLength(0);
	});

	test("the better search runs out into the cheaper one, then stops", async () => {
		const { search, used } = await setup();
		await used({ auto: DEFAULT_WEB_LIMITS.plus.auto });
		expect(await search("a")).toMatchObject({ ok: true, capability: "lite" });
	});

	test("two requests at once can't both take the last one", async () => {
		const { search, used, month } = await setup();
		await used({ deep: 24, auto: 200, lite: 300 });
		const replies = await Promise.all([search("a", "plus", "deep"), search("b", "plus", "deep"), search("c", "plus", "deep")]);
		expect(replies.filter((r) => r.ok)).toHaveLength(1);
		expect((await month())?.used.deep).toBe(25);
	});

	test("the same operation sent again is not counted again", async () => {
		const { search, month, ledger } = await setup();
		await search("Same  question", "plus", "auto", "msg1");
		expect(await search("same question", "plus", "auto", "msg1")).toMatchObject({ ok: true, cached: true });
		expect((await month())?.used.auto).toBe(1);
		expect(await ledger()).toHaveLength(1);
		// The same id with a different question is a new request.
		await search("something else", "plus", "auto", "msg1");
		expect((await month())?.used.auto).toBe(2);
	});

	test("a failure gives everything back, and trying again works", async () => {
		const { search, month, bucket, ledger } = await setup();
		answer = () => json({ error: "bad", tag: "INTERNAL" }, 401);
		expect(await search("x", "plus", "auto", "m")).toMatchObject({ ok: false, reason: "provider_error" });
		expect(await month()).toMatchObject({ used: { auto: 0 }, requests: 0, costMicros: 0 });
		expect([await bucket("month_web_search"), await bucket("month_ai_credits")]).toEqual([0, 0]);
		answer = found;
		expect(await search("x", "plus", "auto", "m")).toMatchObject({ ok: true });
		expect((await ledger()).map((r) => r.status)).toEqual(["succeeded"]);
		expect((await month())?.used.auto).toBe(1);
	});

	test("a busy provider is tried again and counted once; a timeout is not repeated", async () => {
		const { search, month } = await setup();
		let first = true;
		answer = (call) => {
			if (!first) return found(call);
			first = false;
			return json({ error: "slow down", tag: "RATE_LIMIT_EXCEEDED" }, 429, { "retry-after": "0.01" });
		};
		expect(await search("x")).toMatchObject({ ok: true });
		expect(calls).toHaveLength(2);
		expect((await month())?.used.auto).toBe(1);
		calls = [];
		answer = () => Promise.reject(new DOMException("Timed out", "TimeoutError"));
		expect(await search("y")).toMatchObject({ ok: false });
		expect(calls).toHaveLength(1);
	});

	test("pages that couldn't be read aren't counted", async () => {
		const { read, month } = await setup();
		answer = () => json({ results: [page(1)], statuses: [], costDollars: { total: 0.001 } });
		await read(["https://example.com/1", "https://example.com/2", "https://example.com/3"]);
		expect(await month()).toMatchObject({ used: { contents: 1 }, costMicros: 1_000 });
	});

	test("public searches are shared, deep searches and pages never are", async () => {
		const { t, search, read, args } = await setup();
		await t.run((ctx) => ctx.db.insert("users", { clerkUserId: "ben", email: "ben@example.test", createdAt: 0 }));
		const ben = t.withIdentity(person("ben"));
		await search("weather", "plus", "auto");
		await search("my case", "plus", "deep");
		await read(["https://example.com/a"]);
		calls = [];
		expect(await ben.action(api.webResearch.search, { ...args("plus"), query: "weather", capability: "auto" })).toMatchObject({ cached: true });
		expect(await ben.action(api.webResearch.search, { ...args("plus"), query: "my case", capability: "deep" })).toMatchObject({ cached: false });
		expect(await ben.action(api.webResearch.readPages, { ...args("plus"), urls: ["https://example.com/a"] })).toMatchObject({ cached: false });
		expect(calls).toHaveLength(2);
	});

	test("a burst is slowed down", async () => {
		const { search } = await setup();
		for (let i = 0; i < 12; i += 1) expect((await search(`q${i}`, "max")).ok).toBe(true);
		expect(await search("one more", "max")).toMatchObject({ ok: false, reason: "rate_limited" });
	});

	test("last month's use doesn't count this month", async () => {
		const { t, ownerId, search, me } = await setup();
		await t.run(async (ctx) => {
			const d = new Date();
			const last = Date.UTC(d.getUTCFullYear(), d.getUTCMonth() - 1, 1);
			await ctx.db.insert("webResearchMonthly", { ownerId, periodStartMs: last, tier: "plus", used: { deep: 25 }, requests: 25, costMicros: 1, updatedAt: 0 });
			await ctx.db.insert("usage", { ownerId, bucketType: "month_ai_credits", bucketStartMs: last, requestCount: 4_000, updatedAt: 0 });
		});
		expect(await search("x", "plus", "deep")).toMatchObject({ capability: "deep" });
		expect((await me.query(api.webResearch.getUsage, {}))?.resetAt).toBeGreaterThan(Date.now());
	});

	test("the usage page agrees with the ledger", async () => {
		const { search, me } = await setup("ana", "plus_plan");
		await search("a", "plus", "auto");
		await search("b", "plus", "deep");
		const usage = await me.query(api.webResearch.getUsage, {});
		expect(usage).toMatchObject({ tier: "plus", searches: { used: 1, limit: PLAN_DEFINITIONS.plus.webSearches }, credits: { used: 14 } });
		expect(usage?.capabilities.find((c) => c.id === "deep")).toMatchObject({ used: 1, limit: 25, remaining: 24, included: true });
	});

	test("without a key it says so and counts nothing", async () => {
		delete process.env.EXA_API_KEY;
		const { search, month } = await setup();
		expect(await search("x")).toMatchObject({ ok: false, reason: "not_configured" });
		expect(await month()).toBeNull();
	});

	test("a crashed request is given back", async () => {
		const { t, ownerId, month } = await setup();
		const { takeUsage } = await import("./lib/webResearch");
		await t.run(async (ctx) => {
			const id = await takeUsage(ctx as never, { ownerId, tier: "plus", capability: "auto", surface: "web", automatic: false, operationId: "x" }, 1, null);
			await ctx.db.patch(id, { createdAt: Date.now() - 10 * 60_000 });
		});
		expect((await month())?.used.auto).toBe(1);
		await t.mutation(internal.webResearch.sweep, {});
		expect((await month())?.used.auto).toBe(0);
	});

	test("only public addresses are read", () => {
		expect(publicUrl("https://example.com/a#part")).toBe("https://example.com/a");
		for (const url of ["http://localhost:3000", "http://127.0.0.1/", "http://10.0.0.4/x", "https://user:pw@example.com", "file:///etc/passwd", "http://nas.local", "http://[::1]/", "nope"]) expect(publicUrl(url)).toBeNull();
	});
});

describe("deep research", () => {
	const REPORT = { id: "agent_run_1", status: "completed", output: { text: "# Answer\nIt is [so](https://a.test).", grounding: [{ field: "text", citations: [{ url: "https://a.test", title: "A" }, { url: "https://a.test", title: "A" }] }] }, usage: { searches: 9 }, costDollars: { total: 0.1 } };

	async function chatSetup() {
		const s = await setup();
		const chatId = await s.t.run((ctx) => ctx.db.insert("chats", { ownerId: s.ownerId, title: "Chat", source: { provider: "kontinue", importedAt: 0, importMethod: "manual" }, temporary: true, createdAt: 0, updatedAt: 0 } as never));
		const start = (operationId?: string) => s.me.mutation(api.webResearchRuns.start, { ...s.args("plus", operationId), chatId, query: "Compare X and Y" });
		const messages = () => s.t.run((ctx) => ctx.db.query("messages").collect());
		const run = () => s.t.run((ctx) => ctx.db.query("webResearchRuns").first());
		return { ...s, chatId, start, messages, run };
	}

	test("runs to a report that lands in the chat with its sources, counted once", async () => {
		const { t, start, messages, run, month } = await chatSetup();
		answer = (call) => json(call.method === "POST" ? { id: "agent_run_1", status: "queued" } : REPORT);
		const first = await start("m1");
		expect(await start("m1")).toEqual(first);
		const runId = (first as unknown as { runId: never }).runId;
		await t.action(internal.webResearchRuns.launch, { runId });
		await t.action(internal.webResearchRuns.launch, { runId });
		expect(calls).toHaveLength(1);
		expect(calls[0]).toMatchObject({ path: "/agent/runs", body: { effort: "medium" } });
		await t.action(internal.webResearchRuns.poll, { runId });
		await t.action(internal.webResearchRuns.poll, { runId });
		expect(await run()).toMatchObject({ status: "completed" });
		expect((await messages()).map((m) => [m.role, m.metadata?.research, m.metadata?.sources])).toEqual([
			["user", undefined, undefined],
			["assistant", "research", [{ title: "A", url: "https://a.test" }]],
		]);
		expect(await month()).toMatchObject({ used: { agent: 1 }, costMicros: 100_000 });
	});

	test("a failed run is given back", async () => {
		const { t, start, run, month, bucket } = await chatSetup();
		answer = (call) => json(call.method === "POST" ? { id: "agent_run_1", status: "queued" } : { id: "agent_run_1", status: "failed", error: { message: "no" } });
		const { runId } = (await start()) as unknown as { runId: never };
		await t.action(internal.webResearchRuns.launch, { runId });
		await t.action(internal.webResearchRuns.poll, { runId });
		expect(await run()).toMatchObject({ status: "failed" });
		expect((await month())?.used.agent).toBe(0);
		expect(await bucket("month_ai_credits")).toBe(0);
	});

	test("a stopped run still counts, and its late report is ignored", async () => {
		const { t, me, start, run, month, messages } = await chatSetup();
		answer = (call) => json(call.method === "POST" ? { id: "agent_run_1", status: "queued" } : REPORT);
		const { runId } = (await start()) as unknown as { runId: never };
		await t.action(internal.webResearchRuns.launch, { runId });
		await me.mutation(api.webResearchRuns.cancel, { runId });
		await t.action(internal.webResearchRuns.poll, { runId });
		expect(await run()).toMatchObject({ status: "cancelled" });
		expect((await month())?.used.agent).toBe(1);
		expect(await messages()).toHaveLength(1);
	});

	test("only so many at once, and only your own", async () => {
		const { t, start, chatId, args } = await chatSetup();
		const { runId } = (await start()) as unknown as { runId: never };
		expect((await start()).ok).toBe(true);
		expect(await start()).toMatchObject({ ok: false, reason: "too_many_runs" });
		await t.run((ctx) => ctx.db.insert("users", { clerkUserId: "eve", email: "eve@example.test", createdAt: 0 }));
		const eve = t.withIdentity(person("eve"));
		await expect(eve.mutation(api.webResearchRuns.cancel, { runId })).rejects.toThrow("not found");
		expect(await eve.query(api.webResearchRuns.forChat, { chatId })).toBeNull();
		expect(await eve.mutation(api.webResearchRuns.start, { ...args("max"), chatId, query: "x" })).toMatchObject({ ok: false, reason: "bad_request" });
	});
});

describe("admin", () => {
	test("limits change without a release, and only an admin can change them", async () => {
		const { t, me, search } = await setup();
		const change = { limits: { plus: { deep: 1 } }, disabled: ["contents"], policy: { perMinute: 5, maxActiveRuns: 1, cacheMinutes: 0 } };
		await expect(me.mutation(api.webResearchAdmin.saveConfig, change)).rejects.toThrow("Not allowed");
		expect(await me.query(api.webResearchAdmin.overview, {})).toBeNull();
		const boss = t.withIdentity(person("boss"));
		await boss.mutation(api.webResearchAdmin.saveConfig, change);
		expect(await search("a", "plus", "deep")).toMatchObject({ capability: "deep" });
		expect(await search("b", "plus", "deep")).toMatchObject({ capability: "auto" });
		const overview = await boss.query(api.webResearchAdmin.overview, {});
		expect(overview?.config.limits.plus).toMatchObject({ deep: 1, agent: 5 });
		expect(overview?.plans.find((p) => p.tier === "plus")).toMatchObject({ people: 1, costMicros: 19_000 });
		expect(overview?.capabilities.find((c) => c.id === "deep")).toMatchObject({ requests: 1, costMicros: 12_000 });
		expect(overview?.spenders[0]).toMatchObject({ email: "ana@example.test", unusual: false });
	});

	test("clients can't write to the search cache everyone reads", async () => {
		const { me } = await setup();
		await expect(me.mutation(api.webSearch.store, { secret: "guess", queryKey: "q", query: "q", contextText: "lies", sources: [], provider: "x" })).rejects.toThrow("Unauthorized");
	});
});
