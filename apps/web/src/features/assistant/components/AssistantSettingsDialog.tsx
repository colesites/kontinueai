"use client";

import { api } from "@repo/convex/convex/_generated/api";
import { Button } from "@repo/ui/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@repo/ui/components/ui/dialog";
import { Input } from "@repo/ui/components/ui/input";
import { Textarea } from "@repo/ui/components/ui/textarea";
import { cn } from "@repo/ui/lib/utils";
import { useMutation, useQuery } from "convex/react";
import Link from "next/link";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { DAY_LABELS, providerLabel } from "./assistant-shared";

export type AssistantSettings = {
	enabled: boolean;
	timezone: string;
	briefEnabled: boolean;
	briefTime: string;
	briefDays: number[];
	watchEnabled: boolean;
	watchEveryHours: number;
	sources: string[];
	notes?: string;
	deliverEmail: boolean;
	deliverPush: boolean;
};

function Toggle({
	checked,
	onChange,
	label,
	disabled,
}: {
	checked: boolean;
	onChange: (value: boolean) => void;
	label: string;
	disabled?: boolean;
}) {
	return (
		<button
			type="button"
			role="switch"
			aria-checked={checked}
			aria-label={label}
			disabled={disabled}
			onClick={() => onChange(!checked)}
			className={cn(
				"relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors disabled:opacity-40",
				checked ? "bg-primary" : "bg-foreground/15",
			)}
		>
			<span
				className={cn(
					"inline-block size-4 rounded-full bg-background shadow transition-transform",
					checked ? "translate-x-4.5" : "translate-x-0.5",
				)}
			/>
		</button>
	);
}

function Row({
	label,
	hint,
	children,
}: {
	label: string;
	hint?: string;
	children: React.ReactNode;
}) {
	return (
		<div className="flex items-center justify-between gap-4 py-2.5">
			<div className="min-w-0">
				<p className="text-sm font-medium">{label}</p>
				{hint ? <p className="text-xs text-muted-foreground">{hint}</p> : null}
			</div>
			{children}
		</div>
	);
}

const browserTimeZone = () => {
	try {
		return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
	} catch {
		return "UTC";
	}
};

// Plans set the shortest interval (Plus 4h, Pro 2h, Max 1h).
const WATCH_OPTIONS = [
	{ hours: 1, label: "Every hour" },
	{ hours: 2, label: "Every 2 hours" },
	{ hours: 4, label: "Every 4 hours" },
	{ hours: 8, label: "Twice a day" },
];

export function AssistantSettingsDialog({
	open,
	onOpenChange,
	initial,
	canWatch,
	minWatchHours,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	initial: AssistantSettings;
	canWatch: boolean;
	minWatchHours: number | null;
}) {
	const save = useMutation(api.assistant.save);
	const connectors = useQuery(api.connectors.listConnectors, {});
	const [draft, setDraft] = useState<AssistantSettings>(initial);
	const [saving, setSaving] = useState(false);

	useEffect(() => {
		if (!open) return;
		// First time: turn on, in this browser's timezone.
		setDraft(
			initial.enabled
				? initial
				: { ...initial, enabled: true, timezone: browserTimeZone() },
		);
	}, [open, initial]);

	const connected = (connectors ?? [])
		.filter((c) => c.connected)
		.map((c) => c.provider);
	const set = (patch: Partial<AssistantSettings>) =>
		setDraft((current) => ({ ...current, ...patch }));
	const toggleDay = (day: number) =>
		set({
			briefDays: draft.briefDays.includes(day)
				? draft.briefDays.filter((d) => d !== day)
				: [...draft.briefDays, day].sort(),
		});
	const toggleSource = (provider: string) => {
		const all = draft.sources.length ? draft.sources : connected;
		const next = all.includes(provider)
			? all.filter((p) => p !== provider)
			: [...all, provider];
		set({ sources: next.length === connected.length ? [] : next });
	};
	const sourceOn = (provider: string) =>
		!draft.sources.length || draft.sources.includes(provider);

	const onSave = async () => {
		setSaving(true);
		try {
			await save({ settings: { ...draft, notes: draft.notes ?? "" } });
			toast.success(draft.enabled ? "Assistant is on." : "Assistant is off.");
			onOpenChange(false);
		} catch (error) {
			const data = (error as { data?: { message?: string } } | null)?.data;
			toast.error(data?.message ?? "Couldn't save.");
		} finally {
			setSaving(false);
		}
	};

	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-lg">
				<DialogHeader>
					<DialogTitle>Assistant</DialogTitle>
					<DialogDescription>
						It only reads your apps. Anything that would change something waits
						for you to tap Do it.
					</DialogDescription>
				</DialogHeader>

				<div className="divide-y divide-border/60">
					<Row
						label="Assistant"
						hint="Work in the background without being asked."
					>
						<Toggle
							label="Assistant"
							checked={draft.enabled}
							onChange={(enabled) => set({ enabled })}
						/>
					</Row>

					<div
						className={cn(!draft.enabled && "pointer-events-none opacity-50")}
					>
						<Row label="Morning brief" hint={`Timezone: ${draft.timezone}`}>
							<div className="flex items-center gap-2">
								<Input
									type="time"
									value={draft.briefTime}
									onChange={(e) => set({ briefTime: e.target.value })}
									className="h-8 w-28"
									aria-label="Brief time"
									disabled={!draft.briefEnabled}
								/>
								<Toggle
									label="Morning brief"
									checked={draft.briefEnabled}
									onChange={(briefEnabled) => set({ briefEnabled })}
								/>
							</div>
						</Row>
						<div className="flex flex-wrap gap-1.5 pb-3">
							{DAY_LABELS.map((label, day) => (
								<button
									key={label}
									type="button"
									onClick={() => toggleDay(day)}
									className={cn(
										"rounded-full px-2.5 py-1 text-xs transition-colors",
										draft.briefDays.includes(day)
											? "bg-primary text-primary-foreground"
											: "bg-foreground/8 text-muted-foreground hover:text-foreground",
									)}
								>
									{label}
								</button>
							))}
						</div>

						<Row
							label="Check through the day"
							hint={
								canWatch
									? "Flags what needs you, 7am to 9pm."
									: "Included with Plus and up."
							}
						>
							<div className="flex items-center gap-2">
								<select
									value={draft.watchEveryHours}
									onChange={(e) =>
										set({ watchEveryHours: Number(e.target.value) })
									}
									disabled={!canWatch || !draft.watchEnabled}
									aria-label="How often"
									className="h-8 rounded-md border border-input bg-transparent px-2 text-sm disabled:opacity-50"
								>
									{WATCH_OPTIONS.filter(
										(o) => o.hours >= (minWatchHours ?? 4),
									).map((o) => (
										<option key={o.hours} value={o.hours}>
											{o.label}
										</option>
									))}
								</select>
								<Toggle
									label="Check through the day"
									checked={canWatch && draft.watchEnabled}
									disabled={!canWatch}
									onChange={(watchEnabled) => set({ watchEnabled })}
								/>
							</div>
						</Row>

						<div className="space-y-2 py-3">
							<p className="text-sm font-medium">Apps it reads</p>
							{connected.length ? (
								<div className="flex flex-wrap gap-1.5">
									{connected.map((provider) => (
										<button
											key={provider}
											type="button"
											onClick={() => toggleSource(provider)}
											className={cn(
												"rounded-full px-2.5 py-1 text-xs transition-colors",
												sourceOn(provider)
													? "bg-primary text-primary-foreground"
													: "bg-foreground/8 text-muted-foreground hover:text-foreground",
											)}
										>
											{providerLabel(provider)}
										</button>
									))}
								</div>
							) : (
								<p className="text-xs text-muted-foreground">
									No apps connected yet.
								</p>
							)}
							<Link
								href="/settings/connectors"
								className="text-xs text-primary hover:underline"
							>
								Connect apps
							</Link>
						</div>

						<div className="space-y-2 py-3">
							<label
								htmlFor="assistant-notes"
								className="block text-sm font-medium"
							>
								Anything to watch for?
							</label>
							<Textarea
								id="assistant-notes"
								value={draft.notes ?? ""}
								maxLength={1000}
								rows={2}
								onChange={(e) => set({ notes: e.target.value })}
								placeholder="For example: emails from my manager, failing deploys on the main app."
							/>
						</div>

						<Row label="Push notifications">
							<Toggle
								label="Push notifications"
								checked={draft.deliverPush}
								onChange={(deliverPush) => set({ deliverPush })}
							/>
						</Row>
						<Row label="Email">
							<Toggle
								label="Email"
								checked={draft.deliverEmail}
								onChange={(deliverEmail) => set({ deliverEmail })}
							/>
						</Row>
					</div>
				</div>

				<DialogFooter>
					<Button variant="ghost" onClick={() => onOpenChange(false)}>
						Cancel
					</Button>
					<Button onClick={() => void onSave()} disabled={saving}>
						{saving ? "Saving…" : "Save"}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
