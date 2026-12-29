// Reviews that start by themselves (Settings → Source control): when a thread
// that changed files finishes, or on each commit. The result waits in the
// Review panel, with a count on its tab. After an agent fixed findings, the
// same moment checks those fixes.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef } from "react";
import { useFixFindings } from "@/components/panel/FindingCard";
import { useReviewModel } from "@/components/panel/ReviewTab";
import { getSettings } from "./app-settings";
import { onTurnChanged } from "./kode-checkpoints";
import { getReview, recheckFixes, type ReviewScope, startReview } from "./kode-review";
import { onProjectChanged } from "./project-watch";

/** Mounted once. */
export function useAutoReview() {
  const { modelId } = useReviewModel();
  const fix = useFixFindings();
  const latest = useRef({ modelId, fix });
  latest.current = { modelId, fix };
  useEffect(() => {
    const review = async (root: string, scope: ReviewScope) => {
      if (!latest.current.modelId) return;
      const done = await startReview({ root, scope, modelId: latest.current.modelId });
      if (!getSettings().autoFixCritical || done?.state !== "done") return;
      // The agent still asks before it edits when that is how its thread is set.
      latest.current.fix(root, (getReview(root)?.findings ?? []).filter((finding) => finding.state === "open" && finding.severity === "critical"));
    };
    const offTurn = onTurnChanged((root) => {
      // Checking a fix comes instead of a new review, or fixing would never end.
      if (getReview(root)?.findings.some((finding) => finding.state === "sent")) void recheckFixes(root);
      else if (getSettings().autoReview) void review(root, { kind: "uncommitted" });
    });
    const heads = new Map<string, string>();
    const offCommit = onProjectChanged((change) => {
      if (!change.commit || !getSettings().autoReviewCommits) return;
      // The message is written before the commit exists, and hooks run in between.
      window.setTimeout(async () => {
        const sha = await invoke<string | null>("review_head", { root: change.root }).catch(() => null);
        if (!sha || heads.get(change.root) === sha) return;
        heads.set(change.root, sha);
        void review(change.root, { kind: "commit", sha });
      }, 2500);
    });
    return () => {
      offTurn();
      offCommit();
    };
  }, []);
}
