import { Reveal } from "@/components/anim/Reveal";
import { SectionHeading } from "@/components/marketing/ProductFrame";
import { Image } from "@/components/ui/image";
import { builtInAgents, moreAgents } from "@/data/agents";

/** The agents Kontinue runs, on the visitor's own subscriptions. */
export function AgentPlansSection() {
	return (
		<section
			id="agents"
			className="border-t border-border bg-secondary/40 py-20 lg:py-28"
		>
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<div className="grid gap-12 lg:grid-cols-[0.9fr_1.1fr] lg:gap-20">
					<Reveal>
						<SectionHeading title="Use the AI plans you already pay for.">
							Kontinue runs each agent’s official command-line tool on your
							computer, signed in as you. Those turns use your own plan. They
							never count towards Kontinue’s limits, even on Free.
						</SectionHeading>
					</Reveal>

					<Reveal>
						<ul className="overflow-hidden rounded-[1.15rem] border border-border bg-card">
							{builtInAgents.map((agent) => (
								<li
									key={agent.name}
									className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-border px-5 py-5 last:border-b-0 sm:px-6"
								>
									<Image
										src={agent.src}
										alt=""
										width={28}
										height={28}
										className="size-7 object-contain"
									/>
									<span className="font-display text-xl tracking-tight">
										{agent.name}
									</span>
									<code className="rounded-lg bg-secondary px-3 py-1.5 font-mono text-[13px] text-muted-foreground sm:ml-auto">
										{agent.signIn}
									</code>
								</li>
							))}
						</ul>
						<p className="mt-4 text-sm text-muted-foreground">
							Already signed in? Kontinue finds the agents on your computer.
						</p>
					</Reveal>
				</div>

				<Reveal className="mt-14 flex flex-col gap-5 border-t border-border pt-8 lg:flex-row lg:items-baseline">
					<p className="shrink-0 font-medium">Also runs</p>
					<ul className="flex flex-wrap gap-x-7 gap-y-3 text-muted-foreground">
						{moreAgents.map((agent) => (
							<li key={agent.name} className="inline-flex items-center gap-2">
								{agent.src ? (
									<Image
										src={agent.src}
										alt=""
										width={18}
										height={18}
										className="size-[1.1rem] object-contain"
									/>
								) : null}
								{agent.name}
							</li>
						))}
						<li>and any agent that speaks ACP (Agent Client Protocol)</li>
					</ul>
				</Reveal>
			</div>
		</section>
	);
}
