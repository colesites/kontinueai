// Connector tools for assistant runs, filtered to the apps the user picked.
import type { ToolSet } from "ai";
import type { ConnectorTokens } from "../chat/lib/connector-tokens";
import { buildAutonomousConnectorTools } from "../chat/lib/tools-config";

export * from "./policy";

/** Which connector each tool reads, when it isn't the tool's own name. */
const TOOL_SOURCE: Record<string, string> = {
	outlook_mail: "microsoft",
	outlook_calendar: "microsoft",
	onedrive: "microsoft",
};

export function connectorTools(
	tokens: ConnectorTokens,
	timezone: string | null,
	sources: string[],
	connected?: string[],
): ToolSet {
	const all = buildAutonomousConnectorTools(tokens, timezone);
	const keep = (name: string) => {
		if (name === "get_current_time") return true;
		const source = TOOL_SOURCE[name] ?? name;
		if (connected && !connected.includes(source)) return false;
		return !sources.length || sources.includes(source);
	};
	return Object.fromEntries(Object.entries(all).filter(([name]) => keep(name)));
}
