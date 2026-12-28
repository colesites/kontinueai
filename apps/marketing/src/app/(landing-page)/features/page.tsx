import { ArrowRight } from "lucide-react";
import type { Metadata } from "swift-rust";
import Link from "swift-rust/link";
import { PageHero, ProductCTA } from "@/components/marketing/PagePrimitives";
import {
	DesktopFrame,
	DialogFrame,
	SectionHeading,
} from "@/components/marketing/ProductFrame";
import { type FeatureGroup, featureGroups } from "@/data/features";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "Kontinue AI Features | Coding Agents, Chat, Canvas and More",
	description:
		"Everything in Kontinue AI: coding agents, session import, code review, automations, multi-model chat, K-AI 1.0, voice, images, video and connectors.",
	path: "/features",
});

function GroupImage({ image }: { image: NonNullable<FeatureGroup["image"]> }) {
	return image.kind === "window" ? (
		<DesktopFrame src={image.src} alt={image.alt} />
	) : (
		<DialogFrame
			src={image.src}
			alt={image.alt}
			width={image.width}
			height={image.height}
		/>
	);
}

export default function FeaturesPage() {
	return (
		<>
			<PageHero
				eyebrow="Features"
				title="Everything you can do in Kontinue."
				description="What each part does, where it runs, and which plan has it."
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "Features", href: "/features" },
				]}
			>
				<nav aria-label="Feature groups" className="mt-10">
					<ul className="flex flex-wrap gap-2.5">
						{featureGroups.map((group) => (
							<li key={group.id}>
								<a
									href={`#${group.id}`}
									className="inline-flex rounded-full border border-border-strong bg-card px-4 py-2 text-sm font-medium transition-colors hover:bg-accent"
								>
									{group.title}
								</a>
							</li>
						))}
					</ul>
				</nav>
			</PageHero>

			{featureGroups.map((group, index) => (
				<section
					key={group.id}
					id={group.id}
					className={`border-t border-border py-20 lg:py-28 ${index % 2 === 1 ? "bg-secondary/40" : ""}`}
				>
					<div className="mx-auto max-w-6xl px-5 lg:px-8">
						<div
							className={
								group.image
									? "grid items-center gap-10 lg:grid-cols-2 lg:gap-16"
									: ""
							}
						>
							<SectionHeading title={group.title}>
								{group.description}
							</SectionHeading>
							{group.image ? <GroupImage image={group.image} /> : null}
						</div>

						<ul className="mt-14 grid gap-x-12 md:grid-cols-2">
							{group.features.map((feature) => (
								<li
									key={feature.name}
									className="flex flex-col border-t border-border-strong py-6"
								>
									<h3 className="font-display text-xl tracking-tight">
										{feature.name}
									</h3>
									<p className="mt-2 leading-relaxed text-muted-foreground">
										{feature.text}
									</p>
									<p className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm">
										<span>
											{feature.where}, {feature.plan}
										</span>
										{feature.href ? (
											<Link
												href={feature.href}
												aria-label={`More about ${feature.name}`}
												className="group inline-flex items-center gap-1 font-medium text-brand-strong"
											>
												More
												<ArrowRight className="size-3.5 transition-transform group-hover:translate-x-0.5" />
											</Link>
										) : null}
									</p>
								</li>
							))}
						</ul>
					</div>
				</section>
			))}

			<div className="pt-20 lg:pt-28">
				<ProductCTA
					title="Try it on something real."
					description="Open a project or a chat you left unfinished. Free to start."
					eventName="features_signup_clicked"
				/>
			</div>
		</>
	);
}
