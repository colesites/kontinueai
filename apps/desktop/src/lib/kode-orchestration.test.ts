import { expect, test } from "bun:test";
import { saveSubagentRun, type SubagentRecord } from "./kode-orchestration";
import { getCliSession } from "./kode-cli";
import { getSubagentLinks } from "./kode-subagent-links";

const record: SubagentRecord = {
  title: "Fix it · M", prompt: "Fix it", modelId: "cli:codex:m", modelName: "M", parentChatId: "parent", root: "/trees/a",
  reply: "Did it.", steps: [{ id: "1", name: "Read", args: {}, description: "Read a", state: "done" }], todos: [], session: ["codex", "s1"],
};

test("a sub-agent's chat holds its task and work, under the chat that asked", async () => {
  const saved: { role: string; content: string; todos?: unknown }[] = [];
  const web = new Map<string, string>();
  const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: { getItem: (k: string) => web.get(k) ?? null, setItem: (k: string, v: string) => web.set(k, v) } });
  try {
    const chatId = await saveSubagentRun(record, {
      ensureFolder: (path: string) => `folder:${path}`,
      createKodeChatRecord: async ({ projectId }: { projectId?: string | null }) => `chat in ${projectId}`,
      addMessageRecord: async (message: { role: string; content: string }) => void saved.push(message),
    } as unknown as Parameters<typeof saveSubagentRun>[1]);
    expect(chatId).toBe("chat in folder:/trees/a");
    expect(getSubagentLinks()[chatId]).toEqual({ parentChatId: "parent", model: "M", root: "/trees/a" });
    expect(getCliSession(chatId, "codex")).toBe("s1");
    expect(saved.map((message) => message.role)).toEqual(["user", "assistant"]);
    expect(saved[1].content).toContain("Did it.");
    expect(saved[1].content).toContain("```kode-steps");
    expect(saved[1].todos).toBeUndefined();
  } finally {
    if (original) Object.defineProperty(globalThis, "localStorage", original);
    else Reflect.deleteProperty(globalThis, "localStorage");
  }
});
