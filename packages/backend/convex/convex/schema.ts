import { defineSchema, defineTable } from "convex/server";
import { v } from "convex/values";
import { messageSource, researchKind, webCapability, webSurface, webTier } from "./lib/validators";

export default defineSchema({
	users: defineTable({
		clerkUserId: v.string(),
		email: v.string(),
		name: v.optional(v.string()),
		imageUrl: v.optional(v.string()),
		subscriptionStatus: v.optional(v.string()), // 'active', 'canceled'
		// free, starter_plan, plus_plan, pro_plan, max_plan. Like the status and the
		// two fields below, only ever written by users.syncBilling.
		plan: v.optional(v.string()),
		/** The address Clerk verified. `email` is what the app sent at sign-up. */
		verifiedEmail: v.optional(v.string()),
		/** When our server last checked the plan with Clerk. */
		planVerifiedAt: v.optional(v.number()),
		memoryUsedBytes: v.optional(v.number()),
		memoryLimitBytes: v.optional(v.number()),
		fileStorageUsedBytes: v.optional(v.number()),
		// Referral program: this user's own shareable invite code (generated lazily).
		referralCode: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.optional(v.number()),
	})
		.index("by_clerk_id", ["clerkUserId"])
		.index("by_email", ["email"])
		.index("by_referral_code", ["referralCode"]),

	chats: defineTable({
		ownerId: v.id("users"),
		// Temporary chat: kept out of history, search and memory, and deleted
		// when the user leaves it (or by the hourly cleanup).
		temporary: v.optional(v.boolean()),
		// Optional container the chat belongs to. Null/absent = unfiled.
		projectId: v.optional(v.id("projects")),
		title: v.string(),
		summary: v.optional(v.string()),
		archived: v.optional(v.boolean()),
		lastMessageAt: v.optional(v.number()),
		pinnedAt: v.optional(v.number()),
		createdAt: v.number(),
		updatedAt: v.number(),
		source: v.object({
			provider: v.string(),
			sourceUrl: v.optional(v.string()),
			importedAt: v.number(),
			importMethod: v.union(v.literal("automatic"), v.literal("manual")),
		}),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_and_imported_at", ["ownerId", "source.importedAt"])
		.index("by_updated", ["updatedAt"])
		.index("by_owner_project", ["ownerId", "projectId"])
		.index("by_temporary_updated", ["temporary", "updatedAt"])
		.searchIndex("search_title", {
			searchField: "title",
			filterFields: ["ownerId"],
		}),

	// ── Projects ────────────────────────────────────────────
	// Containers that group chats (and, in later slices, tasks/notes/memories).
	projects: defineTable({
		ownerId: v.id("users"),
		name: v.string(),
		description: v.optional(v.string()),
		status: v.union(
			v.literal("active"),
			v.literal("on_hold"),
			v.literal("completed"),
		),
		icon: v.optional(v.string()), // lucide icon name or emoji
		color: v.optional(v.string()), // hex / token for the accent dot
		archived: v.boolean(),
		chatCount: v.number(), // denormalized counter, kept in sync by mutations
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_updated", ["ownerId", "updatedAt"])
		.searchIndex("search_name", {
			searchField: "name",
			filterFields: ["ownerId"],
		}),

	messages: defineTable({
		chatId: v.id("chats"),
		ownerId: v.optional(v.id("users")),
		role: v.union(
			v.literal("system"),
			v.literal("user"),
			v.literal("assistant"),
		),
		content: v.string(),
		tokenCount: v.optional(v.number()),
		embedding: v.optional(v.array(v.float64())),
		createdAt: v.number(),
		order: v.number(),
		metadata: v.optional(
			v.object({
				model: v.optional(v.string()),
				tokenCount: v.optional(v.number()),
				isImported: v.optional(v.boolean()),
				// Pages the answer is based on, and how they were found.
				sources: v.optional(v.array(messageSource)),
				research: v.optional(researchKind),
				// Both messages of a deep research turn (webResearchRuns.ts).
				researchRunId: v.optional(v.id("webResearchRuns")),
				// Kode IDE: the agent's plan/todo list for this turn.
				todos: v.optional(
					v.array(
						v.object({
							title: v.string(),
							description: v.optional(v.string()),
							status: v.string(),
						}),
					),
				),
			}),
		),
	})
		.index("by_chat", ["chatId"])
		.index("by_chat_order", ["chatId", "order"])
		.index("by_owner", ["ownerId"])
		.searchIndex("search_content", {
			searchField: "content",
			filterFields: ["ownerId", "role"],
		}),

	// ── Kode IDE (separate surface) ─────────────────────────
	// The Kode IDE keeps its conversations in its OWN tables so coding chats never
	// leak into the web app's chat list, search, memory extraction, or embeddings.
	// Chat → folder grouping ("project chats") is kept locally on the desktop app,
	// so there is no projectId / source here. Driven by convex/kode.ts only.
	kodeChats: defineTable({
		ownerId: v.id("users"),
		title: v.string(),
		archived: v.optional(v.boolean()),
		lastMessageAt: v.optional(v.number()),
		pinnedAt: v.optional(v.number()),
		createdAt: v.number(),
		updatedAt: v.number(),
		// Set when the chat was created by importing a local coding session, so
		// the desktop app can show where it came from after a reload.
		importSource: v.optional(
			v.object({
				provider: v.string(),
				sessionId: v.string(),
				projectPath: v.optional(v.string()),
				lastActivity: v.optional(v.number()),
				importedAt: v.number(),
				// Incremental sync state. `syncedMessageCount` is the number of
				// imported turns currently persisted in this chat.
				syncedMessageCount: v.optional(v.number()),
				syncedAt: v.optional(v.number()),
			}),
		),
	})
		.index("by_owner", ["ownerId"])
		.index("by_updated", ["updatedAt"]),

	// Continuation context of an imported Kode chat (project state, decisions,
	// AI summary), so another device can continue the chat with the same
	// grounding. Kept apart from kodeChats so the chat list stays small.
	kodeImportContexts: defineTable({
		chatId: v.id("kodeChats"),
		ownerId: v.id("users"),
		contextPrompt: v.string(),
		summary: v.optional(v.string()),
		projectName: v.optional(v.string()),
		updatedAt: v.number(),
	}).index("by_chat", ["chatId"]),

	// Which local agent session (Claude Code, Codex, …) continues each Kode chat
	// (kodeContinuity.ts). Session files live on one computer, so `device`
	// says where it can be resumed.
	kodeCliSessions: defineTable({
		ownerId: v.id("users"),
		chatId: v.id("kodeChats"),
		instanceId: v.string(),
		sessionId: v.string(),
		device: v.string(),
		updatedAt: v.number(),
	})
		.index("by_chatId_and_instanceId", ["chatId", "instanceId"])
		.index("by_ownerId_and_updatedAt", ["ownerId", "updatedAt"]),

	// Prompts queued to send later ("when my limit resets"), mirrored from the
	// desktop app (kodeContinuity.ts). A device claims one before sending it,
	// so two open computers never send it twice. Attachments stay local.
	kodeScheduledPrompts: defineTable({
		ownerId: v.id("users"),
		localId: v.string(),
		chatId: v.id("kodeChats"),
		chatTitle: v.optional(v.string()),
		text: v.string(),
		modelId: v.string(),
		mode: v.string(),
		reason: v.string(),
		fireAt: v.number(),
		createdAt: v.number(),
		claimedBy: v.optional(v.string()),
		claimedAt: v.optional(v.number()),
	})
		.index("by_ownerId_and_localId", ["ownerId", "localId"])
		.index("by_ownerId_and_fireAt", ["ownerId", "fireAt"]),

	// Webhooks that start Kode threads (kodeWebhooks.ts, http.ts).
	kodeWebhooks: defineTable({
		ownerId: v.id("users"),
		name: v.string(),
		token: v.string(),
		projectPath: v.optional(v.string()),
		projectName: v.optional(v.string()),
		instructions: v.optional(v.string()),
		enabled: v.boolean(),
		createdAt: v.number(),
		lastEventAt: v.optional(v.number()),
		// GitHub/GitLab webhook secret; deliveries that carry a signature must match.
		signingSecret: v.optional(v.string()),
		// Reject deliveries without a signature (on for webhooks created since signing).
		requireSignature: v.optional(v.boolean()),
		// Which events start a thread (lib/kodeWebhookGuard.ts).
		filters: v.optional(
			v.object({
				kinds: v.optional(v.array(v.string())),
				branches: v.optional(v.array(v.string())),
				authors: v.optional(v.array(v.string())),
			}),
		),
	})
		.index("by_owner", ["ownerId"])
		.index("by_token", ["token"]),

	kodeWebhookEvents: defineTable({
		webhookId: v.id("kodeWebhooks"),
		ownerId: v.id("users"),
		source: v.string(),
		event: v.string(),
		summary: v.string(),
		payload: v.string(),
		createdAt: v.number(),
		claimedAt: v.optional(v.number()),
		claimedBy: v.optional(v.string()),
	})
		.index("by_owner_claimed", ["ownerId", "claimedAt"])
		.index("by_webhook", ["webhookId", "createdAt"]),

	// A project packed on one machine for another to pick up (kodeProjectMoves.ts).
	kodeProjectMoves: defineTable({
		ownerId: v.id("users"),
		name: v.string(),
		remoteUrl: v.optional(v.string()),
		branch: v.optional(v.string()),
		headSha: v.optional(v.string()),
		headPushed: v.boolean(),
		patch: v.string(),
		changedFiles: v.array(v.string()),
		chatIds: v.array(v.id("kodeChats")),
		fromDevice: v.string(),
		createdAt: v.number(),
		claimedAt: v.optional(v.number()),
		claimedBy: v.optional(v.string()),
	}).index("by_owner", ["ownerId", "createdAt"]),

	kodeMessages: defineTable({
		chatId: v.id("kodeChats"),
		ownerId: v.id("users"),
		role: v.union(
			v.literal("system"),
			v.literal("user"),
			v.literal("assistant"),
		),
		content: v.string(),
		createdAt: v.number(),
		order: v.number(),
		metadata: v.optional(
			v.object({
				model: v.optional(v.string()),
				// Official-docs citations that grounded the answer.
				sources: v.optional(
					v.array(v.object({ title: v.string(), url: v.string() })),
				),
				// The agent's plan/todo list for this turn.
				todos: v.optional(
					v.array(
						v.object({
							title: v.string(),
							description: v.optional(v.string()),
							status: v.string(),
						}),
					),
				),
			}),
		),
	})
		.index("by_chat", ["chatId"])
		.index("by_chat_order", ["chatId", "order"])
		.index("by_owner", ["ownerId"]),

	// ── Kode remote control (kodeRemote.ts) ─────────────────────────────────
	// A desktop app (the host) runs Kode chats on the user's computer; the
	// mobile and web apps steer it through these tables. Both sides only make
	// outbound Convex connections, so it works from anywhere.
	kodeRemoteDevices: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		name: v.string(),
		platform: v.string(),
		appVersion: v.optional(v.string()),
		// Remote control switched on in the desktop app's settings.
		enabled: v.boolean(),
		// Models this computer can run, for the remote composer's picker.
		models: v.array(v.object({ id: v.string(), name: v.string() })),
		defaultModelId: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.number(),
	}).index("by_ownerId_and_deviceId", ["ownerId", "deviceId"]),

	// Heartbeats, kept apart from the device row (high churn).
	kodeRemotePresence: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		lastSeenAt: v.number(),
	}).index("by_ownerId_and_deviceId", ["ownerId", "deviceId"]),

	// The computer's project folders (names only, never paths).
	kodeRemoteProjects: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		projectKey: v.string(),
		name: v.string(),
		order: v.number(),
	}).index("by_ownerId_and_deviceId", ["ownerId", "deviceId"]),

	// Which project each chat sits under on that computer.
	kodeRemoteChatLinks: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		chatId: v.id("kodeChats"),
		projectKey: v.union(v.string(), v.null()),
	})
		.index("by_ownerId_and_deviceId", ["ownerId", "deviceId"])
		.index("by_chatId", ["chatId"]),

	// Live state of a chat's run on the computer: status, the reply so far,
	// recent tool steps and anything waiting on the user.
	kodeRemoteRuns: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		chatId: v.id("kodeChats"),
		status: v.union(
			v.literal("running"),
			v.literal("awaiting"),
			v.literal("idle"),
		),
		text: v.string(),
		steps: v.array(
			v.object({
				id: v.string(),
				name: v.string(),
				label: v.string(),
				state: v.string(),
			}),
		),
		pending: v.array(
			v.object({
				id: v.string(),
				kind: v.union(v.literal("approval"), v.literal("question")),
				title: v.string(),
				detail: v.optional(v.string()),
				questions: v.optional(
					v.array(
						v.object({
							question: v.string(),
							kind: v.optional(v.string()),
							options: v.array(
								v.object({
									value: v.string(),
									label: v.string(),
									description: v.optional(v.string()),
								}),
							),
							allowOther: v.optional(v.boolean()),
							placeholder: v.optional(v.string()),
						}),
					),
				),
			}),
		),
		modelId: v.optional(v.string()),
		updatedAt: v.number(),
	})
		.index("by_ownerId_and_deviceId", ["ownerId", "deviceId"])
		.index("by_ownerId_and_chatId", ["ownerId", "chatId"]),

	// Commands from a phone or browser, claimed and run by the computer.
	kodeRemoteCommands: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		kind: v.union(
			v.literal("send"),
			v.literal("approve"),
			v.literal("answer"),
			v.literal("stop"),
		),
		chatId: v.id("kodeChats"),
		projectKey: v.optional(v.union(v.string(), v.null())),
		newChat: v.optional(v.boolean()),
		text: v.optional(v.string()),
		modelId: v.optional(v.string()),
		mode: v.optional(v.string()),
		stepId: v.optional(v.string()),
		approved: v.optional(v.boolean()),
		values: v.optional(v.array(v.string())),
		status: v.union(
			v.literal("pending"),
			v.literal("done"),
			v.literal("failed"),
		),
		error: v.optional(v.string()),
		createdAt: v.number(),
		expiresAt: v.number(),
		finishedAt: v.optional(v.number()),
	})
		.index("by_ownerId_and_deviceId_and_status", [
			"ownerId",
			"deviceId",
			"status",
		])
		.index("by_status_and_createdAt", ["status", "createdAt"]),

	// Someone has this chat open remotely, so the computer streams the reply.
	kodeRemoteWatchers: defineTable({
		ownerId: v.id("users"),
		deviceId: v.string(),
		chatId: v.id("kodeChats"),
		until: v.number(),
	})
		.index("by_ownerId_and_deviceId", ["ownerId", "deviceId"])
		.index("by_ownerId_and_chatId", ["ownerId", "chatId"]),

	memories: defineTable({
		userId: v.id("users"),
		type: v.union(
			v.literal("preference"),
			v.literal("personal_fact"),
			v.literal("project"),
			v.literal("long_term"),
			v.literal("summary"),
			v.literal("workflow"),
			v.literal("relationship"),
			v.literal("context"),
		),
		content: v.string(),
		normalizedContent: v.string(),
		compressedContent: v.optional(v.string()),
		keywords: v.array(v.string()),
		embedding: v.array(v.float64()),
		importanceScore: v.number(),
		pinned: v.boolean(),
		manuallySaved: v.boolean(),
		archived: v.boolean(),
		sourceChatId: v.optional(v.id("chats")),
		sourceMessageIds: v.array(v.id("messages")),
		// Kode project folder this memory belongs to; absent = every chat.
		scope: v.optional(v.string()),
		// Who saved it on purpose: the user, or Kode/an agent ("remember…").
		savedBy: v.optional(v.union(v.literal("user"), v.literal("kode"))),
		byteSize: v.number(),
		createdAt: v.number(),
		updatedAt: v.number(),
		lastAccessedAt: v.number(),
	})
		.index("by_user_updated", ["userId", "updatedAt"])
		.index("by_user_last_accessed", ["userId", "lastAccessedAt"])
		.index("by_user_type", ["userId", "type"])
		.searchIndex("search_content", {
			searchField: "content",
			filterFields: ["userId", "type", "pinned", "archived"],
		})
		.vectorIndex("by_embedding", {
			vectorField: "embedding",
			dimensions: 1536,
			filterFields: ["userId", "type", "pinned", "archived"],
		}),

	memorySummaries: defineTable({
		userId: v.id("users"),
		periodType: v.union(
			v.literal("conversation"),
			v.literal("daily"),
			v.literal("weekly"),
		),
		periodStart: v.number(),
		periodEnd: v.number(),
		summary: v.string(),
		embedding: v.array(v.float64()),
		byteSize: v.number(),
		sourceChatId: v.optional(v.id("chats")),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_user_period", ["userId", "periodType", "periodStart"])
		.index("by_user_updated", ["userId", "updatedAt"])
		.searchIndex("search_summary", {
			searchField: "summary",
			filterFields: ["userId", "periodType"],
		})
		.vectorIndex("by_embedding", {
			vectorField: "embedding",
			dimensions: 1536,
			filterFields: ["userId", "periodType"],
		}),

	imports: defineTable({
		ownerId: v.id("users"),
		provider: v.string(),
		sourceUrl: v.string(),
		status: v.union(
			v.literal("pending"),
			v.literal("processing"),
			v.literal("success"),
			v.literal("failed"),
		),
		errorCode: v.optional(v.string()),
		errorMessage: v.optional(v.string()),
		messageCount: v.optional(v.number()),
		createdAt: v.number(),
		completedAt: v.optional(v.number()),
	})
		.index("by_owner", ["ownerId"])
		.index("by_status", ["status"]),

	importJobs: defineTable({
		ownerId: v.id("users"),
		provider: v.string(), // "chatgpt" | "claude" | "kontinue"
		// R2 object key for the uploaded raw export (set during upload),
		// later swapped to the parsed-list key once parsing completes.
		sourceObjectKey: v.optional(v.string()),
		sourceFilename: v.optional(v.string()),
		sourceContentType: v.optional(v.string()),
		uploadByteSize: v.optional(v.number()),
		status: v.union(
			v.literal("queued"),
			v.literal("processing"),
			v.literal("completed"),
			v.literal("failed"),
			v.literal("canceled"),
		),
		currentStage: v.optional(v.string()), // "parsing" | "phase1" | "phase2" | "done"
		totalConversations: v.number(),
		processedConversations: v.number(),
		importedMessages: v.number(),
		totalChunks: v.number(),
		completedChunks: v.number(),
		progress: v.number(), // 0..1
		phase1CompletedAt: v.optional(v.number()),
		errorMessage: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.number(),
		completedAt: v.optional(v.number()),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_created", ["ownerId", "createdAt"])
		.index("by_status", ["status"]),

	importChunks: defineTable({
		jobId: v.id("importJobs"),
		ownerId: v.id("users"),
		priority: v.number(), // 1 = oldest, 2 = newest, 3 = middle
		chunkType: v.union(
			v.literal("oldest"),
			v.literal("newest"),
			v.literal("middle"),
		),
		status: v.union(
			v.literal("pending"),
			v.literal("processing"),
			v.literal("done"),
			v.literal("failed"),
		),
		// Indices into the parsed conversation list stored in storage.
		rangeStart: v.number(),
		rangeEnd: v.number(),
		conversationCount: v.number(),
		retryCount: v.number(),
		errorMessage: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_job", ["jobId"])
		.index("by_job_priority_status", ["jobId", "priority", "status"])
		.index("by_status", ["status"]),

	dataExports: defineTable({
		ownerId: v.id("users"),
		format: v.union(v.literal("json"), v.literal("markdown"), v.literal("zip")),
		status: v.union(
			v.literal("processing"),
			v.literal("ready"),
			v.literal("failed"),
		),
		// R2 object key of the finished archive.
		objectKey: v.optional(v.string()),
		byteSize: v.optional(v.number()),
		conversationCount: v.optional(v.number()),
		memoryCount: v.optional(v.number()),
		summaryCount: v.optional(v.number()),
		errorMessage: v.optional(v.string()),
		createdAt: v.number(),
		completedAt: v.optional(v.number()),
		// Soft expiry; UI hints user to download soon.
		expiresAt: v.optional(v.number()),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_created", ["ownerId", "createdAt"]),

	usage: defineTable({
		ownerId: v.id("users"),
		bucketType: v.union(
			v.literal("minute"),
			v.literal("day"),
			v.literal("month"), // free users: 30/month
			v.literal("month_premium"), // paid users: premium-model quota by tier
			v.literal("month_standard"), // paid users: standard-model quota by tier
			v.literal("month_frontier"), // Pro/Max: frontier-model quota
			v.literal("month_kai"), // K-AI 1.0: separate monthly request budget
			v.literal("month_ai_credits"), // shared metered AI work across product surfaces
			v.literal("month_image"), // K-Image generation count
			v.literal("month_video_seconds"), // K-Video generated seconds
			v.literal("day_kai_search"), // K-AI 1.0: daily web-search budget
			v.literal("month_web_search"), // shared monthly search allowance
			// Kode IDE: one GENERAL token budget per window (daily + weekly), all models
			// counted the same. The `requestCount` field stores summed tokens here.
			v.literal("day_kode"),
			v.literal("week_kode"),
			// Kode cost metering (requestCount holds micro-dollars of model cost):
			// 5-hour session (bucketStartMs = session start), Monday-UTC week,
			// and the weekly "relaxed" Kode 1.0 allowance used after limits.
			v.literal("session_kode_cost"),
			v.literal("week_kode_cost"),
			v.literal("week_kode_relaxed"),
			// Credits spent this UTC month (spendable micro-dollars).
			v.literal("month_kode_credits"),
		),
		bucketStartMs: v.number(),
		requestCount: v.number(),
		updatedAt: v.number(),
	}).index("by_owner_bucket", ["ownerId", "bucketType", "bucketStartMs"]),

	// Kode extra usage credits (micro-dollars). Spent after plan limits run out,
	// and for credit-only models (e.g. ultra models on Pro).
	kodeCredits: defineTable({
		ownerId: v.id("users"),
		balanceMicros: v.number(),
		// Spend credits automatically once a plan limit is hit (default on).
		autoUse: v.optional(v.boolean()),
		// Monthly cap on credit spending (micro-dollars); default in kode-usage.ts.
		monthlyLimitMicros: v.optional(v.number()),
		updatedAt: v.number(),
	}).index("by_ownerId", ["ownerId"]),

	// One row per credit purchase, so a payment webhook can never grant twice.
	kodeCreditGrants: defineTable({
		ownerId: v.id("users"),
		paymentId: v.string(),
		micros: v.number(),
		amountCents: v.number(),
		createdAt: v.number(),
	})
		.index("by_paymentId", ["paymentId"])
		.index("by_ownerId", ["ownerId"]),

	// Hourly Kode usage per model, for the Usage page charts and pace estimate.
	kodeUsageHourly: defineTable({
		ownerId: v.id("users"),
		hourStartMs: v.number(),
		modelId: v.string(),
		micros: v.number(),
		requests: v.number(),
	}).index("by_ownerId_and_hourStartMs_and_modelId", ["ownerId", "hourStartMs", "modelId"]),

	// Realtime voice is metered by active conversation time, separately from
	// message quotas. One usage row exists per user per UTC month.
	realtimeVoiceUsage: defineTable({
		ownerId: v.id("users"),
		monthKey: v.string(),
		usedSeconds: v.number(),
		updatedAt: v.number(),
	}).index("by_owner_and_month", ["ownerId", "monthKey"]),

	realtimeVoiceSessions: defineTable({
		ownerId: v.id("users"),
		model: v.string(),
		planTier: v.union(
			v.literal("starter"), // legacy sessions created before Live moved to Pro
			v.literal("pro"),
			v.literal("max"),
		),
		monthKey: v.string(),
		startedAt: v.number(),
		lastMeteredAt: v.number(),
		usedSeconds: v.number(),
		endedAt: v.optional(v.number()),
		endReason: v.optional(v.string()),
	}).index("by_owner_and_started", ["ownerId", "startedAt"]),

	// K-Video long-form render jobs (multi-scene → ffmpeg merge on the Render
	// worker). The worker reports progress/result back via a secret-guarded
	// callback; the UI polls these rows.
	videoJobs: defineTable({
		ownerId: v.id("users"),
		prompt: v.string(),
		durationSec: v.number(),
		resolution: v.string(),
		aspectRatio: v.string(),
		audio: v.boolean(),
		status: v.union(
			v.literal("pending"),
			v.literal("processing"),
			v.literal("completed"),
			v.literal("failed"),
		),
		progress: v.number(), // 0..100
		stage: v.optional(v.string()),
		finalUrl: v.optional(v.string()),
		error: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_created", ["ownerId", "createdAt"]),

	// Global cache of web-search results (not per-user) so identical queries reuse
	// a recent answer instead of re-hitting the search provider. Keyed by a
	// normalized query hash; rows expire via expiresAt (checked at read time).
	webSearchCache: defineTable({
		queryKey: v.string(), // normalized + hashed query
		query: v.string(), // original (display) query
		contextText: v.string(), // built context block injected into the prompt
		sources: v.array(
			v.object({
				title: v.string(),
				url: v.string(),
				snippet: v.optional(v.string()),
			}),
		),
		provider: v.string(), // which provider produced this (tavily/brave)
		createdAt: v.number(),
		expiresAt: v.number(),
	}).index("by_query_key", ["queryKey"]),

	// ── Web research (webResearch.ts) ───────────────────────
	// One row per request to Exa, cached answers included. Written only by the
	// server. The question itself is not kept.
	webResearchUsage: defineTable({
		ownerId: v.id("users"),
		tier: webTier, // the plan at the time
		capability: webCapability,
		endpoint: v.string(),
		surface: webSurface,
		automatic: v.boolean(), // nobody asked; the question needed it
		chatId: v.optional(v.string()),
		// The same operation sent twice is counted once.
		operationId: v.string(),
		status: v.union(
			v.literal("pending"),
			v.literal("succeeded"),
			v.literal("cached"),
			v.literal("failed"),
		),
		units: v.number(),
		credits: v.number(),
		costMicros: v.number(), // Exa's own figure once the request is done
		periodStartMs: v.number(),
		requestId: v.optional(v.string()),
		error: v.optional(v.string()),
		createdAt: v.number(),
		completedAt: v.optional(v.number()),
	})
		.index("by_ownerId_and_operationId", ["ownerId", "operationId"])
		.index("by_ownerId_and_createdAt", ["ownerId", "createdAt"])
		.index("by_status_and_createdAt", ["status", "createdAt"]),

	// Running totals per person and month: what limits are checked against.
	webResearchMonthly: defineTable({
		ownerId: v.id("users"),
		periodStartMs: v.number(),
		tier: webTier,
		used: v.record(v.string(), v.number()),
		requests: v.number(),
		costMicros: v.number(),
		updatedAt: v.number(),
	})
		.index("by_ownerId_and_periodStartMs", ["ownerId", "periodStartMs"])
		.index("by_periodStartMs_and_costMicros", ["periodStartMs", "costMicros"]),

	// Totals per day, plan and capability, for the admin page.
	webResearchDaily: defineTable({
		dayMs: v.number(),
		tier: webTier,
		capability: webCapability,
		requests: v.number(),
		cached: v.number(),
		failed: v.number(),
		units: v.number(),
		costMicros: v.number(),
	}).index("by_dayMs_and_tier_and_capability", ["dayMs", "tier", "capability"]),

	// Results reused for an identical request. Only quick and web searches are
	// shared; deep search and page reads carry the owner in their key.
	webResearchCache: defineTable({
		key: v.string(),
		results: v.array(
			v.object({
				title: v.string(),
				url: v.string(),
				text: v.string(),
				publishedDate: v.optional(v.string()),
			}),
		),
		expiresAt: v.number(),
	})
		.index("by_key", ["key"])
		.index("by_expiresAt", ["expiresAt"]),

	// Deep research reports, from the request to the finished text.
	webResearchRuns: defineTable({
		ownerId: v.id("users"),
		usageId: v.id("webResearchUsage"),
		chatId: v.optional(v.id("chats")),
		query: v.string(),
		status: v.union(
			v.literal("queued"),
			v.literal("running"),
			v.literal("completed"),
			v.literal("failed"),
			v.literal("cancelled"),
		),
		exaRunId: v.optional(v.string()),
		searches: v.optional(v.number()),
		report: v.optional(v.string()),
		sources: v.optional(v.array(messageSource)),
		error: v.optional(v.string()),
		createdAt: v.number(),
		completedAt: v.optional(v.number()),
	})
		.index("by_ownerId_and_status", ["ownerId", "status"])
		.index("by_ownerId_and_createdAt", ["ownerId", "createdAt"])
		.index("by_usageId", ["usageId"])
		.index("by_chatId", ["chatId"]),

	// An admin's changes to the limits and policy in @repo/core/web-research.
	webResearchConfig: defineTable({
		limits: v.optional(v.record(v.string(), v.record(v.string(), v.number()))),
		disabled: v.optional(v.array(v.string())),
		policy: v.optional(
			v.object({
				perMinute: v.optional(v.number()),
				maxActiveRuns: v.optional(v.number()),
				cacheMinutes: v.optional(v.number()),
			}),
		),
		updatedBy: v.string(),
		updatedAt: v.number(),
	}),

	userSettings: defineTable({
		ownerId: v.id("users"),
		defaultModel: v.string(),
		// The Web Search toggle, persisted per user so it survives a new chat, a
		// closed tab, and a different device. Absent = off.
		webSearchEnabled: v.optional(v.boolean()),
		// DEPRECATED — an earlier "auto"/"always" spelling of the same toggle.
		// Kept only so rows written before the rename still validate. Writes clear
		// it, and `users.clearLegacyWebSearchMode` clears the rest; once no row has
		// it, delete this line.
		webSearchMode: v.optional(v.union(v.literal("auto"), v.literal("always"))),
		// Settings → Personalization (web, mobile, desktop): sent with every chat.
		personalization: v.optional(
			v.object({
				name: v.string(),
				about: v.string(),
				instructions: v.string(),
				style: v.union(
					v.literal("default"),
					v.literal("concise"),
					v.literal("explanatory"),
					v.literal("learning"),
					v.literal("formal"),
				),
				updatedAt: v.number(),
			}),
		),
		uiPrefs: v.optional(
			v.object({
				theme: v.optional(v.string()),
				compactMode: v.optional(v.boolean()),
			}),
		),
		// Reminder delivery channels. Absent = use defaults (email + push on).
		reminderChannels: v.optional(
			v.object({
				email: v.optional(v.boolean()),
				push: v.optional(v.boolean()),
			}),
		),
	}).index("by_owner", ["ownerId"]),

	files: defineTable({
		ownerId: v.id("users"),
		chatId: v.optional(v.id("chats")),
		messageId: v.optional(v.id("messages")),
		blobUrl: v.string(), // Public asset URL (CloudFront)
		pathname: v.string(), // Object key for deletion
		filename: v.string(),
		contentType: v.string(),
		size: v.number(), // bytes
		fileType: v.union(
			v.literal("attachment"), // User uploaded
			v.literal("generated-image"), // AI generated
		),
		createdAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_file_type_created", ["ownerId", "fileType", "createdAt"])
		.index("by_chat", ["chatId"])
		.index("by_message", ["messageId"])
		.index("by_owner_chat", ["ownerId", "chatId"]),

	communityManagers: defineTable({
		email: v.string(),
		addedAt: v.number(),
	}).index("by_email", ["email"]),

	feedbackPosts: defineTable({
		ownerId: v.id("users"),
		title: v.string(),
		details: v.string(),
		type: v.union(v.literal("feature"), v.literal("bug"), v.literal("ui_ux")),
		score: v.number(),
		commentCount: v.number(),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_created", ["createdAt"])
		.index("by_score", ["score"])
		.index("by_owner", ["ownerId"]),

	feedbackComments: defineTable({
		postId: v.id("feedbackPosts"),
		ownerId: v.id("users"),
		parentId: v.optional(v.id("feedbackComments")),
		body: v.string(),
		createdAt: v.number(),
	})
		.index("by_post_created", ["postId", "createdAt"])
		.index("by_owner", ["ownerId"]),

	feedbackVotes: defineTable({
		postId: v.id("feedbackPosts"),
		ownerId: v.id("users"),
		direction: v.union(v.literal("up"), v.literal("down")),
	}).index("by_post_owner", ["postId", "ownerId"]),

	// ── Tasks ───────────────────────────────────────────────
	tasks: defineTable({
		ownerId: v.id("users"),
		projectId: v.optional(v.id("projects")),
		title: v.string(),
		description: v.optional(v.string()),
		dueDate: v.optional(v.number()), // epoch ms
		priority: v.union(
			v.literal("low"),
			v.literal("medium"),
			v.literal("high"),
			v.literal("urgent"),
		),
		status: v.union(
			v.literal("todo"),
			v.literal("in_progress"),
			v.literal("done"),
		),
		recurring: v.boolean(),
		recurrenceRule: v.optional(v.string()), // RRULE-ish string, null when not recurring
		// AI task: when isAgentTask, the scheduler runs K-AI with `aiInstruction`
		// (under the optional `agentId` persona) at the due time and delivers the
		// result, instead of just sending a reminder.
		isAgentTask: v.optional(v.boolean()),
		aiInstruction: v.optional(v.string()),
		agentId: v.optional(v.string()),
		linkedConversationId: v.optional(v.id("chats")),
		linkedMemoryIds: v.optional(v.array(v.id("memories"))),
		createdByAgent: v.optional(v.string()), // agent id if AI-created, else undefined
		// Reminder offset in minutes before dueDate (null = no reminder).
		reminderMinutesBefore: v.optional(v.number()),
		// Set when a reminder has been dispatched, to avoid duplicate sends.
		reminderSentAt: v.optional(v.number()),
		completedAt: v.optional(v.number()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_status", ["ownerId", "status"])
		.index("by_owner_due", ["ownerId", "dueDate"])
		.index("by_project", ["projectId"])
		// Drives the reminder cron: find tasks with a pending reminder by due date.
		.index("by_reminder", ["reminderSentAt", "dueDate"])
		.searchIndex("search_title", {
			searchField: "title",
			filterFields: ["ownerId", "status"],
		}),

	// In-app notifications (reminders, task alerts, system messages).
	notifications: defineTable({
		ownerId: v.id("users"),
		type: v.union(
			v.literal("task_reminder"),
			v.literal("task_overdue"),
			v.literal("system"),
		),
		title: v.string(),
		body: v.optional(v.string()),
		// Deep-link target so clicking the notification navigates correctly.
		taskId: v.optional(v.id("tasks")),
		chatId: v.optional(v.id("chats")),
		read: v.boolean(),
		createdAt: v.number(),
	})
		.index("by_owner_created", ["ownerId", "createdAt"])
		.index("by_owner_read", ["ownerId", "read"]),

	// Web Push subscriptions (one row per browser/device the user enabled push on).
	pushSubscriptions: defineTable({
		ownerId: v.id("users"),
		endpoint: v.string(),
		p256dh: v.string(), // client public key
		auth: v.string(), // client auth secret
		userAgent: v.optional(v.string()),
		createdAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_endpoint", ["endpoint"]),

	// Expo push tokens for the mobile app (one row per device).
	expoPushTokens: defineTable({
		ownerId: v.id("users"),
		token: v.string(), // ExponentPushToken[…]
		platform: v.optional(v.string()), // "ios" | "android"
		deviceName: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_token", ["token"]),

	// ── Hosted MCP apps (Linear, Atlassian, Stripe, …) ────────
	// Apps that publish their own MCP server with OAuth sign-in and dynamic
	// client registration. The OAuth client, PKCE verifier and tokens are
	// encrypted at rest like connectors.
	mcpConnections: defineTable({
		ownerId: v.id("users"),
		server: v.string(), // directory id, or "custom"
		name: v.string(),
		url: v.string(),
		status: v.union(v.literal("pending"), v.literal("connected"), v.literal("error")),
		state: v.optional(v.string()), // OAuth state while pending
		clientEncrypted: v.optional(v.string()),
		verifierEncrypted: v.optional(v.string()),
		tokensEncrypted: v.optional(v.string()),
		toolCount: v.optional(v.number()),
		lastError: v.optional(v.string()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_url", ["ownerId", "url"])
		.index("by_state", ["state"]),

	// ── Assistant (background brief + watchers) ────────────
	// One row per user who turned the assistant on. The cron (crons.ts) picks
	// rows whose nextBriefAt / nextWatchAt has passed; 0 means "off".
	assistants: defineTable({
		ownerId: v.id("users"),
		enabled: v.boolean(),
		timezone: v.string(), // IANA, e.g. "Africa/Lagos"
		briefEnabled: v.boolean(),
		briefTime: v.string(), // "HH:MM" in timezone
		briefDays: v.array(v.number()), // 0 = Sunday … 6 = Saturday
		watchEnabled: v.boolean(),
		watchEveryHours: v.number(), // 2 | 4 | 8
		// Connector providers to read; empty = every connected app.
		sources: v.array(v.string()),
		notes: v.optional(v.string()), // "What should I watch for?"
		deliverEmail: v.boolean(),
		deliverPush: v.boolean(),
		nextBriefAt: v.number(),
		nextWatchAt: v.number(),
		lastBriefAt: v.optional(v.number()),
		lastWatchAt: v.optional(v.number()),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_next_brief", ["nextBriefAt"])
		.index("by_next_watch", ["nextWatchAt"]),

	// The conversation with the assistant: its briefs, heads-ups and actions
	// waiting for approval, what the user wrote ("user") and its answers ("reply").
	assistantItems: defineTable({
		ownerId: v.id("users"),
		kind: v.union(
			v.literal("brief"),
			v.literal("alert"),
			v.literal("action"),
			v.literal("user"),
			v.literal("reply"),
		),
		status: v.union(
			v.literal("new"),
			v.literal("seen"),
			v.literal("pending"), // action waiting for the user's OK
			v.literal("running"),
			v.literal("done"),
			v.literal("failed"),
			v.literal("dismissed"),
		),
		title: v.string(),
		body: v.string(), // markdown
		source: v.optional(v.string()), // connector provider, e.g. "gmail"
		url: v.optional(v.string()),
		// For kind "action": exactly what runs on approval.
		proposal: v.optional(
			v.object({
				tool: v.string(),
				input: v.string(), // JSON
				summary: v.string(),
			}),
		),
		result: v.optional(v.string()),
		dedupeKey: v.optional(v.string()),
		// The message of the assistant that a "user" message answers.
		about: v.optional(v.id("assistantItems")),
		// What a "reply" is doing right now, e.g. "Reading Gmail". Set once the
		// web app has taken it on, gone when it is written.
		working: v.optional(v.string()),
		// When a "reply" was last asked for: each try has its own time limit.
		askedAt: v.optional(v.number()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner_created", ["ownerId", "createdAt"])
		.index("by_owner_status", ["ownerId", "status"])
		.index("by_owner_dedupe", ["ownerId", "dedupeKey"]),

	// ── Connectors ──────────────────────────────────────────
	// Third-party OAuth integrations (GitHub, Gmail, Notion, …). Access/refresh
	// tokens are AES-GCM encrypted at rest — NEVER stored in plaintext.
	connectors: defineTable({
		ownerId: v.id("users"),
		provider: v.string(), // "github" | "gmail" | "notion" | "google_calendar" | …
		accessTokenEncrypted: v.string(), // base64(iv || ciphertext+tag)
		refreshTokenEncrypted: v.optional(v.string()),
		scopes: v.array(v.string()),
		connected: v.boolean(),
		// Human-readable account label (e.g. GitHub login) for the UI.
		accountLabel: v.optional(v.string()),
		tokenExpiresAt: v.optional(v.number()),
		lastSyncAt: v.optional(v.number()),
		createdAt: v.number(),
		updatedAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_owner_provider", ["ownerId", "provider"]),

	// ── Canvas ──────────────────────────────────────────────
	canvasCreations: defineTable({
		ownerId: v.id("users"),
		ownerName: v.optional(v.string()),
		ownerImageUrl: v.optional(v.string()),
		mediaType: v.union(v.literal("image"), v.literal("video")),
		mediaUrl: v.string(), // Public asset URL (CloudFront)
		pathname: v.string(), // Object key for deletion
		prompt: v.string(),
		modelId: v.string(),
		aspectRatio: v.string(), // e.g. "16:9", "1:1"
		duration: v.optional(v.number()), // seconds, video only
		quality: v.optional(v.string()), // "standard" | "pro", video only
		audio: v.optional(v.boolean()), // video only
		referenceImageUrl: v.optional(v.string()),
		resolution: v.optional(v.string()),
		isPublished: v.boolean(),
		likeCount: v.number(),
		createdAt: v.number(),
	})
		.index("by_owner", ["ownerId"])
		.index("by_published", ["isPublished", "likeCount"])
		.index("by_published_created", ["isPublished", "createdAt"]),

	canvasLikes: defineTable({
		creationId: v.id("canvasCreations"),
		ownerId: v.id("users"),
		createdAt: v.number(),
	})
		.index("by_creation_owner", ["creationId", "ownerId"])
		.index("by_owner", ["ownerId"]),

	videoCredits: defineTable({
		ownerId: v.id("users"),
		// "2026-02" for the monthly allowance, or the reserved key "bonus" for the
		// persistent referral-reward pool (never resets).
		monthKey: v.string(),
		totalCredits: v.number(), // 300 for monthly; cumulative gifts for "bonus"
		usedCredits: v.number(),
		updatedAt: v.number(),
	}).index("by_owner_month", ["ownerId", "monthKey"]),

	// ── Referrals ("invite & earn") ─────────────────────────
	// One row per invited user, created when they sign up via an invite link.
	// status flips pending → rewarded when the invitee becomes a paying user,
	// at which point the referrer is granted bonus video credits.
	referrals: defineTable({
		referrerUserId: v.id("users"), // the inviter (A) who earns the reward
		refereeUserId: v.id("users"), // the invited user (B) who must pay
		code: v.string(), // referrer's invite code used at signup
		status: v.union(v.literal("pending"), v.literal("rewarded")),
		rewardCredits: v.optional(v.number()), // credits granted when rewarded
		createdAt: v.number(),
		rewardedAt: v.optional(v.number()),
	})
		.index("by_referrer", ["referrerUserId"])
		.index("by_referee", ["refereeUserId"]),

	whitelistedEmails: defineTable({
		email: v.string(),
		addedAt: v.number(),
		// Persisted plan id (`free`, `starter_plan`, `plus_plan`, `pro_plan`, `max_plan`).
		// When set, this overrides the plan synced from billing for that email.
		plan: v.optional(v.string()),
		note: v.optional(v.string()),
	}).index("by_email", ["email"]),
});
