// The import guide moved to /import.
export function GET({ request }: { request: Request }) {
	return Response.redirect(new URL("/import", request.url), 308);
}
