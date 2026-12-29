import { isKaiModel } from "@repo/ai/lib/kai";
import type { AiGatewayModel } from "@repo/ai/lib/model-pricing";
import type { LanguageModel, ModelMessage, StopCondition, ToolSet } from "ai";
import { shouldStopAfterAnswer } from "./request-utils";

/** The attached tool that searches the web: Exa's, or the gateway's. */
export function searchToolName(tools: ToolSet): string | null {
	if (tools.web_search) return "web_search";
	return tools.perplexity_search ? "perplexity_search" : null;
}

type ToolRuntimeOptions = {
	modelId: string;
	webSearchEnabled: boolean;
	supportsTools: boolean;
	hasImageGen: boolean;
	provider: string;
	shouldAttachWebSearchTool: boolean;
	tools: ToolSet;
	maxOutputTokens: number;
};

export type ToolRuntime = {
	requestedToolNames: string[];
	hasTools: boolean;
	shouldDisableTools: boolean;
	maxSteps: number;
	stopWhen: StopCondition<ToolSet>[];
};

function stopWhenStepCountReached(maxSteps: number): StopCondition<ToolSet> {
	return ({ steps }) => steps.length >= maxSteps;
}

export function resolveToolRuntime(options: ToolRuntimeOptions): ToolRuntime {
	const {
		modelId,
		webSearchEnabled,
		supportsTools,
		hasImageGen,
		provider,
		shouldAttachWebSearchTool,
		tools,
		maxOutputTokens,
	} = options;

	const requestedToolNames = Object.keys(tools);
	const hasTools = requestedToolNames.length > 0;
	const supportsRequestedTools =
		(!requestedToolNames.includes("perplexity_search") ||
			shouldAttachWebSearchTool) &&
		(!requestedToolNames.includes("image_generation") ||
			(hasImageGen && (provider === "openai" || provider === "kontinue")));

	const shouldDisableTools = hasTools && !supportsRequestedTools;
	if (shouldDisableTools) {
		console.warn(
			"[chat-debug] tools disabled because model does not support tool calling",
			{
				model: modelId,
				requestedToolNames,
			},
		);
	}

	if (webSearchEnabled && !supportsTools) {
		console.warn(
			`[chat-debug] web search enabled but tools are not supported by this model: ${modelId}`,
		);
	}

	console.log("[chat-debug] tools enabled", hasTools && !shouldDisableTools);

	// Tool flows often need several round-trips before the model can answer:
	// e.g. Notion = search → create_page → final text, or web search = search →
	// (optional follow-up) → answer. With too few steps the model gets cut off
	// *after* a tool call but *before* it writes the user-facing summary, which
	// surfaces as an empty "No response was returned" message. Give generous
	// headroom; `shouldStopAfterAnswer` ends the run as soon as a text answer
	// (with no new tool calls) is produced, so we rarely hit the ceiling.
	const maxSteps = shouldAttachWebSearchTool ? 8 : 6;
	const stopWhen: StopCondition<ToolSet>[] =
		hasTools && !shouldDisableTools
			? [
					stopWhenStepCountReached(maxSteps),
					stopWhenOutputBudgetReached(maxOutputTokens),
					shouldStopAfterAnswer,
				]
			: [];

	return {
		requestedToolNames,
		hasTools,
		shouldDisableTools,
		maxSteps,
		stopWhen,
	};
}

export function getTotalOutputTokens(
	steps: Array<{ usage?: { outputTokens?: number } }>,
): number {
	return steps.reduce((sum, step) => sum + (step.usage?.outputTokens ?? 0), 0);
}

export function stopWhenOutputBudgetReached(
	maxOutputTokens: number,
): StopCondition<ToolSet> {
	return ({ steps }) => getTotalOutputTokens(steps) >= maxOutputTokens;
}

type ReasoningOptions = AiGatewayModel["reasoning_options"];

const effortLevels = (options: ReasoningOptions): string[] =>
	options?.find((option) => option.type === "effort")?.values ?? [];

/**
 * Claude's thinking settings, from what the gateway says the model takes.
 * Claude 4.5 thinks to a token budget. From 4.6 on it decides for itself and
 * takes a level; a budget there is a 400. The newest ones (Opus and Sonnet from
 * 5.5, every Fable) can't be switched off either, so "off" is the lowest level.
 */
export function claudeThinking(options: ReasoningOptions, on: boolean) {
	const levels = effortLevels(options);
	const usesBudget =
		options?.some((option) => option.type === "budget_tokens") &&
		!levels.includes("max");
	if (usesBudget) {
		return {
			thinking: on
				? { type: "enabled" as const, budgetTokens: 2048 }
				: { type: "disabled" as const },
		};
	}
	if (on) {
		// Without "summarized" the newest models return their thinking empty.
		return {
			thinking: { type: "adaptive" as const, display: "summarized" as const },
			effort: "medium" as const,
		};
	}
	return options?.some((option) => option.type === "toggle")
		? { thinking: { type: "disabled" as const } }
		: { thinking: { type: "adaptive" as const }, effort: "low" as const };
}

/** Gemini 3 and later take a level; before that, a budget (0 = off, if it can be). */
function geminiThinking(options: ReasoningOptions, on: boolean) {
	if (on) return { thinkingConfig: { thinkingBudget: undefined } };
	const budget = options?.find((option) => option.type === "budget_tokens");
	const lowest = effortLevels(options)[0];
	if (!budget && lowest && lowest !== "none") {
		return { thinkingConfig: { thinkingLevel: lowest } };
	}
	const canStop = options?.some((option) => option.type === "toggle") ?? true;
	return {
		thinkingConfig: { thinkingBudget: canStop ? 0 : (budget?.min ?? 0) },
	};
}

type BuildStreamOptionsInput = {
	model: LanguageModel;
	/** The model's thinking options in the gateway catalog. */
	reasoningOptions?: ReasoningOptions;
	modelId?: string;
	provider?: string;
	reasoningEnabled?: boolean;
	systemPrompt: string;
	modelMessages: ModelMessage[];
	maxOutputTokens: number;
	tools: ToolSet;
	shouldDisableTools: boolean;
	hasTools: boolean;
	forceImageTool: boolean;
	forceWebSearchTool: boolean;
	stopWhen: StopCondition<ToolSet>[];
	// Called once per perplexity_search call the model actually makes, with the
	// running count for this turn. The gateway executes the search on its own, so
	// this step callback is the only place we learn a search happened — and the
	// only honest place to charge it. Auto-triggered searches land here exactly
	// like toggled ones.
	onWebSearchToolCall?: (callCount: number) => void;
};

export function buildStreamOptions(options: BuildStreamOptionsInput) {
	const {
		model,
		reasoningOptions,
		modelId,
		provider,
		reasoningEnabled,
		systemPrompt,
		modelMessages,
		maxOutputTokens,
		tools,
		shouldDisableTools,
		hasTools,
		forceImageTool,
		forceWebSearchTool,
		stopWhen,
		onWebSearchToolCall,
	} = options;

	let webSearchCallCount = 0;
	const activeToolsEnabled = !shouldDisableTools && hasTools;
	const toolNames = Object.keys(tools);
	const forcedToolName =
		forceImageTool && toolNames.includes("image_generation")
			? "image_generation"
			: forceWebSearchTool
				? searchToolName(tools)
				: null;

	// Claude refuses a forced tool call while it thinks, and the newest ones
	// always think, so it is asked for the tool instead. The line stays for every
	// step: Claude also refuses its own thinking once the instructions change.
	const isClaude =
		provider === "anthropic" || !!modelId?.startsWith("anthropic/");
	const askForTool = activeToolsEnabled && isClaude && forcedToolName;

	const effectiveSystemPrompt = [
		systemPrompt,
		reasoningEnabled === false &&
			"[REASONING DISABLED]: Thinking mode is turned OFF by the user. Do not produce reasoning tokens or chain-of-thought. Answer directly and concisely.",
		askForTool &&
			`The user asked for this, so call the ${forcedToolName} tool before you answer.`,
	]
		.filter(Boolean)
		.join("\n\n");

	return {
		model,
		system: effectiveSystemPrompt,
		messages: modelMessages,
		maxTokens: maxOutputTokens,
		providerOptions: {
			...(provider === "openai" || modelId?.startsWith("openai/")
				? {
						openai: {
							reasoningEffort: reasoningEnabled === false ? "low" : "medium",
						},
					}
				: {}),
			...(isClaude
				? {
						anthropic: claudeThinking(
							reasoningOptions,
							reasoningEnabled !== false,
						),
					}
				: {}),
			...(provider === "google" ||
			modelId?.startsWith("google/") ||
			isKaiModel(modelId)
				? {
						google: geminiThinking(
							reasoningOptions,
							reasoningEnabled !== false,
						),
					}
				: {}),
			openrouter: {
				reasoning: {
					effort: reasoningEnabled === false ? "none" : "medium",
					enabled: reasoningEnabled !== false,
				},
			},
		},
		tools: shouldDisableTools ? undefined : hasTools ? tools : undefined,
		// A forced tool applies to the FIRST step only. Pinning toolChoice for the
		// whole turn made the model call it again on every step until the step
		// limit, e.g. one "generate an image" produced (and billed) 4+ images.
		...(activeToolsEnabled && {
			prepareStep: ({
				stepNumber,
				steps,
			}: {
				stepNumber: number;
				steps: Array<{ toolCalls: Array<{ toolName: string }> }>;
			}) => {
				if (stepNumber === 0 && forcedToolName && !isClaude) {
					return {
						toolChoice: { type: "tool" as const, toolName: forcedToolName },
					};
				}
				// Once an image exists this turn, drop the image tool so the model
				// replies in text instead of generating another one. Several images
				// asked for at once still arrive as parallel calls in one step.
				const madeImage = steps.some((step) =>
					step.toolCalls.some((call) => call.toolName === "image_generation"),
				);
				if (madeImage) {
					return {
						activeTools: toolNames.filter(
							(name) => name !== "image_generation",
						),
					};
				}
				return {};
			},
		}),
		...(stopWhen.length > 0 && { stopWhen }),
		onStepFinish: ({
			finishReason,
			toolCalls,
			toolResults,
		}: {
			finishReason: string;
			toolCalls?: Array<{ toolName: string }>;
			toolResults?: unknown[];
		}) => {
			const toolCallNames = (toolCalls ?? []).map(
				(toolCall) => toolCall.toolName,
			);
			console.log("[chat-debug] step", {
				finishReason,
				toolCallNames,
				toolResultCount: (toolResults ?? []).length,
			});
			if (onWebSearchToolCall) {
				for (const name of toolCallNames) {
					if (name !== "perplexity_search") continue;
					webSearchCallCount += 1;
					onWebSearchToolCall(webSearchCallCount);
				}
			}
		},
		onFinish: ({
			finishReason,
			totalUsage,
			steps,
		}: {
			finishReason: string;
			totalUsage: { outputTokens?: number };
			steps: Array<unknown>;
		}) => {
			const totalOutputTokens = totalUsage.outputTokens ?? 0;

			console.log("[chat-debug] stream finish", {
				finishReason,
				totalOutputTokens,
				maxOutputTokens,
				stepCount: steps.length,
			});

			if (totalOutputTokens > maxOutputTokens) {
				console.warn("[chat-debug] output token budget exceeded", {
					totalOutputTokens,
					maxOutputTokens,
				});
			}
		},
	};
}
