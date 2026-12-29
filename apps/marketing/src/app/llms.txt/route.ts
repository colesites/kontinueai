// kontinueai.com/llms.txt: a plain summary of Kontinue AI for AI assistants
// and answer engines (llmstxt.org format). Prices come from the same plan data
// as the pricing page, so they can't drift out of date.

import { appLinks, formatUsd, plans, product } from "@/data/product";
import { SITE_URL } from "@/lib/metadata";

export function GET() {
	const url = (path: string) => new URL(path, SITE_URL).toString();
	const priceList = plans
		.map((plan) =>
			plan.monthlyPriceUsd === 0
				? `- ${plan.name}: free. ${plan.bestFor}`
				: `- ${plan.name}: ${formatUsd(plan.monthlyPriceUsd)} per month. ${plan.bestFor}`,
		)
		.join("\n");

	const body = `# Kontinue AI

> ${product.positioning.short}

${product.positioning.long}

## What it does

- Desktop app (macOS, Windows, Linux; alpha): runs Claude Code, Codex, Cursor, Gemini CLI, OpenCode, Antigravity and other ACP agents side by side, each in its own Git worktree, using the person's own subscriptions. These turns do not count towards Kontinue limits on any plan, including Free.
- Continue a coding session: finds sessions from Claude Code, Codex, Cursor, Gemini CLI, OpenCode, Antigravity and Aider on the computer and continues them with another agent or model, in the same project.
- Continue a conversation: paste a public share link from ChatGPT, Claude, Gemini, Grok, Perplexity, DeepSeek or others on the web or desktop and continue with another model. ChatGPT data exports also work.
- Remote control: follow threads, approve commands and send prompts from a phone's browser. iPhone and Android apps are coming soon.
- Web app (${product.company.appUrl}): multi-model chat, K-AI 1.0, agents, projects, memory, connectors, images, video, Canvas and Live voice.

## Pricing

${priceList}

Full details: ${url("/pricing")}

## Key pages

- [Home](${url("/")}): the desktop app, agents, session import and remote control
- [Kontinue Web](${url("/web")}): the browser app
- [Import](${url("/import")}): supported apps, what transfers and what does not
- [Features](${url("/features")}): every feature, where it runs and its plan
- [Import a ChatGPT conversation](${url("/import-chatgpt-conversations")})
- [Import a Claude conversation](${url("/import-claude-conversations")})
- [Import a Gemini conversation](${url("/import-gemini-conversations")})
- [K-AI 1.0](${url("/kontinue-model")}): Kontinue AI's own model
- [Models](${url("/models")}): the full model list
- [Pricing](${url("/pricing")})
- [Download the desktop app](${url("/download")}): macOS, Windows and Linux
- [Security and privacy](${url("/security")})
- [Press and company facts](${url("/press")})
- [Launches](${url("/launches")}): the sites Kontinue AI has launched on
- [Blog](${url("/blog")})

## Company

- Web app: ${appLinks.signUp}
- Support: ${product.company.email.support}
- Profiles: ${[...product.company.socialLinks.map((link) => link.href), ...product.company.profiles].join(", ")}
`;
	// Temporarily hidden from /llms.txt:
	// - Founder: ${product.company.founder.name}

	return new Response(body, {
		headers: {
			"Content-Type": "text/plain; charset=utf-8",
			"Cache-Control": "public, max-age=3600",
		},
	});
}
