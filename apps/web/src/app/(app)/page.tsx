"use client";

import { useUser } from "@clerk/nextjs";
import { cn } from "@repo/ui/lib/utils";
import { Ghost } from "lucide-react";
import { ChatInput } from "../../features/chat/components/ChatInput";
import { HomeIntroSection } from "../../features/home/components/HomeIntroSection";
import { useHomePageActions } from "../../features/home/hooks/useHomePageActions";
import { HowToModal } from "../../features/import/components/HowToModal";

export default function HomePage() {
	const { user } = useUser();
	const {
		selectedModel,
		setSelectedModel,
		webSearchEnabled,
		toggleWebSearch,
		deepResearch,
		setDeepResearch,
		reasoningEnabled,
		toggleReasoning,
		imageAspectRatio,
		setImageAspectRatio,
		imageSize,
		setImageSize,
		agentId,
		setAgentId,
		isCreatingChat,
		startChatFromPrompt,
		temporary,
		setTemporary,
		importModalOpen,
		setImportModalOpen,
		importUrl,
		setImportUrl,
		importProvider,
		isImporting,
		handleImport,
	} = useHomePageActions();

	const firstName = user?.firstName?.trim() || "there";

	return (
		<>
			<HowToModal />

			<div className="relative flex h-full flex-col">
				{/* Ambient field — calm, theme-tinted glow behind the composer */}
				<div
					aria-hidden
					className="pointer-events-none absolute inset-0 -z-10 overflow-hidden"
				>
					<div className="absolute left-1/2 top-[-12%] h-[55vh] w-[80vw] -translate-x-1/2 rounded-full bg-primary/10 blur-[130px]" />
					<div className="absolute bottom-[-18%] right-[2%] h-[42vh] w-[42vw] rounded-full bg-accent/10 blur-[130px]" />
				</div>
				<div className="flex-1 overflow-y-auto pb-32 lg:pb-0 flex flex-col justify-center items-center">
					<HomeIntroSection
						firstName={firstName}
						importModalOpen={importModalOpen}
						onImportModalOpenChange={setImportModalOpen}
						importUrl={importUrl}
						onImportUrlChange={setImportUrl}
						importProvider={importProvider}
						isImporting={isImporting}
						onImport={handleImport}
					/>

					<div
						className={cn(
							"w-full transition-all duration-300 z-40",
							"fixed bottom-0 left-0 px-4 pb-5 pointer-events-none",
							"lg:static lg:mt-8 lg:w-full lg:max-w-3xl lg:px-4 lg:pb-0 lg:pointer-events-auto",
						)}
					>
						<div className="pointer-events-auto relative mx-auto w-full max-w-3xl">
							<div className="mb-2 flex items-center justify-end gap-2 px-1">
								{temporary ? (
									<span className="text-xs text-muted-foreground">
										Not saved to history or memory. Deleted when you leave.
									</span>
								) : null}
								<button
									type="button"
									aria-pressed={temporary}
									onClick={() => setTemporary(!temporary)}
									title="Temporary chat"
									className={cn(
										"inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-medium transition-colors",
										temporary
											? "bg-foreground text-background"
											: "surface-inset text-muted-foreground hover:text-foreground",
									)}
								>
									<Ghost className="size-3.5" />
									Temporary
								</button>
							</div>
							{/* Massive Glow Effect */}
							<div className="pointer-events-none absolute -z-10 bg-primary/25 blur-[80px] transition-all duration-500 max-lg:-bottom-4 max-lg:left-0 max-lg:h-[200px] max-lg:w-full lg:left-1/2 lg:top-1/2 lg:h-[250px] lg:w-[120%] lg:-translate-x-1/2 lg:-translate-y-1/2 lg:rounded-[100%] lg:blur-[120px]" />

							<ChatInput
								onSend={startChatFromPrompt}
								isLoading={isCreatingChat}
								disabled={false}
								model={selectedModel}
								onModelChange={setSelectedModel}
								webSearchEnabled={webSearchEnabled}
								onWebSearchToggle={toggleWebSearch}
								deepResearch={deepResearch}
								onDeepResearchChange={setDeepResearch}
								reasoningEnabled={reasoningEnabled}
								onReasoningToggle={toggleReasoning}
								imageAspectRatio={imageAspectRatio}
								imageSize={imageSize}
								onImageAspectRatioChange={setImageAspectRatio}
								onImageSizeChange={setImageSize}
								agentId={agentId}
								onAgentChange={setAgentId}
							/>
						</div>
					</div>
				</div>
			</div>
		</>
	);
}
