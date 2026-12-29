import { gateway } from "@ai-sdk/gateway";
import { createOpenRouter } from "@openrouter/ai-sdk-provider";
import { getAgent } from "@repo/ai/lib/agents";
import { isKaiModel, K_AI_PRIMARY_MODEL } from "@repo/ai/lib/kai";
import {
	isKodeModel,
	KODE_MODEL_CHAIN,
	KODE_PRIMARY_MODEL,
} from "@repo/ai/lib/kode";
import { api as convexApi } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import { getModelAccessClass } from "@repo/core/model-pricing";
import { canAccessModel, canAccessPlanFeature } from "@repo/core/plan-access";
import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import type { WebCapability, WebSource } from "@repo/core/web-research";
import {
	convertToModelMessages,
	createUIMessageStream,
	createUIMessageStreamResponse,
	type LanguageModel,
	pruneMessages,
	streamText,
} from "ai";
import { fetchAction, fetchMutation, fetchQuery } from "convex/nextjs";
import { PLAN_ERROR_CODES, planDeniedResponse } from "../lib/plan-denial";
import { appOrigin } from "../mcp/lib/provider";
import { loadMcpTools } from "../mcp/lib/session";
import { makeCaller, surfaceOf } from "../research/lib/caller";
import { makeResearchTools } from "../research/lib/tools";
import { isCodeSandboxConfigured } from "./lib/code-sandbox";
import { classifyChatError } from "./lib/error-classifier";
import { getGatewayRuntimeConfig } from "./lib/gateway-runtime";
import { getAiGatewayModelsCached } from "./lib/model-utils";
import { getTokenLimitsByTier, getUserPlanTier } from "./lib/plan-limits";
import { isLikelyImageRequest } from "./lib/prompt";
import {
	createInputTooLongResponse,
	estimateUiMessageTokens,
	getLastUserContent,
	hasUserFileAttachments,
	limitMessagesToInputTokens,
	logDetailedError,
} from "./lib/request-utils";
import { getAuthContext, parseChatRouteInput } from "./lib/route-input";
import { logFinalStreamOptions } from "./lib/stream-logging";
import { buildStreamOptions, resolveToolRuntime } from "./lib/stream-runtime";
import { buildToolsAndPrompt } from "./lib/tools-config";
import type { AiGatewayModel } from "./lib/types";
import { runWebSearch } from "./lib/web-search/pipeline";
import {
	resolveWebSearchPolicy,
	shouldRunRetrievalPipeline,
	type WebSearchPolicy,
} from "./lib/web-search/policy";

export const maxDuration = 60;

// Longest we wait for recalled memories before answering without them.
const MEMORY_CONTEXT_TIMEOUT_MS = 800;

/**
 * Chat completion endpoint. Authenticates the caller, enforces plan access and
 * usage limits, gathers memory and web-search context, then streams the model
 * response (K-AI/Kode via OpenRouter, everything else via the AI Gateway) as a
 * UI message stream.
 */
export async function POST(req: Request) {
	try {
		const { userId, hasPlan, getToken } = await getAuthContext();
		if (!userId) {
			// A genuine auth miss: Clerk's middleware didn't resolve a session for
			// this request. If this fires while the user IS signed in, the proxy
			// middleware isn't propagating auth context (see src/proxy.ts).
			console.warn("[chat-auth] 401 — auth() returned no userId on /api/chat");
			return new Response("Unauthorized", { status: 401 });
		}

		const {
			chatId,
			messages,
			modelId,
			webSearchEnabled: requestedWebSearchEnabled,
			reasoningEnabled,
			imageAspectRatio,
			imageSize,
			userTimezone,
			agentId,
		} = await parseChatRouteInput(req);

		const lastUserContent = getLastUserContent(messages);
		console.log("[chat-debug] model string", modelId);

		// K-AI 1.0 is Kontinue's own orchestration layer — its underlying runtime
		// runs on Vercel AI Gateway (Gemini 2.5 Flash Lite with fallbacks).
		const usingKai = isKaiModel(modelId);
		// Kode 1.0 is the Kode IDE's coding model and is NOT offered in the web model
		// picker — its real home is the IDE (Tauri). It routes to OpenRouter via KODE_PRIMARY_MODEL/KODE_MODEL_CHAIN.
		const usingKode = isKodeModel(modelId);
		const usingOpenRouter = usingKode;
		const openRouterPrimary = KODE_PRIMARY_MODEL;
		const openRouterChain = KODE_MODEL_CHAIN;

		let requestedModel: AiGatewayModel;
		if (usingKai) {
			const models = await getAiGatewayModelsCached().catch(() => []);
			const found = models.find((model) => model.id === K_AI_PRIMARY_MODEL);
			requestedModel = found ?? {
				id: K_AI_PRIMARY_MODEL,
				type: "language",
				tags: ["reasoning", "tool-use", "structured-output"],
			};
		} else if (usingOpenRouter) {
			requestedModel = { id: modelId, type: "language", tags: [] };
		} else {
			const models = await getAiGatewayModelsCached();
			const found = models.find((model) => model.id === modelId);
			if (!found) {
				return new Response("Unknown model", { status: 400 });
			}
			requestedModel = found;
		}

		const convexToken = (await getToken?.({ template: "convex" })) ?? undefined;
		const planTier = await getUserPlanTier(userId, hasPlan, convexToken);
		if (usingKode && !canAccessPlanFeature(planTier, "kode")) {
			return planDeniedResponse(
				PLAN_ERROR_CODES.PREMIUM_MODEL_REQUIRED,
				"Kode is available on Pro and Max.",
			);
		}
		// Web search is decided per turn, not switched on and off. The toggle
		// forces a search; with it off we still search when the question needs
		// live data. Either way the search is charged against the same monthly
		// quota — see lib/web-search/policy.ts.
		//
		// K-AI routes through OpenRouter, which can't use the Vercel-gateway
		// search tools, so it searches through our own pipeline instead
		// (`runWebSearch`); Kode has no search path at all.
		const activeAgent = getAgent(agentId ?? null);
		const webSearchPolicy: WebSearchPolicy = resolveWebSearchPolicy({
			toggleOn: requestedWebSearchEnabled,
			// K-AI's search is included on every tier (bounded by the monthly
			// quota); the gateway models' Perplexity search is paid-only.
			planAllowsSearch:
				usingKai || canAccessPlanFeature(planTier, "premium-model"),
			surfaceSupportsSearch: usingKai || !usingOpenRouter,
			lastUserContent,
			// Research/Marketing agents bias toward live data.
			aggressive: activeAgent?.autoWebSearch ?? false,
		});
		const modelClass = usingKai
			? "kai"
			: usingKode
				? "frontier"
				: getModelAccessClass(requestedModel);
		if (
			modelClass !== "kai" &&
			!canAccessModel(planTier, requestedModel.id, modelClass)
		) {
			return planDeniedResponse(
				PLAN_ERROR_CODES.PREMIUM_MODEL_REQUIRED,
				`The ${modelClass} model group is not included in the ${planTier} plan.`,
			);
		}

		const tokenLimits = getTokenLimitsByTier({
			planTier,
			modelClass,
		});
		const maxOutputTokens = tokenLimits.maxOutputTokens;
		// A plan's context allowance applies to one model request, not to how much
		// conversation a person may keep. Imported chats can therefore remain whole
		// while each new response receives the newest fitting run of messages.
		const messagesForModel = limitMessagesToInputTokens(
			messages,
			tokenLimits.maxInputTokens,
		);
		if (
			!canAccessPlanFeature(planTier, "file-upload") &&
			hasUserFileAttachments(messagesForModel)
		) {
			return planDeniedResponse(
				PLAN_ERROR_CODES.FILE_UPLOAD_REQUIRED,
				"File attachments are available on Starter, Plus, Pro, and Max.",
			);
		}
		const estimatedInputTokens = estimateUiMessageTokens(messagesForModel);
		if (estimatedInputTokens > tokenLimits.maxInputTokens) {
			return createInputTooLongResponse({
				tierLabel: tokenLimits.tierLabel,
				maxInputTokens: tokenLimits.maxInputTokens,
				estimatedInputTokens,
			});
		}

		const gatewayRuntime = getGatewayRuntimeConfig();
		const openRouterKey = process.env.OPEN_ROUTER ?? null;
		if (usingOpenRouter) {
			if (!openRouterKey) {
				console.error(
					"Chat API misconfigured: missing OPEN_ROUTER key for Kode.",
				);
				return new Response("AI is not configured. Please try again later.", {
					status: 500,
				});
			}
		} else if (!gatewayRuntime) {
			return new Response("AI is not configured. Please try again later.", {
				status: 500,
			});
		}

		if (!convexToken) {
			return new Response(
				"Your account could not be verified. Please try again.",
				{
					status: 503,
				},
			);
		}
		// Memory context is best-effort: start it now so it runs alongside the
		// usage gate, and cap its wait so a slow or failing embedding call never
		// holds back the first token.
		const memoryContextPromise = (async (): Promise<string | null> => {
			if (!chatId || !lastUserContent.trim()) return null;
			let timer: ReturnType<typeof setTimeout> | undefined;
			try {
				const memoryContext = await Promise.race([
					fetchAction(
						convexApi.memoryWorkers.getChatMemoryContext,
						{
							chatId: chatId as Id<"chats">,
							userMessage: lastUserContent,
						},
						{ token: convexToken },
					),
					new Promise<null>((resolve) => {
						timer = setTimeout(() => {
							console.warn("[chat-debug] memory context timed out", {
								timeoutMs: MEMORY_CONTEXT_TIMEOUT_MS,
							});
							resolve(null);
						}, MEMORY_CONTEXT_TIMEOUT_MS);
					}),
				]);
				return memoryContext?.contextText ?? null;
			} catch (error) {
				logDetailedError("Memory context fetch failed", error);
				return null;
			} finally {
				clearTimeout(timer);
			}
		})();
		const consumeChatRequestPromise = fetchMutation(
			convexApi.messages.consumeChatRequest,
			{
				model: modelId,
				...(modelClass === "kai" ? {} : { modelClass }),
			},
			{ token: convexToken },
		);

		// Everything web research does this turn goes through this: it knows who is
		// asking and looks their plan up with Clerk when something is spent.
		const webCaller = makeCaller({
			userId,
			hasPlan,
			convexToken,
			surface: surfaceOf(req),
			chatId,
		});
		// Sending the same message again (a retry) isn't counted twice.
		const turnId = `${chatId ?? "none"}:${messages.findLast((m) => m.role === "user")?.id ?? ""}`;
		type WebAccess = { exhausted: boolean; available: Set<WebCapability> };
		const webAccessPromise = (async (): Promise<WebAccess> => {
			const none: WebAccess = { exhausted: false, available: new Set() };
			if (webSearchPolicy.mode === "off") return none;
			try {
				const usage = await fetchQuery(
					convexApi.webResearch.getUsage,
					{},
					{ token: convexToken },
				);
				if (!usage) return none;
				const available = new Set(
					usage.capabilities.flatMap((item) =>
						item.remaining > 0 ? [item.id] : [],
					),
				);
				console.log("[web-search] allowance", {
					used: usage.searches.used,
					limit: usage.searches.limit,
					available: [...available],
				});
				return {
					exhausted: usage.configured
						? !available.has("lite") && !available.has("auto")
						: usage.searches.remaining <= 0,
					available: usage.configured ? available : none.available,
				};
			} catch (error) {
				logDetailedError("Web search allowance check failed", error);
				return none;
			}
		})();

		let memoryContextText: string | null = null;
		let searchQuotaExhausted = false;
		let availableResearch: ReadonlySet<WebCapability> = new Set();
		// Settings → Personalization; best-effort like memory.
		// Hosted MCP apps the user connected (Linear, Stripe, …); opened in
		// parallel with the rest and closed when the response ends.
		const mcpPromise = convexToken
			? loadMcpTools({ kind: "user", convexToken }, appOrigin(req))
			: Promise.resolve(null);
		const personalizationPromise = fetchQuery(
			convexApi.users.getPersonalization,
			{},
			{ token: convexToken },
		).catch((error) => {
			logDetailedError("Personalization fetch failed", error);
			return null;
		});
		let personalization: Awaited<typeof personalizationPromise> = null;

		try {
			const [_, memoryText, webAccess, personal] = await Promise.all([
				consumeChatRequestPromise,
				memoryContextPromise,
				webAccessPromise,
				personalizationPromise,
			]);
			memoryContextText = memoryText;
			searchQuotaExhausted = webAccess.exhausted;
			availableResearch = webAccess.available;
			personalization = personal;
		} catch (error) {
			const data =
				typeof error === "object" && error !== null && "data" in error
					? (error as { data?: { message?: string; code?: string } }).data
					: undefined;
			const message =
				data?.message ??
				(error instanceof Error ? error.message : "Plan usage limit reached.");
			return new Response(message, {
				status: 429,
				headers: {
					"Content-Type": "text/plain; charset=utf-8",
					...(data?.code ? { "x-error-code": data.code } : {}),
				},
			});
		}
		// The search we would run this turn, after plan + quota.
		const webSearchActive =
			webSearchPolicy.mode !== "off" && !searchQuotaExhausted;
		console.log("[web-search] policy", {
			mode: webSearchPolicy.mode,
			trigger: webSearchPolicy.trigger,
			intentLikely: webSearchPolicy.intentLikely,
			confidence: webSearchPolicy.confidence.toFixed(2),
			reason: webSearchPolicy.reason,
			active: webSearchActive,
		});

		// K-AI web search: a dedicated retrieval pipeline (NOT a model tool). K-AI
		// runs on a free Gemma tier whose provider 500s far more often once tools
		// are attached, so the decision stays server-side: the policy above already
		// chose, from the toggle or the intent heuristic, whether this turn
		// searches. Results are injected into the prompt with citations.
		let webSearchContextText: string | null = null;
		let foundSources: { kind: "search" | "deep"; sources: WebSource[] } | null =
			null;
		if (
			usingKai &&
			lastUserContent.trim() &&
			shouldRunRetrievalPipeline(webSearchPolicy) &&
			// "Generate an image of…" is a creation request, not a lookup. With the
			// toggle on it used to fetch links to other image sites; only search
			// when the wording itself asks for live info.
			(webSearchPolicy.intentLikely || !isLikelyImageRequest(lastUserContent))
		) {
			if (searchQuotaExhausted) {
				// Only say so when the user actually asked for a search. An auto
				// search they never requested should degrade quietly to a model-only
				// answer, not turn into an upsell.
				webSearchContextText =
					webSearchPolicy.trigger === "manual"
						? "NOTE: The user turned on Web Search but their monthly web-search limit has been reached, so live web results are unavailable for this message. Answer from your existing knowledge and tell them their web-search limit was reached (it resets next month, or they can upgrade)."
						: null;
			} else {
				try {
					const result = await runWebSearch({
						query: lastUserContent,
						caller: webCaller,
						trigger: webSearchPolicy.trigger,
						operationId: turnId,
					});
					if (result?.limited) {
						// Ran out between the check and the search. Only worth a word if
						// they asked for a search.
						webSearchContextText =
							webSearchPolicy.trigger === "manual"
								? `NOTE: The user turned on Web Search, but no live results are available for this message: ${result.message} Answer from your existing knowledge and tell them this.`
								: null;
					} else if (result) {
						webSearchContextText = result.contextText;
						foundSources = {
							kind: result.kind === "deep" ? "deep" : "search",
							sources: result.sources,
						};
					}
				} catch (error) {
					logDetailedError("Web search failed", error);
				}
			}
		}

		// Build the language model. K-AI routes through Vercel AI Gateway using
		// K_AI_PRIMARY_MODEL (Gemini 2.5 Flash Lite), while Kode routes through OpenRouter.
		let modelInstance: LanguageModel;
		if (usingOpenRouter) {
			if (!openRouterKey) {
				throw new Error("OPEN_ROUTER must be configured for Kode.");
			}
			const openrouter = createOpenRouter({ apiKey: openRouterKey });
			modelInstance = openrouter.chat(openRouterPrimary, {
				models: openRouterChain,
			}) as unknown as LanguageModel;
		} else if (usingKai) {
			modelInstance = gateway(K_AI_PRIMARY_MODEL) as unknown as LanguageModel;
		} else {
			modelInstance = gateway(modelId) as unknown as LanguageModel;
		}

		// K-AI never uses the gateway Perplexity tool (incompatible with OpenRouter);
		// its web search runs through our own pipeline above. So the tool-side mode
		// is always off for K-AI, however the toggle is set.
		//
		// For gateway models the mode is what the model is told: "forced" means
		// search this turn, "auto" means the tool is there and it should reach for
		// it when the question needs live data.
		const toolWebSearchMode =
			usingOpenRouter || !webSearchActive ? "off" : webSearchPolicy.mode;
		const toolWebSearchEnabled = toolWebSearchMode !== "off";
		// A forced search we couldn't run is worth saying out loud; an auto search
		// the user never asked for is not.
		const webSearchLimitReached =
			searchQuotaExhausted && webSearchPolicy.trigger === "manual";

		const toolsConfig = buildToolsAndPrompt({
			requestedModel,
			modelId,
			webSearchMode: toolWebSearchMode,
			webSearchLimitReached,
			// In auto mode the model chooses; a positive intent read only makes the
			// prompt lean harder toward searching.
			webSearchIntentLikely: webSearchPolicy.intentLikely,
			lastUserContent,
			maxOutputTokens,
			imageAspectRatio,
			imageSize,
			apiKey: gatewayRuntime?.apiKey ?? "",
			gatewayOpenAIBaseUrl: gatewayRuntime?.gatewayOpenAIBaseUrl ?? "",
			userTimezone,
			memoryContextText,
			personalization,
			webSearchContextText,
			convexToken,
			chatId: chatId ? (chatId as Id<"chats">) : null,
			agentId,
			enableKaiImageGeneration:
				usingKai && PLAN_DEFINITIONS[planTier].imageGenerations > 0,
			kaiImagePlanRequired:
				usingKai && PLAN_DEFINITIONS[planTier].imageGenerations <= 0,
			// File creation via sandboxed Python. Needs both the plan and a runtime
			// that can actually start a sandbox (VERCEL_* creds locally, OIDC on
			// Vercel) — without the latter the tool would only ever fail.
			enableCodeExecution:
				canAccessPlanFeature(planTier, "code-execution") &&
				isCodeSandboxConfigured(),
			userId,
			researchTools: toolWebSearchEnabled
				? makeResearchTools({
						caller: webCaller,
						turnId,
						available: availableResearch,
					})
				: null,
		});

		const mcp = await mcpPromise;
		if (mcp && toolsConfig.supportsTools && mcp.apps.length) {
			toolsConfig.tools = { ...(toolsConfig.tools ?? {}), ...mcp.tools };
			toolsConfig.systemPrompt += `\n\nCONNECTED APPS: The user also connected ${mcp.apps
				.map((app) => `${app.name} (tools named ${app.prefix}__…)`)
				.join(
					", ",
				)}. Use those tools when a request involves these apps, and summarize what you found or did afterwards.`;
		} else if (mcp) {
			void mcp.close();
		}
		const closeMcp = () => {
			if (mcp) void mcp.close();
		};

		const toolRuntime = resolveToolRuntime({
			modelId,
			webSearchEnabled: toolWebSearchEnabled,
			supportsTools: toolsConfig.supportsTools,
			hasImageGen: toolsConfig.hasImageGen,
			provider: toolsConfig.provider,
			shouldAttachWebSearchTool: toolsConfig.shouldAttachWebSearchTool,
			tools: toolsConfig.tools,
			maxOutputTokens,
		});

		// Thinking from earlier replies stays out: Claude rejects it once the
		// instructions or tools differ, and here they do from message to message.
		const modelMessages = pruneMessages({
			messages: await convertToModelMessages(messagesForModel),
			reasoning: "all",
		});
		const streamOptions = buildStreamOptions({
			model: modelInstance,
			reasoningOptions: requestedModel.reasoning_options,
			modelId,
			provider: toolsConfig.provider,
			reasoningEnabled,
			systemPrompt: toolsConfig.systemPrompt,
			modelMessages,
			maxOutputTokens,
			tools: toolsConfig.tools,
			shouldDisableTools: toolRuntime.shouldDisableTools,
			hasTools: toolRuntime.hasTools,
			forceImageTool: toolsConfig.forceImageTool,
			forceWebSearchTool: toolsConfig.forceWebSearchTool,
			stopWhen: toolRuntime.stopWhen,
			// Our own tools count themselves in Convex. This is for the gateway's
			// tool, used when Exa isn't set up.
			//
			// The gateway runs perplexity_search on its own; we only learn a search
			// happened from the step that called it. Charge it here so an
			// auto-triggered search counts exactly like a toggled one, and so a turn
			// where the model never searched costs nothing.
			onWebSearchToolCall: toolWebSearchEnabled
				? (callCount) => {
						// One message costs at most one web search, matching how the
						// K-AI pipeline bills and how the plan's "web searches per
						// month" reads. Extra calls inside the same turn are logged,
						// not charged again.
						if (callCount > 1) {
							console.log("[web-search] extra gateway search in same turn", {
								callCount,
							});
							return;
						}
						void fetchMutation(
							convexApi.webSearch.consumeSearchQuota,
							{ source: webSearchPolicy.trigger },
							{ token: convexToken },
						)
							.then((quota) => {
								console.log("[web-search] gateway search charged", {
									trigger: webSearchPolicy.trigger,
									callCount,
									allowed: quota.allowed,
									reason: quota.reason,
									remaining: quota.remaining,
								});
							})
							.catch((error) => {
								logDetailedError("Web search quota consume failed", error);
							});
					}
				: undefined,
		});

		logFinalStreamOptions({
			modelId,
			planTier,
			requestedToolNames: toolRuntime.requestedToolNames,
			appliedToolNames:
				streamOptions.tools && typeof streamOptions.tools === "object"
					? Object.keys(streamOptions.tools)
					: [],
			webSearchEnabled: toolWebSearchEnabled,
			hasWebSearchCapability: toolsConfig.hasWebSearch,
			supportsTools: toolsConfig.supportsTools,
			imageAspectRatio,
			imageSize,
			openaiImageToolSize: toolsConfig.openaiImageToolSize,
			forceWebSearchTool: toolsConfig.forceWebSearchTool,
			forceImageTool: !!toolsConfig.forceImageTool,
			stopWhenCount: toolRuntime.stopWhen.length,
			maxSteps: toolRuntime.maxSteps,
			systemPrompt: toolsConfig.systemPrompt,
			messageCount: modelMessages.length,
		});

		const result = streamText({
			...streamOptions,
			onFinish: async (event) => {
				try {
					await streamOptions.onFinish?.(event);
				} finally {
					closeMcp();
				}
			},
			onError: () => closeMcp(),
			onAbort: () => closeMcp(),
			// OpenRouter already fails over across the K-AI/Kode chain server-side,
			// so the SDK's default 2 retries (2s + 4s backoff) mostly add dead air
			// before the first token when the free tier is rate limited.
			...(usingOpenRouter ? { maxRetries: 1 } : {}),
		});
		const uiOptions = {
			sendReasoning: reasoningEnabled !== false,
			onError: (error: unknown) => {
				logDetailedError("UI message stream error", error);
				// Map the real (logged) cause to a stable, user-safe message the client
				// turns into a friendly toast. Real details stay in the server logs.
				return classifyChatError(error);
			},
		};
		if (!foundSources) return result.toUIMessageStreamResponse(uiOptions);
		// The search ran before the model, so its sources are sent alongside.
		const data = foundSources;
		return createUIMessageStreamResponse({
			stream: createUIMessageStream({
				execute: ({ writer }) => {
					writer.write({ type: "data-research", data });
					writer.merge(result.toUIMessageStream(uiOptions));
				},
				onError: uiOptions.onError,
			}),
		});
	} catch (error) {
		logDetailedError("Chat API error", error);
		return new Response(classifyChatError(error), { status: 500 });
	}
}
