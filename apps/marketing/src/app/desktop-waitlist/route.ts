// The desktop app shipped; old waitlist links go to the download page.
export function GET({ request }: { request: Request }) {
	return Response.redirect(new URL("/download", request.url), 308);
}
