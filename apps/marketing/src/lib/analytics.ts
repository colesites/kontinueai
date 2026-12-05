// Custom events for Multivrs Analytics. The platform's collector script reads
// `window.__multivrsAnalytics` once loaded; until then events wait in
// `window.multivrsAnalyticsQueue` (the same contract as @multivrs/analytics).

type Primitive = string | number | boolean | null | undefined;
type AnalyticsEvent = { name: string; properties?: Record<string, Primitive> };
type QueueItem = ["page"] | ["event", AnalyticsEvent];

declare global {
	interface Window {
		__multivrsAnalytics?: {
			page(): void;
			track(event: AnalyticsEvent): void;
		};
		multivrsAnalyticsQueue?: QueueItem[];
	}
}

export function track(
	name: string,
	properties?: Record<string, Primitive>,
): void {
	if (typeof window === "undefined") return;
	const event = { name, properties };
	if (window.__multivrsAnalytics) {
		window.__multivrsAnalytics.track(event);
		return;
	}
	window.multivrsAnalyticsQueue ??= [];
	window.multivrsAnalyticsQueue.push(["event", event]);
}
