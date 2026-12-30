"use client";

import { api } from "@repo/convex/convex/_generated/api";
import { PLAN_TIERS, planLabel } from "@repo/core/plan-tier";
import {
	WEB_CAPABILITIES,
	WEB_CAPABILITY_INFO,
	type WebConfig,
	worstCaseCostMicros,
} from "@repo/core/web-research";
import { useMutation, useQuery } from "convex/react";
import { useState } from "react";
import { toast } from "sonner";

const usd = (micros: number) =>
	`$${(micros / 1_000_000).toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
const percent = (part: number, whole: number) =>
	whole > 0 ? `${((part / whole) * 100).toFixed(1)}%` : "n/a";
const cell = "px-3 py-2 text-right tabular-nums first:text-left";
const field =
	"h-8 w-20 rounded-lg bg-transparent px-2 text-right tabular-nums ring-1 ring-foreground/12 focus:outline-none focus:ring-2 focus:ring-primary";

function Table({
	title,
	note,
	head,
	children,
}: {
	title: string;
	note?: string;
	head: string[];
	children: React.ReactNode;
}) {
	return (
		<section className="space-y-3">
			<div>
				<h2 className="text-base font-semibold">{title}</h2>
				{note ? (
					<p className="mt-1 text-sm text-muted-foreground">{note}</p>
				) : null}
			</div>
			<div className="surface-inset overflow-x-auto rounded-2xl">
				<table className="w-full text-sm">
					<thead className="text-xs text-muted-foreground">
						<tr>
							{head.map((label) => (
								<th key={label} className={`${cell} font-medium`}>
									{label}
								</th>
							))}
						</tr>
					</thead>
					<tbody className="divide-y divide-foreground/6">{children}</tbody>
				</table>
			</div>
		</section>
	);
}

/** Limits, cost and unusual use of web research. The server checks who is
 *  asking; this page shows nothing to anyone else. */
export function ResearchAdmin() {
	const data = useQuery(api.webResearchAdmin.overview, {});
	const save = useMutation(api.webResearchAdmin.saveConfig);
	const [draft, setDraft] = useState<WebConfig | null>(null);
	const [saving, setSaving] = useState(false);

	if (data === undefined)
		return <p className="p-8 text-sm text-muted-foreground">Loading</p>;
	if (data === null)
		return (
			<p className="p-8 text-sm text-muted-foreground">
				This page is for admins.
			</p>
		);

	const config = draft ?? data.config;
	const change = (edit: (next: WebConfig) => void) => {
		const next = structuredClone(config);
		edit(next);
		setDraft(next);
	};
	const number = (value: string) => Math.max(0, Math.floor(Number(value) || 0));
	const submit = async () => {
		setSaving(true);
		try {
			await save(config);
			setDraft(null);
			toast.success("Saved. The new limits apply now.");
		} catch {
			toast.error("Couldn't save. Try again.");
		} finally {
			setSaving(false);
		}
	};
	const cost = data.plans.reduce((sum, plan) => sum + plan.costMicros, 0);
	const revenue = data.plans.reduce((sum, plan) => sum + plan.revenueMicros, 0);

	return (
		<div className="mx-auto w-full max-w-5xl space-y-10 p-4 pb-24 sm:p-8">
			<div>
				<h1 className="text-xl font-semibold tracking-tight">Web research</h1>
				<p className="mt-1.5 text-sm text-muted-foreground">
					This month: {usd(cost)} paid to Exa, {percent(cost, revenue)} of the{" "}
					{usd(revenue)} a month that the people using it pay.
					{data.truncated ? " Only the 4,000 biggest users are counted." : ""}
				</p>
			</div>

			<Table
				title="Monthly limits"
				note="Per person. 0 leaves a capability out of the plan. Quick and web searches also share the plan's web search total."
				head={["", ...PLAN_TIERS.map(planLabel), "On"]}
			>
				{WEB_CAPABILITIES.map((capability) => (
					<tr key={capability}>
						<td className={cell}>{WEB_CAPABILITY_INFO[capability].label}</td>
						{PLAN_TIERS.map((tier) => (
							<td key={tier} className={cell}>
								<input
									inputMode="numeric"
									aria-label={`${WEB_CAPABILITY_INFO[capability].label}, ${planLabel(tier)}`}
									value={config.limits[tier][capability]}
									onChange={(event) =>
										change((next) => {
											next.limits[tier][capability] = number(
												event.target.value,
											);
										})
									}
									className={field}
								/>
							</td>
						))}
						<td className={cell}>
							<input
								type="checkbox"
								aria-label={`${WEB_CAPABILITY_INFO[capability].label} on`}
								checked={!config.disabled.includes(capability)}
								onChange={(event) =>
									change((next) => {
										next.disabled = event.target.checked
											? next.disabled.filter((id) => id !== capability)
											: [...next.disabled, capability];
									})
								}
								className="size-4 accent-primary"
							/>
						</td>
					</tr>
				))}
				<tr className="text-muted-foreground">
					<td className={cell}>Most one person can cost</td>
					{data.plans.map((plan) => {
						const most = worstCaseCostMicros(plan.tier, config);
						return (
							<td key={plan.tier} className={cell}>
								{usd(most)}
								{plan.priceMicros ? (
									<span className="block text-xs">
										{percent(most, plan.priceMicros)} of price
									</span>
								) : null}
							</td>
						);
					})}
					<td />
				</tr>
			</Table>

			<div className="flex flex-wrap items-end gap-6 text-sm">
				{(
					[
						["perMinute", "Requests a minute"],
						["maxActiveRuns", "Reports at once"],
						["cacheMinutes", "Reuse results for (minutes)"],
					] as const
				).map(([key, label]) => (
					<label key={key} className="space-y-1.5">
						<span className="block text-xs text-muted-foreground">{label}</span>
						<input
							inputMode="numeric"
							value={config.policy[key]}
							onChange={(event) =>
								change((next) => {
									next.policy[key] = number(event.target.value);
								})
							}
							className={field}
						/>
					</label>
				))}
				<div className="ml-auto flex gap-2">
					{draft ? (
						<button
							type="button"
							onClick={() => setDraft(null)}
							className="h-9 rounded-full px-4 text-muted-foreground hover:text-foreground"
						>
							Undo
						</button>
					) : null}
					<button
						type="button"
						disabled={!draft || saving}
						onClick={() => void submit()}
						className="h-9 rounded-full bg-primary px-5 font-medium text-primary-foreground disabled:opacity-40"
					>
						Save limits
					</button>
				</div>
			</div>

			<Table
				title="By plan"
				note="People who used web research this month."
				head={["", "People", "Cost", "They pay", "Share"]}
			>
				{data.plans.map((plan) => (
					<tr key={plan.tier}>
						<td className={cell}>{planLabel(plan.tier)}</td>
						<td className={cell}>{plan.people.toLocaleString()}</td>
						<td className={cell}>{usd(plan.costMicros)}</td>
						<td className={cell}>{usd(plan.revenueMicros)}</td>
						<td className={cell}>
							{percent(plan.costMicros, plan.revenueMicros)}
						</td>
					</tr>
				))}
			</Table>

			<Table
				title="By capability"
				head={["", "Requests", "Reused", "Failed", "Units", "Cost"]}
			>
				{data.capabilities.map((item) => (
					<tr key={item.id}>
						<td className={cell}>{WEB_CAPABILITY_INFO[item.id].label}</td>
						<td className={cell}>{item.requests.toLocaleString()}</td>
						<td className={cell}>{item.cached.toLocaleString()}</td>
						<td className={cell}>{item.failed.toLocaleString()}</td>
						<td className={cell}>{item.units.toLocaleString()}</td>
						<td className={cell}>{usd(item.costMicros)}</td>
					</tr>
				))}
			</Table>

			<Table title="By day" head={["Day", "Cost"]}>
				{data.days.map((day) => (
					<tr key={day.dayMs}>
						<td className={cell}>
							{new Date(day.dayMs).toLocaleDateString([], {
								month: "short",
								day: "numeric",
								timeZone: "UTC",
							})}
						</td>
						<td className={cell}>{usd(day.costMicros)}</td>
					</tr>
				))}
			</Table>

			<Table
				title="Highest cost"
				note="Marked when someone costs five times their plan's average, or a quarter of what they pay."
				head={["Person", "Plan", "Requests", "Reports", "Cost", ""]}
			>
				{data.spenders.map((person) => (
					<tr key={person.userId}>
						<td className={`${cell} max-w-64 truncate`}>{person.email}</td>
						<td className={cell}>{planLabel(person.tier)}</td>
						<td className={cell}>{person.requests.toLocaleString()}</td>
						<td className={cell}>{person.used.agent ?? 0}</td>
						<td className={cell}>{usd(person.costMicros)}</td>
						<td className={`${cell} text-destructive`}>
							{person.unusual ? "Unusual" : ""}
						</td>
					</tr>
				))}
			</Table>
		</div>
	);
}
