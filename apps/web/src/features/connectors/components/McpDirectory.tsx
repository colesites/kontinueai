"use client";

// More apps: hosted MCP servers (Linear, Stripe, …) that sign in with OAuth and
// need no setup on our side, plus any MCP server by URL.
import { api } from "@repo/convex/convex/_generated/api";
import { Input } from "@repo/ui/components/ui/input";
import { cn } from "@repo/ui/lib/utils";
import { useMutation, useQuery } from "convex/react";
import { AlertCircle, Check, Loader2, Search } from "lucide-react";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import {
	findMcpApp,
	MCP_CATEGORIES,
	MCP_DIRECTORY,
	type McpApp,
} from "../lib/mcp-directory";
import { ConnectorLogo } from "./ConnectorLogo";

type Connection = NonNullable<
	ReturnType<typeof useQuery<typeof api.mcp.list>>
>[number];

function Tile({
	name,
	color,
	logo,
}: {
	name: string;
	color: string;
	logo?: McpApp["logo"];
}) {
	if (logo) {
		return (
			<span
				aria-hidden
				className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-white ring-1 ring-foreground/10"
			>
				{/* The tile is always white, so themed marks use their light version. */}
				<ConnectorLogo
					logo={
						logo.kind === "themed" ? { kind: "single", src: logo.light } : logo
					}
					alt=""
					size={22}
				/>
			</span>
		);
	}
	return (
		<span
			aria-hidden
			className="flex size-9 shrink-0 items-center justify-center rounded-lg text-sm font-semibold text-white"
			style={{ backgroundColor: color }}
		>
			{name.charAt(0).toUpperCase()}
		</span>
	);
}

async function startConnect(body: { app?: string; url?: string }) {
	const res = await fetch("/api/mcp/connect", {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify(body),
	});
	const json = (await res.json().catch(() => ({}))) as {
		authorizeUrl?: string;
		connected?: boolean;
		error?: string;
	};
	if (!res.ok || json.error) throw new Error(json.error ?? "Couldn't connect.");
	return json;
}

function AppRow({
	app,
	connection,
	busy,
	onConnect,
	onDisconnect,
}: {
	app: Pick<McpApp, "name" | "description" | "color" | "logo">;
	connection?: Connection;
	busy: boolean;
	onConnect: () => void;
	onDisconnect: () => void;
}) {
	const connected = connection?.status === "connected";
	const failed = connection?.status === "error";
	return (
		<div className="surface-card flex items-center gap-3 rounded-xl p-3">
			<Tile name={app.name} color={app.color} logo={app.logo} />
			<div className="min-w-0 flex-1">
				<p className="truncate text-sm font-medium">{app.name}</p>
				<p className="truncate text-xs text-muted-foreground">
					{failed
						? (connection?.lastError ?? "Needs reconnecting.")
						: connected && connection?.toolCount
							? `${connection.toolCount} tools`
							: app.description}
				</p>
			</div>
			{busy ? (
				<Loader2 className="size-4 shrink-0 animate-spin text-muted-foreground" />
			) : connected ? (
				<div className="flex shrink-0 items-center gap-2">
					<Check className="size-3.5 text-emerald-500" aria-label="Connected" />
					<button
						type="button"
						onClick={onDisconnect}
						className="surface-inset rounded-full px-2.5 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground"
					>
						Disconnect
					</button>
				</div>
			) : (
				<button
					type="button"
					onClick={onConnect}
					className={cn(
						"shrink-0 rounded-full px-3 py-1 text-[11px] font-semibold transition-transform hover:scale-105 active:scale-95",
						failed
							? "bg-amber-500/15 text-amber-600 dark:text-amber-400"
							: "glow-button text-primary-foreground",
					)}
				>
					{failed ? (
						<span className="inline-flex items-center gap-1">
							<AlertCircle className="size-3" /> Reconnect
						</span>
					) : (
						"Connect"
					)}
				</button>
			)}
		</div>
	);
}

export function McpDirectory() {
	const router = useRouter();
	const params = useSearchParams();
	const connections = useQuery(api.mcp.list, {});
	const disconnect = useMutation(api.mcp.disconnect);
	const [query, setQuery] = useState("");
	const [busy, setBusy] = useState<string | null>(null);
	const [customUrl, setCustomUrl] = useState("");

	// Result of the app's sign-in page (see /api/mcp/callback).
	useEffect(() => {
		const app = params.get("app");
		const status = params.get("status");
		if (!app || !status) return;
		const name = findMcpApp(app)?.name ?? "The app";
		if (status === "connected") toast.success(`${name} connected.`);
		else toast.error(params.get("message") ?? `Couldn't connect ${name}.`);
		router.replace("/settings/connectors");
	}, [params, router]);

	const byServer = useMemo(() => {
		const map = new Map<string, Connection>();
		for (const connection of connections ?? []) {
			if (connection.server !== "custom")
				map.set(connection.server, connection);
		}
		return map;
	}, [connections]);
	const custom = (connections ?? []).filter((c) => c.server === "custom");

	const connect = async (key: string, body: { app?: string; url?: string }) => {
		setBusy(key);
		try {
			const result = await startConnect(body);
			if (result.authorizeUrl) {
				window.location.href = result.authorizeUrl;
				return;
			}
			toast.success("Connected.");
			if (body.url) setCustomUrl("");
		} catch (error) {
			toast.error(error instanceof Error ? error.message : "Couldn't connect.");
		}
		setBusy(null);
	};

	const remove = (connection: Connection) =>
		void disconnect({ id: connection._id }).then(() =>
			toast.success(`${connection.name} disconnected.`),
		);

	const needle = query.trim().toLowerCase();
	const visible = MCP_DIRECTORY.filter(
		(app) =>
			!needle ||
			app.name.toLowerCase().includes(needle) ||
			app.description.toLowerCase().includes(needle),
	);

	return (
		<section className="mt-10">
			<div className="flex flex-wrap items-end justify-between gap-3">
				<div>
					<h2 className="text-lg font-semibold tracking-tight">More apps</h2>
					<p className="mt-1 max-w-xl text-xs text-muted-foreground">
						These apps run their own secure connection. You sign in on their
						site and can disconnect any time. Chat and the Assistant can use
						them once connected.
					</p>
				</div>
				<div className="surface-inset flex h-9 w-full items-center gap-2 rounded-full px-3 sm:w-56">
					<Search className="size-3.5 text-muted-foreground" />
					<input
						value={query}
						onChange={(e) => setQuery(e.target.value)}
						placeholder="Search apps"
						aria-label="Search apps"
						className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground"
					/>
				</div>
			</div>

			{MCP_CATEGORIES.map((category) => {
				const apps = visible.filter((app) => app.category === category.id);
				if (!apps.length) return null;
				return (
					<div key={category.id} className="mt-6">
						<p className="mb-2 text-xs font-medium uppercase tracking-wide text-muted-foreground">
							{category.label}
						</p>
						<div className="grid gap-2 sm:grid-cols-2">
							{apps.map((app) => {
								const connection = byServer.get(app.id);
								return (
									<AppRow
										key={app.id}
										app={app}
										connection={connection}
										busy={busy === app.id}
										onConnect={() => void connect(app.id, { app: app.id })}
										onDisconnect={() => connection && remove(connection)}
									/>
								);
							})}
						</div>
					</div>
				);
			})}

			<div className="mt-8">
				<p className="mb-2 text-xs font-medium uppercase tracking-wide text-muted-foreground">
					Your own MCP server
				</p>
				{custom.length ? (
					<div className="mb-2 grid gap-2 sm:grid-cols-2">
						{custom.map((connection) => (
							<AppRow
								key={connection._id}
								app={{
									name: connection.name,
									description: connection.url,
									color: "#52525B",
								}}
								connection={connection}
								busy={busy === connection._id}
								onConnect={() =>
									void connect(connection._id, { url: connection.url })
								}
								onDisconnect={() => remove(connection)}
							/>
						))}
					</div>
				) : null}
				<form
					className="flex gap-2"
					onSubmit={(e) => {
						e.preventDefault();
						if (customUrl.trim())
							void connect("custom", { url: customUrl.trim() });
					}}
				>
					<Input
						value={customUrl}
						onChange={(e) => setCustomUrl(e.target.value)}
						placeholder="https://example.com/mcp"
						aria-label="MCP server URL"
						type="url"
					/>
					<button
						type="submit"
						disabled={!customUrl.trim() || busy === "custom"}
						className="glow-button shrink-0 rounded-full px-4 text-xs font-semibold text-primary-foreground disabled:opacity-50"
					>
						{busy === "custom" ? (
							<Loader2 className="size-3.5 animate-spin" />
						) : (
							"Add"
						)}
					</button>
				</form>
			</div>
		</section>
	);
}
