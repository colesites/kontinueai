import type { PortableTextBlock } from "@portabletext/react";
import type { SanityImageSource } from "@sanity/image-url";

/**
 * Hand-written result types for the blog queries.
 *
 * Once `bun run typegen` is wired into the build, these can be replaced by the
 * generated types in `src/sanity/types.ts`.
 */

export type SanityImage = SanityImageSource & {
	alt?: string;
	lqip?: string;
};

export interface Author {
	_id?: string;
	name: string;
	role?: string;
	image?: SanityImage;
	bio?: string;
	x?: string;
	linkedin?: string;
	slug?: string;
}

export interface Category {
	title: string;
	slug: string;
}

export interface PostCard {
	_id: string;
	title: string;
	slug: string;
	excerpt?: string;
	publishedAt?: string;
	featured?: boolean;
	views?: number;
	readMins?: number;
	modifiedAt?: string;
	mainImage?: SanityImage;
	seo?: {
		title?: string;
		description?: string;
		image?: SanityImage;
		noIndex?: boolean;
	};
	author?: Author;
	categories?: Category[];
}

export interface Post extends Omit<PostCard, "featured"> {
	body?: PortableTextBlock[];
}

export interface AuthorPage extends Author {
	_id: string;
	posts: PostCard[];
}

export interface PostComment {
	_id: string;
	authorName: string;
	text: string;
	createdAt: string;
}
