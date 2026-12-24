import type { ModelOption } from "./models";

export const OPENAI_MODELS: ModelOption[] = [
	{
		id: "openai/gpt-live-1.2",
		name: "GPT-Live 1.2",
		provider: "openai",
		description:
			"OpenAI's newest voice model, which can listen while it speaks",
		modality: "realtime",
	},
	{
		id: "openai/gpt-live-1.1",
		name: "GPT-Live 1.1",
		provider: "openai",
		description: "Full-duplex voice model for natural conversation",
		modality: "realtime",
	},
	{
		id: "openai/gpt-live-1",
		name: "GPT-Live 1",
		provider: "openai",
		description:
			"Ultra-low-latency realtime multimodal model for natural fluid conversation",
		modality: "realtime",
	},
	{
		id: "openai/gpt-realtime-2.1",
		name: "GPT Realtime 2.1",
		provider: "openai",
		description:
			"Advanced live voice with reasoning, tools, and interruption handling",
		modality: "realtime",
	},
	{
		id: "openai/gpt-realtime-2",
		name: "GPT Realtime 2",
		provider: "openai",
		description:
			"Next-generation realtime speech-to-speech model with enhanced emotional nuances",
		modality: "realtime",
	},
	{
		id: "openai/gpt-realtime-1.5",
		name: "GPT Realtime 1.5",
		provider: "openai",
		description: "Natural, low-latency speech-to-speech conversation",
		modality: "realtime",
	},
	{
		id: "openai/gpt-6.3-astra",
		name: "GPT-6.3 Astra",
		provider: "openai",
		description:
			"OpenAI's newest flagship for complex coding, visual design, and research",
	},
	{
		id: "openai/gpt-6.3-astra-fast",
		name: "GPT-6.3 Astra Fast",
		provider: "openai",
		description: "High-speed edition of GPT-6.3 Astra",
	},
	{
		id: "openai/gpt-6.2-sol",
		name: "GPT-6.2 Sol",
		provider: "openai",
		description:
			"Near-Astra quality at a fraction of the cost",
	},
	{
		id: "openai/gpt-6.2-sol-fast",
		name: "GPT-6.2 Sol Fast",
		provider: "openai",
		description:
			"High-speed edition of GPT-6.2 Sol for rapid agentic execution",
	},
	{
		id: "openai/gpt-6.1-sol",
		name: "GPT 6.1 Sol",
		provider: "openai",
		description:
			"Strong reasoning and agentic problem solving",
	},
	{
		id: "openai/gpt-6.1-sol-fast",
		name: "GPT 6.1 Sol Fast",
		provider: "openai",
		description: "High-speed edition of GPT 6.1 Sol with about 2x faster output",
	},
	{
		id: "openai/gpt-6.1-terra",
		name: "GPT-6.1 Terra",
		provider: "openai",
		description: "Balanced intelligence and cost for everyday work",
	},
	{
		id: "openai/gpt-6.1-terra-fast",
		name: "GPT-6.1 Terra Fast",
		provider: "openai",
		description: "High-speed edition of GPT-6.1 Terra with about 2x faster output",
	},
	{
		id: "openai/gpt-6-sol",
		name: "GPT 6 Sol",
		provider: "openai",
		description:
			"Frontier intelligence combining extreme reasoning depth with fast agentic action",
	},
	{
		id: "openai/gpt-6-sol-fast",
		name: "GPT 6 Sol Fast",
		provider: "openai",
		description: "High-speed edition of GPT 6 Sol with about 2x faster output",
	},
	{
		id: "openai/gpt-6-luna",
		name: "GPT 6 Luna",
		provider: "openai",
		description:
			"High-efficiency GPT-6 intelligence designed for responsive agent workflows",
	},
	{
		id: "openai/gpt-6-luna-fast",
		name: "GPT 6 Luna Fast",
		provider: "openai",
		description: "High-speed edition of GPT 6 Luna with about 2x faster output",
	},
	{
		id: "openai/gpt-6.2-astra",
		name: "GPT-6.2 Astra",
		provider: "openai",
		description:
			"Powerful model for deep reasoning, coding, and research",
	},
	{
		id: "openai/gpt-6.2-astra-fast",
		name: "GPT-6.2 Astra Fast",
		provider: "openai",
		description:
			"High-speed edition of GPT-6.2 Astra for time-critical deep reasoning",
	},
	{
		id: "openai/gpt-6-astra",
		name: "GPT-6 Astra",
		provider: "openai",
		description:
			"Advanced frontier model for deep reasoning, coding, and research",
	},
	{
		id: "openai/gpt-6-astra-fast",
		name: "GPT-6 Astra Fast",
		provider: "openai",
		description: "High-speed edition of GPT-6 Astra with about 2x faster output",
	},
	{
		id: "openai/gpt-5.6-sol",
		name: "GPT 5.6 Sol",
		provider: "openai",
		description:
			"High-capability reasoning model for complex coding and agentic work",
	},
	{
		id: "openai/gpt-5.6-sol-fast",
		name: "GPT 5.6 Sol Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.6 Sol with about 2x faster output",
	},
	{
		id: "openai/gpt-5.6-terra",
		name: "GPT 5.6 Terra",
		provider: "openai",
		description: "Balanced intelligence and cost for capable everyday work",
	},
	{
		id: "openai/gpt-5.6-terra-fast",
		name: "GPT 5.6 Terra Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.6 Terra with about 2x faster output",
	},
	{
		id: "openai/gpt-5.6-luna",
		name: "GPT 5.6 Luna",
		provider: "openai",
		description: "Fast, cost-efficient intelligence for high-volume tasks",
	},
	{
		id: "openai/gpt-5.6-luna-fast",
		name: "GPT 5.6 Luna Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.6 Luna with about 2x faster output",
	},
	{
		id: "openai/gpt-5.5-pro",
		name: "GPT 5.5 Pro",
		provider: "openai",
		description: "High-performance model for advanced reasoning, and coding",
	},
	{
		id: "openai/gpt-5.5",
		name: "GPT 5.5",
		provider: "openai",
		description: "Powerful, general-purpose model for coding, and research",
	},
	{
		id: "openai/gpt-5.5-fast",
		name: "GPT 5.5 Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.5 with about 2x faster output",
	},
	{
		id: "openai/gpt-5.4-pro",
		name: "GPT 5.4 Pro",
		provider: "openai",
		description: "Designed to tackle tough problems",
	},
	{
		id: "openai/gpt-5.4",
		name: "GPT 5.4",
		provider: "openai",
		description: "Fast, efficient model for everyday AI tasks",
	},
	{
		id: "openai/gpt-5.4-fast",
		name: "GPT 5.4 Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.4 with about 2x faster output",
	},
	{
		id: "openai/gpt-5.4-mini",
		name: "GPT 5.4 Mini",
		provider: "openai",
		description: "The strengths of GPT-5.4 to a faster, more efficient model",
	},
	{
		id: "openai/gpt-5.4-mini-fast",
		name: "GPT 5.4 Mini Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.4 Mini with about 2x faster output",
	},
	{
		id: "openai/gpt-5.4-nano",
		name: "GPT 5.4 Nano",
		provider: "openai",
		description: "Designed for tasks where speed and cost matter most",
	},
	{
		id: "openai/gpt-5.3-codex",
		name: "GPT 5.3 Codex",
		provider: "openai",
		description:
			"Specialized model fine-tuned for complex software engineering and code refactoring",
	},
	{
		id: "openai/gpt-5.3-codex-fast",
		name: "GPT 5.3 Codex Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.3 Codex with about 2x faster output",
	},
	{
		id: "openai/gpt-5.2",
		name: "GPT 5.2",
		provider: "openai",
		description:
			"Versatile high-performance model for reasoning, analysis, and coding",
	},
	{
		id: "openai/gpt-5.2-fast",
		name: "GPT 5.2 Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.2 with about 2x faster output",
	},
	{
		id: "openai/gpt-5.1-thinking",
		name: "GPT 5.1 Thinking",
		provider: "openai",
		description:
			"Deep deliberative reasoning model for multi-step STEM and logic tasks",
	},
	{
		id: "openai/gpt-5.1-thinking-fast",
		name: "GPT 5.1 Thinking Fast",
		provider: "openai",
		description: "High-speed edition of GPT 5.1 Thinking with about 2x faster output",
	},
	{
		id: "openai/o3",
		name: "o3",
		provider: "openai",
		description:
			"Frontier reasoning model excelling at complex coding, science, and math",
	},
	{
		id: "openai/o3-fast",
		name: "o3 Fast",
		provider: "openai",
		description: "High-speed edition of o3 with about 2x faster output",
	},
	{
		id: "openai/o3-mini",
		name: "o3-mini",
		provider: "openai",
		description:
			"Fast, cost-efficient reasoning model for STEM and coding tasks",
	},
	{
		id: "openai/o4-mini",
		name: "o4-mini",
		provider: "openai",
		description:
			"Next-generation compact reasoning model optimized for speed and coding",
	},
	{
		id: "openai/gpt-image-2.6-flare",
		name: "GPT Image 2.6 Flare",
		provider: "openai",
		description: "OpenAI's newest image model for quick generation and editing",
	},
	{
		id: "openai/gpt-image-2.6-sunburst",
		name: "GPT Image 2.6 Sunburst",
		provider: "openai",
		description: "OpenAI's newest image model for detailed, creative work",
	},
	{
		id: "openai/gpt-image-2.5-flare",
		name: "GPT Image 2.5 Flare",
		provider: "openai",
		description:
			"High-fidelity photorealistic image generation model",
	},
	{
		id: "openai/gpt-image-2.5-sunburst",
		name: "GPT Image 2.5 Sunburst",
		provider: "openai",
		description:
			"Creative image generation model optimized for design and vibrant stylization",
	},
	{
		id: "openai/gpt-image-2",
		name: "GPT Image 2",
		provider: "openai",
		description: "Fast, high-quality image generation and editing",
	},
	{
		id: "openai/gpt-image-1.5",
		name: "GPT Image 1.5",
		provider: "openai",
		description: "Better instruction following and adherence to prompts",
	},
];
