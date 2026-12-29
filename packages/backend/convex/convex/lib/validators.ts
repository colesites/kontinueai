import { v } from "convex/values";

// Shared by the schema and the functions. Keep this file free of other imports.

export const messageSource = v.object({
	title: v.string(),
	url: v.string(),
	snippet: v.optional(v.string()),
});
export const researchKind = v.union(v.literal("search"), v.literal("deep"), v.literal("research"));

export const webTier = v.union(v.literal("free"), v.literal("starter"), v.literal("plus"), v.literal("pro"), v.literal("max"));
export const webCapability = v.union(v.literal("lite"), v.literal("auto"), v.literal("deep"), v.literal("agent"), v.literal("contents"));
export const webSurface = v.union(v.literal("web"), v.literal("desktop"), v.literal("mobile"));
