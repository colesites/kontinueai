// The homepage and /download show the latest desktop release, so they render
// per request instead of once at build: a new release shows up without a
// rebuild. The release itself is cached for 15 minutes (lib/desktop-release),
// as it was on Vercel; the edge only keeps the page for a minute and refreshes
// it in the background, so visitors don't wait for the app to wake. Every other
// page here keeps its own caching.
const LIVE_RELEASE_PAGES = new Set(["/", "/download"]);
const ONE_MINUTE = 60;

export default function revalidate({ url }: { url: URL }) {
	return LIVE_RELEASE_PAGES.has(url.pathname) ? { ttl: ONE_MINUTE } : undefined;
}
