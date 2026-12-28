import type { Metadata } from "swift-rust";
import {
	FAQList,
	PageHero,
	ProductCTA,
} from "@/components/marketing/PagePrimitives";
import { SectionHeading } from "@/components/marketing/ProductFrame";
import { FeaturesSection } from "@/components/sections/FeaturesSection";
import { appLinks, plans } from "@/data/product";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "Kontinue Web | Continue AI Chats on Any Model",
	description:
		"Bring conversations from ChatGPT, Claude and Gemini into your browser, switch models in the same thread, and work with memory, projects and connected apps.",
	path: "/web",
});

const DEMO_SRC =
	"https://res.cloudinary.com/djsskkp4r/video/upload/q_auto/f_auto/v1784125732/Kontinue_AI_Demo_lqp7s6.mp4";
const DEMO_POSTER =
	"https://res.cloudinary.com/djsskkp4r/video/upload/so_2,q_auto/v1784125732/Kontinue_AI_Demo_lqp7s6.jpg";

const more = [
	{
		title: "Agents for longer jobs",
		text: "Research, Coding, Marketing and Personal Assistant agents each bring their own instructions and tools.",
	},
	{
		title: "A morning brief",
		text: "Assistant reads your connected apps, tells you what needs attention, and suggests actions. They run only when you approve them.",
	},
	{
		title: "Memory and tasks",
		text: "Kontinue can remember useful details and keep a task list, so a new chat doesn’t start from zero.",
	},
	{
		title: "Live voice",
		text: "Talk with a realtime model and interrupt it as you would a person. Included from Pro.",
	},
	{
		title: "Canvas",
		text: "Generate and arrange images and short videos in one space. Included from Pro.",
	},
	{
		title: "Remote control",
		text: "Open the threads running on your computer, approve commands and send new prompts.",
	},
];

const choose = [
	["Continue a chat from another AI app", "Yes", "Yes"],
	["Chat with K-AI 1.0 and other models", "Yes", "Yes"],
	["Run Claude Code, Codex and Cursor on your plans", "No", "Yes"],
	["Work in your local projects and terminal", "No", "Yes"],
	["Follow and steer threads on your computer", "Yes", "Yes"],
	["Use on a phone", "In the browser", "No"],
];

const free = plans[0];

const faqs = [
	{
		question: "Is Kontinue Web free?",
		answer: `Yes. The Free plan includes K-AI 1.0, ${free.limits.automaticImports} conversation imports and ${free.limits.webSearches} web searches a month. Paid plans add models from other providers, higher limits and more tools.`,
	},
	{
		question: "Do I need the desktop app?",
		answer:
			"Only for coding agents and local projects. Chat, imports, memory, projects and connectors all work in the browser.",
	},
	{
		question: "Do I use the same account on both?",
		answer:
			"Yes. Sign in with the same account and your chats and threads are on both.",
	},
];

export default function WebPage() {
	return (
		<>
			<PageHero
				eyebrow="Kontinue Web"
				title="Continue any chat in your browser."
				description="Import a conversation from another AI app, choose the model that suits the next question, and keep everything in one place. Nothing to install."
				primary={{
					label: "Try Kontinue Web",
					href: appLinks.signUp,
					eventName: "web_page_signup_clicked",
				}}
				secondary={{ label: "See how import works", href: "/import" }}
				breadcrumbs={[
					{ name: "Home", href: "/" },
					{ name: "Web", href: "/web" },
				]}
			>
				<div className="card-shadow mt-16 aspect-[1920/1200] overflow-hidden rounded-[1.15rem] border border-border-strong bg-foreground">
					<video
						aria-label="Screen recording: importing a shared conversation into Kontinue Web and continuing it"
						autoPlay
						className="block size-full object-cover"
						disablePictureInPicture
						disableRemotePlayback
						loop
						muted
						playsInline
						poster={DEMO_POSTER}
						preload="metadata"
						src={DEMO_SRC}
						width={1920}
						height={1200}
					>
						<track kind="captions" />
					</video>
				</div>
			</PageHero>

			<FeaturesSection />

			<section className="border-t border-border bg-secondary/40 py-20 lg:py-28">
				<div className="mx-auto max-w-6xl px-5 lg:px-8">
					<SectionHeading title="More than a chat window" />
					<dl className="mt-12 grid gap-x-12 md:grid-cols-2">
						{more.map((item) => (
							<div
								key={item.title}
								className="border-t border-border-strong py-6"
							>
								<dt className="font-display text-xl tracking-tight">
									{item.title}
								</dt>
								<dd className="mt-2 leading-relaxed text-muted-foreground">
									{item.text}
								</dd>
							</div>
						))}
					</dl>
				</div>
			</section>

			<section className="py-20 lg:py-28">
				<div className="mx-auto max-w-4xl px-5 lg:px-8">
					<SectionHeading title="Web or desktop?">
						Use the web for conversations and the desktop app for code. One
						account covers both.
					</SectionHeading>
					<table className="mt-10 w-full text-left">
						<thead>
							<tr className="border-b border-border-strong text-sm">
								<th scope="col" className="py-3 font-medium">
									What you want to do
								</th>
								<th scope="col" className="w-24 py-3 font-medium sm:w-36">
									Web
								</th>
								<th scope="col" className="w-20 py-3 font-medium sm:w-28">
									Desktop
								</th>
							</tr>
						</thead>
						<tbody>
							{choose.map(([task, web, desktop]) => (
								<tr key={task} className="border-b border-border">
									<th scope="row" className="py-4 pr-4 font-normal">
										{task}
									</th>
									{[web, desktop].map((value, index) => (
										<td
											key={index === 0 ? "web" : "desktop"}
											className={
												value === "No" ? "text-muted-foreground" : "font-medium"
											}
										>
											{value}
										</td>
									))}
								</tr>
							))}
						</tbody>
					</table>
				</div>
			</section>

			<FAQList items={faqs} title="Questions about Kontinue Web" />
			<ProductCTA
				title="Bring your next chat with you."
				description="Start free with K-AI 1.0 and import your first conversation."
				eventName="web_page_final_signup_clicked"
			/>
		</>
	);
}
