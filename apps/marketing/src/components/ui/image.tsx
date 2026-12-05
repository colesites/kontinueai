import type { CSSProperties, ImgHTMLAttributes } from "react";

type ImageProps = Omit<
	ImgHTMLAttributes<HTMLImageElement>,
	"src" | "alt" | "placeholder"
> & {
	src: string;
	alt: string;
	/** Cover the nearest positioned parent (next/image `fill`). */
	fill?: boolean;
	/** Above-the-fold images: load eagerly at high priority. */
	priority?: boolean;
	/** "blur" shows `blurDataURL` (e.g. Sanity's LQIP) until the image loads. */
	placeholder?: "blur" | "empty";
	blurDataURL?: string;
	/** Accepted for next/image compatibility; sizing comes from the URL. */
	quality?: number;
};

const FILL: CSSProperties = {
	position: "absolute",
	inset: 0,
	width: "100%",
	height: "100%",
};

/**
 * A plain <img> with next/image's loading defaults. Local assets are small
 * SVGs and icons; Sanity images are already sized and formatted by Sanity's
 * CDN through `urlFor(...)`.
 */
export function Image({
	src,
	alt,
	fill,
	priority,
	placeholder,
	blurDataURL,
	quality: _quality,
	loading,
	style,
	...rest
}: ImageProps) {
	const blur: CSSProperties | undefined =
		placeholder === "blur" && blurDataURL
			? {
					backgroundImage: `url("${blurDataURL}")`,
					backgroundSize: "cover",
					backgroundPosition: "center",
				}
			: undefined;
	return (
		// biome-ignore lint/performance/noImgElement: this is the image component
		<img
			{...rest}
			src={src}
			alt={alt}
			loading={loading ?? (priority ? "eager" : "lazy")}
			fetchPriority={priority ? "high" : undefined}
			decoding="async"
			style={{ ...(fill ? FILL : null), ...blur, ...style }}
		/>
	);
}
