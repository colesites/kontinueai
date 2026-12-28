import type { Metadata } from "swift-rust";
import Link from "swift-rust/link";
import { JsonLd } from "@/components/marketing/JsonLd";
import {
	ContentSection,
	PageHero,
	ProductCTA,
} from "@/components/marketing/PagePrimitives";
import { SectionHeading } from "@/components/marketing/ProductFrame";
import { product } from "@/data/product";
import { pageMetadata } from "@/lib/metadata";
import {
	// founderSchema,
	organizationSchema,
} from "@/lib/structured-data";

export const metadata: Metadata = pageMetadata({
	title: "About Kontinue AI | Why AI Work Should Continue",
	description:
		"Why we are building Kontinue AI: an agentic development environment and workspace where AI work continues across models, tools and devices.",
	path: "/about",
});

const beliefs = [
	{
		title: "Work continues",
		text: "A limit, a new device or a better model is a reason to switch tools, not to start over.",
	},
	{
		title: "You choose the model",
		text: "No single model is best at everything. We include our own, K-AI 1.0, and make it easy to use the others, including the ones you already pay for.",
	},
	{
		title: "You can take it with you",
		text: "Imports bring your history in and exports let you take it out. A workspace should earn its place, not lock you in.",
	},
];

const facts = [
	["Company", product.company.name],
	["Product category", product.company.productCategory],
	// ["Founder", product.company.founder.name],
	["Market", product.company.market],
	["Website", product.company.website],
];

export default function AboutPage() {
	return (
		<>
			<JsonLd
				data={[
					organizationSchema,
					// { "@context": "https://schema.org", ...founderSchema },
				]}
			/>
			<PageHero
				eyebrow="About Kontinue AI"
				title="AI work shouldn’t end when a limit does."
				description="Kontinue AI is an agentic development environment and workspace for continuing AI work across models and platforms."
				primary={{
					label: "Download Desktop",
					href: "/download",
					eventName: "about_download_clicked",
				}}
				secondary={{ label: "Read the blog", href: "/blog" }}
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "About", href: "/about" },
				]}
			/>

			<section className="border-t border-border bg-secondary/40 py-20 lg:py-28">
				<div className="mx-auto grid max-w-6xl gap-8 px-5 lg:grid-cols-[0.9fr_1.1fr] lg:gap-20 lg:px-8">
					<SectionHeading title="The problem we kept running into" />
					<div className="space-y-5 text-lg leading-relaxed text-muted-foreground">
						<p>
							You’re an hour into a fix with Claude Code. The agent knows the
							bug, the files and the plan. Then you hit a usage limit, and all
							of that stays behind while you explain the project to another
							tool.
						</p>
						<p>
							The same thing happens in chat apps. A long conversation fills up,
							or another model would answer better, and moving means copying and
							pasting.
						</p>
						<p className="text-foreground">
							The context belongs to your work. It should go where your work
							goes.
						</p>
					</div>
				</div>
			</section>

			<section className="py-20 lg:py-28">
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<SectionHeading title="What we believe" />
					<dl className="mt-12 border-t border-border-strong">
						{beliefs.map((belief) => (
							<div
								key={belief.title}
								className="grid gap-x-12 gap-y-2 border-b border-border py-7 md:grid-cols-[18rem_1fr]"
							>
								<dt className="font-display text-2xl tracking-tight">
									{belief.title}
								</dt>
								<dd className="max-w-2xl text-lg leading-relaxed text-muted-foreground">
									{belief.text}
								</dd>
							</div>
						))}
					</dl>
				</div>
			</section>

			<ContentSection
				tone="muted"
				title="Where we’re going"
				description="Today you can move a session between agents on your computer, bring a chat in from another app, and steer it all from your phone. We want that to feel like one continuous piece of work, whichever model, tool or device you pick up next."
			/>

			{/* <ContentSection
				tone="dark"
				eyebrow="Founder"
				title={product.company.founder.name}
				description="Founder of Kontinue AI. We will publish a longer biography when more official details are ready."
			>
				<Link
					href="/authors/aderibigbe-adedamola"
					className="link-underline mt-8 inline-block font-medium text-background"
				>
					View founder and author profile
				</Link>
			</ContentSection> */}

			<ContentSection title="Company facts">
				<dl className="mt-12 grid gap-px overflow-hidden rounded-[1.4rem] border border-border bg-border sm:grid-cols-2 lg:grid-cols-4">
					{facts.map(([label, value]) => (
						<div key={label} className="bg-card p-6">
							<dt className="font-mono text-[0.65rem] uppercase tracking-widest text-muted-foreground">
								{label}
							</dt>
							<dd className="mt-3 font-display text-lg">{value}</dd>
						</div>
					))}
				</dl>
				<div className="mt-8 flex flex-wrap gap-5 text-sm">
					<Link
						href="/press"
						className="link-underline font-medium text-brand-strong"
					>
						Press and company assets
					</Link>
					<a
						href={`mailto:${product.company.email.support}`}
						className="link-underline font-medium text-brand-strong"
					>
						Contact Kontinue AI
					</a>
				</div>
			</ContentSection>

			<ProductCTA
				title="Continue something today."
				description="Bring one unfinished session or chat. It’s free to start."
				eventName="about_final_signup_clicked"
			/>
		</>
	);
}
