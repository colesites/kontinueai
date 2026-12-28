import { ArrowUpRight } from "lucide-react";
import type { Metadata } from "swift-rust";
import Link from "swift-rust/link";
import { PageHero, ProductCTA } from "@/components/marketing/PagePrimitives";
import { SectionHeading } from "@/components/marketing/ProductFrame";
import { TrackedLink } from "@/components/marketing/TrackedLink";
import { PostWall } from "@/components/sections/TestimonialsSection";
import { appLinks, product } from "@/data/product";
import { caseStudies, testimonials } from "@/data/testimonials";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "Customers and Feedback | Kontinue AI",
	description:
		"How people use Kontinue AI to continue coding sessions and conversations, and how to share your own story.",
	path: "/customers",
});

const prompts = [
	"What were you working on when you hit a limit?",
	"Which tool did you come from, and what did you continue on?",
	"What still gets in your way?",
];

export default function CustomersPage() {
	const hasStories = testimonials.length > 0 || caseStudies.length > 0;
	return (
		<>
			<PageHero
				eyebrow="Customers"
				title={
					hasStories ? "What people say." : "Tell us what you’re continuing."
				}
				description={
					hasStories
						? "Posts and replies from X, in their own words."
						: "Kontinue is young, and we only publish quotes from real people who agreed to share them. Yours could be the first."
				}
				primary={{
					label: "Share your feedback",
					href: appLinks.feedback,
					eventName: "customers_feedback_clicked",
				}}
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "Customers", href: "/customers" },
				]}
			/>

			{testimonials.length > 0 ? (
				<section className="py-16 lg:py-20">
					<div className="mx-auto max-w-6xl px-5 lg:px-8">
						<PostWall posts={testimonials} />
					</div>
				</section>
			) : null}

			{caseStudies.length > 0 ? (
				<section className="py-16 lg:py-20">
					<div className="mx-auto max-w-6xl px-5 lg:px-8">
						<SectionHeading title="Longer stories" />
						<ul className="mt-10 border-t border-border-strong">
							{caseStudies.map((study) => (
								<li key={study.href} className="border-b border-border py-6">
									<Link href={study.href} className="group block">
										<p className="text-sm text-muted-foreground">
											{study.customer}
										</p>
										<h3 className="font-display mt-1 text-2xl tracking-tight group-hover:text-brand-strong">
											{study.title}
										</h3>
										<p className="mt-2 max-w-2xl text-muted-foreground">
											{study.summary}
										</p>
									</Link>
								</li>
							))}
						</ul>
					</div>
				</section>
			) : null}

			<section className="border-y border-border bg-secondary/40 py-20 lg:py-28">
				<div className="mx-auto grid max-w-6xl gap-12 px-5 lg:grid-cols-2 lg:gap-20 lg:px-8">
					<div>
						<SectionHeading title="What we’d love to hear">
							A few honest lines help more than praise. Post on the feedback
							board, or write to us if you’d rather keep it private.
						</SectionHeading>
						<div className="mt-8 flex flex-wrap items-center gap-x-6 gap-y-4">
							<TrackedLink
								href={appLinks.feedback}
								target="_blank"
								rel="noopener noreferrer"
								eventName="customers_feedback_clicked"
								eventProperties={{ location: "customers_prompts" }}
							>
								Open the feedback board
								<ArrowUpRight />
							</TrackedLink>
							<a
								href={`mailto:${product.company.email.general}?subject=My%20Kontinue%20story`}
								className="link-underline font-medium text-brand-strong"
							>
								{product.company.email.general}
							</a>
						</div>
					</div>
					<ol>
						{prompts.map((prompt, index) => (
							<li
								key={prompt}
								className="font-display flex gap-5 border-t border-border-strong py-6 text-xl tracking-tight"
							>
								<span className="text-brand">{index + 1}</span>
								{prompt}
							</li>
						))}
					</ol>
				</div>
			</section>

			<div className="pt-20 lg:pt-28">
				<ProductCTA
					title="Haven’t tried it yet?"
					description="Continue one session you left unfinished and see how it feels."
					eventName="customers_signup_clicked"
				/>
			</div>
		</>
	);
}
