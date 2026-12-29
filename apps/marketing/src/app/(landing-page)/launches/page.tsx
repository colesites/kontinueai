import type { Metadata } from "swift-rust";
import { Breadcrumbs } from "@/components/marketing/PagePrimitives";
import { Image } from "@/components/ui/image";
import { launches } from "@/data/launches";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "Where Kontinue AI Has Launched",
	description:
		"Find Kontinue AI on the sites where it has launched: follow along, leave a review or get the desktop app for Mac, Windows and Linux.",
	path: "/launches",
});

const tile =
	"flex h-44 flex-col items-center justify-center gap-4 rounded-2xl border border-border bg-card px-5 transition-colors hover:border-foreground/20 hover:bg-accent";

export default function LaunchesPage() {
	return (
		<section className="relative overflow-hidden px-5 pt-32 pb-24 lg:px-8 lg:pt-40 lg:pb-32">
			<div
				aria-hidden
				className="bg-grid mask-fade-edges pointer-events-none absolute inset-x-0 top-0 h-[32rem] opacity-50"
			/>
			<div className="@container relative mx-auto max-w-6xl">
				<Breadcrumbs
					items={[
						{ name: "Home", href: "/" },
						{ name: "Launches", href: "/launches" },
					]}
				/>
				<h1 className="heading">Where we’ve launched</h1>
				<p className="mt-7 max-w-2xl text-lg leading-relaxed text-muted-foreground sm:text-xl">
					Kontinue AI around the web. Say hello, leave a review or follow along.
				</p>

				<ul className="mt-14 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
					{launches.map((launch) => (
						<li key={launch.href}>
							<a
								href={launch.href}
								target="_blank"
								rel="noopener noreferrer"
								className={tile}
							>
								<Image
									src={launch.logo}
									alt={launch.wordmark ? launch.name : ""}
									width={160}
									height={48}
									className="h-12 w-auto max-w-40 object-contain"
								/>
								{launch.wordmark ? null : (
									<span className="font-medium text-foreground">
										{launch.name}
									</span>
								)}
							</a>
						</li>
					))}
				</ul>

				{/* The desktop app's screens are drawn with Slint. Its free licence asks
				    for this badge, as it is, on a public page where visitors easily find
				    it. This is that page; without it we'd have to buy a licence. */}
				<h2 className="mt-20 font-display text-xl tracking-tight">
					Built with
				</h2>
				<ul className="mt-5 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
					<li>
						<a
							href="https://slint.dev"
							target="_blank"
							rel="noopener noreferrer"
							className={tile}
						>
							<Image
								src="/made-with-slint.svg"
								alt="Made with Slint"
								width={106}
								height={48}
								className="h-12 w-auto"
							/>
						</a>
					</li>
				</ul>
			</div>
		</section>
	);
}
