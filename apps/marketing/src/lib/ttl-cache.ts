/**
 * A small in-memory cache for server-side fetches. The production server is
 * one long-lived process, so this gives request-time pages the same "refresh
 * every N seconds" behavior Next.js ISR did: the first request after expiry
 * refreshes the value, concurrent requests share one in-flight fetch, and a
 * failed refresh keeps serving the last good value.
 */
type Entry<T> = { value?: T; expires: number; pending?: Promise<T> };

const store = new Map<string, Entry<unknown>>();

export async function cached<T>(
	key: string,
	ttlSeconds: number | false,
	load: () => Promise<T>,
): Promise<T> {
	if (ttlSeconds === false || ttlSeconds <= 0) return load();
	const now = Date.now();
	const entry = store.get(key) as Entry<T> | undefined;
	if (entry && "value" in entry && entry.expires > now) return entry.value as T;
	if (entry?.pending) return entry.pending;

	const pending = load().then(
		(value) => {
			store.set(key, { value, expires: Date.now() + ttlSeconds * 1000 });
			return value;
		},
		(error) => {
			if (entry && "value" in entry) {
				store.set(key, { value: entry.value, expires: entry.expires });
				return entry.value as T;
			}
			store.delete(key);
			throw error;
		},
	);
	store.set(key, { ...entry, expires: entry?.expires ?? 0, pending });
	return pending;
}
