// Remembered permissions: "Always allow `bun test` in this project".
//
// When Kode asks before running a command, "Always allow" saves a rule for that
// command's prefix in that project folder (Settings → Personalization →
// Allowed without asking). Later commands that start with the same prefix
// run without asking, like Claude Code's `Bash(bun test:*)` rules.
//
// Safety: a rule never covers a command that chains or redirects (&&, ;, |,
// >, backticks, $( )): "git status" must not let "git status && rm -rf ." in.
// Rules only apply in modes that would have asked; they never widen Plan mode.
import { getSettings, updateSettings, type AppSettings } from "@/lib/app-settings";

export type AllowRule = AppSettings["kodeAllowRules"][number];

/** The tools a command rule covers. */
export const RULE_TOOLS = new Set(["run_command", "start_background_command"]);

/** Package managers whose `run`/`exec`/`x` takes the script name as the real command. */
const RUNNERS = new Set(["npm", "pnpm", "yarn", "bun", "bunx", "npx", "cargo", "go", "uv", "poetry", "pip", "python", "python3", "make", "git", "docker", "deno"]);
const SUBCOMMAND = /^[a-z][\w:.-]*$/i;

/** Shell syntax that runs or redirects more than one command. */
export function isCompound(command: string): boolean {
  return /&&|\|\||[;|`<>]|\$\(|\n/.test(command);
}

/**
 * The prefix a rule saves for a command: the program plus its subcommand
 * ("git status", "cargo test"), and the script for run-style commands
 * ("npm run build", "bun run dev"). Paths and flags are left out.
 */
export function commandPrefix(command: string): string {
  const words = command.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "";
  const out = [words[0]];
  if (RUNNERS.has(words[0]) && words[1] && SUBCOMMAND.test(words[1])) {
    out.push(words[1]);
    if (/^(run|exec|x|dlx)$/.test(words[1]) && words[2] && SUBCOMMAND.test(words[2])) out.push(words[2]);
  }
  return out.join(" ");
}

export function ruleMatches(rule: AllowRule, root: string | null, tool: string, command: string): boolean {
  if (!root || rule.root !== root || !RULE_TOOLS.has(tool) || !RULE_TOOLS.has(rule.tool)) return false;
  const cmd = command.trim().replace(/\s+/g, " ");
  if (!cmd || isCompound(cmd)) return false;
  return cmd === rule.pattern || cmd.startsWith(`${rule.pattern} `);
}

/** A saved rule allows this tool call. */
export function isAllowedByRule(root: string | null, tool: string, args: Record<string, unknown>): boolean {
  const command = typeof args.command === "string" ? args.command : "";
  return getSettings().kodeAllowRules.some((rule) => ruleMatches(rule, root, tool, command));
}

/** Programs never offered "Always allow": one rule would cover too much. */
const NEVER_REMEMBER = new Set(["rm", "rmdir", "sudo", "su", "doas", "dd", "mkfs", "chmod", "chown", "kill", "killall", "pkill", "shutdown", "reboot", "curl", "wget", "sh", "bash", "zsh", "eval", "xargs", "find"]);

/** The prefix "Always allow" would save for this call, or null when it can't be offered. */
export function canRemember(tool: string, args: Record<string, unknown>): string | null {
  if (!RULE_TOOLS.has(tool)) return null;
  const command = typeof args.command === "string" ? args.command.trim() : "";
  if (!command || isCompound(command)) return null;
  const prefix = commandPrefix(command);
  if (!prefix || NEVER_REMEMBER.has(prefix.split(" ")[0])) return null;
  return prefix;
}

export function addAllowRule(root: string, pattern: string) {
  if (!root || !pattern) return;
  const rules = getSettings().kodeAllowRules;
  if (rules.some((r) => r.root === root && r.pattern === pattern)) return;
  updateSettings({ kodeAllowRules: [...rules, { root, tool: "run_command", pattern, createdAt: Date.now() }] });
}

export function removeAllowRule(rule: AllowRule) {
  updateSettings({
    kodeAllowRules: getSettings().kodeAllowRules.filter(
      (r) => !(r.root === rule.root && r.tool === rule.tool && r.pattern === rule.pattern),
    ),
  });
}
