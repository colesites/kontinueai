"use client";

// Settings → Personalization: shared with Kode on the desktop and the phone
// (Convex userSettings.personalization), sent with every chat.
import { api } from "@repo/convex/convex/_generated/api";
import { Button } from "@repo/ui/components/ui/button";
import { Input } from "@repo/ui/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@repo/ui/components/ui/select";
import { Textarea } from "@repo/ui/components/ui/textarea";
import { useMutation, useQuery } from "convex/react";
import { useEffect, useState } from "react";

type Style = "default" | "concise" | "explanatory" | "learning" | "formal";

const STYLES: { value: Style; label: string; hint: string }[] = [
	{ value: "default", label: "Default", hint: "Kontinue's usual answers" },
	{ value: "concise", label: "Concise", hint: "Short and direct" },
	{ value: "explanatory", label: "Explanatory", hint: "Explains the why" },
	{ value: "learning", label: "Learning", hint: "Teaches as it goes" },
	{ value: "formal", label: "Formal", hint: "Clear and professional" },
];

type Draft = {
	name: string;
	about: string;
	instructions: string;
	style: Style;
};
const EMPTY: Draft = {
	name: "",
	about: "",
	instructions: "",
	style: "default",
};

export function SettingsPersonalizationPanel() {
	const saved = useQuery(api.users.getPersonalization, {});
	const save = useMutation(api.users.setPersonalization);
	const [draft, setDraft] = useState<Draft>(EMPTY);
	const [loadedAt, setLoadedAt] = useState<number | null>(null);
	const [status, setStatus] = useState<"idle" | "saving" | "saved" | "error">(
		"idle",
	);

	// Load the saved values once (and again if another device saves).
	useEffect(() => {
		if (saved === undefined) return;
		const at = saved?.updatedAt ?? 0;
		if (loadedAt !== null && at <= loadedAt) return;
		setDraft(
			saved
				? {
						name: saved.name,
						about: saved.about,
						instructions: saved.instructions,
						style: saved.style,
					}
				: EMPTY,
		);
		setLoadedAt(at);
	}, [saved, loadedAt]);

	const dirty =
		saved !== undefined &&
		JSON.stringify(draft) !==
			JSON.stringify(
				saved
					? {
							name: saved.name,
							about: saved.about,
							instructions: saved.instructions,
							style: saved.style,
						}
					: EMPTY,
			);

	const onSave = async () => {
		setStatus("saving");
		try {
			const result = await save({ personalization: draft });
			setLoadedAt(result.updatedAt);
			setStatus("saved");
		} catch {
			setStatus("error");
		}
	};

	const field = (key: keyof Draft) => (value: string) => {
		setDraft((current) => ({ ...current, [key]: value }));
		setStatus("idle");
	};

	return (
		<div className="space-y-6">
			<div>
				<h2 className="text-xl font-semibold tracking-tight">
					Personalization
				</h2>
				<p className="mt-2 text-sm text-muted-foreground">
					What Kontinue should know about you and how it should respond. Used in
					every chat here, in Kode on your computer and on your phone.
				</p>
			</div>

			<div className="surface-inset space-y-5 rounded-2xl p-4 sm:p-5">
				<div className="block space-y-2">
					<label htmlFor="personal-name" className="block text-sm font-medium">
						What should Kontinue call you?
					</label>
					<Input
						id="personal-name"
						value={draft.name}
						maxLength={80}
						onChange={(e) => field("name")(e.target.value)}
						placeholder="Your name"
					/>
				</div>
				<div className="block space-y-2">
					<label htmlFor="personal-about" className="block text-sm font-medium">
						What should Kontinue know about you?
					</label>
					<Textarea
						id="personal-about"
						value={draft.about}
						maxLength={2000}
						rows={4}
						onChange={(e) => field("about")(e.target.value)}
						placeholder="Your work, interests, what you're learning. For example: Product designer moving into frontend development."
					/>
				</div>
				<div className="block space-y-2">
					<label
						htmlFor="personal-instructions"
						className="block text-sm font-medium"
					>
						How should Kontinue respond?
					</label>
					<Textarea
						id="personal-instructions"
						value={draft.instructions}
						maxLength={2000}
						rows={4}
						onChange={(e) => field("instructions")(e.target.value)}
						placeholder="For example: Keep answers short. Use British spelling. Ask before making big assumptions."
					/>
				</div>
				<div className="space-y-2">
					<span className="text-sm font-medium">Response style</span>
					<Select
						value={draft.style}
						onValueChange={(value) => field("style")(value)}
					>
						<SelectTrigger className="w-full sm:w-64">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{STYLES.map((style) => (
								<SelectItem key={style.value} value={style.value}>
									{style.label} · {style.hint}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</div>
				<div className="flex items-center gap-3">
					<Button
						onClick={() => void onSave()}
						disabled={!dirty || status === "saving"}
					>
						{status === "saving" ? "Saving…" : "Save"}
					</Button>
					{status === "saved" && !dirty ? (
						<span className="text-xs text-muted-foreground">
							Saved. Every device uses it from the next message.
						</span>
					) : null}
					{status === "error" ? (
						<span className="text-xs text-destructive">
							Couldn't save. Check your connection and try again.
						</span>
					) : null}
				</div>
			</div>
		</div>
	);
}
