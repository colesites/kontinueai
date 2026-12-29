"use client";

import { api } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import { Button } from "@repo/ui/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@repo/ui/components/ui/dropdown-menu";
import { useMutation, useQuery } from "convex/react";
import {
	ArrowDown,
	Eraser,
	MoreHorizontal,
	Plug,
	Radar,
	Settings2,
	Sunrise,
} from "lucide-react";
import Link from "next/link";
import {
	Fragment,
	useCallback,
	useEffect,
	useLayoutEffect,
	useMemo,
	useRef,
	useState,
} from "react";
import { toast } from "sonner";
import { AssistantComposer } from "./AssistantComposer";
import { type Turn, type TurnActions, TurnView } from "./AssistantMessages";
import { AssistantSettingsDialog } from "./AssistantSettingsDialog";
import { dayLabel, formatWhen } from "./assistant-shared";

const PAGE = 60;
const IDEAS = [
	"What needs me today?",
	"Send me a brief every weekday at 8:00",
	"Tell me when a deployment fails",
	"Every Friday at 16:00, sum up what was merged this week",
];

function errorText(error: unknown): string {
	const data = (error as { data?: { message?: string } } | null)?.data;
	return data?.message ?? "Something went wrong. Try again.";
}

/** Has the server write the answer. It goes on when this page is closed. */
async function startReply(replyId: Id<"assistantItems">): Promise<void> {
	const response = await fetch("/api/assistant/reply", {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify({ replyId }),
	});
	if (!response.ok) {
		throw new Error((await response.text()) || "The answer didn't start.");
	}
}

export function AssistantClient() {
	const assistant = useQuery(api.assistant.get, {});
	const [limit, setLimit] = useState(PAGE);
	const came = useQuery(api.assistantChat.list, { limit });
	// The last list stays while a longer one comes.
	const kept = useRef(came);
	if (came) kept.current = came;
	const talk = came ?? kept.current;
	const items = talk?.items;

	const say = useMutation(api.assistantChat.say);
	const stop = useMutation(api.assistantChat.stop);
	const retry = useMutation(api.assistantChat.retry);
	const fail = useMutation(api.assistantChat.fail);
	const clear = useMutation(api.assistantChat.clear);
	const approve = useMutation(api.assistant.approve);
	const dismiss = useMutation(api.assistant.dismiss);
	const markAllSeen = useMutation(api.assistant.markAllSeen);
	const runNow = useMutation(api.assistant.runNow);

	const [settingsOpen, setSettingsOpen] = useState(false);
	const [about, setAbout] = useState<Turn | null>(null);

	const hasNew = items?.some((item) => item.status === "new") ?? false;
	useEffect(() => {
		if (!hasNew || document.hidden) return;
		const timer = setTimeout(() => void markAllSeen({}), 2500);
		return () => clearTimeout(timer);
	}, [hasNew, markAllSeen]);

	// The end stays in view, unless you scrolled up to read.
	const view = useRef<HTMLDivElement>(null);
	const [atEnd, setAtEnd] = useState(true);
	const following = useRef(true);
	const toEnd = useCallback((smooth = false) => {
		following.current = true;
		view.current?.scrollTo({
			top: view.current.scrollHeight,
			behavior: smooth ? "smooth" : "auto",
		});
	}, []);
	// biome-ignore lint/correctness/useExhaustiveDependencies: runs when the words change
	useLayoutEffect(() => {
		if (following.current) toEnd();
	}, [items, toEnd]);
	const onScroll = () => {
		const box = view.current;
		if (!box) return;
		const near = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
		following.current = near;
		setAtEnd(near);
	};

	const begin = useCallback(
		(replyId: Id<"assistantItems">) =>
			startReply(replyId).catch((error) =>
				fail({
					replyId,
					why: error instanceof Error ? error.message : "It didn't start.",
				}),
			),
		[fail],
	);

	const send = async (text: string): Promise<boolean> => {
		try {
			following.current = true;
			const { replyId } = await say({
				text,
				...(about ? { about: about._id } : {}),
				timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
			});
			setAbout(null);
			if (replyId) void begin(replyId);
			return true;
		} catch (error) {
			toast.error(errorText(error));
			return false;
		}
	};

	const actions = useMemo<TurnActions>(() => {
		const told = (error: unknown) => void toast.error(errorText(error));
		return {
			answer: setAbout,
			approve: (turn) => void approve({ itemId: turn._id }).catch(told),
			dismiss: (turn) => void dismiss({ itemId: turn._id }).catch(told),
			retry: (turn) =>
				void retry({ replyId: turn._id })
					.then(() => begin(turn._id))
					.catch(told),
		};
	}, [approve, dismiss, retry, begin]);

	const start = async (mode: "brief" | "watch") => {
		try {
			await runNow({ mode });
			toast.success(
				mode === "brief"
					? "Making your brief. It comes here in a minute."
					: "Checking your apps. You hear from it only if something needs you.",
			);
		} catch (error) {
			toast.error(errorText(error));
		}
	};

	const settings = assistant?.settings;
	const enabled = settings?.enabled ?? false;
	const running = items?.findLast(
		(item) => item.kind === "reply" && item.status === "running",
	);
	const status = !assistant
		? ""
		: !enabled
			? "Answers you here. It doesn't write on its own yet."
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
	const aboutWords = about
		? about.title || about.body.replace(/[#*_`>]/g, "").slice(0, 160)
		: null;
	const fresh = items?.length === 0;

	return (
		<div className="flex h-full w-full flex-col">
			<header className="flex h-14 shrink-0 items-center gap-3 border-b border-border/50 px-5">
				<h1 className="text-sm font-semibold">Assistant</h1>
				<p className="min-w-0 flex-1 truncate text-xs text-muted-foreground">
					{status}
				</p>
				{assistant?.canUse ? (
					<>
						<Button
							size="icon-sm"
							variant="ghost"
							aria-label="Assistant settings"
							title="Settings"
							onClick={() => setSettingsOpen(true)}
						>
							<Settings2 className="size-4" />
						</Button>
						<DropdownMenu>
							<DropdownMenuTrigger asChild>
								<Button
									size="icon-sm"
									variant="ghost"
									aria-label="More"
									title="More"
								>
									<MoreHorizontal className="size-4" />
								</Button>
							</DropdownMenuTrigger>
							<DropdownMenuContent align="end" className="w-52">
								<DropdownMenuItem onSelect={() => void start("brief")}>
									<Sunrise className="size-4" /> Brief me now
								</DropdownMenuItem>
								{assistant.canWatch ? (
									<DropdownMenuItem onSelect={() => void start("watch")}>
										<Radar className="size-4" /> Check my apps now
									</DropdownMenuItem>
								) : null}
								<DropdownMenuItem asChild>
									<Link href="/settings/connectors">
										<Plug className="size-4" /> Connected apps
									</Link>
								</DropdownMenuItem>
								<DropdownMenuSeparator />
								<DropdownMenuItem
									disabled={!items?.length}
									onSelect={() => {
										if (
											window.confirm(
												"Clear the whole conversation? This can't be undone.",
											)
										)
											void clear({});
									}}
								>
									<Eraser className="size-4" /> Clear the conversation
								</DropdownMenuItem>
							</DropdownMenuContent>
						</DropdownMenu>
					</>
				) : null}
			</header>

			{assistant && !assistant.canUse ? (
				<div className="m-auto max-w-md space-y-4 px-6 text-center">
					<p className="text-xl font-semibold tracking-tight">
						An assistant that writes to you first
					</p>
					<p className="text-sm text-muted-foreground">
						It reads your calendar, mail, GitHub and tasks, sends a morning
						brief, tells you what needs you, and answers whenever you write. It
						changes nothing without your yes. Included with every paid plan.
					</p>
					<Button size="sm" asChild>
						<Link href="/pricing">See plans</Link>
					</Button>
				</div>
			) : (
				<div className="relative min-h-0 flex-1">
					<div
						ref={view}
						onScroll={onScroll}
						className="absolute inset-0 overflow-y-auto"
					>
						<div className="mx-auto flex min-h-full w-full max-w-3xl flex-col justify-end gap-6 px-5 pb-44 pt-6">
							{talk?.more ? (
								<button
									type="button"
									onClick={() => {
										following.current = false;
										setLimit((now) => now + PAGE);
									}}
									className="mx-auto text-xs text-muted-foreground hover:text-foreground"
								>
									Show earlier messages
								</button>
							) : null}
							{fresh ? (
								<div className="my-auto space-y-5 text-center">
									<p className="text-2xl font-semibold tracking-tight">
										What should I take off your plate?
									</p>
									<div className="flex flex-wrap justify-center gap-2">
										{IDEAS.map((idea) => (
											<button
												key={idea}
												type="button"
												onClick={() => void send(idea)}
												className="rounded-full border border-border/70 px-3.5 py-2 text-xs text-muted-foreground transition-colors hover:bg-foreground/5 hover:text-foreground"
											>
												{idea}
											</button>
										))}
									</div>
								</div>
							) : null}
							{items?.map((turn, at) => {
								const day = dayLabel(turn.createdAt);
								const before = items[at - 1];
								return (
									<Fragment key={turn._id}>
										{!before || dayLabel(before.createdAt) !== day ? (
											<p className="text-center text-xs text-muted-foreground">
												{day}
											</p>
										) : null}
										<TurnView turn={turn} actions={actions} />
									</Fragment>
								);
							})}
						</div>
					</div>
					<div className="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-background via-background/80 to-transparent px-5 pb-5 pt-10">
						<div className="pointer-events-auto relative mx-auto w-full max-w-3xl">
							{atEnd ? null : (
								<button
									type="button"
									aria-label="Go to the newest message"
									title="Go to the newest message"
									onClick={() => toEnd(true)}
									className="surface-card absolute -top-12 left-1/2 flex size-8 -translate-x-1/2 items-center justify-center rounded-full"
								>
									<ArrowDown className="size-4" />
								</button>
							)}
							<AssistantComposer
								about={aboutWords}
								onAboutClear={() => setAbout(null)}
								onSend={send}
								onStop={() =>
									running ? void stop({ replyId: running._id }) : undefined
								}
								running={Boolean(running)}
								disabled={!assistant}
							/>
						</div>
					</div>
				</div>
			)}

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
