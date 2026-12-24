// A project's or publisher's real logo. Without one: a plain outline icon.

import { Blocks, Folder, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type Logo, useProjectIcon, usePublisherLogo } from "@/lib/logos";
import { cn } from "@/lib/utils";

function Mark({ logo, className, plateClassName }: { logo: Logo; className?: string; plateClassName: string }) {
  return (
    <img
      src={logo.src}
      alt=""
      draggable={false}
      className={cn(
        "shrink-0 object-contain",
        className,
        logo.plate === "light" && cn("dark:bg-white", plateClassName),
        logo.plate === "dark" && cn("bg-neutral-900 dark:bg-transparent", plateClassName),
      )}
    />
  );
}

/** Next to a project's name: its own icon, or a folder. */
export function ProjectIcon({ path, className }: { path: string | null | undefined; className?: string }) {
  const logo = useProjectIcon(path);
  if (!logo) {
    return (
      <span aria-hidden="true" className={cn("grid size-4 shrink-0 place-items-center text-muted-foreground", className)}>
        <Folder size={15} strokeWidth={1.6} />
      </span>
    );
  }
  return <Mark logo={logo} className={cn("size-4 rounded-[4px]", className)} plateClassName="p-px" />;
}

/** On a plugin or skill: the logo of whoever publishes it. */
export function PublisherLogo({ owner, icon: Icon = Blocks, className }: { owner: string | null; icon?: LucideIcon; className?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  // A marketplace lists hundreds: fetch a logo once its card is near the screen.
  const [near, setNear] = useState(false);
  useEffect(() => {
    if (near || !box.current) return;
    const watcher = new IntersectionObserver((entries) => entries.some((entry) => entry.isIntersecting) && setNear(true), { rootMargin: "300px" });
    watcher.observe(box.current);
    return () => watcher.disconnect();
  }, [near]);
  const logo = usePublisherLogo(near ? owner : null);
  return (
    <span ref={box} aria-hidden="true" className={cn("grid size-8 shrink-0 place-items-center overflow-hidden rounded-lg text-muted-foreground", !logo && "border border-edge", className)}>
      {logo ? <Mark logo={logo} className="size-full" plateClassName="p-1" /> : <Icon size={15} strokeWidth={1.6} />}
    </span>
  );
}
