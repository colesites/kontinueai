import { api } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import { upgradeHelps, type WebDenial } from "@repo/core/web-research";
import { useMutation, useQuery } from "convex/react";
import { useRouter } from "next/navigation";
import { useCallback, useRef, useState } from "react";
import { toast } from "sonner";

/** Whether this person can start a deep research report, and how many are left. */
export function useResearchAllowance() {
	const usage = useQuery(api.webResearch.getUsage, {});
	const agent = usage?.capabilities.find((item) => item.id === "agent");
	return {
		/** False where Exa isn't set up or an admin turned reports off. */
		offered: Boolean(usage?.configured && agent && !agent.disabled),
		included: agent?.included ?? false,
		remaining: agent?.remaining ?? 0,
	};
}

/** Deep research in one chat: start, follow, stop. */
export function useDeepResearch(chatId: Id<"chats"> | undefined) {
	const router = useRouter();
	const run = useQuery(
		api.webResearchRuns.forChat,
		chatId ? { chatId } : "skip",
	);
	const cancelRun = useMutation(api.webResearchRuns.cancel);
	const [starting, setStarting] = useState(false);
	const busy = useRef(false);

	const start = useCallback(
		async (question: string) => {
			const query = question.trim();
			if (!chatId || !query || busy.current) return;
			busy.current = true;
			setStarting(true);
			try {
				const response = await fetch("/api/research/runs", {
					method: "POST",
					headers: { "Content-Type": "application/json" },
					body: JSON.stringify({
						chatId,
						query,
						operationId: crypto.randomUUID(),
					}),
				});
				if (response.ok) return;
				const { error } = (await response.json().catch(() => ({}))) as {
					error?: { code?: WebDenial; message?: string };
				};
				toast.error(error?.message ?? "Research couldn't start. Try again.", {
					...(error?.code && upgradeHelps(error.code)
						? {
								action: {
									label: "See plans",
									onClick: () => router.push("/pricing"),
								},
							}
						: {}),
				});
			} catch {
				toast.error("Research couldn't start. Check your connection.");
			} finally {
				busy.current = false;
				setStarting(false);
			}
		},
		[chatId, router],
	);

	const stop = useCallback(async () => {
		if (!run) return;
		try {
			await cancelRun({ runId: run._id });
		} catch {
			toast.error("Couldn't stop the research. Try again.");
		}
	}, [cancelRun, run]);

	return { run: run ?? null, starting, start, stop };
}
