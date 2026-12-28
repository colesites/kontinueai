import { ArrowRight, Check } from "lucide-react";
import Link from "swift-rust/link";
import { Reveal } from "@/components/anim/Reveal";
import { SectionHeading } from "@/components/marketing/ProductFrame";
import { formatUsd, plans } from "@/data/product";

const paid = plans.filter((plan) => plan.monthlyPriceUsd > 0);
const free = plans.find((plan) => plan.id === "free");
const pro = plans.find((plan) => plan.id === "pro");

const freeList = [
	"The desktop app, with every agent and parallel threads",
	"Claude Code, Codex, Cursor and others on your own plans",
	"Continue coding sessions from the tools on your computer",
	"Remote control from your phone",
	`K-AI 1.0 for chat, Kode 1.0 for code, and ${free?.limits.automaticImports ?? 10} conversation imports a month`,
];

const paidList = [
	"Models from OpenAI, Anthropic, Google and others, without a separate subscription to each",
	"A model to fall back on when your other plans run out",
	"More imports, web searches, file uploads and memory",
	"An assistant that briefs you each morning from your connected apps",
	`Canvas, Live voice and frontier models from ${pro?.name ?? "Pro"}`,
];

function List({ items }: { items: string[] }) {
	return (
		<ul className="mt-6 space-y-3.5">
			{items.map((item) => (
				<li key={item} className="flex gap-3 leading-relaxed">
					<Check
						aria-hidden
						className="mt-1 size-4 shrink-0 text-brand"
						strokeWidth={2.5}
					/>
					{item}
				</li>
			))}
		</ul>
	);
}

/** Why use it, and what paying adds. Also shown on /pricing. */
export function WhyKontinueSection({
	showLink = true,
}: {
	showLink?: boolean;
}) {
	return (
		<section
			id="why"
			className="border-y border-border bg-secondary/40 py-20 lg:py-28"
		>
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<Reveal>
					<SectionHeading title="Free with your own plans. Paid when you want ours.">
						You don’t need another AI subscription to use Kontinue. Upgrade when
						you’d rather have the models, higher limits and creative tools in
						one bill.
					</SectionHeading>
				</Reveal>

				<div className="mt-14 grid gap-12 md:grid-cols-2 md:gap-0">
					<Reveal className="md:pr-12">
						<h3 className="font-display text-2xl tracking-tight">
							Free <span className="text-muted-foreground">$0</span>
						</h3>
						<List items={freeList} />
					</Reveal>
					<Reveal className="md:border-l md:border-border-strong md:pl-12">
						<h3 className="font-display text-2xl tracking-tight">
							Paid plans{" "}
							<span className="text-muted-foreground">
								from {formatUsd(paid[0]?.monthlyPriceUsd ?? 0)} a month
							</span>
						</h3>
						<List items={paidList} />
					</Reveal>
				</div>

				{showLink ? (
					<Link
						href="/pricing"
						className="group mt-10 inline-flex items-center gap-1.5 font-medium text-brand-strong"
					>
						Compare plans and limits
						<ArrowRight className="size-4 transition-transform group-hover:translate-x-0.5" />
					</Link>
				) : null}
			</div>
		</section>
	);
}
