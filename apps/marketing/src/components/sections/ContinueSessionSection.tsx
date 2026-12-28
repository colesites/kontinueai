import { Reveal } from "@/components/anim/Reveal";
import {
	DesktopFrame,
	DialogFrame,
	SectionHeading,
} from "@/components/marketing/ProductFrame";
import { sessionSources } from "@/data/agents";

const points = [
	{
		title: "Find it",
		text: `Kontinue lists the sessions already on your computer from ${sessionSources.slice(0, -1).join(", ")} and ${sessionSources.at(-1)}. The ones that just hit a limit come first.`,
	},
	{
		title: "Hand it over",
		text: "The next model gets the original task, recent turns, the plan and the files that changed. You don’t explain the project again.",
	},
	{
		title: "Switch whenever you like",
		text: "Move a live thread to another agent or model the same way, before a limit stops you.",
	},
];

/** Desktop: continuing a coding session. Shared chat links are a separate section. */
export function ContinueSessionSection() {
	return (
		<section id="continue" className="overflow-hidden py-20 lg:py-28">
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<Reveal>
					<SectionHeading title="Hit a limit? Continue the same session.">
						Claude Code hits its limit halfway through a fix. Open the same
						session in Kontinue, choose Codex, and send “continue”.
					</SectionHeading>
				</Reveal>

				<Reveal className="relative mt-12 pb-16 lg:pb-24">
					<DesktopFrame
						src="/product/desktop-resume.webp"
						alt="A thread that began in Claude Code and was finished by GPT-6.3 Astra in Codex, in the same project"
						className="lg:w-[86%]"
					/>
					<div className="absolute -right-1 bottom-0 w-[46%] max-w-[25rem] sm:right-0">
						<DialogFrame
							src="/product/import-sessions.webp"
							alt="Kontinue’s import window listing sessions from Claude Code, Codex, Cursor, Antigravity, Gemini CLI and OpenCode, with two marked as having hit a limit"
							width={1236}
							height={1236}
							className="max-sm:rounded-lg"
						/>
					</div>
				</Reveal>

				<Reveal
					as="ol"
					stagger={0.08}
					className="mt-12 grid gap-x-10 gap-y-8 md:grid-cols-3"
				>
					{points.map((point, index) => (
						<li
							key={point.title}
							data-anim
							className="border-t border-border-strong pt-5"
						>
							<h3 className="font-display text-xl tracking-tight">
								<span className="mr-2 text-brand">{index + 1}</span>
								{point.title}
							</h3>
							<p className="mt-2 leading-relaxed text-muted-foreground">
								{point.text}
							</p>
						</li>
					))}
				</Reveal>
			</div>
		</section>
	);
}
