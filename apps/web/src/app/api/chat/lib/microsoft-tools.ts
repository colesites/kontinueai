// Microsoft 365 through Microsoft Graph: Outlook mail, Outlook Calendar and
// OneDrive. One connector ("microsoft"), three tools. Tokens last about an
// hour and Microsoft rotates the refresh token on every refresh, so both are
// saved back each time.
import { tool } from "ai";
import { z } from "zod";
import {
	MICROSOFT_SCOPES,
	MICROSOFT_TOKEN_URL,
} from "../../connectors/lib/oauth-providers";
import type { ConnectorTokens } from "./connector-tokens";

const GRAPH = "https://graph.microsoft.com/v1.0";
const NOT_CONNECTED =
	"Microsoft 365 is not connected. Connect it in Settings → Connectors.";

export async function getMicrosoftAccessToken(
	tokens: ConnectorTokens,
): Promise<{ accessToken: string } | { error: string }> {
	const tokenSet = await tokens.getRefreshableToken("microsoft");
	if (!tokenSet) return { error: NOT_CONNECTED };
	if (
		tokenSet.tokenExpiresAt != null &&
		tokenSet.tokenExpiresAt - Date.now() > 60_000
	) {
		return { accessToken: tokenSet.accessToken };
	}
	if (!tokenSet.refreshToken) {
		return {
			error:
				"Microsoft 365 access expired. Reconnect it in Settings → Connectors.",
		};
	}
	const clientId = process.env.MICROSOFT_CLIENT_ID;
	const clientSecret = process.env.MICROSOFT_CLIENT_SECRET;
	if (!clientId || !clientSecret) {
		return { error: "Microsoft 365 is not configured on this server." };
	}
	const res = await fetch(MICROSOFT_TOKEN_URL, {
		method: "POST",
		headers: { "Content-Type": "application/x-www-form-urlencoded" },
		body: new URLSearchParams({
			client_id: clientId,
			client_secret: clientSecret,
			refresh_token: tokenSet.refreshToken,
			grant_type: "refresh_token",
			scope: MICROSOFT_SCOPES.join(" "),
		}),
	});
	if (!res.ok) {
		console.error("[oauth microsoft] refresh failed", { status: res.status });
		return {
			error:
				"Microsoft 365 access expired. Reconnect it in Settings → Connectors.",
		};
	}
	const json = (await res.json()) as {
		access_token?: string;
		refresh_token?: string;
		expires_in?: number;
	};
	if (!json.access_token) return { error: NOT_CONNECTED };
	const expiresAt = json.expires_in
		? Date.now() + json.expires_in * 1000
		: undefined;
	await tokens
		.persistRefreshedToken(
			"microsoft",
			json.access_token,
			expiresAt,
			json.refresh_token,
		)
		.catch((error) => {
			console.error("[oauth microsoft] couldn't save refreshed token", error);
		});
	return { accessToken: json.access_token };
}

async function graph(
	tokens: ConnectorTokens,
	path: string,
	init?: RequestInit & { query?: Record<string, string> },
): Promise<{ ok: true; data: unknown } | { ok: false; error: string }> {
	const token = await getMicrosoftAccessToken(tokens);
	if ("error" in token) return { ok: false, error: token.error };
	const url = new URL(`${GRAPH}${path}`);
	for (const [key, value] of Object.entries(init?.query ?? {})) {
		url.searchParams.set(key, value);
	}
	const res = await fetch(url, {
		...init,
		headers: {
			Authorization: `Bearer ${token.accessToken}`,
			"Content-Type": "application/json",
			...(init?.headers ?? {}),
		},
	});
	if (!res.ok) {
		const text = await res.text().catch(() => "");
		return {
			ok: false,
			error: `Microsoft Graph error ${res.status}: ${text.slice(0, 300)}`,
		};
	}
	if (res.status === 202 || res.status === 204) return { ok: true, data: null };
	return { ok: true, data: await res.json() };
}

const stripHtml = (html: string) =>
	html
		.replace(/<style[\s\S]*?<\/style>/gi, "")
		.replace(/<[^>]+>/g, " ")
		.replace(/&nbsp;/g, " ")
		.replace(/\s+/g, " ")
		.trim();

type GraphMessage = {
	id: string;
	subject?: string;
	from?: { emailAddress?: { name?: string; address?: string } };
	receivedDateTime?: string;
	bodyPreview?: string;
	isRead?: boolean;
	importance?: string;
	webLink?: string;
	body?: { content?: string; contentType?: string };
	toRecipients?: Array<{ emailAddress?: { address?: string } }>;
};

const recipients = (list?: string) =>
	(list ?? "")
		.split(",")
		.map((address) => address.trim())
		.filter(Boolean)
		.map((address) => ({ emailAddress: { address } }));

export function makeOutlookMailTool(tokens: ConnectorTokens) {
	return tool({
		description: [
			"Read and draft email in the user's connected Outlook (Microsoft 365).",
			"",
			"Actions:",
			"- search: find messages. `query` uses Outlook search (words, from:name, subject:word). Empty query lists the newest. `unreadOnly` limits to unread.",
			"- read: full message by `messageId`.",
			"- create_draft: save a draft in Outlook Drafts (to, subject, body). The user sends it from Outlook.",
			"- send: send an email (to, subject, body). Only when the user clearly asked to send.",
		].join("\n"),
		inputSchema: z.object({
			action: z.enum(["search", "read", "create_draft", "send"]),
			query: z.string().optional(),
			unreadOnly: z.boolean().optional(),
			limit: z.number().int().min(1).max(50).optional(),
			messageId: z.string().optional(),
			to: z.string().optional().describe("Comma-separated addresses."),
			cc: z.string().optional(),
			subject: z.string().optional(),
			body: z.string().optional().describe("Plain text body."),
		}),
		execute: async (input) => {
			if (input.action === "search") {
				const query: Record<string, string> = {
					$top: String(input.limit ?? 15),
					$select:
						"id,subject,from,receivedDateTime,bodyPreview,isRead,importance,webLink",
				};
				if (input.query?.trim()) {
					query.$search = `"${input.query.trim().replace(/"/g, "")}"`;
				} else {
					query.$orderby = "receivedDateTime desc";
					if (input.unreadOnly) query.$filter = "isRead eq false";
				}
				const result = await graph(tokens, "/me/messages", {
					query,
					headers: input.query ? { ConsistencyLevel: "eventual" } : {},
				});
				if (!result.ok) return { connected: true, error: result.error };
				const messages = (
					(result.data as { value?: GraphMessage[] }).value ?? []
				).filter((m) => !input.unreadOnly || !m.isRead);
				return {
					connected: true,
					messages: messages.map((m) => ({
						id: m.id,
						subject: m.subject ?? "(no subject)",
						from: m.from?.emailAddress?.name ?? m.from?.emailAddress?.address,
						fromAddress: m.from?.emailAddress?.address,
						received: m.receivedDateTime,
						unread: m.isRead === false,
						important: m.importance === "high",
						preview: m.bodyPreview?.slice(0, 240),
						url: m.webLink,
					})),
				};
			}
			if (input.action === "read") {
				if (!input.messageId) return { error: "messageId is required." };
				const result = await graph(
					tokens,
					`/me/messages/${encodeURIComponent(input.messageId)}`,
				);
				if (!result.ok) return { connected: true, error: result.error };
				const m = result.data as GraphMessage;
				const body = m.body?.content ?? "";
				return {
					connected: true,
					id: m.id,
					subject: m.subject,
					from: m.from?.emailAddress?.address,
					to: m.toRecipients?.map((r) => r.emailAddress?.address),
					received: m.receivedDateTime,
					body: (m.body?.contentType === "html" ? stripHtml(body) : body).slice(
						0,
						12_000,
					),
					url: m.webLink,
				};
			}
			if (!input.to?.trim() || !input.subject?.trim()) {
				return { error: "to and subject are required." };
			}
			const message = {
				subject: input.subject,
				body: { contentType: "Text", content: input.body ?? "" },
				toRecipients: recipients(input.to),
				ccRecipients: recipients(input.cc),
			};
			if (input.action === "create_draft") {
				const result = await graph(tokens, "/me/messages", {
					method: "POST",
					body: JSON.stringify(message),
				});
				if (!result.ok) return { connected: true, error: result.error };
				const draft = result.data as GraphMessage;
				return {
					connected: true,
					drafted: true,
					id: draft.id,
					url: draft.webLink,
				};
			}
			const result = await graph(tokens, "/me/sendMail", {
				method: "POST",
				body: JSON.stringify({ message, saveToSentItems: true }),
			});
			if (!result.ok) return { connected: true, error: result.error };
			return { connected: true, sent: true };
		},
	});
}

type GraphEvent = {
	id: string;
	subject?: string;
	start?: { dateTime?: string; timeZone?: string };
	end?: { dateTime?: string; timeZone?: string };
	location?: { displayName?: string };
	isOnlineMeeting?: boolean;
	onlineMeeting?: { joinUrl?: string } | null;
	organizer?: { emailAddress?: { name?: string } };
	webLink?: string;
	isCancelled?: boolean;
};

export function makeOutlookCalendarTool(
	tokens: ConnectorTokens,
	userTimezone: string | null,
) {
	return tool({
		description: [
			"Read and create events on the user's connected Outlook Calendar (Microsoft 365).",
			"",
			"Actions:",
			"- list: events between timeMin and timeMax (ISO 8601). Defaults to the next 7 days.",
			"- create: create an event (subject, start, end as ISO 8601; optional location, body, attendees).",
		].join("\n"),
		inputSchema: z.object({
			action: z.enum(["list", "create"]),
			timeMin: z.string().optional(),
			timeMax: z.string().optional(),
			subject: z.string().optional(),
			start: z.string().optional(),
			end: z.string().optional(),
			location: z.string().optional(),
			body: z.string().optional(),
			attendees: z.string().optional().describe("Comma-separated addresses."),
		}),
		execute: async (input) => {
			const tz = userTimezone ?? "UTC";
			if (input.action === "list") {
				const result = await graph(tokens, "/me/calendarView", {
					query: {
						startDateTime: input.timeMin ?? new Date().toISOString(),
						endDateTime:
							input.timeMax ??
							new Date(Date.now() + 7 * 24 * 3_600_000).toISOString(),
						$top: "30",
						$orderby: "start/dateTime",
						$select:
							"id,subject,start,end,location,isOnlineMeeting,onlineMeeting,organizer,webLink,isCancelled",
					},
					headers: { Prefer: `outlook.timezone="${tz}"` },
				});
				if (!result.ok) return { connected: true, error: result.error };
				const events = (result.data as { value?: GraphEvent[] }).value ?? [];
				return {
					connected: true,
					timezone: tz,
					events: events.map((e) => ({
						id: e.id,
						title: e.subject,
						start: e.start?.dateTime,
						end: e.end?.dateTime,
						location: e.location?.displayName || undefined,
						joinUrl: e.onlineMeeting?.joinUrl,
						organizer: e.organizer?.emailAddress?.name,
						cancelled: e.isCancelled || undefined,
						url: e.webLink,
					})),
				};
			}
			if (!input.subject || !input.start || !input.end) {
				return { error: "subject, start and end are required." };
			}
			const result = await graph(tokens, "/me/events", {
				method: "POST",
				body: JSON.stringify({
					subject: input.subject,
					start: { dateTime: input.start, timeZone: "UTC" },
					end: { dateTime: input.end, timeZone: "UTC" },
					location: input.location
						? { displayName: input.location }
						: undefined,
					body: input.body
						? { contentType: "Text", content: input.body }
						: undefined,
					attendees: recipients(input.attendees).map((r) => ({
						...r,
						type: "required",
					})),
				}),
			});
			if (!result.ok) return { connected: true, error: result.error };
			const event = result.data as GraphEvent;
			return {
				connected: true,
				created: true,
				id: event.id,
				title: event.subject,
				url: event.webLink,
			};
		},
	});
}

type DriveItem = {
	id: string;
	name?: string;
	webUrl?: string;
	size?: number;
	lastModifiedDateTime?: string;
	file?: { mimeType?: string };
	folder?: unknown;
	parentReference?: { path?: string };
};

const TEXT_TYPES =
	/^(text\/|application\/(json|xml|javascript|x-yaml|yaml|csv))/;

export function makeOneDriveTool(tokens: ConnectorTokens) {
	return tool({
		description: [
			"Search and read files in the user's connected OneDrive (Microsoft 365).",
			"",
			"Actions:",
			"- search: find files by `query` (names and contents). Empty query lists recent files.",
			"- read: read a text file (txt, md, csv, json…) by `itemId`. Office files can't be read as text; share their link instead.",
		].join("\n"),
		inputSchema: z.object({
			action: z.enum(["search", "read"]),
			query: z.string().optional(),
			itemId: z.string().optional(),
			limit: z.number().int().min(1).max(50).optional(),
		}),
		execute: async (input) => {
			if (input.action === "search") {
				const path = input.query?.trim()
					? `/me/drive/root/search(q='${encodeURIComponent(input.query.trim().replace(/'/g, "''"))}')`
					: "/me/drive/recent";
				const result = await graph(tokens, path, {
					query: { $top: String(input.limit ?? 15) },
				});
				if (!result.ok) return { connected: true, error: result.error };
				const items = (result.data as { value?: DriveItem[] }).value ?? [];
				return {
					connected: true,
					files: items.map((item) => ({
						id: item.id,
						name: item.name,
						type: item.folder ? "folder" : item.file?.mimeType,
						modified: item.lastModifiedDateTime,
						size: item.size,
						url: item.webUrl,
					})),
				};
			}
			if (!input.itemId) return { error: "itemId is required." };
			const meta = await graph(
				tokens,
				`/me/drive/items/${encodeURIComponent(input.itemId)}`,
			);
			if (!meta.ok) return { connected: true, error: meta.error };
			const item = meta.data as DriveItem;
			const mime = item.file?.mimeType ?? "";
			if (!TEXT_TYPES.test(mime)) {
				return {
					connected: true,
					name: item.name,
					url: item.webUrl,
					note: `Can't read ${mime || "this file"} as text here. Open it in OneDrive.`,
				};
			}
			const token = await getMicrosoftAccessToken(tokens);
			if ("error" in token) return { connected: false, error: token.error };
			const res = await fetch(
				`${GRAPH}/me/drive/items/${encodeURIComponent(input.itemId)}/content`,
				{ headers: { Authorization: `Bearer ${token.accessToken}` } },
			);
			if (!res.ok) {
				return {
					connected: true,
					error: `Couldn't download ${item.name} (${res.status}).`,
				};
			}
			const text = await res.text();
			return {
				connected: true,
				name: item.name,
				url: item.webUrl,
				content: text.slice(0, 20_000),
				truncated: text.length > 20_000,
			};
		},
	});
}
