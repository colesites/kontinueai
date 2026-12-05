"use client";

import * as Sentry from "@sentry/react";
import { useEffect } from "react";

export default function GlobalError({
	error,
}: {
	error: Error & { digest?: string };
}) {
	useEffect(() => {
		Sentry.captureException(error);
	}, [error]);

	return (
		<html lang="en">
			<body
				style={{
					fontFamily: "system-ui, sans-serif",
					display: "grid",
					placeItems: "center",
					minHeight: "100vh",
					margin: 0,
				}}
			>
				<main style={{ textAlign: "center" }}>
					<h1 style={{ fontSize: 24, fontWeight: 600 }}>
						Something went wrong
					</h1>
					<p style={{ color: "#555" }}>
						An unexpected error occurred. Please try again.
					</p>
				</main>
			</body>
		</html>
	);
}
