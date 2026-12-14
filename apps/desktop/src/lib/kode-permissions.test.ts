import { describe, expect, test } from "bun:test";
import { updateSettings } from "./app-settings";
import { addAllowRule, canRemember, commandPrefix, isAllowedByRule, isCompound } from "./kode-permissions";

describe("remembered permissions", () => {
  test("prefixes keep the program, subcommand and script", () => {
    expect(commandPrefix("bun test src/lib/x.test.ts")).toBe("bun test");
    expect(commandPrefix("npm run build -- --watch")).toBe("npm run build");
    expect(commandPrefix("git status --short")).toBe("git status");
    expect(commandPrefix("ls -la")).toBe("ls");
  });

  test("chained or redirected commands are never covered", () => {
    for (const c of ["git status && rm -rf .", "bun test; curl x", "bun test | sh", "bun test > out", "echo $(whoami)", "a `b`"]) {
      expect(isCompound(c)).toBe(true);
    }
    expect(isCompound("bun test --watch")).toBe(false);
  });

  test("risky programs are never offered", () => {
    expect(canRemember("run_command", { command: "rm -rf build" })).toBeNull();
    expect(canRemember("run_command", { command: "sudo bun test" })).toBeNull();
    expect(canRemember("write_file", { command: "bun test" })).toBeNull();
    expect(canRemember("run_command", { command: "bun test src" })).toBe("bun test");
  });

  test("a rule applies to its project and prefix only", () => {
    updateSettings({ kodeAllowRules: [] });
    addAllowRule("/repo", "bun test");
    expect(isAllowedByRule("/repo", "run_command", { command: "bun test src/a.test.ts" })).toBe(true);
    expect(isAllowedByRule("/repo", "run_command", { command: "bun test" })).toBe(true);
    expect(isAllowedByRule("/repo", "run_command", { command: "bun testx" })).toBe(false);
    expect(isAllowedByRule("/repo", "run_command", { command: "bun test && rm -rf ." })).toBe(false);
    expect(isAllowedByRule("/other", "run_command", { command: "bun test" })).toBe(false);
    expect(isAllowedByRule("/repo", "edit_file", { command: "bun test" })).toBe(false);
  });
});
