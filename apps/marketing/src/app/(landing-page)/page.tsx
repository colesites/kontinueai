"use bun";

import type { Metadata } from "swift-rust";
import { JsonLd } from "@/components/marketing/JsonLd";
import { AgentPlansSection } from "@/components/sections/AgentPlansSection";
import { ContinueSessionSection } from "@/components/sections/ContinueSessionSection";
import { FAQSection } from "@/components/sections/FAQSection";
import { FinalCTA } from "@/components/sections/FinalCTA";
import { HeroSection } from "@/components/sections/HeroSection";
import { RemoteSection } from "@/components/sections/RemoteSection";
import { TestimonialsSection } from "@/components/sections/TestimonialsSection";
import { WebImportSection } from "@/components/sections/WebImportSection";
import { WhyKontinueSection } from "@/components/sections/WhyKontinueSection";
import { WorkspaceSection } from "@/components/sections/WorkspaceSection";
import { testimonials } from "@/data/testimonials";
import {
	formatDownloads,
	getDesktopRelease,
	SHOW_DOWNLOADS_FROM,
} from "@/lib/desktop-release";
import { pageMetadata } from "@/lib/metadata";
import { softwareSchema } from "@/lib/structured-data";

export const metadata: Metadata = pageMetadata({
	title: "Kontinue AI | The ADE for Continuing AI Work Across Models",
	description:
		"Continue Claude Code and Codex sessions after a limit, run coding agents side by side on your own plans, and steer them from your phone. Free to start.",
	path: "/",
});

export default async function Home() {
	const release = await getDesktopRelease();
	const desktop = {
		version: release?.version ?? null,
		downloads:
			release && release.totalDownloads >= SHOW_DOWNLOADS_FROM
				? formatDownloads(release.totalDownloads)
				: null,
	};
	return (
		<>
			<JsonLd data={softwareSchema} />
			<HeroSection desktop={desktop} />
			<ContinueSessionSection />
			<AgentPlansSection />
			<RemoteSection />
			<WorkspaceSection />
			<WebImportSection />
			<WhyKontinueSection />
			<TestimonialsSection items={testimonials} />
			<FAQSection />
			<FinalCTA />
		</>
	);
}
