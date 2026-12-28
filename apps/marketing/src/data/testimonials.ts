import posts from "./x-posts.json";

/**
 * Real posts and replies from X, shown on the homepage and /customers.
 *
 * Add one with `bun run add-post <link>`, which copies the words from X itself.
 * While the list is empty the homepage section stays hidden and /customers asks
 * for feedback. Ask people before you feature them.
 */
export interface XPost {
	id: string;
	url: string;
	name: string;
	/** Without the @. */
	handle: string;
	text: string;
	/** Part of a long post to show instead, word for word, with … where it was cut. */
	excerpt?: string;
	/** Shown larger than the rest. */
	featured?: boolean;
	date: string;
	/** Path in /public. */
	avatar?: string;
	/** Handles this post answers, with the @. */
	replyingTo?: string[];
}

export interface CaseStudy {
	title: string;
	customer: string;
	summary: string;
	/** The full story, usually a blog post. */
	href: string;
}

export const testimonials: XPost[] = posts;

export const caseStudies: CaseStudy[] = [];
