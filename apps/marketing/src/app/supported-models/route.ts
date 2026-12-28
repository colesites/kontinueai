// The model catalogue moved to /models.
export function GET({ request }: { request: Request }) {
	return Response.redirect(new URL("/models", request.url), 308);
}
