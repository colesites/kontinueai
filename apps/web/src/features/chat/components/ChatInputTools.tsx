"use client";

import { AGENTS } from "@repo/ai/lib/agents";
import { isKaiModel } from "@repo/ai/lib/kai";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@repo/ui/components/ui/dropdown-menu";
import { cn } from "@repo/ui/lib/utils";
import {
	Bot,
	Brain,
	Check,
	ChevronLeft,
	ChevronRight,
	Plug,
	Plus,
	Telescope,
	X,
} from "lucide-react";
import { useRouter } from "next/navigation";
import { type ChangeEvent, type RefObject, useState } from "react";
import { CiGlobe } from "react-icons/ci";
import { FaPaperclip } from "react-icons/fa";
import { toast } from "sonner";
import {
	PromptInputButton,
	PromptInputTools,
} from "../../../components/ai-elements/prompt-input";
import { useResearchAllowance } from "../hooks/useDeepResearch";
import { ChatInputImageOptions } from "./ChatInputImageOptions";
import { ChatInputModelSelector } from "./ChatInputModelSelector";

type ChatInputToolsProps = {
	model: string;
	showModelSelector?: boolean;
	modelSelectorOpen: boolean;
	onModelSelectorOpenChange: (open: boolean) => void;
	onModelChange: (model: string) => void;
	canUsePaidFeatures: boolean;
	webSearchEnabled: boolean;
	onWebSearchToggle?: () => void;
	deepResearch?: boolean;
	onDeepResearchChange?: (on: boolean) => void;
	canSearch: boolean;
	reasoningEnabled?: boolean;
	onReasoningToggle?: () => void;
	canReason?: boolean;
	canGenerateImage: boolean;
	fileInputRef: RefObject<HTMLInputElement | null>;
	onAttachClick: () => void;
	onFileSelect: (event: ChangeEvent<HTMLInputElement>) => void;
	imageAspectRatio: string;
	imageSize: string | null;
	onImageAspectRatioChange?: (value: string) => void;
	onImageSizeChange?: (value: string | null) => void;
	agentId?: string | null;
	onAgentChange?: (value: string | null) => void;
};

export function ChatInputTools({
	model,
	showModelSelector = true,
	modelSelectorOpen,
	onModelSelectorOpenChange,
	onModelChange,
	canUsePaidFeatures,
	webSearchEnabled,
	onWebSearchToggle,
	deepResearch = false,
	onDeepResearchChange,
	canSearch,
	reasoningEnabled = true,
	onReasoningToggle,
	canReason = false,
	canGenerateImage,
	fileInputRef,
	onAttachClick,
	onFileSelect,
	imageAspectRatio,
	imageSize,
	onImageAspectRatioChange,
	onImageSizeChange,
	agentId = null,
	onAgentChange,
}: ChatInputToolsProps) {
	const router = useRouter();
	// Drill-in navigation inside the "+" menu: "root" shows the tools, "agents"
	// swaps the same panel to the agent list with a back arrow (works on mobile
	// where side-flyout submenus clip off-screen).
	const [menuView, setMenuView] = useState<"root" | "agents">("root");
	const activeAgent = AGENTS.find((a) => a.id === agentId) ?? null;
	// K-AI's web search is free for every tier (bounded by a daily quota), so it
	// isn't gated behind paid plans like the gateway models' Perplexity search.
	const isKai = isKaiModel(model);
	const webSearchAllowed = canUsePaidFeatures || isKai;
	const isWebSearchEnabled = webSearchAllowed && webSearchEnabled;
	const showWebSearchButton = canSearch;
	const handleWebSearchClick = () => {
		if (!webSearchAllowed) {
			toast.error("Web search is available on Starter/Pro plans.");
			return;
		}
		onWebSearchToggle?.();
	};
	const reports = useResearchAllowance();
	const handleDeepResearchClick = () => {
		if (deepResearch) return onDeepResearchChange?.(false);
		if (reports.remaining > 0) return onDeepResearchChange?.(true);
		toast.error(
			reports.included
				? "You've used this month's deep research reports."
				: "Deep research isn't in your plan.",
			{
				action: { label: "See plans", onClick: () => router.push("/pricing") },
			},
		);
	};
	const handleAttachClick = () => {
		onAttachClick();
	};

	return (
		<PromptInputTools>
			<DropdownMenu
				onOpenChange={(open) => {
					if (!open) setMenuView("root");
				}}
			>
				<DropdownMenuTrigger asChild>
					<PromptInputButton
						type="button"
						className="h-8 w-8 shrink-0 p-0 rounded-full border border-foreground/10 bg-foreground/[0.04] text-muted-foreground hover:bg-foreground/10 hover:text-foreground hover:border-foreground/15"
						aria-label="Add attachment or tools"
					>
						<Plus className="h-4 w-4" />
					</PromptInputButton>
				</DropdownMenuTrigger>
				<DropdownMenuContent
					align="start"
					sideOffset={8}
					className="glass w-56 rounded-xl border-foreground/10"
				>
					{menuView === "root" ? (
						<>
							{showWebSearchButton && (
								<DropdownMenuItem
									onClick={handleWebSearchClick}
									className={cn(
										"cursor-pointer gap-2",
										isWebSearchEnabled && "text-primary focus:text-primary",
									)}
								>
									<CiGlobe className="h-4 w-4" />
									<span>
										{isWebSearchEnabled
											? "Web Search (On)"
											: "Web Search (Off)"}
									</span>
								</DropdownMenuItem>
							)}
							{onDeepResearchChange && reports.offered && (
								<DropdownMenuItem
									onClick={handleDeepResearchClick}
									className={cn(
										"cursor-pointer gap-2",
										deepResearch && "text-primary focus:text-primary",
									)}
								>
									<Telescope className="h-4 w-4" />
									<span>Deep research</span>
									<span className="ml-auto text-xs tabular-nums text-muted-foreground">
										{reports.included ? `${reports.remaining} left` : "Upgrade"}
									</span>
								</DropdownMenuItem>
							)}
							{canReason && (
								<DropdownMenuItem
									onClick={onReasoningToggle}
									className={cn(
										"cursor-pointer gap-2",
										reasoningEnabled && "text-primary focus:text-primary",
									)}
								>
									<Brain className="h-4 w-4" />
									<span>
										{reasoningEnabled ? "Thinking (On)" : "Thinking (Off)"}
									</span>
								</DropdownMenuItem>
							)}
							<DropdownMenuItem
								onClick={handleAttachClick}
								className="cursor-pointer gap-2"
							>
								<FaPaperclip className="h-4 w-4" />
								<span>Attach File</span>
							</DropdownMenuItem>
							<DropdownMenuItem
								onClick={() => {
									// Remember where to return after the (possibly OAuth-redirecting)
									// connectors flow, since browser history gets clobbered.
									try {
										sessionStorage.setItem(
											"connectors:returnTo",
											window.location.pathname + window.location.search,
										);
									} catch {
										// ignore storage failures
									}
									router.push("/settings/connectors");
								}}
								className="cursor-pointer gap-2"
							>
								<Plug className="h-4 w-4" />
								<span>Connectors</span>
							</DropdownMenuItem>

							{onAgentChange && (
								<DropdownMenuItem
									onSelect={(e) => {
										e.preventDefault();
										setMenuView("agents");
									}}
									className="cursor-pointer gap-2"
								>
									<Bot className="h-4 w-4" />
									<span>Agents</span>
									<span className="ml-auto flex items-center gap-1 text-xs text-muted-foreground">
										{activeAgent ? activeAgent.name : "None"}
										<ChevronRight className="h-3.5 w-3.5" />
									</span>
								</DropdownMenuItem>
							)}
						</>
					) : (
						<>
							<DropdownMenuItem
								onSelect={(e) => {
									e.preventDefault();
									setMenuView("root");
								}}
								className="cursor-pointer gap-2 text-muted-foreground"
							>
								<ChevronLeft className="h-4 w-4" />
								<span>Agents</span>
							</DropdownMenuItem>
							<DropdownMenuSeparator />
							<DropdownMenuItem
								onClick={() => onAgentChange?.(null)}
								className={cn(
									"cursor-pointer gap-2",
									!agentId && "text-primary focus:text-primary",
								)}
							>
								<Check
									className={cn(
										"h-4 w-4 shrink-0",
										agentId ? "opacity-0" : "opacity-100",
									)}
								/>
								<span>None</span>
							</DropdownMenuItem>
							{AGENTS.map((agent) => (
								<DropdownMenuItem
									key={agent.id}
									onClick={() => onAgentChange?.(agent.id)}
									className={cn(
										"cursor-pointer gap-2",
										agentId === agent.id && "text-primary focus:text-primary",
									)}
								>
									<Check
										className={cn(
											"h-4 w-4 shrink-0",
											agentId === agent.id ? "opacity-100" : "opacity-0",
										)}
									/>
									<span>{agent.name}</span>
								</DropdownMenuItem>
							))}
						</>
					)}
				</DropdownMenuContent>
			</DropdownMenu>

			{deepResearch ? (
				<PromptInputButton
					type="button"
					onClick={() => onDeepResearchChange?.(false)}
					className="h-8 shrink-0 gap-1.5 rounded-full bg-primary/12 px-3 text-xs font-medium text-primary hover:bg-primary/18"
					aria-label="Turn off deep research"
				>
					<Telescope className="h-3.5 w-3.5" />
					<span className="max-sm:hidden">Deep research</span>
					<X className="h-3 w-3" />
				</PromptInputButton>
			) : null}

			{showModelSelector ? (
				<ChatInputModelSelector
					model={model}
					onModelChange={onModelChange}
					open={modelSelectorOpen}
					onOpenChange={onModelSelectorOpenChange}
				/>
			) : null}

			<input
				ref={fileInputRef}
				type="file"
				multiple
				accept="image/*,text/*,application/json,application/xml,application/x-yaml,text/xml,application/pdf,application/msword,application/vnd.openxmlformats-officedocument.wordprocessingml.document,video/mp4,video/webm,video/quicktime,audio/mpeg,audio/mp4,audio/aac,audio/wav,audio/ogg,audio/webm,audio/flac"
				onChange={onFileSelect}
				disabled={false}
				className="hidden"
			/>

			{canGenerateImage && onImageAspectRatioChange && onImageSizeChange && (
				<ChatInputImageOptions
					model={model}
					imageAspectRatio={imageAspectRatio}
					imageSize={imageSize}
					onImageAspectRatioChange={onImageAspectRatioChange}
					onImageSizeChange={onImageSizeChange}
				/>
			)}
		</PromptInputTools>
	);
}
