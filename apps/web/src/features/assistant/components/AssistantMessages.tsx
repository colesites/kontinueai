"use client";

import type { api } from "@repo/convex/convex/_generated/api";
import { cn } from "@repo/ui/lib/utils";
import type { FunctionReturnType } from "convex/server";
import {
	ArrowUpRight,
	Check,
	CornerUpLeft,
	Loader2,
	RotateCcw,
	X,
} from "lucide-react";
import { memo } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { clock, providerLabel } from "./assistant-shared";

export type Turn = FunctionReturnType<
	typeof api.assistantChat.list
>["items"][number];

export type TurnActions = {
	answer: (turn: Turn) => void;
	approve: (turn: Turn) => void;
	dismiss: (turn: Turn) => void;
	retry: (turn: Turn) => void;
};

function Markdown({ children }: { children: string }) {
	return (
		<div className="prose prose-sm dark:prose-invert max-w-none text-[14.5px] leading-relaxed prose-p:my-2 prose-ul:my-2 prose-ol:my-2 prose-li:my-0.5 prose-headings:mb-1 prose-headings:mt-4 prose-headings:text-[14.5px] first:prose-headings:mt-0">
			<ReactMarkdown
				remarkPlugins={[remarkGfm]}
				components={{
					a: ({ children: words, href }) => (
						<a href={href} target="_blank" rel="noreferrer">
							{words}
						</a>
					),
				}}
			>
				{children}
			</ReactMarkdown>
		</div>
	);
}

/** What stands under a message while you point at it. */
function Under({
	turn,
	actions,
	children,
}: {
	turn: Turn;
	actions: TurnActions;
	children?: React.ReactNode;
}) {
	return (
		<div className="mt-1 flex h-6 items-center gap-3 text-xs text-muted-foreground opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
			<button
				type="button"
				onClick={() => actions.answer(turn)}
				className="inline-flex items-center gap-1 hover:text-foreground"
			>
				<CornerUpLeft className="size-3.5" /> Reply
			</button>
			{children}
			<span>{clock(turn.createdAt)}</span>
		</div>
	);
}

function Suggestion({ turn, actions }: { turn: Turn; actions: TurnActions }) {
	const from = providerLabel(turn.source);
	if (turn.status === "done" || turn.status === "dismissed") {
		const done = turn.status === "done";
		return (
			<div className="flex items-center gap-2.5 text-sm text-muted-foreground">
				{done ? (
					<Check className="size-4 shrink-0 text-emerald-500" />
				) : (
					<X className="size-4 shrink-0" />
				)}
				<span className={cn("min-w-0 truncate", done && "text-foreground")}>
					{turn.title}
				</span>
				<span className="shrink-0 text-xs">{done ? "Done" : "Not done"}</span>
			</div>
		);
	}
	const running = turn.status === "running";
	return (
		<div className="surface-card max-w-xl rounded-2xl p-4">
			<div className="flex items-start justify-between gap-3">
				<p className="text-sm font-medium">{turn.title}</p>
				{from ? (
					<span className="shrink-0 text-xs text-muted-foreground">{from}</span>
				) : null}
			</div>
			{turn.actionSummary ? (
				<p className="mt-1 text-sm text-muted-foreground">
					{turn.actionSummary}
				</p>
			) : null}
			{turn.status === "failed" && turn.result ? (
				<p className="mt-1 text-sm text-destructive">{turn.result}</p>
			) : null}
			<div className="mt-3 flex items-center gap-2">
				<button
					type="button"
					disabled={running}
					onClick={() => actions.approve(turn)}
					className="inline-flex h-8 items-center gap-1.5 rounded-full bg-foreground px-3.5 text-xs font-medium text-background transition-opacity hover:opacity-90 disabled:opacity-60"
				>
					{running ? <Loader2 className="size-3.5 animate-spin" /> : null}
					{running
						? "Working on it"
						: turn.status === "failed"
							? "Try again"
							: "Yes, do it"}
				</button>
				{running ? null : (
					<>
						<button
							type="button"
							onClick={() => actions.dismiss(turn)}
							className="h-8 rounded-full px-3 text-xs text-muted-foreground transition-colors hover:bg-foreground/5 hover:text-foreground"
						>
							No
						</button>
						<button
							type="button"
							onClick={() => actions.answer(turn)}
							className="h-8 rounded-full px-3 text-xs text-muted-foreground transition-colors hover:bg-foreground/5 hover:text-foreground"
						>
							Change it
						</button>
					</>
				)}
			</div>
		</div>
	);
}

export const TurnView = memo(function TurnView({
	turn,
	actions,
}: {
	turn: Turn;
	actions: TurnActions;
}) {
	switch (turn.kind) {
		case "user":
			return (
				<div className="flex flex-col items-end">
					{turn.about ? (
						<p className="mb-1 flex max-w-[75%] items-center gap-1.5 text-xs text-muted-foreground">
							<CornerUpLeft className="size-3 shrink-0" />
							<span className="truncate">{turn.about.title}</span>
						</p>
					) : null}
					<div
						title={clock(turn.createdAt)}
						className="max-w-[75%] whitespace-pre-wrap break-words rounded-3xl bg-foreground/8 px-4 py-2.5 text-[14.5px] leading-relaxed"
					>
						{turn.body}
					</div>
				</div>
			);
		case "action":
			return <Suggestion turn={turn} actions={actions} />;
		case "reply": {
			const running = turn.status === "running";
			return (
				<div className="group">
					{turn.body ? <Markdown>{turn.body}</Markdown> : null}
					{running ? (
						<p
							role="status"
							className="mt-1 flex h-6 items-center gap-2 text-sm text-muted-foreground"
						>
							<Loader2 className="size-3.5 animate-spin" />
							{turn.working ?? "Thinking"}
						</p>
					) : turn.result ? (
						<p className="mt-1 flex items-center gap-3 text-sm">
							<span
								className={
									turn.status === "failed"
										? "text-destructive"
										: "text-muted-foreground"
								}
							>
								{turn.result}
							</span>
							<button
								type="button"
								onClick={() => actions.retry(turn)}
								className="inline-flex items-center gap-1 text-muted-foreground hover:text-foreground"
							>
								<RotateCcw className="size-3.5" /> Try again
							</button>
						</p>
					) : (
						<Under turn={turn} actions={actions} />
					)}
				</div>
			);
		}
		default:
			// A brief or a heads-up: it wrote first.
			return (
				<div className="group">
					<p className="flex items-baseline gap-2">
						<span className="text-[14.5px] font-medium">{turn.title}</span>
						<span className="text-xs text-muted-foreground">
							{[providerLabel(turn.source), clock(turn.createdAt)]
								.filter(Boolean)
								.join(", ")}
						</span>
					</p>
					<Markdown>{turn.body}</Markdown>
					<Under turn={turn} actions={actions}>
						{turn.url ? (
							<a
								href={turn.url}
								target="_blank"
								rel="noreferrer"
								className="inline-flex items-center gap-1 hover:text-foreground"
							>
								<ArrowUpRight className="size-3.5" /> Open
							</a>
						) : null}
						{turn.kind === "alert" ? (
							<button
								type="button"
								onClick={() => actions.dismiss(turn)}
								className="hover:text-foreground"
							>
								Put away
							</button>
						) : null}
					</Under>
				</div>
			);
	}
});
