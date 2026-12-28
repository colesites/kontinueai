import { DesktopDownloadButton } from "@/components/marketing/DesktopDownloadButton";
import { ParticleLogos } from "@/components/marketing/ParticleLogos";
import { DesktopFrame, PhoneFrame } from "@/components/marketing/ProductFrame";
import { TrackedLink } from "@/components/marketing/TrackedLink";

export function HeroSection({
	desktop = { version: null, downloads: null },
}: {
	/** Latest desktop release, for the download button. */
	desktop?: { version: string | null; downloads: string | null };
}) {
	return (
		<section className="relative flex min-h-svh flex-col justify-center overflow-x-clip pt-44 pb-16 sm:pt-52 xl:min-h-[max(100svh,46rem)] xl:py-0">
			<div
				aria-hidden
				className="bg-grid mask-fade-edges pointer-events-none absolute inset-0 opacity-70"
			/>

			<div className="relative z-10 mx-auto w-full max-w-6xl px-5 lg:px-8">
				<div className="text-center xl:w-[min(33vw,34rem)] xl:pt-12 xl:text-left">
					<h1 className="font-display text-[clamp(2.9rem,12.5vw,5.75rem)] leading-[0.98] font-semibold tracking-[-0.045em] xl:text-[min(4.7vw,5rem)]">
						Your AI session doesn’t have to end here. Continue.
					</h1>
					<p className="mx-auto mt-6 max-w-xl text-lg leading-relaxed text-muted-foreground xl:mx-0 xl:max-w-[27rem]">
						Kontinue AI is the agentic development environment (ADE) for
						continuing AI work across models and platforms, with the plans you
						already pay for.
					</p>
					<div className="mt-8">
						<DesktopDownloadButton
							location="homepage_hero"
							version={desktop.version}
							downloads={desktop.downloads}
							className="xl:items-start xl:text-left"
							secondary={
								<TrackedLink
									href="/web"
									eventName="hero_web_clicked"
									eventProperties={{ location: "homepage_hero" }}
									variant="outline"
									size="lg"
									className="w-full px-6 sm:w-auto"
								>
									Try Kontinue Web
								</TrackedLink>
							}
						/>
						<p className="mt-2 text-[13px] text-muted-foreground">
							iPhone and Android apps coming soon
						</p>
					</div>
				</div>
			</div>

			{/* Product: under the copy on small screens. On wide ones a tilted window
			    runs off the right edge with the phone in front, sized by the screen. */}
			<div className="relative mx-auto mt-14 w-full max-w-4xl px-5 pb-10 lg:px-8 xl:absolute xl:inset-y-0 xl:left-1/2 xl:mt-0 xl:w-[min(100vw,120rem)] xl:max-w-none xl:-translate-x-1/2 xl:p-0">
				<div className="xl:absolute xl:top-[calc(50%+min(5vw,6rem))] xl:left-[calc(63%-16rem)] xl:w-[59%] xl:-translate-y-1/2 xl:-rotate-4">
					<div className="animate-hero-in">
						<DesktopFrame
							src="/product/desktop-agents-1200.webp"
							srcSet="/product/desktop-agents-1200.webp 1200w, /product/desktop-agents.webp 2400w"
							sizes="(min-width: 1280px) 59vw, 100vw"
							alt="Kontinue AI on desktop: Claude Opus 5.6 leads a checkout task while Codex, Cursor and Antigravity each work on their own branch"
							priority
						/>
					</div>
				</div>
				<div className="absolute right-6 -bottom-4 w-[27%] max-w-[13.5rem] min-w-[7.5rem] xl:top-[calc(50%-min(5.5vw,6.6rem))] xl:right-auto xl:bottom-auto xl:left-[83%] xl:w-[14%] xl:max-w-none xl:-translate-y-1/2 xl:rotate-6">
					<div className="animate-hero-in [animation-delay:0.15s]">
						<PhoneFrame
							src="/product/phone-threads.webp"
							alt="The same threads on a phone, with one waiting for an answer"
							priority
							className="w-full max-xl:rounded-[1.5rem] max-xl:p-1 max-xl:[&>div]:rounded-[1.25rem]"
						/>
					</div>
				</div>
			</div>

			{/* The models and agents Kontinue works with, around the product. */}
			<div className="pointer-events-none absolute inset-x-0 top-0 h-[42rem] xl:h-[calc(100%+8rem)]">
				<ParticleLogos />
			</div>
		</section>
	);
}
