// Which agents have a newer version out. Asked when Settings, Agents is open,
// at most every few hours.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { CliStatus, ProviderInstance } from "./kode-cli";

const MAX_AGE = 3 * 60 * 60 * 1000;
let latest: Record<string, string> = {};
let askedAt = 0;

const parts = (version: string) => version.split("-")[0].split(".").map((part) => Number.parseInt(part, 10) || 0);

export function isNewer(candidate: string, installed: string): boolean {
  const [a, b] = [parts(candidate), parts(installed)];
  for (let i = 0; i < Math.max(a.length, b.length); i++) if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  return false;
}

/** The newer version waiting for this agent, or null when it is up to date or can't be updated from here. */
export function useAgentUpdates() {
  const [, redraw] = useState(0);
  useEffect(() => {
    if (Date.now() - askedAt < MAX_AGE) return;
    askedAt = Date.now();
    let gone = false;
    invoke<Record<string, string>>("agent_latest_versions").then(
      (found) => {
        latest = found;
        if (!gone) redraw((count) => count + 1);
      },
      () => {
        askedAt = 0;
      },
    );
    return () => {
      gone = true;
    };
  }, []);
  return (instance: ProviderInstance, status: CliStatus | undefined): string | null => {
    const newest = latest[instance.kind === "acp" ? (instance.preset ?? "") : instance.kind];
    // Homebrew's stable Claude Code: its update can't reach the newest version.
    if (status?.stableChannel) return null;
    return newest && status?.updateCommand && status.version && isNewer(newest, status.version.replace(/^[^\d]*/, "")) ? newest : null;
  };
}
