import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { isMac } from "@/lib/platform";

/**
 * Whether the top left corner of the app is free. On a Mac the traffic lights
 * sit there, except in fullscreen. Windows and Linux have their own title bar.
 */
export function useCornerIsFree(): boolean {
  const [isFullscreen, setIsFullscreen] = useState(false);

  useEffect(() => {
    if (!isMac) return;
    const window = getCurrentWindow();
    let unlisten: (() => void) | undefined;

    void window
      .isFullscreen()
      .then(setIsFullscreen)
      .catch(() => undefined);

    void window
      .onResized(async () => {
        try {
          setIsFullscreen(await window.isFullscreen());
        } catch {
          // Ignore window API failures (e.g. browser-only dev mode).
        }
      })
      .then((cleanup) => {
        unlisten = cleanup;
      })
      .catch(() => undefined);

    return () => unlisten?.();
  }, []);

  return isFullscreen || !isMac;
}
