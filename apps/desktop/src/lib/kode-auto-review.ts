// Settings: review the changes by itself whenever a thread that changed files
// finishes. The result waits in the Review panel, with a count on its tab.

import { useEffect, useRef } from "react";
import { useReviewModel } from "@/components/panel/ReviewTab";
import { getSettings } from "./app-settings";
import { onTurnChanged } from "./kode-checkpoints";
import { startReview } from "./kode-review";

/** Mounted once. */
export function useAutoReview() {
  const { modelId } = useReviewModel();
  const model = useRef(modelId);
  model.current = modelId;
  useEffect(
    () =>
      onTurnChanged((root) => {
        if (getSettings().autoReview && model.current) void startReview({ root, scope: { kind: "uncommitted" }, modelId: model.current });
      }),
    [],
  );
}
