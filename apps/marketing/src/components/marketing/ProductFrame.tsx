import { Signal, Wifi } from "lucide-react";
import type { ReactNode } from "react";
import { Image } from "@/components/ui/image";
import { cn } from "@/lib/utils";

/** A desktop app screenshot (1440 x 900) with the macOS window buttons drawn in. */
export function DesktopFrame({
	src,
	srcSet,
	sizes,
	alt,
	priority,
	className,
}: {
	src: string;
	srcSet?: string;
	sizes?: string;
	alt: string;
	priority?: boolean;
	className?: string;
}) {
	return (
		<div
			className={cn(
				"@container relative overflow-hidden rounded-[0.9rem] border border-border-strong bg-card card-shadow",
				className,
			)}
		>
			<Image
				src={src}
				srcSet={srcSet}
				sizes={sizes}
				alt={alt}
				width={1440}
				height={900}
				priority={priority}
				className="block h-auto w-full"
			/>
			<span
				aria-hidden
				className="absolute left-[1.1cqw] top-[1.05cqw] flex gap-[0.55cqw]"
			>
				{["#ff5f57", "#febc2e", "#28c840"].map((color) => (
					<span
						key={color}
						className="size-[0.85cqw] rounded-full"
						style={{ background: color }}
					/>
				))}
			</span>
		</div>
	);
}

/** A phone around a mobile app screenshot (393 x 800, taken below the status bar). */
export function PhoneFrame({
	src,
	alt,
	priority,
	className,
}: {
	src: string;
	alt: string;
	priority?: boolean;
	className?: string;
}) {
	return (
		<div
			className={cn(
				"@container w-60 rounded-[2.4rem] bg-foreground p-[0.45rem] card-shadow",
				className,
			)}
		>
			<div className="overflow-hidden rounded-[2rem] bg-white">
				<div
					aria-hidden
					className="relative flex items-center justify-between px-[9cqw] pb-[1.5cqw] pt-[3.5cqw] text-[4.2cqw] font-semibold text-foreground"
				>
					9:41
					<span className="absolute left-1/2 top-[3cqw] h-[6.5cqw] w-[26cqw] -translate-x-1/2 rounded-full bg-foreground" />
					<span className="flex items-center gap-[1cqw]">
						<Signal className="size-[4.2cqw]" strokeWidth={2.5} />
						<Wifi className="size-[4.2cqw]" strokeWidth={2.5} />
					</span>
				</div>
				<Image
					src={src}
					alt={alt}
					width={393}
					height={800}
					priority={priority}
					className="block h-auto w-full"
				/>
			</div>
		</div>
	);
}

/** One of the app's own dialogs, cut out of the window. */
export function DialogFrame({
	src,
	alt,
	width,
	height,
	className,
}: {
	src: string;
	alt: string;
	width: number;
	height: number;
	className?: string;
}) {
	return (
		<Image
			src={src}
			alt={alt}
			width={width}
			height={height}
			className={cn(
				"block h-auto w-full rounded-[1.15rem] border border-border bg-card card-shadow",
				className,
			)}
		/>
	);
}

/** Section heading. Its size follows the width it is given, so half columns get a smaller one. */
export function SectionHeading({
	title,
	children,
	className,
}: {
	title: string;
	children?: ReactNode;
	className?: string;
}) {
	return (
		<div className={cn("@container w-full min-w-0", className)}>
			<h2 className="heading">{title}</h2>
			{children ? (
				<p className="mt-6 max-w-2xl text-lg leading-relaxed text-muted-foreground sm:text-xl sm:leading-relaxed">
					{children}
				</p>
			) : null}
		</div>
	);
}
