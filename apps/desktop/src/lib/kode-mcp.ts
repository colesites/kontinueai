// MCP client for the renderer: server configs, discovery, and tool execution.
// Configs live in the device store; the actual protocol runs in Rust (mcp.rs).

import { deviceStore } from "@/lib/device-store";
import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import type { KodeToolDefinition } from "./kode-chat";

export type McpServerConfig = {
  id: string;
  name: string;
  command?: string;
  args?: string[];
  env?: Record<string, string>;
  url?: string;
  enabled: boolean;
};

const CONFIGS_KEY = "kode.mcpServers.v1";

export function loadMcpConfigs(): McpServerConfig[] {
  try {
    const parsed = JSON.parse(deviceStore.getItem(CONFIGS_KEY) ?? "[]");
    return Array.isArray(parsed) ? (parsed as McpServerConfig[]) : [];
  } catch {
    return [];
  }
}

export function saveMcpConfigs(configs: McpServerConfig[]): void {
  deviceStore.setItem(CONFIGS_KEY, JSON.stringify(configs));
  notifyMcpChanged();
}

// ---------------------------------------------------------------------------
// Change signal: Settings edits (toggle, sign-in) make Kode reload its tools.
// ---------------------------------------------------------------------------

let mcpVersion = 0;
const mcpListeners = new Set<() => void>();

export function notifyMcpChanged(): void {
  mcpVersion += 1;
  for (const listener of mcpListeners) listener();
}

export function useMcpVersion(): number {
  return useSyncExternalStore(
    (listener) => {
      mcpListeners.add(listener);
      return () => mcpListeners.delete(listener);
    },
    () => mcpVersion,
  );
}

// ---------------------------------------------------------------------------
// OAuth for remote servers (src-tauri/src/mcp_auth.rs)
// ---------------------------------------------------------------------------

/** Error prefix from Rust meaning "sign in to this server". */
export const MCP_AUTH_REQUIRED = "MCP_AUTH_REQUIRED";

export const mcpSignedIn = (url: string) => invoke<boolean>("mcp_oauth_status", { url });

export async function mcpSignIn(url: string): Promise<void> {
  await invoke("mcp_oauth_login", { url });
  notifyMcpChanged();
}

export async function mcpSignOut(url: string): Promise<void> {
  await invoke("mcp_oauth_logout", { url });
  notifyMcpChanged();
}

/** Whether a remote server asks for sign-in (connects once, then disconnects). */
export async function mcpNeedsSignIn(config: McpServerConfig): Promise<boolean> {
  if (!config.url) return false;
  const probe = { ...config, id: `probe-${config.id}` };
  try {
    await startMcpServer(probe);
    await stopMcpServer(probe.id);
    return false;
  } catch (error) {
    return String(error).includes(MCP_AUTH_REQUIRED);
  }
}

export type McpTool = {
  serverId: string;
  name: string;
  description?: string;
  inputSchema?: Record<string, unknown>;
};

const MCP_PREFIX = "mcp__";

/** Full tool name the model calls, e.g. `mcp__github__create_issue`. */
export function mcpToolName(serverId: string, toolName: string): string {
  return `${MCP_PREFIX}${serverId}__${toolName}`;
}

export async function startMcpServer(config: McpServerConfig): Promise<void> {
  await invoke("mcp_start", {
    serverId: config.id,
    command: config.command ?? null,
    args: config.args ?? [],
    env: config.env ?? {},
    url: config.url ?? null,
  });
}

export async function listMcpTools(serverId: string): Promise<McpTool[]> {
  const result = await invoke<{ tools?: unknown }>("mcp_list_tools", { serverId });
  const rows = result?.tools;
  if (!Array.isArray(rows)) return [];
  const tools: McpTool[] = [];
  for (const row of rows) {
    if (!row || typeof row !== "object") continue;
    const tool = row as { name?: string; description?: string; inputSchema?: Record<string, unknown> };
    if (typeof tool.name !== "string" || !tool.name) continue;
    tools.push({
      serverId,
      name: tool.name,
      description: typeof tool.description === "string" ? tool.description : undefined,
      inputSchema: tool.inputSchema,
    });
  }
  return tools;
}

export async function stopMcpServer(serverId: string): Promise<void> {
  try {
    await invoke("mcp_stop", { serverId });
  } catch {
    // ignore — it may already be stopped
  }
}

// ─── Per-tool permission memory ─────────────────────────────────────────────

const PERMISSIONS_KEY = "kode.mcpPermissions.v1";

export type McpPermission = "allow" | "deny";

export function getMcpPermission(fullToolName: string): McpPermission | undefined {
  try {
    const parsed = JSON.parse(deviceStore.getItem(PERMISSIONS_KEY) ?? "{}");
    const value = parsed?.[fullToolName];
    return value === "allow" || value === "deny" ? value : undefined;
  } catch {
    return undefined;
  }
}

export function setMcpPermission(fullToolName: string, permission: McpPermission): void {
  try {
    const parsed = JSON.parse(deviceStore.getItem(PERMISSIONS_KEY) ?? "{}");
    parsed[fullToolName] = permission;
    deviceStore.setItem(PERMISSIONS_KEY, JSON.stringify(parsed));
  } catch {
    // ignore
  }
}

export function clearMcpPermissions(): void {
  deviceStore.removeItem(PERMISSIONS_KEY);
}

/** Start every enabled server and return their tools + the Kode tool definitions. */
export async function discoverMcpTools(configs: McpServerConfig[]): Promise<{ tools: McpTool[]; definitions: KodeToolDefinition[] }> {
  const tools: McpTool[] = [];
  for (const config of configs.filter((c) => c.enabled)) {
    try {
      await startMcpServer(config);
      tools.push(...(await listMcpTools(config.id)));
    } catch (error) {
      console.warn(`[mcp] failed to start ${config.name}: ${String(error)}`);
    }
  }
  const definitions: KodeToolDefinition[] = tools.map((tool) => ({
    type: "function",
    function: {
      name: mcpToolName(tool.serverId, tool.name),
      description: tool.description ?? `MCP tool: ${tool.name}`,
      parameters: tool.inputSchema ?? { type: "object", properties: {} },
    },
  }));
  return { tools, definitions };
}
