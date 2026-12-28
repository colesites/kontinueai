import type { Metadata } from "swift-rust";
import Link from "swift-rust/link";
import { JsonLd } from "@/components/marketing/JsonLd";
import {
	ContentSection,
	FAQList,
	PageHero,
} from "@/components/marketing/PagePrimitives";
import { PricingComparison } from "@/components/marketing/PricingComparison";
import { PricingPlanGrid } from "@/components/sections/PricingPlanGrid";
import { WhyKontinueSection } from "@/components/sections/WhyKontinueSection";
import { pricingTiers } from "@/data/pricing";
import { pageMetadata } from "@/lib/metadata";
import { softwareSchema } from "@/lib/structured-data";

export const metadata: Metadata = pageMetadata({
	title: "Kontinue AI Pricing | Free With Your Own Plans",
	description:
		"Run Claude Code, Codex and Cursor on the plans you have for free. Compare what Starter, Plus, Pro and Max add: models, limits, Canvas and Live.",
	path: "/pricing",
});

const faqs = [
	{
		question: "Do Claude Code and Codex use up my Kontinue limits?",
		answer:
			"No. When an agent runs with your own sign-in, it uses that provider’s plan and its limits. Kontinue doesn’t count or charge for those turns on any plan.",
	},
	{
		question: "What happens when I reach a limit?",
		answer:
			"That model group or tool pauses until your allowance resets, and you can continue with another one. In the desktop app, paid plans keep Kode 1.0 working at a lighter pace.",
	},
	{
		question: "Can I cancel?",
		answer:
			"Yes, at any time in your account settings. You keep your plan until the end of the billing period. We don’t refund partial months.",
	},
	{
		question: "How does annual billing work?",
		answer:
			"You pay for the year up front at a lower monthly price. Limits still reset every month.",
	},
];

export default function PricingPage() {
	return (
		<>
			<JsonLd data={softwareSchema} />
			<PageHero
				eyebrow="Pricing"
				title="Start free. Pay for what you add."
				description="Coding agents that run on your own subscriptions cost nothing extra here. Pay when you want Kontinue’s included models, higher limits and creative tools."
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "Pricing", href: "/pricing" },
				]}
			/>

			<section className="bg-background pb-24 lg:pb-32">
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<div className="max-w-3xl">
						<h2 className="heading">
							Start small. Move up when the work grows.
						</h2>
						<p className="mt-6 text-lg leading-relaxed text-muted-foreground">
							Every plan has the desktop app. Plus suits most people who use
							other models daily. Pro and Max add Canvas, Live, video and
							Frontier models.
						</p>
					</div>
					<div className="mt-14">
						<PricingPlanGrid tiers={pricingTiers} location="pricing_page" />
					</div>
				</div>
			</section>

			<WhyKontinueSection showLink={false} />

			<ContentSection
				eyebrow="How credits work"
				title="Access is included. Metered AI work uses credits."
				description="AI usage credits keep different models and tools on one understandable balance. They do not charge you merely for opening a feature."
			>
				<div className="mt-12 grid gap-5 md:grid-cols-3">
					<article className="rounded-[1.35rem] border border-border bg-card p-7">
						<p className="font-mono text-xs text-brand">01</p>
						<h3 className="font-display mt-8 text-xl">Feature access</h3>
						<p className="mt-3 text-sm leading-relaxed text-muted-foreground">
							Every plan includes the desktop app, and Pro and Max include
							Canvas. Opening, editing or organising work does not spend
							credits.
						</p>
					</article>
					<article className="rounded-[1.35rem] border border-border bg-card p-7">
						<p className="font-mono text-xs text-brand">02</p>
						<h3 className="font-display mt-8 text-xl">AI work</h3>
						<p className="mt-3 text-sm leading-relaxed text-muted-foreground">
							Paid-model requests, web search, K-Image, K-Video, Live, Canvas AI
							actions and Kode AI runs use the shared credit balance.
						</p>
					</article>
					<article className="rounded-[1.35rem] border border-border bg-card p-7">
						<p className="font-mono text-xs text-brand">03</p>
						<h3 className="font-display mt-8 text-xl">Two safeguards</h3>
						<p className="mt-3 text-sm leading-relaxed text-muted-foreground">
							Each plan has request limits and a credit balance. Costlier model
							groups and heavier tools use more credits than Basic requests.
						</p>
					</article>
				</div>
				<div className="mt-5 grid grid-cols-2 overflow-hidden rounded-[1.35rem] border border-border bg-card sm:grid-cols-4">
					{[
						["Basic request", "1 credit"],
						["Pro request", "6 credits"],
						["Frontier request", "25 credits"],
						["Web search", "4 credits"],
						["K-Image", "20 credits"],
						["K-Video", "from 15/second"],
						["Kontinue Live", "2/second"],
						["Kode AI unit (up to 25K tokens)", "25 credits"],
					].map(([label, value]) => (
						<div key={label} className="border-b border-r border-border p-4">
							<p className="font-mono text-[10px] uppercase tracking-[0.12em] text-muted-foreground">
								{label}
							</p>
							<p className="mt-1.5 text-sm font-semibold tabular-nums">
								{value}
							</p>
						</div>
					))}
				</div>
				<p className="mt-4 text-xs leading-relaxed text-muted-foreground">
					These are operation rates. The feature-specific request, duration and
					build ceilings in the comparison table still apply.
				</p>
			</ContentSection>

			<section className="border-t border-border bg-secondary/40 py-24 lg:py-32">
				<div className="mx-auto max-w-[88rem] px-5 lg:px-8">
					<div className="max-w-3xl">
						<p className="eyebrow">Feature comparison</p>
						<h2 className="heading mt-5">Every limit, side by side.</h2>
						<p className="mt-6 text-lg leading-relaxed text-muted-foreground">
							Values are shown wherever quantity matters. On smaller screens,
							pick a plan and read its limits one by one.
						</p>
					</div>
					<div className="mt-14">
						<PricingComparison />
					</div>
					<div className="mt-8 flex flex-wrap gap-5 text-sm">
						<Link
							href="/models"
							className="link-underline font-medium text-brand-strong"
						>
							See every model
						</Link>
						<Link
							href="/legal/terms-of-service"
							className="link-underline font-medium text-brand-strong"
						>
							Read the Terms of Service
						</Link>
					</div>
				</div>
			</section>

			<FAQList items={faqs} title="Questions about billing" />
		</>
	);
}
