import { useAuth, useSignIn } from "@clerk/clerk-react";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { ArrowLeft, Loader2 } from "lucide-react";
import { type FormEvent, type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import {
	claimAuthTicket,
	clearPendingBrowserSignIn,
	hasPendingBrowserSignIn,
	parseAuthCallback,
	releaseAuthTicket,
	startBrowserSignIn,
} from "@/lib/desktop-auth";
import { cn } from "@/lib/utils";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { AlphaBadge } from "@/components/ui/alpha-badge";
import { fieldClassName } from "@/components/ui/dialog";

type AuthMode = "sign-in" | "sign-up";
type AuthStep = "welcome" | "browser";
type BusyAction = "browser" | "ticket" | null;

function clerkError(error: unknown) {
	if (typeof error === "object" && error && "errors" in error) {
		const errors = (
			error as { errors?: Array<{ longMessage?: string; message?: string }> }
		).errors;
		return (
			errors?.[0]?.longMessage ??
			errors?.[0]?.message ??
			"Something went wrong. Please try again."
		);
	}
	return "Something went wrong. Please try again.";
}

function errorMessage(caught: unknown) {
	return caught instanceof Error ? caught.message : clerkError(caught);
}

export function AuthScreen() {
	const { isLoaded: signInLoaded, setActive, signIn } = useSignIn();
	const { isSignedIn } = useAuth();
	const [step, setStep] = useState<AuthStep>(() =>
		hasPendingBrowserSignIn() ? "browser" : "welcome",
	);
	const [lastMode, setLastMode] = useState<AuthMode>("sign-in");
	const [pastedTicket, setPastedTicket] = useState("");
	const [showPaste, setShowPaste] = useState(false);
	const [busy, setBusy] = useState<BusyAction>(null);
	const [error, setError] = useState<string | null>(null);

	/** Exchanges a one-time sign-in token minted by the web app for a session. */
	const signInWithTicket = useCallback(
		async (ticket: string) => {
			if (!signInLoaded || isSignedIn || !claimAuthTicket(ticket)) return;
			setBusy("ticket");
			setError(null);
			try {
				const attempt = await signIn.create({ strategy: "ticket", ticket });
				if (attempt.status !== "complete" || !attempt.createdSessionId) {
					throw new Error("We couldn't finish signing you in. Please try again.");
				}
				clearPendingBrowserSignIn();
				await setActive({ session: attempt.createdSessionId });
			} catch (caught) {
				releaseAuthTicket(ticket);
				setError(errorMessage(caught));
				setBusy(null);
			}
		},
		[isSignedIn, signIn, signInLoaded, setActive],
	);

	// The browser can return before Clerk is ready to exchange a ticket.
	// Hold those URLs until sign-in can accept them.
	const queuedUrls = useRef<string[]>([]);
	const handleUrlsRef = useRef<(urls: string[]) => void>(() => {});
	handleUrlsRef.current = (urls: string[]) => {
		if (isSignedIn) return;
		if (!signInLoaded || !signIn) {
			queuedUrls.current.push(...urls);
			return;
		}
		for (const url of urls) {
			const result = parseAuthCallback(url);
			if (!result) continue;
			setStep("browser");
			if (result.ok) {
				void signInWithTicket(result.ticket);
			} else {
				setError(result.reason);
			}
			return;
		}
	};

	useEffect(() => {
		if (!signInLoaded || !signIn) return;
		const queued = queuedUrls.current.splice(0);
		if (queued.length > 0) handleUrlsRef.current(queued);
	}, [signInLoaded, signIn]);

	useEffect(() => {
		let disposed = false;
		let unlisten: (() => void) | undefined;

		getCurrent()
			.then((urls) => {
				if (!disposed && urls?.length) handleUrlsRef.current(urls);
			})
			.catch(() => {});

		onOpenUrl((urls) => handleUrlsRef.current(urls))
			.then((fn) => {
				if (disposed) fn();
				else unlisten = fn;
			})
			.catch(() => {});

		// Loopback callbacks emitted by start_desktop_auth_server.
		let unlistenOauth: (() => void) | undefined;
		import("@tauri-apps/api/event")
			.then(({ listen }) =>
				listen<string>("oauth://callback", (event) => {
					if (!disposed && event.payload) {
						handleUrlsRef.current([event.payload]);
					}
				}),
			)
			.then((fn) => {
				if (disposed) fn();
				else unlistenOauth = fn;
			})
			.catch(() => {});

		return () => {
			disposed = true;
			unlisten?.();
			unlistenOauth?.();
		};
	}, []);

	const handleOpenBrowser = async (mode: AuthMode) => {
		if (busy === "ticket") return;
		setError(null);
		setBusy("browser");
		setLastMode(mode);
		try {
			await startBrowserSignIn(mode);
			setStep("browser");
		} catch (caught) {
			setError(errorMessage(caught));
		} finally {
			setBusy(null);
		}
	};

	const cancelBrowser = () => {
		clearPendingBrowserSignIn();
		setStep("welcome");
		setShowPaste(false);
		setPastedTicket("");
		setError(null);
		setBusy(null);
	};

	const submitPastedTicket = (event: FormEvent<HTMLFormElement>) => {
		event.preventDefault();
		const ticket = pastedTicket.trim();
		if (!ticket || busy) return;
		void signInWithTicket(ticket);
	};

	const finishing = busy === "ticket";
	const pasteCode = showPaste ? (
		<form className="mt-6 flex gap-2" onSubmit={submitPastedTicket}>
			<input
				value={pastedTicket}
				onChange={(event) => setPastedTicket(event.target.value)}
				aria-label="Sign-in code"
				placeholder="Sign-in code"
				className={fieldClassName("h-9 min-w-0 flex-1 font-mono text-label")}
				// biome-ignore lint/a11y/noAutofocus: opened by a click to paste here
				autoFocus
				required
			/>
			<button type="submit" disabled={busy !== null} className="btn-quiet h-9 rounded-lg px-3 text-body font-medium disabled:opacity-50">
				Sign in
			</button>
		</form>
	) : (
		<button type="button" className="mt-6 text-label text-muted-foreground hover:text-foreground" onClick={() => setShowPaste(true)}>
			{step === "browser" ? "Didn't come back? Paste a code" : "I have a sign-in code"}
		</button>
	);

	if (step === "browser")
		return (
			<AuthShell error={error}>
				<h1 className="text-[22px] leading-7 font-semibold tracking-tight">{finishing ? "Signing you in" : "Continue in your browser"}</h1>
				{finishing ? (
					<Loader2 className="mt-4 size-4 animate-spin text-muted-foreground" />
				) : (
					<>
						<p className="mt-1.5 text-body text-muted-foreground">Finish signing in there and Kontinue opens by itself.</p>
						<div className="mt-6 flex items-center gap-2">
							<button type="button" disabled={busy === "browser"} onClick={() => void handleOpenBrowser(lastMode)} className="btn-primary h-9 flex-1 rounded-lg text-body font-medium disabled:opacity-50">
								Open the browser again
							</button>
							<button type="button" onClick={cancelBrowser} className="flex h-9 items-center gap-1.5 rounded-lg px-3 text-body text-muted-foreground row-hover hover:text-foreground">
								<ArrowLeft size={14} /> Back
							</button>
						</div>
						{pasteCode}
					</>
				)}
			</AuthShell>
		);

	return (
		<AuthShell error={error}>
			<h1 className="flex items-center gap-2.5 text-[22px] leading-7 font-semibold tracking-tight">
				Kontinue
				<AlphaBadge />
			</h1>
			<p className="mt-1.5 text-body text-muted-foreground">Your agents, your projects and every model in one place.</p>
			<div className="mt-6 space-y-2">
				{(["sign-in", "sign-up"] as const).map((mode) => (
					<button
						key={mode}
						type="button"
						disabled={busy !== null}
						onClick={() => void handleOpenBrowser(mode)}
						className={cn("flex h-9 w-full items-center justify-center gap-2 rounded-lg text-body font-medium disabled:opacity-60", mode === "sign-in" ? "btn-primary" : "btn-quiet")}
					>
						{busy === "browser" && lastMode === mode ? <Loader2 className="animate-spin" size={14} /> : null}
						{mode === "sign-in" ? "Sign in" : "Create an account"}
					</button>
				))}
			</div>
			{pasteCode}
		</AuthShell>
	);
}

function AuthShell({ error, children }: { error: string | null; children: ReactNode }) {
	return (
		<div data-tauri-drag-region className="fixed inset-0 z-50 grid place-items-center bg-background p-6 text-foreground">
			<section className="w-full max-w-[320px]">
				<ModelSelectorLogo provider="kontinue" className="mb-5 size-9" />
				{children}
				{error ? (
					<p role="alert" className="mt-5 text-label text-danger">
						{error}
					</p>
				) : null}
			</section>
		</div>
	);
}
