import { useEffect } from "react";
import { useAuth, useUser } from "@clerk/expo";
import { useMutation } from "convex/react";
import { api } from "@repo/convex/convex/_generated/api";

import { usePlanTier } from "@/hooks/use-plan-tier";
import { API_BASE_URL } from "@/lib/chat-api";
import {
  clearPendingReferralCode,
  readPendingReferralCode,
} from "@/lib/referral";
import { getDisplayName } from "@/lib/user-display";

/**
 * Ensures the signed-in Clerk user has a Convex `users` record (mirrors
 * apps/web/src/components/UserSync.tsx). Without this, every owner-scoped
 * query returns empty for first-time mobile users.
 */
export function UserSync() {
  const { user, isLoaded } = useUser();
  const { isLoaded: isAuthLoaded, getToken } = useAuth();
  const getOrCreateUser = useMutation(api.users.getOrCreateUser);
  const planTier = usePlanTier();

  useEffect(() => {
    if (!isLoaded || !isAuthLoaded || !user) return;

    void (async () => {
      // Web reads the `kontinue_ref` cookie here; mobile keeps the code from
      // an invite link or the sign-up form. The server only attributes on the
      // very first sync, so it's cleared after one successful send.
      const referralCode = await readPendingReferralCode();
      try {
        await getOrCreateUser({
          email: user.primaryEmailAddress?.emailAddress ?? "",
          name: getDisplayName(user, "") || undefined,
          imageUrl: user.imageUrl ?? undefined,
          ...(referralCode ? { referralCode } : {}),
        });
        if (referralCode) await clearPendingReferralCode();
        // The server asks Clerk for the plan and saves it; an app can't.
        const token = await getToken();
        if (token) {
          await fetch(`${API_BASE_URL}/api/billing/sync`, {
            method: "POST",
            headers: { Authorization: `Bearer ${token}` },
          });
        }
      } catch (error) {
        console.warn("[user-sync] failed to sync user", error);
      }
    })();
  }, [getOrCreateUser, getToken, isAuthLoaded, isLoaded, planTier, user]);

  return null;
}
