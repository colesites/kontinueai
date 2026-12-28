/** The /features directory. Only list what ships today; check the app first. */
export interface Feature {
	name: string;
	text: string;
	where: "Desktop" | "Web" | "Desktop and web" | "Phone";
	/** Lower case: it follows "Desktop, ". */
	plan: string;
	href?: string;
}

export interface FeatureGroup {
	id: string;
	title: string;
	description: string;
	image?:
		| { kind: "window"; src: string; alt: string }
		| {
				kind: "dialog";
				src: string;
				alt: string;
				width: number;
				height: number;
		  };
	features: Feature[];
}

const ALL = "every plan";

export const featureGroups: FeatureGroup[] = [
	{
		id: "continue",
		title: "Continue your work",
		description:
			"Two ways in: coding sessions from your computer, and conversations from a share link.",
		image: {
			kind: "dialog",
			src: "/product/import-sessions.webp",
			alt: "The import window listing coding sessions by tool, with recent limit hits first",
			width: 1236,
			height: 1236,
		},
		features: [
			{
				name: "Coding session import",
				text: "Finds sessions from Claude Code, Codex, Cursor, Gemini CLI, OpenCode, Antigravity and Aider on your computer and continues them in the same project.",
				where: "Desktop",
				plan: ALL,
				href: "/#continue",
			},
			{
				name: "Shared chat import",
				text: "Paste a public link from ChatGPT, Claude, Gemini and other AI apps, or upload a ChatGPT export.",
				where: "Desktop and web",
				plan: "10 a month on Free",
				href: "/import",
			},
			{
				name: "Switch agent or model",
				text: "Move a live thread to another agent. It gets the task, recent turns, plan and changed files.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Secret check",
				text: "Looks for keys and passwords in a session and lets you redact them before it’s imported.",
				where: "Desktop",
				plan: ALL,
			},
		],
	},
	{
		id: "code",
		title: "Code with agents",
		description:
			"Run the agents you already use, on your own plans, in one workspace.",
		image: {
			kind: "window",
			src: "/product/desktop-agents.webp",
			alt: "One thread with Codex, Cursor and Antigravity working on separate branches",
		},
		features: [
			{
				name: "Your own agents",
				text: "Claude Code, Codex, Cursor and any ACP agent, through their official tools. You can add several accounts for the same provider.",
				where: "Desktop",
				plan: ALL,
				href: "/#agents",
			},
			{
				name: "Parallel threads",
				text: "Give each task its own Git worktree and setup command, so threads don’t get in each other’s way.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Sub-agents",
				text: "One agent can split a job between others, even from different providers, and review what comes back.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Terminal, editor and browser",
				text: "Arrange them in split panes. Point at something in the built-in browser to tell an agent what to change.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Code review",
				text: "Runs your checks and has an agent read the diff. It reports findings and never edits on its own.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Git and pull requests",
				text: "Commit, push, open a pull request and have an agent fix checks that fail.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Checkpoints",
				text: "Go back to an earlier state of your files when a run takes a wrong turn.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Kode 1.0",
				text: "Kontinue’s own coding model. Paid plans keep it working at a lighter pace after other limits run out.",
				where: "Desktop",
				plan: "limits vary by plan",
				href: "/models#coding",
			},
		],
	},
	{
		id: "automate",
		title: "Automate and check in",
		description:
			"Let routine work start by itself, and answer from wherever you are.",
		image: {
			kind: "window",
			src: "/product/desktop-automations.webp",
			alt: "The Automations screen with five schedules, each with its time, project and next run",
		},
		features: [
			{
				name: "Automations",
				text: "Run a prompt every hour, day, weekday or week.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Bots",
				text: "Give a bot a job, a schedule and its own thread. Webhooks can start it too.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Remote control",
				text: "Read threads, approve commands, answer questions and send prompts from your phone’s browser.",
				where: "Phone",
				plan: ALL,
				href: "/#mobile",
			},
			{
				name: "Assistant",
				text: "A morning brief from your connected apps, checks through the day, and actions that wait for your approval.",
				where: "Desktop and web",
				plan: "from Starter",
			},
		],
	},
	{
		id: "chat",
		title: "Chat and research",
		description:
			"One conversation can use several models, so you can change your mind without starting again.",
		features: [
			{
				name: "K-AI 1.0",
				text: "Kontinue’s own intelligence layer for writing, research, reasoning and code. It works with your memory, projects and connectors.",
				where: "Desktop and web",
				plan: ALL,
				href: "/kontinue-model",
			},
			{
				name: "Multi-model chat",
				text: "Choose from OpenAI, Anthropic, Google, xAI and other providers, and switch in the middle of a thread.",
				where: "Desktop and web",
				plan: "from Starter",
				href: "/models",
			},
			{
				name: "Web search",
				text: "Answers with current information and links to the sources.",
				where: "Desktop and web",
				plan: "with K-AI on Free",
			},
			{
				name: "Specialised agents",
				text: "Research, Coding, Marketing and Personal Assistant, each set up for its kind of work.",
				where: "Web",
				plan: "limits vary by plan",
			},
			{
				name: "Projects",
				text: "Keep related chats and files together.",
				where: "Desktop and web",
				plan: ALL,
			},
			{
				name: "Memory",
				text: "Saves useful details so you don’t repeat them in the next chat.",
				where: "Desktop and web",
				plan: "size varies by plan",
			},
		],
	},
	{
		id: "create",
		title: "Speak and create",
		description: "Talk through an idea, then make the picture or the clip.",
		features: [
			{
				name: "Kontinue Live",
				text: "Realtime voice you can interrupt, with models from several providers.",
				where: "Web",
				plan: "from Pro",
				href: "/models#voice",
			},
			{
				name: "Voice input",
				text: "Dictate a prompt instead of typing it.",
				where: "Desktop and web",
				plan: ALL,
			},
			{
				name: "Image generation",
				text: "Create and edit images with K-Image and models from OpenAI and Google.",
				where: "Desktop and web",
				plan: "from Starter",
				href: "/models#image",
			},
			{
				name: "Video generation",
				text: "Turn a prompt into a short clip with K-Video.",
				where: "Desktop and web",
				plan: "from Pro",
			},
			{
				name: "Canvas",
				text: "Generate and arrange images and video in one space, and publish what you make.",
				where: "Desktop and web",
				plan: "from Pro",
			},
			{
				name: "Design mode",
				text: "Describe a screen, edit the result on a canvas, then hand the exact design to an agent to build.",
				where: "Desktop",
				plan: ALL,
			},
		],
	},
	{
		id: "connect",
		title: "Connect your tools",
		description:
			"Bring in what you already use, and decide what Kontinue may do with it.",
		features: [
			{
				name: "Connectors",
				text: "GitHub, Notion, Vercel, Todoist, Microsoft, Gmail, and Google Calendar, Drive and Sheets.",
				where: "Desktop and web",
				plan: "availability varies by plan",
			},
			{
				name: "MCP servers, plugins and skills",
				text: "Give coding agents new tools and instructions, and share the same set between them.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Bring your own key",
				text: "Use an Anthropic, OpenAI or Agent Router API key. It’s stored in your computer’s keychain.",
				where: "Desktop",
				plan: ALL,
			},
			{
				name: "Share and export",
				text: "Share a conversation with a link, or export your data whenever you want.",
				where: "Web",
				plan: ALL,
			},
		],
	},
];
