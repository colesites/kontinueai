"use client";

import { Play } from "lucide-react";
import { useState } from "react";
import { Image } from "@/components/ui/image";
import { track } from "@/lib/analytics";

/**
 * A YouTube video behind its thumbnail. The player (about 1 MB of scripts, and
 * YouTube's cookies) only loads once someone presses play.
 */
export function VideoEmbed({
	id,
	title,
	poster,
	duration,
	location,
}: {
	id: string;
	title: string;
	poster: string;
	/** Shown on the thumbnail, such as "1:04". */
	duration: string;
	/** Where the video sits, for analytics. */
	location: string;
}) {
	const [playing, setPlaying] = useState(false);

	return (
		<div className="relative aspect-video overflow-hidden rounded-[1.15rem] border border-border-strong bg-card card-shadow">
			{playing ? (
				<iframe
					src={`https://www.youtube-nocookie.com/embed/${id}?autoplay=1&rel=0`}
					title={title}
					allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share"
					referrerPolicy="strict-origin-when-cross-origin"
					allowFullScreen
					className="absolute inset-0 size-full"
				/>
			) : (
				<button
					type="button"
					onClick={() => {
						track("demo_video_played", { location });
						setPlaying(true);
					}}
					aria-label={`Play video: ${title}`}
					className="group absolute inset-0 size-full cursor-pointer"
				>
					<Image
						src={poster}
						alt=""
						width={1280}
						height={720}
						className="size-full object-cover"
					/>
					<span className="absolute bottom-4 left-4 inline-flex items-center gap-2.5 rounded-full bg-foreground py-2.5 pl-4 pr-5 text-sm font-medium text-background transition-transform duration-200 group-hover:scale-[1.03] sm:bottom-6 sm:left-6">
						<Play className="size-4 fill-current" />
						Watch the demo
						<span className="tabular-nums text-background/60">{duration}</span>
					</span>
				</button>
			)}
		</div>
	);
}
