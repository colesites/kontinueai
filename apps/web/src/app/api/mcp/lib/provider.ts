// An OAuth client for one hosted MCP app, backed by Convex (convex/mcp.ts).
// The MCP SDK does discovery, dynamic client registration, PKCE and refresh;
// this only supplies storage and catches the redirect URL.
import type { OAuthClientProvider } from "@modelcontextprotocol/sdk/client/auth.js";
import type {
	OAuthClientInformationMixed,
	OAuthClientMetadata,
	OAuthTokens,
} from "@modelcontextprotocol/sdk/shared/auth.js";

export function mcpRedirectUrl(origin: string): string {
	return `${origin}/api/mcp/callback`;
}

export function appOrigin(req: Request): string {
	return process.env.NEXT_PUBLIC_APP_URL ?? new URL(req.url).origin;
}

const parse = <T>(json: string | null | undefined): T | undefined => {
	if (!json) return undefined;
	try {
		return JSON.parse(json) as T;
	} catch {
		return undefined;
	}
};

export type ProviderStore = {
	state?: string;
	client?: string | null;
	verifier?: string | null;
	tokens?: string | null;
	onClient?: (client: string) => Promise<void> | void;
	onTokens?: (tokens: string) => Promise<void> | void;
};

export class StoredOAuthProvider implements OAuthClientProvider {
	/** Set when the SDK wants the user to sign in. */
	authorizationUrl: URL | null = null;
	client: OAuthClientInformationMixed | undefined;
	verifier: string | undefined;
	currentTokens: OAuthTokens | undefined;

	constructor(
		private readonly redirect: string,
		private readonly store: ProviderStore,
	) {
		this.client = parse(store.client);
		this.verifier = store.verifier ?? undefined;
		this.currentTokens = parse(store.tokens);
	}

	get redirectUrl() {
		return this.redirect;
	}

	get clientMetadata(): OAuthClientMetadata {
		return {
			client_name: "Kontinue AI",
			client_uri: "https://kontinueai.com",
			redirect_uris: [this.redirect],
			grant_types: ["authorization_code", "refresh_token"],
			response_types: ["code"],
			token_endpoint_auth_method: "none",
		};
	}

	state() {
		return this.store.state ?? "";
	}

	clientInformation() {
		return this.client;
	}

	async saveClientInformation(info: OAuthClientInformationMixed) {
		this.client = info;
		await this.store.onClient?.(JSON.stringify(info));
	}

	tokens() {
		return this.currentTokens;
	}

	async saveTokens(tokens: OAuthTokens) {
		this.currentTokens = tokens;
		await this.store.onTokens?.(JSON.stringify(tokens));
	}

	redirectToAuthorization(url: URL) {
		this.authorizationUrl = url;
	}

	saveCodeVerifier(verifier: string) {
		this.verifier = verifier;
	}

	codeVerifier() {
		if (!this.verifier) throw new Error("No sign-in in progress for this app.");
		return this.verifier;
	}
}

/** fetch for OAuth steps: never hang a request on a slow app. */
export const oauthFetch = async (
	input: string | URL,
	init?: RequestInit,
): Promise<Response> => {
	try {
		return await fetch(input, {
			...init,
			signal: init?.signal ?? AbortSignal.timeout(15_000),
		});
	} catch (error) {
		console.warn(
			"[mcp oauth] request failed",
			String(input),
			String(error).slice(0, 120),
		);
		throw error;
	}
};
