import { Reveal } from "@/components/anim/Reveal";
import { TrackedLink } from "@/components/marketing/TrackedLink";
import { appLinks } from "@/data/product";

export function FinalCTA() {
	return (
		<section className="bg-background py-20 lg:py-28">
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<Reveal y={32}>
					<div className="glow-rail rounded-[2rem]">
						<div className="relative overflow-hidden rounded-[inherit] bg-foreground px-6 py-16 text-center sm:px-12 sm:py-24">
							<div
								aria-hidden
								className="bg-grid mask-fade-edges pointer-events-none absolute inset-0 opacity-[0.12] invert"
							/>
							<div className="@container relative">
								<h2 className="heading text-background">
									Your work deserves to continue.
								</h2>
								<p className="mx-auto mt-6 max-w-md text-lg leading-relaxed text-background/70">
									Open the session you left unfinished. Free to start, with the
									plans you already have.
								</p>
								<div className="mt-10 flex flex-col items-center justify-center gap-3 sm:flex-row">
									<TrackedLink
										href="/download"
										eventName="final_cta_download_clicked"
										eventProperties={{ location: "homepage_final" }}
										variant="brand"
										size="lg"
										className="w-full sm:w-auto"
									>
										Download Desktop
									</TrackedLink>
									<TrackedLink
										href={appLinks.signUp}
										target="_blank"
										rel="noopener noreferrer"
										eventName="final_cta_web_clicked"
										eventProperties={{ location: "homepage_final" }}
										size="lg"
										className="w-full border border-background/25 bg-transparent text-background hover:bg-background/10 sm:w-auto"
									>
										Try Kontinue Web
									</TrackedLink>
								</div>
							</div>
						</div>
					</div>
				</Reveal>
			</div>
		</section>
	);
}
