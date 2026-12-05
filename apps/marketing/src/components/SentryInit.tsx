"use client";

import * as Sentry from "@sentry/react";
import { SENTRY_DSN } from "@/lib/sentry";

// Runs once when the client bundle loads, before any island renders.
if (typeof window !== "undefined" && process.env.NODE_ENV === "production") {
	Sentry.init({
		dsn: SENTRY_DSN,
		tunnel: "/monitoring",
		integrations: [
			Sentry.replayIntegration({ maskAllText: true, blockAllMedia: true }),
		],
		tracesSampleRate: 0.1,
		enableLogs: true,
		replaysSessionSampleRate: 0.01,
		replaysOnErrorSampleRate: 0.1,
		sendDefaultPii: false,
	});
}

export function SentryInit() {
	return null;
}
