"use client";

import { type ComponentType, useEffect, useState } from "react";

/**
 * Sanity Studio runs only in the browser. It's loaded after mount so the
 * server never imports it and the marketing pages don't carry its bundle.
 */
export function StudioClient() {
	const [Studio, setStudio] = useState<ComponentType | null>(null);
	const [failed, setFailed] = useState(false);

	useEffect(() => {
		let live = true;
		Promise.all([import("sanity"), import("../../../sanity.config")])
			.then(([sanity, mod]) => {
				if (!live) return;
				const config = mod.default;
				setStudio(() => () => <sanity.Studio config={config} />);
			})
			.catch((error) => {
				console.error("Failed to load Sanity Studio", error);
				if (live) setFailed(true);
			});
		return () => {
			live = false;
		};
	}, []);

	return (
		<div
			id="sanity"
			style={{
				height: "100vh",
				maxHeight: "100dvh",
				overscrollBehavior: "none",
			}}
		>
			{Studio ? (
				<Studio />
			) : (
				<p
					style={{
						margin: 0,
						padding: "2rem",
						fontFamily: "system-ui, sans-serif",
						fontSize: 14,
						color: "#6b7280",
					}}
				>
					{failed
						? "Studio failed to load. Reload to try again."
						: "Loading Studio…"}
				</p>
			)}
		</div>
	);
}
