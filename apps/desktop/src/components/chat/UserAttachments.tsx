// What a user attached to a message, drawn as its own row above the bubble:
// image thumbnails (click to view full size) and a small card per other file.

import { FileText, MessageSquarePlus } from "lucide-react";
import { ImageBlock } from "@/components/ai-elements/rich-blocks";
import type { MessageImage, MessageNote } from "@/lib/kode-attachments";
import { cn } from "@/lib/utils";

export function UserAttachments({ images, files, notes }: { images: MessageImage[]; files: string[]; notes: MessageNote[] }) {
  if (images.length === 0 && files.length === 0 && notes.length === 0) return null;
  return (
    <div className="ml-auto flex max-w-full flex-wrap justify-end gap-2">
      {images.map((image) => (
        <ImageBlock key={image.path} image={image} compact />
      ))}
      {files.map((name) => {
        const ext = name.includes(".") ? name.split(".").pop()!.slice(0, 4) : "";
        return (
          <span
            key={name}
            title={name}
            className="flex h-10 max-w-[240px] items-center gap-2 rounded-xl border border-edge bg-hover pr-3 pl-1.5 text-label"
          >
            <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-hover text-micro font-medium uppercase text-muted-foreground">
              {ext || <FileText size={13} />}
            </span>
            <span className="truncate">{name}</span>
          </span>
        );
      })}
      {notes.map((item, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: two notes can say the same
        <div key={index} className={cn("flex max-w-[260px] rounded-xl border border-edge bg-raised p-1.5 text-label", item.picture ? "flex-col gap-1.5" : "items-center gap-2 pr-3.5")}>
          {item.picture ? (
            <ImageBlock image={item.picture} compact />
          ) : (
            <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-hover text-muted-foreground">
              <MessageSquarePlus size={13} strokeWidth={1.7} />
            </span>
          )}
          <span className={cn("min-w-0", item.picture && "px-1.5 pb-0.5")}>
            <span title={item.title} className={cn("block truncate", item.note && "text-muted-foreground")}>
              {item.title}
            </span>
            {item.note ? <span className="line-clamp-2 block">{item.note}</span> : null}
          </span>
        </div>
      ))}
    </div>
  );
}
