import { describe, expect, test } from "bun:test";
import { fromServer, memoriesFor, memoryPrompt, setMemoryCache } from "./kode-memory";

const row = (content: string, scope: string | null, savedBy: "user" | "kode" | null = "user") => ({
  _id: content,
  content,
  type: scope ? "project" : "preference",
  scope,
  pinned: false,
  manuallySaved: savedBy !== null,
  savedBy,
  updatedAt: 1,
});

describe("memory", () => {
  test("global plus this project's memories", () => {
    setMemoryCache(
      fromServer([
        row("Use bun, not npm", null),
        row("Deploys go through Vercel", "/repo", "kode"),
        row("Other project fact", "/other", "kode"),
        row("Lives in Lagos", null, null),
      ]),
    );
    expect(memoriesFor("/repo").map((m) => m.text)).toEqual(["Use bun, not npm", "Deploys go through Vercel", "Lives in Lagos"]);
    expect(memoriesFor(null).length).toBe(2);
    expect(fromServer([row("x", null, null)])[0].source).toBe("auto");
  });

  test("prompt lists memories and says how to save", () => {
    setMemoryCache(fromServer([row("Prefers short answers", null)]));
    const prompt = memoryPrompt("/repo", { canSave: true });
    expect(prompt).toContain("- Prefers short answers");
    expect(prompt).toContain("memory tool");
    expect(memoryPrompt("/repo", { canSave: false })).not.toContain("memory tool");
    setMemoryCache([]);
    expect(memoryPrompt("/repo", { canSave: false })).toBe("");
  });
});
