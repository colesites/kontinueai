// The one dialog every screen uses: shared scrim, overlay surface, header
// layout, focus trap, Escape and click-outside to close. Built on Radix so
// focus returns to the control that opened it.

import type * as React from "react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { X } from "lucide-react";
import { cn } from "@/lib/utils";

const WIDTH = {
  sm: "max-w-[400px]",
  md: "max-w-[460px]",
  lg: "max-w-[620px]",
  xl: "max-w-[760px]",
} as const;

export function Dialog({
  open,
  onOpenChange,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children: React.ReactNode;
}) {
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      {children}
    </DialogPrimitive.Root>
  );
}

export function DialogContent({
  title,
  description,
  size = "md",
  position = "center",
  hideHeader = false,
  className,
  children,
  ...props
}: Omit<React.ComponentProps<typeof DialogPrimitive.Content>, "title"> & {
  /** Always required: read by screen readers even when the header is hidden. */
  title: string;
  description?: React.ReactNode;
  size?: keyof typeof WIDTH;
  /** "top" pins the dialog near the top so a results list can grow downward. */
  position?: "center" | "top";
  /** Search-style dialogs draw their own header row. */
  hideHeader?: boolean;
}) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className="app-scrim fixed inset-0 z-[70] data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:animate-in data-[state=open]:fade-in-0" />
      <div
        className={cn(
          "pointer-events-none fixed inset-0 z-[70] flex justify-center p-4",
          position === "center" ? "items-center" : "items-start pt-[14vh]",
        )}
      >
        <DialogPrimitive.Content
          {...(description ? {} : { "aria-describedby": undefined })}
          onOpenAutoFocus={(event) => {
            const box = event.currentTarget as HTMLElement;
            event.preventDefault();
            // Something inside already took it (autoFocus).
            if (box.contains(document.activeElement) && document.activeElement !== box) return;
            (box.querySelector<HTMLElement>("input:not([type=hidden],[type=checkbox],[type=radio],[type=file],[readonly],:disabled), textarea:not(:disabled)") ?? box).focus();
          }}
          className={cn(
            "surface-overlay pointer-events-auto relative flex max-h-[calc(100vh-2rem)] w-full flex-col overflow-hidden text-popover-foreground outline-none duration-150 data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-[0.98] data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-[0.98]",
            WIDTH[size],
            className,
          )}
          {...props}
        >
          {hideHeader ? (
            <>
              <DialogPrimitive.Title className="sr-only">{title}</DialogPrimitive.Title>
              {description ? (
                <DialogPrimitive.Description className="sr-only">{description}</DialogPrimitive.Description>
              ) : null}
            </>
          ) : (
            <header className="flex shrink-0 items-start justify-between gap-4 px-5 pt-5 pb-1">
              <div className="min-w-0">
                <DialogPrimitive.Title className="text-[15px] leading-snug font-semibold text-foreground">
                  {title}
                </DialogPrimitive.Title>
                {description ? (
                  <DialogPrimitive.Description className="mt-1 text-label leading-relaxed text-muted-foreground">
                    {description}
                  </DialogPrimitive.Description>
                ) : null}
              </div>
              <DialogPrimitive.Close
                aria-label="Close"
                className="-mt-1 -mr-1.5 flex size-6 shrink-0 items-center justify-center rounded-md text-faint transition-colors row-hover hover:text-foreground"
              >
                <X size={15} />
              </DialogPrimitive.Close>
            </header>
          )}
          {children}
        </DialogPrimitive.Content>
      </div>
    </DialogPrimitive.Portal>
  );
}

/** Padded, scrollable body below the header. */
export function DialogBody({ className, ...props }: React.ComponentProps<"div">) {
  return <div className={cn("min-h-0 flex-1 overflow-y-auto px-5 pt-3 pb-5", className)} {...props} />;
}

/** Right-aligned actions: secondary first, primary last. */
export function DialogFooter({ className, ...props }: React.ComponentProps<"div">) {
  return <div className={cn("flex shrink-0 items-center justify-end gap-2 px-5 pb-5", className)} {...props} />;
}

export const DialogClose = DialogPrimitive.Close;

/** Shared text input for dialogs and inline forms. */
export function fieldClassName(extra?: string) {
  return cn(
    "w-full rounded-lg border border-edge bg-pane px-3 text-body text-foreground outline-none transition-colors placeholder:text-faint focus:border-ring",
    extra,
  );
}
