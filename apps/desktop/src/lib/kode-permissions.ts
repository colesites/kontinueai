// Remembered permissions: "Always allow `bun test` in this project".
//
// The list is a setting (Settings → Personalization → Allowed without asking).
// Rust decides what a rule covers and which commands can have one
// (src-tauri/src/agent/allow.rs).
import { getSettings, updateSettings, type AppSettings } from "@/lib/app-settings";

export type AllowRule = AppSettings["kodeAllowRules"][number];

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
