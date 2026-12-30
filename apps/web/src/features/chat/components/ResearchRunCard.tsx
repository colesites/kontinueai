"use client";

import { Loader2, Telescope } from "lucide-react";
import { useEffect, useState } from "react";
import type { useDeepResearch } from "../hooks/useDeepResearch";

type Research = ReturnType<typeof useDeepResearch>;

function elapsed(since: number): string {
	const seconds = Math.max(0, Math.floor((Date.now() - since) / 1000));
	const minutes = Math.floor(seconds / 60);
	return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`;
}

/** A deep research report on its way, or one that didn't make it. */
export function ResearchRunCard({ research }: { research: Research }) {
	const { run, starting, start, stop } = research;
	const active = run?.status === "queued" || run?.status === "running";
	const [, tick] = useState(0);
	useEffect(() => {
		if (!active) return;
		const timer = setInterval(() => tick((count) => count + 1), 1000);
		return () => clearInterval(timer);
	}, [active]);

	if (!run) return null;
	return (
		<div
			role="status"
			className="my-3 flex w-full items-center gap-3 rounded-[22px] bg-card/60 px-4 py-3 text-sm ring-1 ring-foreground/8 sm:w-fit sm:min-w-96"
		>
			{active ? (
				<Loader2 className="size-4 shrink-0 animate-spin text-primary" />
			) : (
				<Telescope className="size-4 shrink-0 text-muted-foreground" />
			)}
			<div className="min-w-0 flex-1">
				<p className="font-medium">
					{active
						? "Researching"
						: run.status === "cancelled"
							? "Research stopped"
							: "Research didn't finish"}
				</p>
				<p className="text-xs text-muted-foreground tabular-nums">
					{active
						? `${elapsed(run.createdAt)}${run.searches ? `, ${run.searches} searches` : ""}. You can close this page.`
						: run.status === "cancelled"
							? "The report still counts towards this month."
							: "It wasn't counted towards this month."}
				</p>
			</div>
			<button
				type="button"
				disabled={starting}
				onClick={() => void (active ? stop() : start(run.query))}
				className="shrink-0 rounded-full px-3 py-1.5 text-xs font-medium ring-1 ring-foreground/12 transition-colors hover:bg-foreground/5 disabled:opacity-50"
			>
				{active ? "Stop" : "Try again"}
			</button>
		</div>
	);
}
