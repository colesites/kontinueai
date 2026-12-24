import { getAuthContext } from "../../../chat/lib/route-input";
import { gatewayKey, jsonError } from "../../../kode/lib/gateway-stream";

// Live dictation for the desktop chat box. The app streams the microphone
// straight to the AI Gateway, so words appear while you talk; this route only
// hands it a pass that opens one transcription and expires within a minute.
// The gateway key itself never leaves the server.

const GATEWAY = "ai-gateway.vercel.sh";
const MODEL = process.env.DICTATION_LIVE_MODEL ?? "google/gemini-transcribe-live-1";
const SAMPLE_RATE = 16_000;
/** Time to open the connection. A dictation that has started can run longer. */
const PASS_SECONDS = 60;

export async function POST() {
	const { userId } = await getAuthContext();
	if (!userId) return jsonError(401, "unauthorized", "Sign in to use dictation.");
	const key = gatewayKey();
	if (!key) return jsonError(500, "misconfigured", "Dictation is not configured on the server.");

	const upstream = await fetch(`https://${GATEWAY}/v1/realtime/client-secrets`, {
		method: "POST",
		headers: {
			Authorization: `Bearer ${key}`,
			"Content-Type": "application/json",
			"ai-gateway-protocol-version": "0.0.1",
			"ai-gateway-auth-method": "api-key",
		},
		body: JSON.stringify({ model: MODEL, routeKind: "transcription", expiresIn: PASS_SECONDS }),
	}).catch(() => null);
	const pass = (await upstream?.json().catch(() => null)) as { token?: string } | null;
	if (!upstream?.ok || !pass?.token) {
		console.error("[desktop/transcribe/live] gateway error", upstream?.status);
		return jsonError(502, "transcription_failed", "Live dictation isn't available right now.");
	}

	return Response.json(
		{
			url: `wss://${GATEWAY}/v4/ai/transcription-model?ai-model-id=${encodeURIComponent(MODEL)}`,
			protocols: ["ai-gateway-transcription.v1", `ai-gateway-auth.${pass.token}`],
			sampleRate: SAMPLE_RATE,
			start: {
				type: "transcription-stream.start",
				inputAudioFormat: { type: "audio/pcm", rate: SAMPLE_RATE },
			},
		},
		{ headers: { "Cache-Control": "no-store" } },
	);
}
