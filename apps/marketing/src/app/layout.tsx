import type { Metadata, Viewport } from "swift-rust";
import { JsonLd } from "@/components/marketing/JsonLd";
import { SentryInit } from "@/components/SentryInit";
import { SmoothScroll } from "@/components/SmoothScroll";
import { product } from "@/data/product";
import {
	DEFAULT_OG_IMAGE,
	OG_IMAGE_HEIGHT,
	OG_IMAGE_WIDTH,
	SITE_URL,
} from "@/lib/metadata";
import { organizationSchema, websiteSchema } from "@/lib/structured-data";

// Display, body and mono faces with their full weight ranges; globals.css maps
// them to --font-ui-display, --font-ui-body and --font-ui-mono.
const FONTS_URL =
	"https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,200..800&family=Hanken+Grotesk:wght@100..900&family=JetBrains+Mono:wght@400;500&display=swap";

function googleTagManager(id: string): string {
	const gtm = JSON.stringify(id).replace(/</g, "\\u003c");
	return `(function(w,d,s,l,i){w[l]=w[l]||[];w[l].push({'gtm.start':new Date().getTime(),event:'gtm.js'});var f=d.getElementsByTagName(s)[0],j=d.createElement(s),dl=l!='dataLayer'?'&l='+l:'';j.async=true;j.src='https://www.googletagmanager.com/gtm.js?id='+i+dl;f.parentNode.insertBefore(j,f);})(window,document,'script','dataLayer',${gtm});`;
}

// Defaults for pages without their own; matches the homepage.
const siteTitle = "Kontinue AI | The ADE for Continuing AI Work Across Models";
const siteDescription =
	"Continue Claude Code and Codex sessions after a limit, run coding agents side by side on your own plans, and steer them from your phone. Free to start.";

export const metadata: Metadata = {
	metadataBase: new URL(SITE_URL),
	title: {
		default: siteTitle,
		template: "%s | Kontinue AI",
	},
	description: siteDescription,
	applicationName: "Kontinue AI",
	authors: [{ name: product.company.name }],
	creator: "Kontinue AI",
	publisher: "Kontinue AI",
	category: "technology",
	alternates: {
		canonical: "/",
	},
	keywords: [
		"Kontinue AI",
		"kontinueai",
		"K-AI 1.0",
		"agentic development environment",
		"ADE",
		"coding agent orchestrator",
		"continue Claude Code session",
		"import AI conversations",
		"continue AI conversation after limit",
		"portable AI conversations",
	],
	openGraph: {
		title: siteTitle,
		description: siteDescription,
		url: "/",
		siteName: "Kontinue AI",
		images: [
			{
				url: DEFAULT_OG_IMAGE,
				width: OG_IMAGE_WIDTH,
				height: OG_IMAGE_HEIGHT,
				alt: "Kontinue AI",
				type: "image/png",
			},
		],
		locale: "en_US",
		type: "website",
	},
	twitter: {
		card: "summary_large_image",
		title: siteTitle,
		description: siteDescription,
		images: [
			{
				url: DEFAULT_OG_IMAGE,
				width: OG_IMAGE_WIDTH,
				height: OG_IMAGE_HEIGHT,
				alt: "Kontinue AI",
			},
		],
	},
	icons: {
		icon: "/favicon.ico",
		shortcut: "/favicon.ico",
		apple: "/favicon.ico",
	},
	robots: {
		index: true,
		follow: true,
		googleBot: {
			index: true,
			follow: true,
			"max-image-preview": "large",
			"max-snippet": -1,
			"max-video-preview": -1,
		},
	},
};

export const viewport: Viewport = {
	themeColor: "#fafaf6",
	colorScheme: "light",
};

export default function RootLayout({
	children,
}: Readonly<{
	children: React.ReactNode;
}>) {
	const gtmId = process.env.GTM;
	return (
		<html lang="en" suppressHydrationWarning>
			<head>
				<link rel="preconnect" href="https://fonts.googleapis.com" />
				<link
					rel="preconnect"
					href="https://fonts.gstatic.com"
					crossOrigin="anonymous"
				/>
				<link rel="stylesheet" href={FONTS_URL} />
				{gtmId ? (
					<script
						// biome-ignore lint/security/noDangerouslySetInnerHtml: Google Tag Manager bootstrap; the id is JSON-escaped
						dangerouslySetInnerHTML={{ __html: googleTagManager(gtmId) }}
					/>
				) : null}
			</head>
			<body className="antialiased">
				{/* Flag JS presence before paint so scroll-reveal elements start hidden. */}
				<script
					// biome-ignore lint/security/noDangerouslySetInnerHtml: tiny inline bootstrap flag, no dynamic data
					dangerouslySetInnerHTML={{
						__html: "document.documentElement.classList.add('gsap')",
					}}
				/>
				<JsonLd data={organizationSchema} />
				<JsonLd data={websiteSchema} />
				<SentryInit />
				<SmoothScroll>{children}</SmoothScroll>
			</body>
		</html>
	);
}
