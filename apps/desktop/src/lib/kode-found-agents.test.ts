import { describe, expect, test } from "bun:test";
import { DEFAULT_PROVIDERS } from "./app-settings";
import { type CliStatus, CLAUDE_LATEST_COMMAND, cliUpdateStep, cliVersionIssue, unlistedAgents, withFoundAgents } from "./kode-cli";

const installed = (...ids: string[]) => ids.map((instance) => ({ instance, installed: true }));
const start = { kodeProviders: DEFAULT_PROVIDERS, kodeAgentsSeen: [] as string[] };
const claude = DEFAULT_PROVIDERS[0];
const status = (more: Partial<CliStatus>): CliStatus[] => [
  { instance: "claude", provider: "claude", installed: true, version: "2.1.352", path: null, loggedIn: true, installMethod: "homebrew", updateCommand: "brew upgrade", error: null, ...more },
];

describe("agents found on this computer", () => {
  test("Gemini, OpenCode and Antigravity join the list, switched on", () => {
    const looking = unlistedAgents(start);
    expect(looking.map((agent) => agent.id)).toContain("antigravity");
    const next = withFoundAgents(start, looking, installed("claude", "gemini", "opencode"));
    expect(next?.kodeProviders.filter((agent) => agent.enabled).map((agent) => agent.id)).toEqual(["claude", "gemini", "opencode"]);
  });

  test("only once: removing or switching one off sticks", () => {
    const next = withFoundAgents(start, unlistedAgents(start), installed("gemini"));
    if (!next) throw new Error("nothing was found");
    const removed = { ...next, kodeProviders: next.kodeProviders.filter((agent) => agent.id !== "gemini") };
    expect(unlistedAgents(removed).map((agent) => agent.id)).not.toContain("gemini");
    expect(withFoundAgents(removed, unlistedAgents(removed), installed("gemini"))).toBeNull();
  });

  test("a choice made among Claude Code, Codex and Cursor is kept", () => {
    const chosen = { ...start, kodeProviders: DEFAULT_PROVIDERS.map((agent) => ({ ...agent, enabled: agent.id === "codex" })) };
    const next = withFoundAgents(chosen, [], installed("claude", "codex", "cursor"));
    expect(next?.kodeProviders.filter((agent) => agent.enabled).map((agent) => agent.id)).toEqual(["codex"]);
  });

  test("an agent you added yourself isn't added twice", () => {
    const own = { ...start, kodeProviders: [...DEFAULT_PROVIDERS, { ...claude, id: "my-gemini", kind: "acp" as const, preset: "gemini" as const, builtIn: false }] };
    expect(unlistedAgents(own).map((agent) => agent.id)).not.toContain("gemini");
  });
});

describe("models that need a newer agent", () => {
  test("5.6 needs Claude Code 2.1.354", () => {
    expect(cliVersionIssue("claude-opus-5-6", claude, status({}))).toContain("2.1.354");
    expect(cliVersionIssue("claude-sonnet-5-6", claude, status({ version: "2.1.354" }))).toBeNull();
    expect(cliVersionIssue("claude-opus-5-5", claude, status({}))).toBeNull();
  });

  test("Homebrew's stable Claude Code gets the command that switches it, others the Update button", () => {
    expect(cliUpdateStep(claude, status({ stableChannel: true }))?.command).toBe(CLAUDE_LATEST_COMMAND);
    expect(cliUpdateStep(claude, status({}))?.command).toBeNull();
    expect(cliUpdateStep(claude, status({ installed: false }))).toBeNull();
  });
});
