export interface Faq {
	question: string;
	answer: string;
}

/** Homepage questions. Pricing, import and web pages keep their own. */
export const faqs: Faq[] = [
	{
		question: "What is Kontinue AI?",
		answer:
			"An agentic development environment (ADE) and workspace for continuing AI work across models and platforms. The desktop app runs coding agents such as Claude Code, Codex and Cursor in one place and continues their sessions. The web app does the same for conversations you started in ChatGPT, Claude, Gemini and others.",
	},
	{
		question: "Do I need to pay if I already have Claude or ChatGPT?",
		answer:
			"No. Agents such as Claude Code and Codex run on your computer with your own sign-in, so they use the plan you already have. That works on the Free plan and never counts towards Kontinue’s limits. You pay for Kontinue when you want its included models, higher limits, or tools like Canvas and Live.",
	},
	{
		question: "What comes over when I continue a coding session?",
		answer:
			"The messages, the project folder and its branch. The next model also gets a short handoff: the original task, recent turns, the plan and the files that changed. You can check for secrets and redact them before you import.",
	},
	{
		question: "Does my code go through Kontinue’s servers?",
		answer:
			"Your project stays on your computer, and each agent talks to its own provider through its official command-line tool. Thread messages are saved to your Kontinue account so you can open them on your phone or the web. If you use one of Kontinue’s included models, the parts of your code it needs are sent to that model to answer you.",
	},
	{
		question: "Is there a mobile app?",
		answer:
			"The iPhone and Android apps are coming soon. Until then, open Kontinue in your phone’s browser: you can read threads, approve commands, answer questions and send new prompts to your computer.",
	},
	{
		question: "Which computers does the desktop app support?",
		answer:
			"macOS on Apple silicon and Intel, Windows 10 and 11, and Linux as an AppImage, .deb or .rpm. It is in alpha and updates itself.",
	},
];
