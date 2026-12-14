export const PROVIDER_LABELS: Record<string, string> = {
	github: "GitHub",
	gmail: "Gmail",
	google_calendar: "Google Calendar",
	google_drive: "Google Drive",
	google_sheets: "Google Sheets",
	notion: "Notion",
	vercel: "Vercel",
	todoist: "Todoist",
	microsoft: "Microsoft 365",
};

export const DAY_LABELS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export function providerLabel(provider: string | null | undefined): string {
	if (!provider) return "";
	return PROVIDER_LABELS[provider] ?? provider.replace(/_/g, " ");
}

export function formatWhen(at: number | null, timeZone?: string): string {
	if (!at) return "";
	try {
		return new Intl.DateTimeFormat(undefined, {
			weekday: "short",
			hour: "numeric",
			minute: "2-digit",
			timeZone,
		}).format(at);
	} catch {
		return new Date(at).toLocaleString();
	}
}

export function timeAgo(at: number): string {
	const minutes = Math.round((Date.now() - at) / 60_000);
	if (minutes < 1) return "just now";
	if (minutes < 60) return `${minutes}m ago`;
	const hours = Math.round(minutes / 60);
	if (hours < 24) return `${hours}h ago`;
	return `${Math.round(hours / 24)}d ago`;
}
