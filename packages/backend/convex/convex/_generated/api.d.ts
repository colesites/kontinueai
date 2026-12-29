/* eslint-disable */
/**
 * Generated `api` utility.
 *
 * THIS CODE IS AUTOMATICALLY GENERATED.
 *
 * To regenerate, run `npx convex dev`.
 * @module
 */

import type * as agentTasks from "../agentTasks.js";
import type * as aiUsage from "../aiUsage.js";
import type * as assetUrls from "../assetUrls.js";
import type * as assistant from "../assistant.js";
import type * as assistantChat from "../assistantChat.js";
import type * as canvas from "../canvas.js";
import type * as chats from "../chats.js";
import type * as connectors from "../connectors.js";
import type * as crons from "../crons.js";
import type * as exports from "../exports.js";
import type * as exportsWorker from "../exportsWorker.js";
import type * as feedback from "../feedback.js";
import type * as files from "../files.js";
import type * as firecrawl from "../firecrawl.js";
import type * as http from "../http.js";
import type * as importParsers from "../importParsers.js";
import type * as imports from "../imports.js";
import type * as importsWorker from "../importsWorker.js";
import type * as kode from "../kode.js";
import type * as kodeContinuity from "../kodeContinuity.js";
import type * as kodeProjectMoves from "../kodeProjectMoves.js";
import type * as kodeRemote from "../kodeRemote.js";
import type * as kodeRemoteNotify from "../kodeRemoteNotify.js";
import type * as kodeUsage from "../kodeUsage.js";
import type * as kodeWebhooks from "../kodeWebhooks.js";
import type * as lib_aiUsageCredits from "../lib/aiUsageCredits.js";
import type * as lib_assistantAnswers from "../lib/assistantAnswers.js";
import type * as lib_assistantSchedule from "../lib/assistantSchedule.js";
import type * as lib_chatMessages from "../lib/chatMessages.js";
import type * as lib_encryption from "../lib/encryption.js";
import type * as lib_exa from "../lib/exa.js";
import type * as lib_kodeWebhookGuard from "../lib/kodeWebhookGuard.js";
import type * as lib_kodeWebhookSummary from "../lib/kodeWebhookSummary.js";
import type * as lib_pushDelivery from "../lib/pushDelivery.js";
import type * as lib_serverSecret from "../lib/serverSecret.js";
import type * as lib_validators from "../lib/validators.js";
import type * as lib_videoCredits from "../lib/videoCredits.js";
import type * as lib_webResearch from "../lib/webResearch.js";
import type * as mcp from "../mcp.js";
import type * as memories from "../memories.js";
import type * as memoryWorkers from "../memoryWorkers.js";
import type * as messages from "../messages.js";
import type * as notifications from "../notifications.js";
import type * as projects from "../projects.js";
import type * as push from "../push.js";
import type * as r2 from "../r2.js";
import type * as realtimeVoice from "../realtimeVoice.js";
import type * as referrals from "../referrals.js";
import type * as reminderDelivery from "../reminderDelivery.js";
import type * as tasks from "../tasks.js";
import type * as titleGenerator from "../titleGenerator.js";
import type * as users from "../users.js";
import type * as videoJobs from "../videoJobs.js";
import type * as webResearch from "../webResearch.js";
import type * as webResearchAdmin from "../webResearchAdmin.js";
import type * as webResearchRuns from "../webResearchRuns.js";
import type * as webSearch from "../webSearch.js";
import type * as whitelist from "../whitelist.js";

import type {
  ApiFromModules,
  FilterApi,
  FunctionReference,
} from "convex/server";

declare const fullApi: ApiFromModules<{
  agentTasks: typeof agentTasks;
  aiUsage: typeof aiUsage;
  assetUrls: typeof assetUrls;
  assistant: typeof assistant;
  assistantChat: typeof assistantChat;
  canvas: typeof canvas;
  chats: typeof chats;
  connectors: typeof connectors;
  crons: typeof crons;
  exports: typeof exports;
  exportsWorker: typeof exportsWorker;
  feedback: typeof feedback;
  files: typeof files;
  firecrawl: typeof firecrawl;
  http: typeof http;
  importParsers: typeof importParsers;
  imports: typeof imports;
  importsWorker: typeof importsWorker;
  kode: typeof kode;
  kodeContinuity: typeof kodeContinuity;
  kodeProjectMoves: typeof kodeProjectMoves;
  kodeRemote: typeof kodeRemote;
  kodeRemoteNotify: typeof kodeRemoteNotify;
  kodeUsage: typeof kodeUsage;
  kodeWebhooks: typeof kodeWebhooks;
  "lib/aiUsageCredits": typeof lib_aiUsageCredits;
  "lib/assistantAnswers": typeof lib_assistantAnswers;
  "lib/assistantSchedule": typeof lib_assistantSchedule;
  "lib/chatMessages": typeof lib_chatMessages;
  "lib/encryption": typeof lib_encryption;
  "lib/exa": typeof lib_exa;
  "lib/kodeWebhookGuard": typeof lib_kodeWebhookGuard;
  "lib/kodeWebhookSummary": typeof lib_kodeWebhookSummary;
  "lib/pushDelivery": typeof lib_pushDelivery;
  "lib/serverSecret": typeof lib_serverSecret;
  "lib/validators": typeof lib_validators;
  "lib/videoCredits": typeof lib_videoCredits;
  "lib/webResearch": typeof lib_webResearch;
  mcp: typeof mcp;
  memories: typeof memories;
  memoryWorkers: typeof memoryWorkers;
  messages: typeof messages;
  notifications: typeof notifications;
  projects: typeof projects;
  push: typeof push;
  r2: typeof r2;
  realtimeVoice: typeof realtimeVoice;
  referrals: typeof referrals;
  reminderDelivery: typeof reminderDelivery;
  tasks: typeof tasks;
  titleGenerator: typeof titleGenerator;
  users: typeof users;
  videoJobs: typeof videoJobs;
  webResearch: typeof webResearch;
  webResearchAdmin: typeof webResearchAdmin;
  webResearchRuns: typeof webResearchRuns;
  webSearch: typeof webSearch;
  whitelist: typeof whitelist;
}>;

/**
 * A utility for referencing Convex functions in your app's public API.
 *
 * Usage:
 * ```js
 * const myFunctionReference = api.myModule.myFunction;
 * ```
 */
export declare const api: FilterApi<
  typeof fullApi,
  FunctionReference<any, "public">
>;

/**
 * A utility for referencing Convex functions in your app's internal API.
 *
 * Usage:
 * ```js
 * const myFunctionReference = internal.myModule.myFunction;
 * ```
 */
export declare const internal: FilterApi<
  typeof fullApi,
  FunctionReference<any, "internal">
>;

export declare const components: {
  firecrawlScrape: import("convex-firecrawl-scrape/_generated/component.js").ComponentApi<"firecrawlScrape">;
};
