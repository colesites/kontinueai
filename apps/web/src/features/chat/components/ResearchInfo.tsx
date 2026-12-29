"use client";

import type { MessageResearch } from "@repo/core/chat-search-results";
import { RESEARCH_KIND_LABEL, sourceHost } from "@repo/core/web-research";
import { cn } from "@repo/ui/lib/utils";
import { ChevronDown, Globe, Loader2, Telescope } from "lucide-react";
import { useState } from "react";

const SHOWN = 6;

/** Above the answer, while the web is being searched. */
export function ResearchActivity({ research }: { research: MessageResearch }) {
	if (!research.activity) return null;
	return (
		<div
			role="status"
			className="not-prose mb-3 flex items-center gap-2 text-xs text-muted-foreground"
		>
			<Loader2 className="size-3.5 shrink-0 animate-spin text-primary" />
			<span className="min-w-0 truncate">{research.activity}</span>
		</div>
	);
}

/** Below the answer: how it was researched, and every source. */
export function ResearchSources({ research }: { research: MessageResearch }) {
	const [open, setOpen] = useState(false);
	const [all, setAll] = useState(false);
	const { kind, sources, error } = research;
	const Icon = kind === "search" ? Globe : Telescope;
	if (!sources.length) {
		return error ? (
			<p className="not-prose mt-3 text-xs text-muted-foreground">{error}</p>
		) : null;
	}
	const shown = all ? sources : sources.slice(0, SHOWN);
	return (
		<div className="not-prose mt-4 border-t border-foreground/8 pt-2.5 text-xs">
			<button
				type="button"
				aria-expanded={open}
				onClick={() => setOpen(!open)}
				className="flex max-w-full items-center gap-2 text-muted-foreground transition-colors hover:text-foreground"
			>
				<Icon className="size-3.5 shrink-0" />
				<span className="font-medium">{RESEARCH_KIND_LABEL[kind]}</span>
				<span className="truncate tabular-nums">
					{sources.length} {sources.length === 1 ? "source" : "sources"}
				</span>
				<ChevronDown
					className={cn(
						"size-3.5 shrink-0 transition-transform",
						open && "rotate-180",
					)}
				/>
			</button>
			{open ? (
				<ol className="mt-2 space-y-0.5">
					{shown.map((source, index) => (
						<li key={source.url}>
							<a
								href={source.url}
								target="_blank"
								rel="noopener noreferrer"
								className="-mx-2 flex gap-2.5 rounded-lg px-2 py-1.5 no-underline transition-colors hover:bg-foreground/5"
							>
								<span className="w-4 shrink-0 text-right tabular-nums text-muted-foreground">
									{index + 1}
								</span>
								<span className="min-w-0">
									<span className="block truncate font-medium text-foreground">
										{source.title}
									</span>
									<span className="block truncate text-muted-foreground">
										{sourceHost(source.url)}
									</span>
									{source.snippet ? (
										<span className="mt-0.5 line-clamp-2 leading-relaxed text-muted-foreground">
											{source.snippet}
										</span>
									) : null}
								</span>
							</a>
						</li>
					))}
					{sources.length > SHOWN && !all ? (
						<li>
							<button
								type="button"
								onClick={() => setAll(true)}
								className="py-1 pl-6.5 text-muted-foreground hover:text-foreground"
							>
								Show all {sources.length}
							</button>
						</li>
					) : null}
				</ol>
			) : null}
		</div>
	);
}
