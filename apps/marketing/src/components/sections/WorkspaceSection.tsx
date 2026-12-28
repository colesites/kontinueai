"use client";

import {
	DesktopFrame,
	SectionHeading,
} from "@/components/marketing/ProductFrame";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";

const views = [
	{
		id: "design",
		label: "Design mode",
		text: "Describe a screen and see it drawn on a canvas, matched to your project. Change it by chat or by hand, then hand the exact design to an agent to build.",
		src: "/product/desktop-design.webp",
		alt: "Design mode with three phone screens for an Apple Pay checkout: cart, payment and confirmation, and a Build with agent button",
	},
	{
		id: "agents",
		label: "Build with agents",
		text: "Give one agent the task and let it hand parts to others. Each works in its own Git worktree, so nobody edits the same files.",
		src: "/product/desktop-agents.webp",
		alt: "One thread leading three agents: Codex is done, Cursor and Antigravity are working",
	},
	{
		id: "review",
		label: "Review the changes",
		text: "An agent reads the diff and lists what it found, with the reason and a fix. Nothing is edited until you say so.",
		src: "/product/desktop-review.webp",
		alt: "The Review panel with three findings; one is open and shows a wrong total and the line that fixes it",
	},
	{
		id: "bots",
		label: "Bots",
		text: "Give a bot a name and a job. It keeps its own thread, and it can start on a schedule or when a webhook arrives.",
		src: "/product/desktop-bots.webp",
		alt: "Three bots in the sidebar. Relay’s thread shows a production error it looked into and fixed on a branch",
	},
	{
		id: "schedule",
		label: "Schedule",
		text: "Set the routine work once: dependency updates on Mondays, a commit review each morning, failing checks every afternoon.",
		src: "/product/desktop-automations.webp",
		alt: "The Automations screen with five schedules, each with its time, project and next run",
	},
];

/** What the desktop workspace does, one real screen at a time. */
export function WorkspaceSection() {
	return (
		<section
			id="workspace"
			className="border-t border-border bg-secondary/40 py-20 lg:py-28"
		>
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<SectionHeading title="From first idea to merged pull request.">
					Design it, build it, review it, and leave the routine work to bots.
					All in one workspace.
				</SectionHeading>

				<Tabs defaultValue="design" className="mt-12">
					<div className="-mx-5 overflow-x-auto px-5 [scrollbar-width:none] lg:mx-0 lg:px-0">
						<TabsList
							aria-label="Workspace views"
							className="h-auto gap-1 rounded-full bg-accent p-1"
						>
							{views.map((view) => (
								<TabsTrigger
									key={view.id}
									value={view.id}
									className="cursor-pointer rounded-full px-4 py-2.5 sm:px-5"
								>
									{view.label}
								</TabsTrigger>
							))}
						</TabsList>
					</div>
					{/* Every view stays mounted in the same grid cell: switching never shows
					    an empty frame, and the page doesn't jump. */}
					<div className="mt-6 grid">
						{views.map((view) => (
							<TabsContent
								key={view.id}
								value={view.id}
								keepMounted
								className="col-start-1 row-start-1 flex min-w-0 flex-col justify-between transition-opacity duration-300 data-[state=inactive]:invisible data-[state=inactive]:opacity-0"
							>
								<p className="max-w-2xl text-lg leading-relaxed text-muted-foreground">
									{view.text}
								</p>
								<DesktopFrame src={view.src} alt={view.alt} className="mt-6" />
							</TabsContent>
						))}
					</div>
				</Tabs>

				<ul className="mt-10 flex flex-wrap gap-x-8 gap-y-3 text-muted-foreground">
					<li>Split panes and terminal</li>
					<li>Built-in browser you can point at</li>
					<li>Pull requests and check fixes</li>
					<li>Checkpoints to roll back</li>
					<li>Plugins, skills and MCP</li>
				</ul>
			</div>
		</section>
	);
}
