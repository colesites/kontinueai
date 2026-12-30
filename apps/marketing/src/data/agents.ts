/**
 * Coding agents Kontinue desktop can run, and the ones whose past sessions it
 * can open. Source: apps/desktop-native/engine/data/agent-catalog.json and the session
 * importer. Update this file when the app gains or drops one.
 */
export interface CodingAgent {
	name: string;
	src?: string;
	/** The agent's own sign-in command, run once in a terminal. */
	signIn?: string;
}

export const builtInAgents: Required<CodingAgent>[] = [
	{
		name: "Claude Code",
		src: "/claude-ai-icon.svg",
		signIn: "claude auth login",
	},
	{ name: "Codex", src: "/openai.svg", signIn: "codex login" },
	{ name: "Cursor", src: "/logos/cursor.svg", signIn: "cursor-agent login" },
];

export const moreAgents: CodingAgent[] = [
	{ name: "Gemini CLI", src: "/gemini.svg" },
	{ name: "Antigravity", src: "/logos/antigravity.svg" },
	{ name: "OpenCode", src: "/logos/opencode.svg" },
	{ name: "Qwen Code", src: "/qwen_light.svg" },
	{ name: "Kimi CLI", src: "/logos/moonshotai.svg" },
	{ name: "GitHub Copilot" },
	{ name: "Amp" },
	{ name: "Goose" },
	{ name: "Auggie" },
];

/** Tools whose sessions the desktop app finds on your computer and continues. */
export const sessionSources = [
	"Claude Code",
	"Codex",
	"Cursor",
	"Gemini CLI",
	"OpenCode",
	"Antigravity",
	"Aider",
] as const;
