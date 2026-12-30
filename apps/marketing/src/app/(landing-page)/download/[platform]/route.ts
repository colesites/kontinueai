// kontinueai.com/download/mac (mac-intel, windows, linux, linux-deb, linux-rpm): sends
// the browser straight to the latest installer on GitHub Releases, so the
// download starts without leaving the page and links never change between
// versions. Falls back to the releases page if the file isn't found.

import type { RouteHandlerContext } from "swift-rust";
import {
	getDesktopRelease,
	isDesktopPlatform,
	RELEASES_URL,
} from "@/lib/desktop-release";

export async function GET({
	params,
}: RouteHandlerContext<{ platform: string }>) {
	const { platform } = params;
	const release = isDesktopPlatform(platform)
		? await getDesktopRelease()
		: null;
	const file =
		release && isDesktopPlatform(platform)
			? release.files[platform]
			: undefined;

	// The target changes with each release; don't let browsers or CDNs keep it.
	return new Response(null, {
		status: 302,
		headers: {
			Location: file?.url ?? `${RELEASES_URL}/latest`,
			"Cache-Control": "no-store",
		},
	});
}
