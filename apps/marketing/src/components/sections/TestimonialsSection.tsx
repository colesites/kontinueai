import { SectionHeading } from "@/components/marketing/ProductFrame";
import { Image } from "@/components/ui/image";
import type { XPost } from "@/data/testimonials";
import { cn } from "@/lib/utils";

// Quotes sit loosely on the page, as if pinned there: each takes the next spot,
// with its own tilt and offset. The spots repeat, so any number of posts works.
const SPOTS = [
	"rotate-1 lg:mt-16",
	"-rotate-2 lg:mt-24",
	"rotate-1 max-lg:ml-8 lg:mt-6",
	"-rotate-1",
	"-rotate-3 max-lg:ml-14 lg:ml-10",
	"rotate-2 lg:ml-6",
	"-rotate-1 max-lg:ml-6 lg:-ml-2",
	"rotate-2 lg:ml-8",
];

const COLUMNS = [0, 1, 2, 3];

function Quote({ post, spot }: { post: XPost; spot: number }) {
	const text = post.excerpt ?? post.text;
	return (
		<figure className={cn("relative", SPOTS[spot % SPOTS.length])}>
			<blockquote
				className={cn(
					"leading-snug tracking-tight text-pretty break-words whitespace-pre-line",
					post.featured
						? "text-[2rem] leading-[1.15]"
						: text.length < 50
							? "text-2xl"
							: "text-lg",
				)}
			>
				{text}
			</blockquote>
			<figcaption className="mt-4 flex items-center gap-3 text-sm leading-tight">
				{post.avatar ? (
					<Image
						src={post.avatar}
						alt=""
						width={40}
						height={40}
						className="size-10 shrink-0 rounded-full object-cover"
					/>
				) : (
					<span
						aria-hidden
						className="grid size-10 shrink-0 place-items-center rounded-full bg-accent font-semibold"
					>
						{[...post.name][0]}
					</span>
				)}
				<span className="min-w-0">
					<span className="block font-semibold">{post.name}</span>
					<a
						href={post.url}
						target="_blank"
						rel="noopener noreferrer"
						aria-label={`Open ${post.name}’s post on X, ${post.date}`}
						className="block text-muted-foreground transition-colors after:absolute after:-inset-2 after:rounded-xl hover:text-foreground"
					>
						@{post.handle}
					</a>
				</span>
			</figcaption>
		</figure>
	);
}

/** The scattered quotes. Four loose columns on wide screens, one on phones. */
export function PostWall({ posts }: { posts: XPost[] }) {
	return (
		<div className="grid gap-x-10 gap-y-14 sm:grid-cols-2 lg:grid-cols-4">
			{COLUMNS.map((column) => (
				<div key={column} className="flex min-w-0 flex-col gap-14 lg:gap-20">
					{posts.map((post, index) =>
						index % COLUMNS.length === column ? (
							<Quote key={post.id} post={post} spot={index} />
						) : null,
					)}
				</div>
			))}
		</div>
	);
}

/** Homepage posts. Hidden while there are none. */
export function TestimonialsSection({ items }: { items: XPost[] }) {
	if (items.length === 0) return null;
	return (
		<section
			id="testimonials"
			className="overflow-x-clip pt-24 pb-10 lg:pt-36 lg:pb-16"
		>
			<div className="mx-auto max-w-6xl px-5 lg:px-8">
				<SectionHeading title="People who continue." />
				<div className="mt-14 lg:mt-6">
					<PostWall posts={items} />
				</div>
			</div>
		</section>
	);
}
