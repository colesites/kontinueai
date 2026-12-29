// Web research (Exa) for the desktop app. Everything runs on the Kontinue
// server, which checks the plan and counts the use; the app only asks.

import type { WebCapability, WebSource } from "@repo/core/web-research";
import type { PlanTier } from "@repo/core/plan-tier";
import { invoke } from "@tauri-apps/api/core";
import { anyApi, type FunctionReference } from "convex/server";
import { ensureKontinueServer } from "@/lib/desktop-auth";
import { getSessionToken } from "@/lib/kode-chat";

export type ResearchRun = {
  _id: string;
  query: string;
  status: "queued" | "running" | "failed" | "cancelled";
  searches: number;
  createdAt: number;
};

export type WebResearchUsage = {
  tier: PlanTier;
  configured: boolean;
  resetAt: number;
  searches: { used: number; limit: number; remaining: number };
  capabilities: { id: WebCapability; disabled: boolean; included: boolean; used: number; limit: number; remaining: number }[];
};

export const webResearchApi = anyApi as unknown as {
  webResearch: { getUsage: FunctionReference<"query", "public", Record<string, never>, WebResearchUsage | null> };
  webResearchRuns: {
    forChat: FunctionReference<"query", "public", { chatId: string }, ResearchRun | null>;
    cancel: FunctionReference<"mutation", "public", { runId: string }, unknown>;
  };
};

/** Have the server save your plan. Quiet: every chat request does it as well. */
export async function syncBilling(): Promise<void> {
  try {
    await ensureKontinueServer();
    const sessionToken = await getSessionToken();
    if (sessionToken) await invoke("kontinue_api_post", { path: "/api/billing/sync", sessionToken, body: {} });
  } catch (error) {
    console.warn("[billing] could not sync the plan", error);
  }
}

async function post<T>(path: string, body: Record<string, unknown>): Promise<T> {
  await ensureKontinueServer();
  const sessionToken = await getSessionToken();
  if (!sessionToken) throw new Error("Sign in to search the web.");
  return await invoke<T>("kontinue_api_post", {
    path: `/api/research/${path}`,
    sessionToken,
    // One id per action, so a repeated request is never counted twice.
    body: { ...body, operationId: crypto.randomUUID() },
  });
}

export type WebAnswer = {
  kind: "search" | "deep";
  /** What was found, as text. */
  results: string;
  /** The same with instructions for the model on how to use and cite it. */
  context: string;
  sources: WebSource[];
};

/** `auto` only searches when the question needs something current. */
export async function searchWeb(query: string, mode: "auto" | "forced" | "deep", chatId?: string): Promise<WebAnswer | null> {
  const reply = await post<{ searched: false } | ({ searched: true } & WebAnswer)>("search", { query: query.slice(0, 2_000), mode, chatId });
  return reply.searched ? reply : null;
}

/** The report arrives in the chat by itself, along with the question. */
export async function startResearch(query: string, chatId: string): Promise<void> {
  await post<{ runId: string }>("runs", { query, chatId });
}
