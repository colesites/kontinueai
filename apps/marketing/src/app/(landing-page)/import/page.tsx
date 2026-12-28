import { ArrowRight } from "lucide-react";
import type { Metadata } from "swift-rust";
import Link from "swift-rust/link";
import {
	FAQList,
	PageHero,
	ProductCTA,
} from "@/components/marketing/PagePrimitives";
import {
	DialogFrame,
	SectionHeading,
} from "@/components/marketing/ProductFrame";
import { HowItWorksSection } from "@/components/sections/HowItWorksSection";
import { Image } from "@/components/ui/image";
import {
	appLinks,
	formatFileSize,
	importSources,
	moreImportSources,
	plans,
} from "@/data/product";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "Import ChatGPT, Claude and Gemini Chats | Kontinue AI",
	description:
		"Paste a share link from ChatGPT, Claude, Gemini, Grok, Perplexity or DeepSeek and continue the conversation on another model. See what transfers.",
	path: "/import",
});

const free = plans[0];

const transfers = [
	"The text of every message in the share",
	"Who said what, in the original order",
	"Code blocks, lists and other text formatting where the shared page includes it",
];

const stays = [
	"Images, uploaded files and voice recordings",
	"Tool output the other app leaves out of its shared page",
	"That app’s memory, custom instructions and project settings",
	"Messages sent after you created the link",
];

const faqs = [
	{
		question: "Can I choose a different model after importing?",
		answer:
			"Yes. Use K-AI 1.0 or any other model on your plan, and change it again later in the same conversation.",
	},
	{
		question: "Why didn’t my link import?",
		answer:
			"The shared page has to open without signing in. Open the link in a private window: if you can’t read the chat there, Kontinue can’t either. Turn sharing on again and copy a new link. Workspace accounts sometimes block public links.",
	},
	{
		question: "Can I import my whole ChatGPT history?",
		answer: `Yes. Export your data from ChatGPT and upload the conversations.json file. The Free plan accepts files up to ${formatFileSize(free.limits.importUploadBytes)}.`,
	},
	{
		question: "Is importing free?",
		answer: `The Free plan includes ${free.limits.automaticImports} imports a month. Paid plans include more.`,
	},
	{
		question: "Can I import a Claude Code or Codex session here?",
		answer:
			"Those live on your computer rather than behind a link, so the desktop app imports them. It finds the sessions for you and continues them in the same project.",
	},
	{
		question: "Is my imported conversation private?",
		answer:
			"It is saved to your account and is not used to train AI models. The original share link stays public until you turn it off in the app it came from.",
	},
];

export default function ImportPage() {
	return (
		<>
			<PageHero
				eyebrow="Import conversations"
				title="Bring the chat. Continue."
				description="Paste a share link from another AI app and continue the conversation in Kontinue, on the model you choose."
				primary={{
					label: "Import a conversation",
					href: appLinks.import,
					eventName: "import_page_cta_clicked",
				}}
				secondary={{ label: "What transfers", href: "#transfers" }}
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "Import", href: "/import" },
				]}
			/>

			<HowItWorksSection />

			<section className="py-20 lg:py-28">
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<SectionHeading title="Where you can import from">
						Links must be public. The guides show where each app keeps its Share
						button.
					</SectionHeading>
					<ul className="mt-12 border-t border-border-strong">
						{importSources.map((source) => (
							<li
								key={source.id}
								className="grid gap-x-8 gap-y-2 border-b border-border py-6 md:grid-cols-[13rem_1fr_9rem] md:items-baseline"
							>
								<h3 className="font-display flex items-center gap-3 text-xl tracking-tight">
									{source.logo ? (
										<Image
											src={source.logo}
											alt=""
											width={24}
											height={24}
											className="size-6 object-contain"
										/>
									) : null}
									{source.name}
								</h3>
								<p className="leading-relaxed text-muted-foreground">
									<span className="font-medium text-foreground">
										{source.methods.join(" or ")}.
									</span>{" "}
									{source.limitations}
								</p>
								{source.guidePath ? (
									<Link
										href={source.guidePath}
										aria-label={`${source.name} import guide`}
										className="group inline-flex items-center gap-1.5 text-sm font-medium text-brand-strong md:justify-self-end"
									>
										Read the guide
										<ArrowRight className="size-4 transition-transform group-hover:translate-x-0.5" />
									</Link>
								) : null}
							</li>
						))}
					</ul>
					<p className="mt-6 text-muted-foreground">
						Public links from {moreImportSources.slice(0, -1).join(", ")} and{" "}
						{moreImportSources.at(-1)} work too.
					</p>
				</div>
			</section>

			<section
				id="transfers"
				className="border-y border-border bg-secondary/40 py-20 lg:py-28"
			>
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<SectionHeading title="What transfers, and what doesn’t">
						Kontinue reads the page your link opens. If something isn’t on that
						page, it can’t come over.
					</SectionHeading>
					<div className="mt-12 grid gap-12 md:grid-cols-2 md:gap-0">
						{[
							{ title: "Comes over", items: transfers },
							{ title: "Stays behind", items: stays },
						].map((group, index) => (
							<div
								key={group.title}
								className={
									index === 0
										? "md:pr-12"
										: "md:border-l md:border-border-strong md:pl-12"
								}
							>
								<h3 className="font-display text-2xl tracking-tight">
									{group.title}
								</h3>
								<ul className="mt-5">
									{group.items.map((item) => (
										<li
											key={item}
											className="border-t border-border py-3.5 leading-relaxed text-muted-foreground"
										>
											{item}
										</li>
									))}
								</ul>
							</div>
						))}
					</div>
					<p className="mt-10 max-w-2xl text-muted-foreground">
						Uploaded export files are deleted after they are read. More in our{" "}
						<Link
							href="/security"
							className="font-medium text-brand-strong underline-offset-4 hover:underline"
						>
							security overview
						</Link>
						.
					</p>
				</div>
			</section>

			<section className="py-20 lg:py-28">
				<div className="mx-auto grid max-w-6xl items-center gap-12 px-5 lg:grid-cols-2 lg:gap-16 lg:px-8">
					<div>
						<SectionHeading title="Looking for a coding session?">
							Sessions from Claude Code, Codex, Cursor and other coding tools
							are files on your computer, not links. The desktop app finds them
							and continues them in the same project.
						</SectionHeading>
						<Link
							href="/#continue"
							className="group mt-6 inline-flex items-center gap-1.5 font-medium text-brand-strong"
						>
							See how the desktop app does it
							<ArrowRight className="size-4 transition-transform group-hover:translate-x-0.5" />
						</Link>
					</div>
					<DialogFrame
						src="/product/import-sessions.webp"
						alt="The desktop app listing coding sessions found on this Mac"
						width={1236}
						height={1236}
						className="mx-auto max-w-md"
					/>
				</div>
			</section>

			<FAQList items={faqs} title="Questions about importing" />
			<ProductCTA
				title="Continue your last conversation."
				description="Your first imports are free. Paste a link and send the next message."
				eventName="import_page_signup_clicked"
			/>
		</>
	);
}
