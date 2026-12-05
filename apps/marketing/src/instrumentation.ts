import * as Sentry from "@sentry/bun";
import { SENTRY_DSN } from "@/lib/sentry";

export async function register() {
	Sentry.init({
		dsn: SENTRY_DSN,
		// Production builds only, so local development doesn't report.
		enabled: process.env.NODE_ENV === "production",
		tracesSampleRate: 1,
		enableLogs: true,
		sendDefaultPii: true,
	});
}

export function onRequestError(
	error: unknown,
	request: Request,
	context: { routePath?: string },
) {
	Sentry.captureException(error, {
		extra: { method: request.method, routePath: context?.routePath },
	});
}
