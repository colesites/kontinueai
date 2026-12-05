import type { QueryParams } from "@sanity/client";
import { cached } from "@/lib/ttl-cache";
import { client } from "./client";

/**
 * Thin wrapper around `client.fetch` with time-based caching (default 60s), so
 * new content shows up without a webhook, as Next.js ISR did.
 *
 * Reads published content from the public dataset, so no token is required.
 * `tags` are kept for call-site compatibility; there is no on-demand
 * revalidation yet.
 */
export async function sanityFetch<QueryResponse>({
	query,
	params = {},
	revalidate = 60,
}: {
	query: string;
	params?: QueryParams;
	revalidate?: number | false;
	tags?: string[];
}): Promise<QueryResponse> {
	return cached(`sanity:${query}:${JSON.stringify(params)}`, revalidate, () =>
		client.fetch<QueryResponse>(query, params),
	);
}
