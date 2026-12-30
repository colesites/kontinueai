export interface Launch {
	name: string;
	/** Our page on that site. */
	href: string;
	/** The site's own logo, in `public/logos`. */
	logo: string;
	/** Set when the logo already spells the name, so it isn't written twice. */
	wordmark?: boolean;
}

/** The sites Kontinue AI has launched on, newest last. Add one when it is live. */
export const launches: Launch[] = [
	{
		name: "GitHub",
		href: "https://github.com/colesites/kontinueai",
		logo: "/logos/github.svg",
	},
	{
		name: "Product Hunt",
		href: "https://www.producthunt.com/products/kontinue-ai",
		logo: "/logos/producthunt.svg",
	},
];
