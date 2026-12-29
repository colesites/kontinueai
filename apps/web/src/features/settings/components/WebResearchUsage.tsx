"use client";

import { api } from "@repo/convex/convex/_generated/api";
import { PLAN_DEFINITIONS } from "@repo/core/plan-config";
import { planLabel } from "@repo/core/plan-tier";
import { WEB_CAPABILITY_INFO } from "@repo/core/web-research";
import { Progress } from "@repo/ui/components/ui/progress";
import { useQuery } from "convex/react";
import Link from "next/link";

/** Web research this month: what is used and left, per kind. */
export function WebResearchUsage() {
	const usage = useQuery(api.webResearch.getUsage, {});
	if (!usage) return null;
	const resets = new Date(usage.resetAt).toLocaleDateString([], {
		month: "long",
		day: "numeric",
		timeZone: "UTC",
	});
	const rows = usage.capabilities.filter((item) => !item.disabled);
	const included = rows.filter((item) => item.included);
	const missing = rows.filter((item) => !item.included);
	const usedUp = included.some((item) => item.remaining === 0);
	return (
		<div className="space-y-4">
			<div>
				<h3 className="text-base font-semibold tracking-tight">Web research</h3>
				<p className="mt-1 text-sm text-muted-foreground">
					{PLAN_DEFINITIONS[usage.tier].name} plan, on every device and model.
					Resets {resets}.
				</p>
			</div>
			<div className="surface-inset space-y-5 rounded-2xl p-4 sm:p-5">
				{included.map((item) => {
					const info = WEB_CAPABILITY_INFO[item.id];
					return (
						<div key={item.id} className="space-y-2">
							<div className="flex flex-wrap justify-between gap-x-3 gap-y-1 text-sm">
								<span className="font-medium">{info.label}</span>
								<span className="tabular-nums text-muted-foreground">
									{item.used.toLocaleString()} of {item.limit.toLocaleString()}{" "}
									{info.unit}, {item.remaining.toLocaleString()} left
								</span>
							</div>
							<Progress
								value={item.limit ? (item.used / item.limit) * 100 : 0}
								className="h-2"
							/>
							<p className="text-[11px] leading-relaxed text-muted-foreground">
								{info.description}. {info.credits}{" "}
								{info.credits === 1 ? "credit" : "credits"} each.
							</p>
						</div>
					);
				})}
				<p className="text-[11px] leading-relaxed text-muted-foreground">
					Quick and web searches share {usage.searches.limit.toLocaleString()} a
					month; you have {usage.searches.remaining.toLocaleString()} left.
					Lookups that fail aren't counted.
				</p>
				{(usedUp || missing.length > 0) && usage.tier !== "max" ? (
					<div className="flex flex-wrap items-center justify-between gap-3 border-t border-foreground/8 pt-4 text-sm">
						<span className="text-muted-foreground">
							{missing.length
								? `Not in ${planLabel(usage.tier)}: ${missing.map((item) => WEB_CAPABILITY_INFO[item.id].label.toLowerCase()).join(", ")}.`
								: "Higher plans include more of each."}
						</span>
						<Link
							href="/pricing"
							className="font-medium text-primary hover:underline"
						>
							See plans
						</Link>
					</div>
				) : null}
			</div>
		</div>
	);
}
