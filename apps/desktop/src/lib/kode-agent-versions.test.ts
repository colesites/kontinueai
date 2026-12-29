import { describe, expect, test } from "bun:test";
import { DEFAULT_PROVIDERS } from "./app-settings";
import { type CliStatus, CLAUDE_LATEST_COMMAND, cliUpdateStep, cliVersionIssue } from "./kode-cli";

const claude = DEFAULT_PROVIDERS[0];
const status = (more: Partial<CliStatus>): CliStatus[] => [
  { instance: "claude", provider: "claude", installed: true, version: "2.1.352", path: null, loggedIn: true, installMethod: "homebrew", updateCommand: "brew upgrade", error: null, ...more },
];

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
