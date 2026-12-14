// Apps that publish their own hosted MCP server with OAuth sign-in and
// dynamic client registration, so connecting needs no keys on our side.
// Checked Dec 2026: each server advertises a registration endpoint and PKCE.
// Slack, Asana, HubSpot, Zoom and Box don't allow open registration yet, and
// Figma and Dropbox only accept pre-approved partners.

import type { ConnectorLogo } from "./connector-catalog";

export type McpCategory = "work" | "developer" | "business";

export type McpApp = {
	id: string;
	name: string;
	description: string;
	url: string;
	category: McpCategory;
	/** Tile color for the letter mark (apps without a logo file). */
	color: string;
	/** Brand logo from svgl.app, in /public/connectors/mcp. */
	logo?: ConnectorLogo;
};

const LOGO_DIR = "/connectors/mcp";
const single = (file: string): ConnectorLogo => ({
	kind: "single",
	src: `${LOGO_DIR}/${file}.svg`,
});
const themed = (file: string): ConnectorLogo => ({
	kind: "themed",
	light: `${LOGO_DIR}/${file}_light.svg`,
	dark: `${LOGO_DIR}/${file}_dark.svg`,
});
// Most marks come from svgl.app. svgl has none for these, so: Airtable, Square,
// Wix and Intercom from Simple Icons (CC0), Jam's own favicon SVG, and
// monday.com's own 256px PNG icon.
const LOGOS: Record<string, ConnectorLogo> = {
	airtable: single("airtable"),
	square: single("square"),
	wix: single("wix"),
	intercom: single("intercom"),
	jam: single("jam"),
	monday: { kind: "single", src: `${LOGO_DIR}/monday.png` },
	linear: single("linear"),
	atlassian: single("atlassian"),
	clickup: single("clickup"),
	calendly: single("calendly"),
	granola: themed("granola"),
	canva: single("canva"),
	sentry: single("sentry"),
	supabase: single("supabase"),
	neon: single("neon"),
	cloudflare: single("cloudflare"),
	posthog: single("posthog"),
	huggingface: single("huggingface"),
	stripe: single("stripe"),
	paypal: single("paypal"),
	attio: themed("attio"),
	webflow: single("webflow"),
};

export const MCP_CATEGORIES: { id: McpCategory; label: string }[] = [
	{ id: "work", label: "Work and projects" },
	{ id: "developer", label: "Developer" },
	{ id: "business", label: "Business and sales" },
];

const ENTRIES: McpApp[] = [
	// Work and projects
	{
		id: "linear",
		name: "Linear",
		description: "Issues, projects and cycles.",
		url: "https://mcp.linear.app/mcp",
		category: "work",
		color: "#5E6AD2",
	},
	{
		id: "atlassian",
		name: "Jira and Confluence",
		description: "Atlassian issues, pages and spaces.",
		url: "https://mcp.atlassian.com/v1/mcp",
		category: "work",
		color: "#1868DB",
	},
	{
		id: "monday",
		name: "monday.com",
		description: "Boards, items and updates.",
		url: "https://mcp.monday.com/mcp",
		category: "work",
		color: "#FF3D57",
	},
	{
		id: "clickup",
		name: "ClickUp",
		description: "Tasks, lists and docs.",
		url: "https://mcp.clickup.com/mcp",
		category: "work",
		color: "#7B68EE",
	},
	{
		id: "airtable",
		name: "Airtable",
		description: "Bases, tables and records.",
		url: "https://mcp.airtable.com/mcp",
		category: "work",
		color: "#18BFFF",
	},
	{
		id: "calendly",
		name: "Calendly",
		description: "Scheduled meetings and booking links.",
		url: "https://mcp.calendly.com/mcp",
		category: "work",
		color: "#006BFF",
	},
	{
		id: "granola",
		name: "Granola",
		description: "Your meeting notes and transcripts.",
		url: "https://mcp.granola.ai/mcp",
		category: "work",
		color: "#2F6B3F",
	},
	{
		id: "canva",
		name: "Canva",
		description: "Find, create and export designs.",
		url: "https://mcp.canva.com/mcp",
		category: "work",
		color: "#00C4CC",
	},
	// Developer
	{
		id: "sentry",
		name: "Sentry",
		description: "Errors, issues and releases.",
		url: "https://mcp.sentry.dev/mcp",
		category: "developer",
		color: "#362D59",
	},
	{
		id: "supabase",
		name: "Supabase",
		description: "Projects, databases and logs.",
		url: "https://mcp.supabase.com/mcp",
		category: "developer",
		color: "#3ECF8E",
	},
	{
		id: "neon",
		name: "Neon",
		description: "Serverless Postgres projects and queries.",
		url: "https://mcp.neon.tech/mcp",
		category: "developer",
		color: "#00E599",
	},
	{
		id: "cloudflare",
		name: "Cloudflare",
		description: "Workers, KV, R2 and D1.",
		url: "https://bindings.mcp.cloudflare.com/mcp",
		category: "developer",
		color: "#F38020",
	},
	{
		id: "posthog",
		name: "PostHog",
		description: "Product analytics, flags and insights.",
		url: "https://mcp.posthog.com/mcp",
		category: "developer",
		color: "#F54E00",
	},
	{
		id: "huggingface",
		name: "Hugging Face",
		description: "Models, datasets and Spaces.",
		url: "https://huggingface.co/mcp",
		category: "developer",
		color: "#FFB000",
	},
	{
		id: "jam",
		name: "Jam",
		description: "Bug reports with logs and replays.",
		url: "https://mcp.jam.dev/mcp",
		category: "developer",
		color: "#E9488B",
	},
	// Business and sales
	{
		id: "stripe",
		name: "Stripe",
		description: "Payments, customers and invoices.",
		url: "https://mcp.stripe.com",
		category: "business",
		color: "#635BFF",
	},
	{
		id: "paypal",
		name: "PayPal",
		description: "Transactions, invoices and disputes.",
		url: "https://mcp.paypal.com/mcp",
		category: "business",
		color: "#003087",
	},
	{
		id: "square",
		name: "Square",
		description: "Orders, payments and catalog.",
		url: "https://mcp.squareup.com/mcp",
		category: "business",
		color: "#3E4348",
	},
	{
		id: "intercom",
		name: "Intercom",
		description: "Conversations and contacts.",
		url: "https://mcp.intercom.com/mcp",
		category: "business",
		color: "#1F8DED",
	},
	{
		id: "attio",
		name: "Attio",
		description: "CRM records, lists and notes.",
		url: "https://mcp.attio.com/mcp",
		category: "business",
		color: "#1D1D1F",
	},
	{
		id: "webflow",
		name: "Webflow",
		description: "Sites, pages and CMS items.",
		url: "https://mcp.webflow.com/mcp",
		category: "business",
		color: "#146EF5",
	},
	{
		id: "wix",
		name: "Wix",
		description: "Sites, stores and bookings.",
		url: "https://mcp.wix.com/mcp",
		category: "business",
		color: "#0C6EFC",
	},
];

export const MCP_DIRECTORY: McpApp[] = ENTRIES.map((app) => ({
	...app,
	logo: LOGOS[app.id],
}));

export function findMcpApp(id: string): McpApp | null {
	return MCP_DIRECTORY.find((app) => app.id === id) ?? null;
}
