"use client";

import { api } from "@repo/convex/convex/_generated/api";
import { Button } from "@repo/ui/components/ui/button";
import { cn } from "@repo/ui/lib/utils";
import { useMutation, useQuery } from "convex/react";
import {
	Check,
	ExternalLink,
	Loader2,
	Radar,
	Settings2,
	Sunrise,
	X,
} from "lucide-react";
import Link from "next/link";
import { useEffect, useState } from "react";
import ReactMarkdown from "react-markdown";
import { toast } from "sonner";
import { AssistantSettingsDialog } from "./AssistantSettingsDialog";
import { formatWhen, providerLabel, timeAgo } from "./assistant-shared";

type Item = NonNullable<ReturnType<typeof useInbox>>[number];

function useInbox() {
	return useQuery(api.assistant.inbox, { limit: 60 });
}

function errorText(error: unknown): string {
	const data = (error as { data?: { message?: string } } | null)?.data;
	return (
		data?.message ??
		(error instanceof Error ? error.message : "Something went wrong.")
	);
}

function Markdown({ children }: { children: string }) {
	return (
		<div className="prose prose-sm dark:prose-invert max-w-none prose-p:my-1.5 prose-ul:my-1.5 prose-headings:mt-3 prose-headings:mb-1 prose-headings:text-sm">
			<ReactMarkdown>{children}</ReactMarkdown>
		</div>
	);
}

function ActionCard({ item }: { item: Item }) {
	const approve = useMutation(api.assistant.approve);
	const dismiss = useMutation(api.assistant.dismiss);
	const running = item.status === "running";
	return (
		<div className="surface-card rounded-2xl p-4">
			<div className="flex items-start justify-between gap-3">
				<div className="min-w-0 space-y-1">
					<p className="text-sm font-medium">{item.title}</p>
					{item.body ? (
						<p className="text-sm text-muted-foreground">{item.body}</p>
					) : null}
					{item.actionSummary ? (
						<p className="text-xs text-muted-foreground">
							<span className="font-medium text-foreground/80">Will do:</span>{" "}
							{item.actionSummary}
						</p>
					) : null}
					{item.status === "failed" && item.result ? (
						<p className="text-xs text-destructive">{item.result}</p>
					) : null}
				</div>
				{item.source ? (
					<span className="shrink-0 text-xs text-muted-foreground">
						{providerLabel(item.source)}
					</span>
				) : null}
			</div>
			<div className="mt-3 flex items-center gap-2">
				<Button
					size="sm"
					disabled={running}
					onClick={() =>
						void approve({ itemId: item._id }).catch((error) =>
							toast.error(errorText(error)),
						)
					}
				>
					{running ? (
						<Loader2 className="size-3.5 animate-spin" />
					) : (
						<Check className="size-3.5" />
					)}
					{running
						? "Running…"
						: item.status === "failed"
							? "Try again"
							: "Do it"}
				</Button>
				<Button
					size="sm"
					variant="ghost"
					disabled={running}
					onClick={() => void dismiss({ itemId: item._id })}
				>
					<X className="size-3.5" /> Dismiss
				</Button>
			</div>
		</div>
	);
}

function AlertRow({ item }: { item: Item }) {
	const dismiss = useMutation(api.assistant.dismiss);
	return (
		<div className="group flex items-start gap-3 px-4 py-3">
			<span
				className={cn(
					"mt-1.5 size-2 shrink-0 rounded-full",
					item.status === "new" ? "bg-primary" : "bg-transparent",
				)}
			/>
			<div className="min-w-0 flex-1 space-y-1">
				<div className="flex items-baseline justify-between gap-3">
					<p className="text-sm font-medium">{item.title}</p>
					<span className="shrink-0 text-xs text-muted-foreground">
						{[providerLabel(item.source), timeAgo(item.createdAt)]
							.filter(Boolean)
							.join(" · ")}
					</span>
				</div>
				<div className="text-sm text-muted-foreground">
					<Markdown>{item.body}</Markdown>
				</div>
				{item.url ? (
					<a
						href={item.url}
						target="_blank"
						rel="noreferrer"
						className="inline-flex items-center gap-1 text-xs text-primary hover:underline"
					>
						Open <ExternalLink className="size-3" />
					</a>
				) : null}
			</div>
			<button
				type="button"
				aria-label="Dismiss"
				title="Dismiss"
				onClick={() => void dismiss({ itemId: item._id })}
				className="shrink-0 rounded-md p-1 text-muted-foreground opacity-0 transition hover:text-foreground group-hover:opacity-100"
			>
				<X className="size-3.5" />
			</button>
		</div>
	);
}

export function AssistantClient() {
	const assistant = useQuery(api.assistant.get, {});
	const items = useInbox();
	const markAllSeen = useMutation(api.assistant.markAllSeen);
	const runNow = useMutation(api.assistant.runNow);
	const [settingsOpen, setSettingsOpen] = useState(false);
	const [starting, setStarting] = useState<"brief" | "watch" | null>(null);

	const hasNew = items?.some((item) => item.status === "new") ?? false;
	useEffect(() => {
		if (!hasNew) return;
		const timer = setTimeout(() => void markAllSeen({}), 2500);
		return () => clearTimeout(timer);
	}, [hasNew, markAllSeen]);

	const settings = assistant?.settings;
	const enabled = settings?.enabled ?? false;
	const pending =
		items?.filter(
			(item) =>
				item.kind === "action" &&
				(item.status === "pending" ||
					item.status === "running" ||
					item.status === "failed"),
		) ?? [];
	const brief = items?.find((item) => item.kind === "brief");
	const alerts = items?.filter((item) => item.kind === "alert") ?? [];
	const finished =
		items
			?.filter((item) => item.kind === "action" && item.status === "done")
			.slice(0, 5) ?? [];

	const start = async (mode: "brief" | "watch") => {
		setStarting(mode);
		try {
			await runNow({ mode });
			toast.success(
				mode === "brief"
					? "Making your brief. It shows up here in a minute."
					: "Checking your apps now.",
			);
		} catch (error) {
			toast.error(errorText(error));
		} finally {
			setStarting(null);
		}
	};

	const status = !assistant
		? ""
		: !enabled
			? "Off"
			: [
					assistant.nextBriefAt
						? `Next brief ${formatWhen(assistant.nextBriefAt, settings?.timezone)}`
						: null,
					assistant.nextWatchAt
						? `next check ${formatWhen(assistant.nextWatchAt, settings?.timezone)}`
						: null,
				]
					.filter(Boolean)
					.join(", ");

	return (
		<div className="mx-auto flex h-full w-full max-w-3xl flex-col overflow-y-auto px-5 py-6">
			<header className="mb-5 flex items-center justify-between gap-3">
				<div className="min-w-0">
					<h1 className="text-2xl font-semibold tracking-tight">Assistant</h1>
					<p className="text-xs text-muted-foreground">
						{status ||
							"Checks your connected apps, sends a morning brief, and asks before changing anything."}
					</p>
				</div>
				<div className="flex items-center gap-2">
					{enabled ? (
						<>
							<Button
								size="sm"
								variant="outline"
								disabled={starting !== null}
								onClick={() => void start("brief")}
							>
								{starting === "brief" ? (
									<Loader2 className="size-3.5 animate-spin" />
								) : (
									<Sunrise className="size-3.5" />
								)}
								<span className="hidden sm:inline">Brief now</span>
							</Button>
							{assistant?.canWatch ? (
								<Button
									size="sm"
									variant="outline"
									disabled={starting !== null}
									onClick={() => void start("watch")}
								>
									{starting === "watch" ? (
										<Loader2 className="size-3.5 animate-spin" />
									) : (
										<Radar className="size-3.5" />
									)}
									<span className="hidden sm:inline">Check now</span>
								</Button>
							) : null}
						</>
					) : null}
					<Button
						size="sm"
						variant="ghost"
						aria-label="Assistant settings"
						onClick={() => setSettingsOpen(true)}
					>
						<Settings2 className="size-4" />
					</Button>
				</div>
			</header>

			{assistant && !assistant.canUse ? (
				<div className="surface-card mb-6 space-y-3 rounded-2xl p-5">
					<p className="text-sm font-medium">
						The Assistant is included with paid plans
					</p>
					<ul className="space-y-1 text-sm text-muted-foreground">
						<li>
							Starter: a morning brief from your calendar, email, GitHub, tasks
							and other connected apps.
						</li>
						<li>
							Plus and up: checks through the day that flag what needs you, more
							often on Pro and Max.
						</li>
						<li>
							Suggestions like adding a task or a meeting, which only run when
							you tap Do it.
						</li>
					</ul>
					<div className="pt-1">
						<Button size="sm" asChild>
							<Link href="/pricing">See plans</Link>
						</Button>
					</div>
				</div>
			) : null}

			{assistant?.canUse && !enabled ? (
				<div className="surface-card mb-6 space-y-3 rounded-2xl p-5">
					<p className="text-sm font-medium">
						Let Kontinue keep an eye on things
					</p>
					<ul className="space-y-1 text-sm text-muted-foreground">
						<li>
							A morning brief from your calendar, email, GitHub, tasks and other
							connected apps.
						</li>
						<li>
							Checks through the day that flag what needs you
							{assistant.canWatch ? "" : " (Plus and up)"}.
						</li>
						<li>
							Suggestions like adding a task or a meeting, which only run when
							you tap Do it.
						</li>
					</ul>
					<div className="flex flex-wrap items-center gap-2 pt-1">
						<Button size="sm" onClick={() => setSettingsOpen(true)}>
							Turn on
						</Button>
						<Link
							href="/settings/connectors"
							className="text-xs text-muted-foreground hover:text-foreground"
						>
							Connect more apps
						</Link>
					</div>
				</div>
			) : null}

			{pending.length ? (
				<section className="mb-6 space-y-2">
					<h2 className="px-1 text-xs font-medium uppercase tracking-wide text-muted-foreground">
						Needs your OK
					</h2>
					{pending.map((item) => (
						<ActionCard key={item._id} item={item} />
					))}
				</section>
			) : null}

			{brief ? (
				<section className="mb-6 space-y-2">
					<h2 className="px-1 text-xs font-medium uppercase tracking-wide text-muted-foreground">
						{brief.title}
						<span className="ml-2 normal-case tracking-normal">
							{timeAgo(brief.createdAt)}
						</span>
					</h2>
					<div className="surface-card rounded-2xl px-5 py-4">
						<Markdown>{brief.body}</Markdown>
					</div>
				</section>
			) : null}

			{alerts.length ? (
				<section className="mb-6 space-y-2">
					<h2 className="px-1 text-xs font-medium uppercase tracking-wide text-muted-foreground">
						Heads up
					</h2>
					<div className="surface-card divide-y divide-border/60 rounded-2xl">
						{alerts.map((item) => (
							<AlertRow key={item._id} item={item} />
						))}
					</div>
				</section>
			) : null}

			{finished.length ? (
				<section className="mb-6 space-y-2">
					<h2 className="px-1 text-xs font-medium uppercase tracking-wide text-muted-foreground">
						Done
					</h2>
					<div className="surface-card divide-y divide-border/60 rounded-2xl">
						{finished.map((item) => (
							<div
								key={item._id}
								className="flex items-center gap-3 px-4 py-2.5 text-sm"
							>
								<Check className="size-3.5 shrink-0 text-primary" />
								<span className="min-w-0 flex-1 truncate">{item.title}</span>
								<span className="shrink-0 text-xs text-muted-foreground">
									{timeAgo(item.createdAt)}
								</span>
							</div>
						))}
					</div>
				</section>
			) : null}

			{enabled && items && items.length === 0 ? (
				<p className="py-10 text-center text-sm text-muted-foreground">
					Nothing yet. Your first brief arrives{" "}
					{assistant?.nextBriefAt
						? formatWhen(assistant.nextBriefAt, settings?.timezone)
						: "at the time you set"}
					, or tap Brief now.
				</p>
			) : null}

			{assistant ? (
				<AssistantSettingsDialog
					open={settingsOpen}
					onOpenChange={setSettingsOpen}
					initial={assistant.settings}
					canWatch={assistant.canWatch}
					minWatchHours={assistant.minWatchHours}
				/>
			) : null}
		</div>
	);
}
