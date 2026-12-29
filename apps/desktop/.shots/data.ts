const now = Date.now(); const m = 60_000, h = 60 * m, d = 24 * h;
const chat = (id: string, title: string, ago: number, extra = {}) => ({ _id: id, title, createdAt: now - ago - h, updatedAt: now - ago, lastMessageAt: now - ago, ...extra });
export const kodeChats = [
  chat("k1", "Add Apple Pay to checkout", 1 * m),
  chat("k2", "Fix double charge on retry", 6 * m, { importSource: { provider: "claude_code", sessionId: "s1", projectPath: "/Users/ada/code/acme-store", importedAt: now - 20 * m } }),
  chat("k3", "Speed up product search", 34 * m),
  chat("k4", "Upgrade to React 19", 3 * h, { importSource: { provider: "codex", sessionId: "s2", projectPath: "/Users/ada/code/acme-store", importedAt: now - 3 * h } }),
  chat("k5", "Rate-limit the public API", 9 * m),
  chat("k6", "Webhook retries with backoff", 5 * h),
  chat("k7", "Offline cart on Android", 1 * d),
  chat("k8", "Push notification deep links", 2 * d),
  chat("b1", "Patch", 42 * m), chat("b2", "Iris", 2 * h), chat("b3", "Relay", 12 * m),
];
const steps = (list: any[]) => "```kode-steps\n" + JSON.stringify(list) + "\n```\n\n";
export const TASK = "Review the Apple Pay plan and build each part";
const msgs: Record<string, any[]> = {
  k1: [
    { _id: "m1", chatId: "k1", role: "user", order: 1, createdAt: now - 6 * m, content: "Add Apple Pay to checkout. Have Codex write the payment intent API, Cursor build the button, and Antigravity cover it with tests. You review and merge." },
    { _id: "m2", chatId: "k1", role: "assistant", order: 2, createdAt: now - 5 * m, metadata: { model: "cli:claude:claude-opus-5-6", todos: [ { title: "Read the checkout flow", status: "completed" }, { title: "Split the work into worktrees", status: "completed" }, { title: "Review each branch", status: "in_progress" }, { title: "Run the full checkout suite", status: "pending" } ] }, content: steps([
      { id: "a", name: "read_file", description: "Read src/checkout/PaymentStep.tsx", state: "done", args: { path: "src/checkout/PaymentStep.tsx" } },
      { id: "b", name: "read_file", description: "Read src/server/payments.ts", state: "done", args: { path: "src/server/payments.ts" } },
      { id: "c", name: "run_command", description: "bun test checkout", state: "done", args: { command: "bun test checkout" }, result: "42 pass" },
    ]) + "Checkout already creates a payment intent, so Apple Pay can reuse it. I split the work in three, each in its own worktree so nobody edits the same files." },
  ],
  k2: [
    { _id: "n1", chatId: "k2", role: "user", order: 1, createdAt: now - 26 * m, content: "Customers get charged twice when the network drops during checkout. Find out why and fix it." },
    { _id: "n2", chatId: "k2", role: "assistant", order: 2, createdAt: now - 24 * m, metadata: { model: "cli:claude:claude-opus-5-6" }, content: "The retry sends a new request without an idempotency key, so the payment provider treats it as a second order. I'll reuse one key per cart." },
    { _id: "n3", chatId: "k2", role: "user", order: 3, createdAt: now - 8 * m, content: "Continue." },
    { _id: "n4", chatId: "k2", role: "assistant", order: 4, createdAt: now - 7 * m, metadata: { model: "cli:codex:gpt-6.3-astra" }, content: steps([
      { id: "a", name: "edit_file", description: "Edited src/server/payments.ts", state: "done", args: { path: "src/server/payments.ts", old_string: "createIntent(cart)", new_string: "createIntent(cart, { idempotencyKey: cart.id })" } },
      { id: "c", name: "run_command", description: "bun test payments", state: "done", args: { command: "bun test payments" }, result: "18 pass" },
    ]) + "Picked up where Claude Code stopped. Each cart now sends **one idempotency key**, so a retry returns the first charge instead of making another. 18 tests pass." },
  ],
};
msgs.b3 = [
  { _id: "r1", chatId: "b3", role: "user", order: 1, createdAt: now - 14 * m, content: "New error in production: checkout fails for carts with a gift card and free shipping. 23 customers in the last hour." },
  { _id: "r2", chatId: "b3", role: "assistant", order: 2, createdAt: now - 12 * m, metadata: { model: "cli:claude:claude-opus-5-6" }, content: steps([
    { id: "a", name: "read_file", description: "Read src/checkout/totals.ts", state: "done", args: { path: "src/checkout/totals.ts" } },
    { id: "b", name: "edit_file", description: "Edited src/checkout/totals.ts", state: "done", args: { path: "src/checkout/totals.ts", old_string: "return subtotal - giftCard + shipping", new_string: "return Math.max(0, subtotal + shipping - giftCard)" } },
    { id: "c", name: "run_command", description: "bun test totals", state: "done", args: { command: "bun test totals" }, result: "31 pass" },
  ]) + "Found it. A gift card larger than the cart made the total **negative**, and the payment provider rejects that.\n\nTotals now stop at zero. I added a test for this cart, all 31 pass, and the fix is on `fix/gift-card-total`, ready for you to review." },
];
const recent = Object.fromEntries(Object.entries(msgs).map(([k, v]) => [k, { messages: v, hasMore: false }]));
const empty: any[] = []; const none = { messages: empty, hasMore: false };
const usage = { plan: "pro", session: { used: 24, limit: 100, resetAt: now + 2 * h }, weekly: { used: 31, limit: 100, resetAt: now + 4 * d }, relaxed: { used: 0, limit: 0 }, creditsMicros: 0, credits: { balance: 0, autoUse: false, monthlyLimit: 0, monthSpent: 0, monthResetAt: now + 9 * d } };
const cu = { _id: "u1", clerkUserId: "u1", email: "ada@example.com", name: "Ada Mensah", plan: "pro", subscriptionStatus: "active" };
export function queries(name: string, args: any): any {
  switch (name) {
    case "kode:getUserChats": return kodeChats;
    case "kode:getRecentMessages": return recent[args.chatId] ?? none;
    case "kode:getMessages": return msgs[args.chatId] ?? empty;
    case "kodeUsage:getUsage": return usage;
    case "users:getCurrentUser": return cu;
    case "tasks:listTasks": return myTasks;
    case "assistant:attentionCount": return 0;
    case "users:getPersonalization": return null;
    default: return /list|get(User|Messages|MyLikes)/.test(name) ? empty : null;
  }
}

const at = (days: number, h = 0, mi = 0) => { const d = new Date(); d.setDate(d.getDate() + days); d.setHours(h, mi, 0, 0); return d.getTime(); };
const mk = (id: string, title: string, extra: any = {}) => ({ _id: id, title, priority: "medium", status: "todo", recurring: false, createdAt: at(-9), updatedAt: at(-2), ...extra });
const myTasks = [
  mk("t1", "Send the revised invoice to Northwind", { dueDate: at(-2, 9), priority: "urgent", reminderMinutesBefore: 60 }),
  mk("t2", "Review the checkout pull request", { dueDate: at(0, 23, 30), status: "in_progress", priority: "high" }),
  mk("t3", "Summarise my unread email", { dueDate: at(1, 9), isAgentTask: true, aiInstruction: "Summarise my unread email and list anything urgent.", recurring: true, recurrenceRule: "FREQ=DAILY" }),
  mk("t4", "Plan the January release", { dueDate: at(4), description: "Ask design about the new icons first." }),
  mk("t5", "Read about edge caching", { priority: "low" }),
  mk("t6", "Try the new image pipeline"),
  mk("t7", "Book flights", { status: "done", completedAt: at(-1) }),
];
