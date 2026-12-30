import { useCallback, useEffect, useRef, useState } from "react";
import { ActivityIndicator, Pressable, View } from "react-native";
import { useAuth } from "@clerk/expo";
import { type Href, useRouter } from "expo-router";
import { useMutation, useQuery } from "convex/react";
import {
  ChevronDown,
  ChevronUp,
  Globe,
  Telescope,
} from "lucide-react-native";
import { api } from "@repo/convex/convex/_generated/api";
import type { Id } from "@repo/convex/convex/_generated/dataModel";
import type { MessageResearch } from "@repo/core/chat-search-results";
import {
  RESEARCH_KIND_LABEL,
  sourceHost,
  upgradeHelps,
  type WebDenial,
} from "@repo/core/web-research";

import { openLink } from "@/components/chat/markdown";
import { Icon } from "@/components/ui/icon";
import { Text } from "@/components/ui/text";
import { toast } from "@/components/ui/toast";
import { API_BASE_URL } from "@/lib/chat-api";

const SHOWN = 6;

/** Whether this person can start a deep research report, and how many are left. */
export function useResearchAllowance() {
  const router = useRouter();
  const usage = useQuery(api.webResearch.getUsage, {});
  const agent = usage?.capabilities.find((item) => item.id === "agent");
  const included = agent?.included ?? false;
  const remaining = agent?.remaining ?? 0;
  return {
    /** False where Exa isn't set up or an admin turned reports off. */
    offered: Boolean(usage?.configured && agent && !agent.disabled),
    note: included ? `${remaining} left` : "Upgrade",
    /** True when a report can start; otherwise says why not. */
    check: () => {
      if (remaining > 0) return true;
      toast.error(
        included
          ? "You've used this month's deep research reports."
          : "Deep research isn't in your plan.",
        {
          action: {
            label: "See plans",
            onPress: () => router.push("/pricing" as Href),
          },
        },
      );
      return false;
    },
  };
}

/** Deep research in one chat: start, follow, stop (web useDeepResearch). */
export function useDeepResearch(chatId: Id<"chats"> | undefined) {
  const router = useRouter();
  const { getToken } = useAuth();
  const run = useQuery(
    api.webResearchRuns.forChat,
    chatId ? { chatId } : "skip",
  );
  const cancelRun = useMutation(api.webResearchRuns.cancel);
  const [starting, setStarting] = useState(false);
  const busy = useRef(false);

  /** False when it didn't start, so the question can go back in the composer. */
  const start = useCallback(
    async (question: string): Promise<boolean> => {
      const query = question.trim();
      if (!chatId || !query || busy.current) return false;
      busy.current = true;
      setStarting(true);
      try {
        const token = await getToken();
        const response = await fetch(`${API_BASE_URL}/api/research/runs`, {
          method: "POST",
          headers: {
            Authorization: `Bearer ${token}`,
            "Content-Type": "application/json",
          },
          body: JSON.stringify({
            chatId,
            query,
            operationId: `${chatId}-${Date.now()}-${Math.random().toString(36).slice(2)}`,
          }),
        });
        if (response.ok) return true;
        const { error } = (await response.json().catch(() => ({}))) as {
          error?: { code?: WebDenial; message?: string };
        };
        toast.error(error?.message ?? "Research couldn't start. Try again.", {
          ...(error?.code && upgradeHelps(error.code)
            ? {
                action: {
                  label: "See plans",
                  onPress: () => router.push("/pricing" as Href),
                },
              }
            : {}),
        });
        return false;
      } catch {
        toast.error("Research couldn't start. Check your connection.");
        return false;
      } finally {
        busy.current = false;
        setStarting(false);
      }
    },
    [chatId, getToken, router],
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

function elapsed(since: number): string {
  const seconds = Math.max(0, Math.floor((Date.now() - since) / 1000));
  const minutes = Math.floor(seconds / 60);
  return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`;
}

/** A deep research report on its way, or one that didn't make it. */
export function ResearchRunCard({
  research,
}: {
  research: ReturnType<typeof useDeepResearch>;
}) {
  const { run, starting, start, stop } = research;
  const active = run?.status === "queued" || run?.status === "running";
  const [, tick] = useState(0);
  useEffect(() => {
    if (!active) return;
    const timer = setInterval(() => tick((count) => count + 1), 1000);
    return () => clearInterval(timer);
  }, [active]);

  if (!run) return null;
  return (
    <View
      accessibilityLiveRegion="polite"
      className="my-3 flex-row items-center gap-3 rounded-[22px] border border-foreground/8 bg-card/60 px-4 py-3"
    >
      <Icon
        as={Telescope}
        size={16}
        className={active ? "text-primary" : "text-muted-foreground"}
      />
      <View className="min-w-0 flex-1">
        <Text className="text-[14px] font-medium text-foreground">
          {active
            ? "Researching"
            : run.status === "cancelled"
              ? "Research stopped"
              : "Research didn't finish"}
        </Text>
        <Text className="text-[12px] leading-4 text-muted-foreground">
          {active
            ? `${elapsed(run.createdAt)}${run.searches ? `, ${run.searches} searches` : ""}. You can close the app.`
            : run.status === "cancelled"
              ? "The report still counts towards this month."
              : "It wasn't counted towards this month."}
        </Text>
      </View>
      <Pressable
        accessibilityRole="button"
        disabled={starting}
        onPress={() => void (active ? stop() : start(run.query))}
        hitSlop={8}
        className="rounded-full border border-foreground/12 px-3 py-1.5 active:bg-foreground/6 disabled:opacity-50"
      >
        <Text className="text-[12px] font-medium text-foreground">
          {active ? "Stop" : "Try again"}
        </Text>
      </Pressable>
    </View>
  );
}

/** Above the answer, while the web is being searched. */
export function ResearchActivity({ research }: { research: MessageResearch }) {
  if (!research.activity) return null;
  return (
    <View
      accessibilityLiveRegion="polite"
      className="mb-2 flex-row items-center gap-2"
    >
      <ActivityIndicator size="small" />
      <Text
        numberOfLines={1}
        className="min-w-0 shrink text-[12px] text-muted-foreground"
      >
        {research.activity}
      </Text>
    </View>
  );
}

/** Below the answer: how it was researched, and every source. */
export function ResearchSources({ research }: { research: MessageResearch }) {
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState(false);
  const { kind, sources, error } = research;
  if (!sources.length) {
    return error ? (
      <Text className="mt-2 text-[12px] text-muted-foreground">{error}</Text>
    ) : null;
  }
  return (
    <View className="mt-3 border-t border-foreground/8 pt-2">
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded: open }}
        onPress={() => setOpen(!open)}
        hitSlop={6}
        className="flex-row items-center gap-2 py-1 active:opacity-70"
      >
        <Icon
          as={kind === "search" ? Globe : Telescope}
          size={14}
          className="text-muted-foreground"
        />
        <Text className="text-[12px] font-medium text-muted-foreground">
          {RESEARCH_KIND_LABEL[kind]}
        </Text>
        <Text className="text-[12px] text-muted-foreground">
          {sources.length} {sources.length === 1 ? "source" : "sources"}
        </Text>
        <Icon
          as={open ? ChevronUp : ChevronDown}
          size={14}
          className="text-muted-foreground"
        />
      </Pressable>
      {open
        ? (all ? sources : sources.slice(0, SHOWN)).map((source, index) => (
            <Pressable
              key={source.url}
              accessibilityRole="link"
              onPress={() => openLink(source.url)}
              className="flex-row gap-2.5 rounded-lg py-2 active:bg-foreground/6"
            >
              <Text className="w-5 text-right text-[12px] text-muted-foreground">
                {index + 1}
              </Text>
              <View className="min-w-0 flex-1">
                <Text
                  numberOfLines={1}
                  className="text-[13px] font-medium text-foreground"
                >
                  {source.title}
                </Text>
                <Text
                  numberOfLines={1}
                  className="text-[12px] text-muted-foreground"
                >
                  {sourceHost(source.url)}
                </Text>
                {source.snippet ? (
                  <Text
                    numberOfLines={2}
                    className="mt-0.5 text-[12px] leading-4 text-muted-foreground"
                  >
                    {source.snippet}
                  </Text>
                ) : null}
              </View>
            </Pressable>
          ))
        : null}
      {open && sources.length > SHOWN && !all ? (
        <Pressable onPress={() => setAll(true)} hitSlop={6} className="py-1.5 pl-7">
          <Text className="text-[12px] text-muted-foreground">
            Show all {sources.length}
          </Text>
        </Pressable>
      ) : null}
    </View>
  );
}
