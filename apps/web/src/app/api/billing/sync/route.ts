import { getUserPlanTier } from "../../chat/lib/plan-limits";
import { getAuthContext } from "../../chat/lib/route-input";

// Every app calls this once it is signed in (and again when the plan changes):
// ask Clerk for the plan and save it. The apps can't save one themselves.
export async function POST() {
	const { userId, hasPlan, getToken } = await getAuthContext();
	const token = userId
		? await getToken?.({ template: "convex" }).catch(() => null)
		: null;
	if (!userId || !token) {
		return Response.json(
			{ error: { code: "unauthenticated", message: "Sign in first." } },
			{ status: 401 },
		);
	}
	try {
		return Response.json({ tier: await getUserPlanTier(userId, hasPlan, token) });
	} catch (error) {
		console.error("[billing] sync failed", error);
		return Response.json(
			{ error: { code: "unavailable", message: "Couldn't check your plan." } },
			{ status: 503 },
		);
	}
}
