import { describe, expect, test } from "bun:test";
import { convexTest } from "convex-test";
import { api, internal } from "./_generated/api";
import schema from "./schema";

const modules = {
  "./_generated/server.ts": () => import("./_generated/server"),
  "./users.ts": () => import("./users"),
  "./chats.ts": () => import("./chats"),
};

const identity = (subject: string) => ({
  subject,
  issuer: "https://clerk.test",
  tokenIdentifier: `https://clerk.test|${subject}`,
});

describe("Convex security branches", () => {
  test("missing authentication rejects user synchronization", async () => {
    const t = convexTest(schema, modules);
    await expect(
      t.mutation(api.users.getOrCreateUser, {
        email: "anonymous@example.test",
      }),
    ).rejects.toThrow("Not authenticated");
  });

  test("server identity overrides attempts to supply another user ID", async () => {
    const t = convexTest(schema, modules);
    const asAttacker = t.withIdentity(identity("attacker"));
    const forgedArgs = {
      clerkUserId: "victim",
      email: "attacker@example.test",
    };
    await expect(
      asAttacker.mutation(api.users.getOrCreateUser, forgedArgs),
    ).rejects.toThrow("Unexpected field");

    await asAttacker.mutation(api.users.getOrCreateUser, {
      email: "attacker@example.test",
    });
    const current = await asAttacker.query(api.users.getCurrentUser, {});
    expect(current?.clerkUserId).toBe("attacker");
  });

  test("a person cannot give themselves a plan or a whitelisted address", async () => {
    process.env.KODE_SERVER_SECRET = "test-secret";
    const t = convexTest(schema, modules);
    await t.run((ctx) =>
      ctx.db.insert("whitelistedEmails", { email: "vip@example.test", plan: "max_plan", addedAt: Date.now() }),
    );
    const attacker = t.withIdentity(identity("attacker"));
    const forged = { email: "vip@example.test", plan: "max_plan", subscriptionStatus: "active" };
    // At sign-up, and again later.
    for (let round = 0; round < 2; round += 1) {
      await attacker.mutation(api.users.getOrCreateUser, forged);
      expect((await attacker.query(api.users.getCurrentUser, {}))?.plan).toBe("free");
    }
    await expect(
      attacker.mutation(api.users.syncBilling, { secret: "guess", plan: "max_plan" }),
    ).rejects.toThrow("Unauthorized");
    // The server names the address Clerk verified, so the borrowed one is worthless.
    await attacker.mutation(api.users.syncBilling, { secret: "test-secret", plan: "free", email: "attacker@example.test" });
    expect((await attacker.query(api.users.getCurrentUser, {}))?.plan).toBe("free");
  });

  test("the server's plan is saved, whitelist grants win, and a cancelled plan ends", async () => {
    process.env.KODE_SERVER_SECRET = "test-secret";
    const t = convexTest(schema, modules);
    await t.run((ctx) =>
      ctx.db.insert("whitelistedEmails", { email: "vip@example.test", plan: "max_plan", addedAt: Date.now() }),
    );
    const person = t.withIdentity(identity("person"));
    await person.mutation(api.users.getOrCreateUser, { email: "me@example.test" });
    const sync = (plan: string, email = "me@example.test") =>
      person.mutation(api.users.syncBilling, { secret: "test-secret", plan, email });
    expect(await sync("pro_plan")).toEqual({ plan: "pro_plan" });
    expect(await person.query(api.users.getCurrentUser, {})).toMatchObject({ plan: "pro_plan", subscriptionStatus: "active" });
    expect(await sync("free", "vip@example.test")).toEqual({ plan: "max_plan" });
    await sync("free");
    expect(await person.query(api.users.getCurrentUser, {})).toMatchObject({ plan: "free", subscriptionStatus: "inactive" });
  });

  test("plans the server never confirmed can be dropped", async () => {
    const t = convexTest(schema, modules);
    await t.run(async (ctx) => {
      await ctx.db.insert("users", { clerkUserId: "made-up", email: "a@x", plan: "max_plan", createdAt: 1 });
      await ctx.db.insert("users", { clerkUserId: "paying", email: "b@x", plan: "pro_plan", planVerifiedAt: 5, createdAt: 1 });
    });
    expect((await t.mutation(internal.users.dropUnverifiedPlans, { dryRun: true })).unverified).toBe(1);
    await t.mutation(internal.users.dropUnverifiedPlans, {});
    const plans = await t.run((ctx) => ctx.db.query("users").collect());
    expect(plans.map((user) => user.plan)).toEqual(["free", "pro_plan"]);
  });

  test("missing and foreign chats expose the same mutation error", async () => {
    const t = convexTest(schema, modules);
    const { foreignChatId, missingChatId } = await t.run(async (ctx) => {
      const now = Date.now();
      const ownerId = await ctx.db.insert("users", {
        clerkUserId: "owner",
        email: "owner@example.test",
        createdAt: now,
      });
      await ctx.db.insert("users", {
        clerkUserId: "attacker",
        email: "attacker@example.test",
        createdAt: now,
      });
      const foreignChatId = await ctx.db.insert("chats", {
        ownerId,
        title: "Private",
        createdAt: now,
        updatedAt: now,
        source: { provider: "test", importedAt: now, importMethod: "manual" },
      });
      const missingChatId = await ctx.db.insert("chats", {
        ownerId,
        title: "Deleted",
        createdAt: now,
        updatedAt: now,
        source: { provider: "test", importedAt: now, importMethod: "manual" },
      });
      await ctx.db.delete(missingChatId);
      return { foreignChatId, missingChatId };
    });
    const asAttacker = t.withIdentity(identity("attacker"));
    for (const chatId of [foreignChatId, missingChatId]) {
      await expect(
        asAttacker.mutation(api.chats.updateChatTitle, {
          chatId,
          title: "Probe",
        }),
      ).rejects.toThrow("Chat not found");
    }
  });
});
