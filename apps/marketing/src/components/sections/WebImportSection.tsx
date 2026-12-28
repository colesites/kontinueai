import { ArrowRight } from "lucide-react";
import Link from "swift-rust/link";
import { Reveal } from "@/components/anim/Reveal";
import {
	DialogFrame,
	SectionHeading,
} from "@/components/marketing/ProductFrame";
import { VideoEmbed } from "@/components/marketing/VideoEmbed";

const steps = [
	[
		"Share",
		"Use Share in ChatGPT, Claude, Gemini or another app and copy the link.",
	],
	["Import", "Paste it into Kontinue. The messages come over in order."],
	["Continue", "Choose a model and send your next message."],
];

/** Web: continuing a shared conversation. Coding sessions are a separate section. */
export function WebImportSection() {
	return (
		<section id="import" className="py-20 lg:py-28">
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<div className="grid items-center gap-12 lg:grid-cols-2 lg:gap-16">
					<div>
						<Reveal>
							<SectionHeading title="Your conversations, wherever you need them.">
								Not everything starts in a code editor. Bring a chat from
								another AI app with its share link and keep talking.
							</SectionHeading>
						</Reveal>
						<Reveal as="ol" stagger={0.06} className="mt-8">
							{steps.map(([name, text], index) => (
								<li
									key={name}
									data-anim
									className="grid grid-cols-[1.5rem_1fr] gap-4 border-t border-border-strong py-4"
								>
									<span className="font-display text-lg text-brand">
										{index + 1}
									</span>
									<span>
										<span className="font-medium">{name}.</span>{" "}
										<span className="text-muted-foreground">{text}</span>
									</span>
								</li>
							))}
						</Reveal>
						<Link
							href="/import"
							className="group mt-4 inline-flex items-center gap-1.5 font-medium text-brand-strong"
						>
							See what transfers from each app
							<ArrowRight className="size-4 transition-transform group-hover:translate-x-0.5" />
						</Link>
					</div>
					<Reveal>
						<DialogFrame
							src="/product/import-link.webp"
							alt="Import from a link, with ChatGPT, Claude, Gemini, Grok, Perplexity and DeepSeek listed"
							width={1236}
							height={720}
						/>
					</Reveal>
				</div>

				<Reveal className="mx-auto mt-16 max-w-4xl lg:mt-24">
					<h3 className="font-display mb-6 text-center text-2xl tracking-tight">
						See it in 60 seconds
					</h3>
					<VideoEmbed
						id="XoGqT0fYEow"
						title="Meet Kontinue AI (In 60 Seconds)"
						poster="/product/demo-video.webp"
						duration="1:04"
						location="homepage"
					/>
				</Reveal>
			</div>
		</section>
	);
}
