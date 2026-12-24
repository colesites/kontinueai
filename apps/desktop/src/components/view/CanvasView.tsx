// Canvas: make images and videos, and see what others published.

import { Download, Heart, Link, Loader2, Play } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useMutation, usePaginatedQuery, useQuery } from "convex/react";
import { IMAGE_MODELS, K_IMAGE_MODEL_ID, K_VIDEO_MODEL_ID, VIDEO_MODELS } from "@repo/ai/lib/canvas-models";
import { ChatInput, type StagedAttachment } from "@/components/chat/ChatInput";
import type { AnyModelOption } from "@/components/chat/ModelPickerPopover";
import { Page } from "@/components/layout/ViewHeader";
import { PillButton, Segmented } from "@/components/settings/settings-ui";
import { Dialog, DialogContent } from "@/components/ui/dialog";
import { api, type CanvasCreation } from "@/lib/convex-api";
import { cn } from "@/lib/utils";

const PAGE_SIZE = 24;
const WEB_APP = import.meta.env.VITE_WEB_APP_URL || "https://chat.kontinueai.com";

export default function CanvasView() {
  // Tab: "community" | "mine"
  const [tab, setTab] = useState<"community" | "mine">("community");

  // Mode: "image" | "video"
  const [mode, setMode] = useState<"image" | "video">("image");
  const [aspectRatio, setAspectRatio] = useState("3:2");
  const [imageModel, setImageModel] = useState(K_IMAGE_MODEL_ID);
  const [videoModel, setVideoModel] = useState(K_VIDEO_MODEL_ID);
  const [duration, setDuration] = useState(5);
  const [notice, setNotice] = useState<string | null>(null);

  // Lightbox & Generation states
  const [expandedCreation, setExpandedCreation] = useState<CanvasCreation | null>(null);
  const [isGenerating, setIsGenerating] = useState(false);
  const [publishingIds, setPublishingIds] = useState<Set<string>>(new Set());

  const activeModel = mode === "image" ? imageModel : videoModel;

  // Map canvas models to AnyModelOption format expected by ModelPickerPopover
  const canvasModels = useMemo(() => {
    const list = mode === "image" ? IMAGE_MODELS : VIDEO_MODELS;
    return list.map((m) => ({
      id: m.id,
      name: m.name,
      provider: m.provider,
      description: m.description,
      tier: "pro" as const,
    }));
  }, [mode]);

  // Convex queries
  const {
    results: publishedResults,
    status: publishedStatus,
    loadMore: loadMorePublished,
  } = usePaginatedQuery(
    api.canvas.listPublished,
    { sortBy: "likes" },
    { initialNumItems: PAGE_SIZE }
  );

  const {
    results: myResults,
    status: myStatus,
    loadMore: loadMoreMy,
  } = usePaginatedQuery(
    api.canvas.listMyCreations,
    {},
    { initialNumItems: PAGE_SIZE }
  );

  const publishedCreations = publishedResults as CanvasCreation[] | undefined;
  const myCreations = myResults as CanvasCreation[] | undefined;
  const displayCreations = tab === "community" ? publishedCreations : myCreations;
  const paginationStatus = tab === "community" ? publishedStatus : myStatus;

  const credits = useQuery(api.canvas.getCredits);
  const myLikesRaw = useQuery(api.canvas.getMyLikes);

  const myLikes = useMemo(() => {
    return new Set(Array.isArray(myLikesRaw) ? myLikesRaw : []);
  }, [myLikesRaw]);

  // Convex mutations
  const toggleLikeMutation = useMutation(api.canvas.toggleLike);
  const publishMutation = useMutation(api.canvas.publishCreation);
  const createCreationMutation = useMutation(api.canvas.createCreation);

  const showToast = useCallback((text: string) => {
    setNotice(text);
    window.setTimeout(() => setNotice((current) => (current === text ? null : current)), 4000);
  }, []);

  const handleToggleLike = async (creationId: string) => {
    try {
      await toggleLikeMutation({ creationId });
    } catch {
      showToast("Couldn't save your like. Try again.");
    }
  };

  const handlePublish = async (creationId: string) => {
    setPublishingIds((prev) => new Set(prev).add(creationId));
    try {
      const res = await publishMutation({ creationId });
      showToast(res.isPublished ? "Published to the community" : "Only you can see it now");
    } catch {
      showToast("Couldn't change who sees this. Try again.");
    } finally {
      setPublishingIds((prev) => {
        const next = new Set(prev);
        next.delete(creationId);
        return next;
      });
    }
  };

  const handleGenerate = async (promptText: string, attachments?: StagedAttachment[]) => {
    const cleanPrompt = promptText.trim();
    if (!cleanPrompt || isGenerating) return;

    setIsGenerating(true);

    // Check for attached reference image
    const refImage = attachments?.find(
      (a) => (a.mediaType && a.mediaType.startsWith("image/")) || (typeof a.url === "string" && a.url.startsWith("data:image"))
    )?.url;

    try {
      const endpoint = `${WEB_APP}/api/canvas/${
        mode === "image" ? "generate-image" : "generate-video"
      }`;

      const res = await fetch(endpoint, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          prompt: cleanPrompt,
          model: activeModel,
          aspectRatio,
          resolution: "1280x720",
          ...(refImage && { image: refImage }),
          ...(mode === "video" && { duration, quality: "standard" }),
        }),
      });

      const data = await res.json();
      if (!res.ok) throw new Error(data.error || "Generation request failed");

      if (data.mediaUrl && data.pathname) {
        await createCreationMutation({
          mediaType: mode,
          mediaUrl: data.mediaUrl,
          pathname: data.pathname,
          prompt: cleanPrompt,
          modelId: activeModel,
          aspectRatio,
          duration: mode === "video" ? duration : undefined,
          resolution: "1280x720",
          referenceImageUrl: refImage || undefined,
        });


        setTab("mine");
      } else {
        showToast("Still working on it. It appears under Mine when it is ready.");
        setTab("mine");
      }
    } catch (error) {
      showToast(error instanceof Error ? error.message : "That didn't work. Try again.");
    } finally {
      setIsGenerating(false);
    }
  };

  const share = (creation: CanvasCreation) => {
    void navigator.clipboard.writeText(`${WEB_APP}/canvas?id=${creation._id}`).then(
      () => showToast("Link copied"),
      () => showToast("Couldn't copy the link."),
    );
  };

  return (
    <Page
      title="Canvas"
      controls={
        <Segmented
          value={tab}
          options={[
            { value: "community", label: "Community" },
            { value: "mine", label: "Mine" },
          ]}
          onChange={setTab}
        />
      }
      actions={notice ? <p role="status" className="truncate text-label text-muted-foreground">{notice}</p> : null}
      className="relative flex flex-col overflow-hidden"
    >
      <div className="min-h-0 flex-1 overflow-y-auto px-5 pt-5 pb-48">
        {!displayCreations || paginationStatus === "LoadingFirstPage" ? (
          <div className="flex h-full items-center justify-center">
            <Loader2 size={16} className="animate-spin text-faint" />
          </div>
        ) : displayCreations.length === 0 && !isGenerating ? (
          <div className="flex h-full items-center justify-center text-body text-muted-foreground">
            {tab === "mine" ? "What you make appears here." : "Nobody has published anything yet."}
          </div>
        ) : (
          <div className="columns-2 gap-3 lg:columns-3 2xl:columns-5 xl:columns-4">
            {isGenerating && tab === "mine" ? (
              <div className="mb-3 flex aspect-[3/2] break-inside-avoid items-center justify-center gap-2 rounded-xl border border-edge text-label text-muted-foreground">
                <Loader2 size={13} className="animate-spin" />
                Making your {mode}
              </div>
            ) : null}
            {displayCreations.map((creation) => (
              <CreationCard
                key={creation._id}
                creation={creation}
                mine={tab === "mine"}
                liked={myLikes.has(creation._id)}
                publishing={publishingIds.has(creation._id)}
                onLike={() => void handleToggleLike(creation._id)}
                onPublish={() => void handlePublish(creation._id)}
                onOpen={() => setExpandedCreation(creation)}
                onShare={() => share(creation)}
              />
            ))}
          </div>
        )}
        {paginationStatus === "CanLoadMore" || paginationStatus === "LoadingMore" ? (
          <div className="flex justify-center py-6">
            <PillButton disabled={paginationStatus === "LoadingMore"} onClick={() => (tab === "community" ? loadMorePublished : loadMoreMy)(PAGE_SIZE)}>
              {paginationStatus === "LoadingMore" ? "Loading" : "Load more"}
            </PillButton>
          </div>
        ) : null}
      </div>

      <div className="pointer-events-none absolute inset-x-0 bottom-0 z-20 px-5 pb-4">
        <div className="pointer-events-auto mx-auto w-full max-w-3xl">
          <ChatInput
            placeholder={mode === "image" ? "Describe an image" : "Describe a video"}
            loading={isGenerating}
            models={canvasModels as AnyModelOption[]}
            modelId={activeModel}
            onModelChange={(id) => (mode === "image" ? setImageModel : setVideoModel)(id)}
            hideAgentMode
            compact
            canvasControls={{
              mode,
              onModeChange: setMode,
              aspectRatio,
              onAspectRatioChange: setAspectRatio,
              duration,
              onDurationChange: setDuration,
              credits: credits?.available,
            }}
            onSend={(text, _model, attachments) => {
              setTab("mine");
              void handleGenerate(text, attachments);
            }}
          />
        </div>
      </div>

      {expandedCreation ? (
        <CreationDialog
          creation={expandedCreation}
          liked={myLikes.has(expandedCreation._id)}
          onClose={() => setExpandedCreation(null)}
          onLike={() => void handleToggleLike(expandedCreation._id)}
          onShare={() => share(expandedCreation)}
        />
      ) : null}
    </Page>
  );
}

const overlayButton = "grid size-7 place-items-center rounded-lg bg-black/65 text-white transition-colors hover:bg-black";

function CreationCard({
  creation,
  mine,
  liked,
  publishing,
  onLike,
  onPublish,
  onOpen,
  onShare,
}: {
  creation: CanvasCreation;
  mine: boolean;
  liked: boolean;
  publishing: boolean;
  onLike: () => void;
  onPublish: () => void;
  onOpen: () => void;
  onShare: () => void;
}) {
  const video = useRef<HTMLVideoElement>(null);
  return (
    <div
      onMouseEnter={() => void video.current?.play().catch(() => undefined)}
      onMouseLeave={() => {
        if (!video.current) return;
        video.current.pause();
        video.current.currentTime = 0;
      }}
      className="group relative mb-3 break-inside-avoid overflow-hidden rounded-xl border border-edge bg-raised"
    >
      <button type="button" aria-label={creation.prompt} onClick={onOpen} className="block w-full">
        {creation.mediaType === "image" ? (
          <img src={creation.mediaUrl} alt={creation.prompt} loading="lazy" className="h-auto w-full" />
        ) : (
          // The fragment makes WebKit draw the first frame before it plays.
          <video ref={video} src={creation.mediaUrl.includes("#") ? creation.mediaUrl : `${creation.mediaUrl}#t=0.001`} muted loop playsInline preload="metadata" className="block h-auto w-full" />
        )}
      </button>
      {creation.mediaType === "video" ? (
        <span className="pointer-events-none absolute top-2 left-2 grid size-6 place-items-center rounded-md bg-black/65 text-white transition-opacity group-hover:opacity-0">
          <Play size={11} className="fill-current" />
        </span>
      ) : null}
      <div className="pointer-events-none absolute inset-x-0 bottom-0 flex items-center gap-1 p-2 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 *:pointer-events-auto">
        {mine ? (
          <button type="button" disabled={publishing} onClick={onPublish} className="h-7 rounded-lg bg-black/65 px-2.5 text-label text-white transition-colors hover:bg-black">
            {publishing ? "Saving" : creation.isPublished ? "Unpublish" : "Publish"}
          </button>
        ) : (
          <span className="flex h-7 min-w-0 items-center rounded-lg bg-black/65 px-2.5 text-label text-white">
            <span className="truncate">{creation.ownerName || "Someone"}</span>
          </span>
        )}
        <span className="min-w-1 flex-1" />
        <button type="button" title="Copy link" aria-label="Copy link" onClick={onShare} className={overlayButton}>
          <Link size={13} />
        </button>
        <button type="button" title={liked ? "Unlike" : "Like"} aria-label={liked ? "Unlike" : "Like"} aria-pressed={liked} onClick={onLike} className={cn(overlayButton, creation.likeCount > 0 && "flex w-auto items-center gap-1 px-2 text-label")}>
          <Heart size={13} className={liked ? "fill-danger text-danger" : undefined} />
          {creation.likeCount > 0 ? <span className="tnum">{creation.likeCount}</span> : null}
        </button>
      </div>
    </div>
  );
}

function CreationDialog({ creation, liked, onClose, onLike, onShare }: { creation: CanvasCreation; liked: boolean; onClose: () => void; onLike: () => void; onShare: () => void }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [creation._id]);

  const download = async () => {
    try {
      const blob = await (await fetch(creation.mediaUrl)).blob();
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = `canvas-${creation._id}.${creation.mediaType === "video" ? "mp4" : "png"}`;
      anchor.click();
      URL.revokeObjectURL(url);
    } catch {
      setFailed(true);
    }
  };

  const details = [creation.modelId.split("/").pop(), creation.aspectRatio, creation.duration ? `${creation.duration}s` : null].filter(Boolean).join(", ");
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="xl" title={creation.ownerName || "Your creation"} description={new Date(creation.createdAt).toLocaleDateString(undefined, { dateStyle: "medium" })}>
        <div className="flex max-h-[62vh] items-center justify-center overflow-hidden bg-black">
          {creation.mediaType === "image" ? (
            <img src={creation.mediaUrl} alt={creation.prompt} className="max-h-[62vh] w-auto object-contain" />
          ) : (
            // biome-ignore lint/a11y/useMediaCaption: generated clips have no speech track to caption
            <video src={creation.mediaUrl} controls autoPlay loop playsInline className="max-h-[62vh] w-auto" />
          )}
        </div>
        <div className="flex items-start gap-4 px-5 py-4">
          <div className="min-w-0 flex-1">
            <p className="max-h-20 overflow-y-auto text-body leading-relaxed select-text">{creation.prompt}</p>
            <p className="mt-1 text-label text-muted-foreground">{failed ? "Couldn't save the file. Try again." : details}</p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <PillButton onClick={onLike}>
              <Heart size={13} className={liked ? "fill-danger text-danger" : undefined} />
              {creation.likeCount}
            </PillButton>
            <PillButton onClick={onShare}>
              <Link size={13} />
              Copy link
            </PillButton>
            <PillButton onClick={() => void download()}>
              <Download size={13} />
              Save
            </PillButton>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
