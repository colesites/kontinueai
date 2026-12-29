// Exa over HTTP. Only called from Convex actions, so the key never leaves the
// server. Docs: https://exa.ai/docs/reference/search, /get-contents, /agent-api.

import type { SearchCapability } from "@repo/core/web-research";

const BASE = "https://api.exa.ai";
const RETRY_STATUS = new Set([429, 500, 503, 504]);
const MAX_WAIT_MS = 4_000;
const HIGHLIGHT_CHARS = 1_500;
export const PAGE_CHARS = 8_000;

export type ExaResult = {
	title: string;
	url: string;
	text: string;
	publishedDate?: string;
};

export class ExaError extends Error {
	constructor(
		message: string,
		readonly status: number,
	) {
		super(message);
	}
}

export function exaConfigured(): boolean {
	return Boolean(process.env.EXA_API_KEY);
}

type CallOptions = {
	method?: "GET" | "POST";
	body?: unknown;
	timeoutMs: number;
	/** Extra tries. Exa has no idempotency key, so a call that starts paid work
	 *  is only repeated when Exa turned it away before starting. */
	retries?: number;
	retryOn?: ReadonlySet<number>;
};

async function call(path: string, options: CallOptions): Promise<Record<string, unknown>> {
	const key = process.env.EXA_API_KEY;
	if (!key) throw new ExaError("Exa is not configured", 0);
	const { method = "POST", body, timeoutMs, retries = 0, retryOn = RETRY_STATUS } = options;
	for (let attempt = 0; ; attempt += 1) {
		let response: Response;
		try {
			response = await fetch(`${BASE}${path}`, {
				method,
				headers: { "x-api-key": key, "Content-Type": "application/json" },
				...(body === undefined ? {} : { body: JSON.stringify(body) }),
				signal: AbortSignal.timeout(timeoutMs),
			});
		} catch (error) {
			// A timeout may still have been billed, so it is not tried again.
			throw new ExaError(error instanceof Error ? error.message : "Network error", 0);
		}
		if (response.ok) return (await response.json()) as Record<string, unknown>;
		if (attempt < retries && retryOn.has(response.status)) {
			const asked = Number(response.headers.get("retry-after")) * 1000;
			const wait = asked > 0 ? asked : 500 * 2 ** attempt;
			if (wait <= MAX_WAIT_MS) {
				await new Promise((resolve) => setTimeout(resolve, wait));
				continue;
			}
		}
		const detail = (await response.text().catch(() => "")).slice(0, 300);
		throw new ExaError(detail || `HTTP ${response.status}`, response.status);
	}
}

const text = (value: unknown) => (typeof value === "string" ? value : "");

/** What Exa says it charged, in micro-dollars. */
export function costMicros(data: Record<string, unknown>): number | null {
	const total = (data.costDollars as { total?: unknown } | undefined)?.total;
	return typeof total === "number" && total >= 0 ? Math.round(total * 1_000_000) : null;
}

function results(data: Record<string, unknown>, maxChars: number): ExaResult[] {
	const rows = Array.isArray(data.results) ? (data.results as Record<string, unknown>[]) : [];
	return rows.flatMap((row) => {
		const url = text(row?.url);
		if (!/^https?:\/\//i.test(url)) return [];
		const highlights = Array.isArray(row.highlights) ? row.highlights.map(text).join("\n…\n") : "";
		const body = (highlights || text(row.text) || text(row.summary)).trim().slice(0, maxChars);
		const published = text(row.publishedDate).slice(0, 10);
		return [{ title: (text(row.title).trim() || url).slice(0, 300), url, text: body, ...(published ? { publishedDate: published } : {}) }];
	});
}

export type ExaReply = { results: ExaResult[]; costMicros: number | null; requestId: string };

export async function exaSearch(args: { type: SearchCapability; query: string; numResults: number }): Promise<ExaReply> {
	const data = await call("/search", {
		// Only fields every type takes: `lite` answers 400 to most others.
		body: {
			query: args.query,
			type: args.type,
			numResults: args.numResults,
			contents: { highlights: { maxCharacters: HIGHLIGHT_CHARS } },
		},
		timeoutMs: args.type === "deep" ? 30_000 : 10_000,
		retries: 2,
	});
	return { results: results(data, HIGHLIGHT_CHARS * 2), costMicros: costMicros(data), requestId: text(data.requestId) };
}

/** Pages that couldn't be read come back missing, not as an error. */
export async function exaContents(urls: string[]): Promise<ExaReply> {
	const data = await call("/contents", {
		body: { urls, text: { maxCharacters: PAGE_CHARS } },
		timeoutMs: 25_000,
		retries: 1,
	});
	return {
		results: results(data, PAGE_CHARS).filter((page) => page.text),
		costMicros: costMicros(data),
		requestId: text(data.requestId),
	};
}

export type AgentRun = {
	id: string;
	status: "queued" | "running" | "completed" | "failed" | "cancelled";
	report: string;
	sources: { title: string; url: string }[];
	searches: number;
	costMicros: number | null;
	error: string;
};

function agentRun(data: Record<string, unknown>): AgentRun {
	const output = (data.output ?? {}) as { text?: unknown; grounding?: unknown };
	const seen = new Map<string, string>();
	for (const entry of Array.isArray(output.grounding) ? output.grounding : []) {
		for (const citation of Array.isArray(entry?.citations) ? entry.citations : []) {
			const url = text(citation?.url);
			if (/^https?:\/\//i.test(url) && !seen.has(url)) seen.set(url, (text(citation.title).trim() || url).slice(0, 300));
		}
	}
	const status = text(data.status) as AgentRun["status"];
	return {
		id: text(data.id),
		status,
		report: text(output.text).trim(),
		sources: [...seen].slice(0, 40).map(([url, title]) => ({ title, url })),
		searches: Number((data.usage as { searches?: unknown } | undefined)?.searches) || 0,
		costMicros: costMicros(data),
		error: text((data.error as { message?: unknown } | null | undefined)?.message),
	};
}

const REPORT_PROMPT =
	"Write a clear research report in Markdown. Open with the answer in two or three sentences, then use short sections with headings. Put a Markdown link to the source next to each claim it supports. Say where sources disagree and what you could not confirm. Do not add a list of sources at the end.";

export async function exaStartAgent(query: string): Promise<AgentRun> {
	return agentRun(
		await call("/agent/runs", {
			body: { query, effort: "medium", systemPrompt: REPORT_PROMPT },
			timeoutMs: 20_000,
			retries: 2,
			retryOn: new Set([429, 503]),
		}),
	);
}

export async function exaGetAgent(id: string): Promise<AgentRun> {
	return agentRun(await call(`/agent/runs/${encodeURIComponent(id)}`, { method: "GET", timeoutMs: 15_000, retries: 1 }));
}

export async function exaCancelAgent(id: string): Promise<AgentRun> {
	return agentRun(await call(`/agent/runs/${encodeURIComponent(id)}/cancel`, { timeoutMs: 15_000, retries: 1 }));
}
