// Keeps Kode's personalization and memory in step with the server, so the
// web app, the phone and this Mac share them (Convex `userSettings.
// personalization` and `memories`). Mounted once in the app layout.
//
// Personalization is also kept in local settings, so a turn's prompt never
// waits on the network: the newer of the two wins (`personalUpdatedAt`).
import { useEffect, useRef } from "react";
import { useConvexAuth, useQuery } from "convex/react";
import { api } from "@/lib/convex-api";
import { getSettings, updateSettings, type AppSettings } from "@/lib/app-settings";
import { fromServer, migrateLocalMemories, setMemoryCache } from "@/lib/kode-memory";

type PersonalFields = Pick<AppSettings, "personalName" | "personalAbout" | "personalInstructions" | "responseStyle">;

let pushTimer: number | undefined;

/** Change personalization here and on the server (debounced while typing). */
export function savePersonalization(patch: Partial<PersonalFields>) {
  updateSettings({ ...patch, personalUpdatedAt: Date.now() });
  window.clearTimeout(pushTimer);
  pushTimer = window.setTimeout(() => void pushPersonalization(), 800);
}

async function pushPersonalization() {
  const { convex } = await import("@/lib/convex");
  if (!convex) return;
  const s = getSettings();
  try {
    const saved = await convex.mutation(api.users.setPersonalization, {
      personalization: {
        name: s.personalName,
        about: s.personalAbout,
        instructions: s.personalInstructions,
        style: s.responseStyle,
      },
    });
    // Only if nothing changed while it was saving.
    if (getSettings().personalUpdatedAt <= saved.updatedAt + 1000) updateSettings({ personalUpdatedAt: saved.updatedAt });
  } catch {
    // Offline or signed out: tried again on the next change or launch.
  }
}

const hasLocalPersonalization = (s: AppSettings) =>
  Boolean(s.personalName.trim() || s.personalAbout.trim() || s.personalInstructions.trim() || s.responseStyle !== "default");

export function KodePersonalSync() {
  const { isAuthenticated } = useConvexAuth();
  const personalization = useQuery(api.users.getPersonalization, isAuthenticated ? {} : "skip");
  const memories = useQuery(api.memories.listKodeMemories, isAuthenticated ? { limit: 200 } : "skip");
  const migrated = useRef(false);

  useEffect(() => {
    if (personalization === undefined) return;
    const local = getSettings();
    if (personalization === null) {
      // Nothing on the server yet: what this Mac has becomes the shared copy.
      if (hasLocalPersonalization(local)) void pushPersonalization();
      return;
    }
    if (personalization.updatedAt > local.personalUpdatedAt) {
      updateSettings({
        personalName: personalization.name,
        personalAbout: personalization.about,
        personalInstructions: personalization.instructions,
        responseStyle: personalization.style,
        personalUpdatedAt: personalization.updatedAt,
      });
    } else if (local.personalUpdatedAt > personalization.updatedAt + 1000) {
      // Changed here while offline.
      void pushPersonalization();
    }
  }, [personalization]);

  useEffect(() => {
    if (memories === undefined || memories === null) return;
    setMemoryCache(fromServer(memories));
    if (!migrated.current) {
      migrated.current = true;
      void migrateLocalMemories();
    }
  }, [memories]);

  return null;
}
