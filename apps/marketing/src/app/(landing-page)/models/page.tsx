import type { Metadata } from "swift-rust";
import Link from "swift-rust/link";
import { PageHero, ProductCTA } from "@/components/marketing/PagePrimitives";
import { SectionHeading } from "@/components/marketing/ProductFrame";
import { Image } from "@/components/ui/image";
import {
	codingModelsByPlan,
	type ModelKind,
	modelCount,
	modelProviders,
} from "@/data/models";
import { appLinks, plans } from "@/data/product";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "AI Models on Kontinue AI | GPT, Claude, Gemini, Grok and More",
	description:
		"Every chat, image, voice and coding model in Kontinue AI, from OpenAI, Anthropic, Google, xAI, DeepSeek and others, and the plan each group needs.",
	path: "/models",
});

const kinds: Array<{
	kind: ModelKind;
	title: string;
	description: string;
}> = [
	{
		kind: "chat",
		title: "Chat",
		description:
			"For writing, research, reasoning and code. Change model at any point in a conversation.",
	},
	{
		kind: "image",
		title: "Image",
		description: "For creating and editing pictures in chat and Canvas.",
	},
	{
		kind: "voice",
		title: "Live voice",
		description:
			"For realtime conversations you can interrupt. Included from Pro.",
	},
];

const requestRows = [
	{ label: "K-AI 1.0", key: "kaiRequests" },
	{ label: "Basic models", key: "basicModelRequests" },
	{ label: "Pro models", key: "proModelRequests" },
	{ label: "Frontier models", key: "frontierModelRequests" },
] as const;

const planName = new Map(plans.map((plan) => [plan.id, plan.name]));

export default function ModelsPage() {
	return (
		<>
			<PageHero
				eyebrow="Models"
				title={`${modelCount} models. One conversation.`}
				description="Start on one model and finish on another without losing the thread. This list comes from the same catalogue as the app."
				primary={{
					label: "Start free",
					href: appLinks.signUp,
					eventName: "models_signup_clicked",
				}}
				secondary={{ label: "Which plan do I need?", href: "#plans" }}
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "Models", href: "/models" },
				]}
			>
				<nav aria-label="Model types" className="mt-10">
					<ul className="flex flex-wrap gap-2.5">
						{[
							...kinds.map(({ kind, title }) => ({ id: kind, title })),
							{ id: "coding", title: "Coding" },
						].map((item) => (
							<li key={item.id}>
								<a
									href={`#${item.id}`}
									className="inline-flex rounded-full border border-border-strong bg-card px-4 py-2 text-sm font-medium transition-colors hover:bg-accent"
								>
									{item.title}
								</a>
							</li>
						))}
					</ul>
				</nav>
			</PageHero>

			{kinds.map((group, index) => (
				<section
					key={group.kind}
					id={group.kind}
					className={`border-t border-border py-20 lg:py-28 ${index % 2 === 1 ? "bg-secondary/40" : ""}`}
				>
					<div className="mx-auto max-w-6xl px-5 lg:px-8">
						<SectionHeading title={group.title}>
							{group.description}
						</SectionHeading>
						<div className="mt-12 border-t border-border-strong">
							{modelProviders.map((provider) => {
								const models = provider.models.filter(
									(model) => model.kind === group.kind,
								);
								if (models.length === 0) return null;
								return (
									<div
										key={provider.id}
										className="grid gap-x-8 gap-y-4 border-b border-border py-6 md:grid-cols-[13rem_1fr]"
									>
										<h3 className="font-display flex items-center gap-3 self-start text-xl tracking-tight">
											<Image
												src={provider.logo}
												alt=""
												width={24}
												height={24}
												className="size-6 object-contain"
											/>
											{provider.name}
										</h3>
										<ul className="grid grid-cols-2 gap-x-6 gap-y-2 pt-0.5 max-sm:text-[0.95rem] lg:grid-cols-3">
											{models.map((model) => (
												<li key={model.id} title={model.description}>
													{model.name}
													{model.hasFast ? (
														<span className="ml-2 text-sm text-muted-foreground">
															+ Fast
														</span>
													) : null}
												</li>
											))}
										</ul>
									</div>
								);
							})}
						</div>
					</div>
				</section>
			))}

			<section
				id="coding"
				className="border-t border-border bg-secondary/40 py-20 lg:py-28"
			>
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<SectionHeading title="Coding on desktop">
						Agents such as Claude Code and Codex use the models on your own
						subscription, on any Kontinue plan. These are the ones Kontinue
						includes as well.
					</SectionHeading>
					<dl className="mt-12 border-t border-border-strong">
						{codingModelsByPlan.map((group) => (
							<div
								key={group.plan}
								className="grid gap-x-8 gap-y-2 border-b border-border py-6 md:grid-cols-[13rem_1fr]"
							>
								<dt className="font-display text-xl tracking-tight">
									{group.plan === "free"
										? "Every plan"
										: group.plan === "max"
											? "Max"
											: `From ${planName.get(group.plan)}`}
								</dt>
								<dd className="leading-relaxed text-muted-foreground">
									{group.models.join(", ")}
								</dd>
							</div>
						))}
					</dl>
				</div>
			</section>

			<section id="plans" className="border-t border-border py-20 lg:py-28">
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<SectionHeading title="Which plan includes which models">
						Chat models are grouped by what they cost to run. A model can move
						to another group when its provider changes the price.
					</SectionHeading>
					<div className="mt-12 overflow-x-auto">
						<table className="w-full min-w-[40rem] text-left">
							<caption className="sr-only">
								Monthly chat requests by model group and plan
							</caption>
							<thead>
								<tr className="border-b border-border-strong">
									<th scope="col" className="py-3 text-sm font-medium">
										Requests a month
									</th>
									{plans.map((plan) => (
										<th key={plan.id} scope="col" className="py-3 font-medium">
											{plan.name}
										</th>
									))}
								</tr>
							</thead>
							<tbody>
								{requestRows.map((row) => (
									<tr key={row.key} className="border-b border-border">
										<th scope="row" className="py-4 pr-4 font-normal">
											{row.label}
										</th>
										{plans.map((plan) => {
											const value = plan.limits[row.key];
											return (
												<td
													key={plan.id}
													className={`tabular-nums ${value === 0 ? "text-muted-foreground" : "font-medium"}`}
												>
													{value === null
														? "Unlimited"
														: value === 0
															? "No"
															: value.toLocaleString("en-US")}
												</td>
											);
										})}
									</tr>
								))}
							</tbody>
						</table>
					</div>
					<p className="mt-6 max-w-2xl text-muted-foreground">
						Starter’s Basic group is GPT-5.4 mini, Gemini 3 Flash and Gemini 3.1
						Flash Lite.{" "}
						<Link
							href="/pricing"
							className="font-medium text-brand-strong underline-offset-4 hover:underline"
						>
							Compare every limit
						</Link>
						.
					</p>
				</div>
			</section>

			<ProductCTA
				title="Pick a model for the next message."
				description="Start with K-AI 1.0 for free, and bring in the others when you need them."
				eventName="models_final_signup_clicked"
			/>
		</>
	);
}
