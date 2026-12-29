import type { Metadata } from "swift-rust";
import { pageMetadata } from "@/lib/metadata";

// Kept out of search and the sitemap until there is something to read here.
export const metadata: Metadata = pageMetadata({
	title: "Docs | Kontinue AI",
	description: "The Kontinue AI docs are coming soon.",
	path: "/docs",
	noIndex: true,
});

export default function DocsPage() {
	return (
		<section className="relative grid min-h-[80svh] place-items-center overflow-hidden px-5 py-32 text-center lg:px-8">
			<div
				aria-hidden
				className="bg-grid mask-fade-edges pointer-events-none absolute inset-0 opacity-50"
			/>
			<div className="@container relative w-full">
				<h1 className="heading">Docs</h1>
				<p className="mt-6 text-lg text-muted-foreground sm:text-xl">
					Coming soon
				</p>
			</div>
		</section>
	);
}
