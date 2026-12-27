import { useLayoutEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { PhysicalSize } from "@tauri-apps/api/dpi";

// At fractional DPI, WebView2 can round the renderer up to the next logical
// pixel. Keep the border inside the actual client area, leaving layout and
// intrinsic preview measurements independent of the native window size.
export function useWindowOutline() {
  useLayoutEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const panel = getCurrentWindow();
    const style = document.documentElement.style;
    let disposed = false;
    let current: PhysicalSize | undefined;

    const apply = (size: PhysicalSize, scale = window.devicePixelRatio) => {
      // The preview starts hidden at 1 × 1 while it measures its content.
      if (disposed || !(size.width > 1 && size.height > 1 && scale > 0)) return;
      current = size;
      style.setProperty("--outline-width", `${size.width / scale}px`);
      style.setProperty("--outline-height", `${size.height / scale}px`);
    };

    const listeners = [
      panel.onResized(({ payload }) => apply(payload)),
      panel.onScaleChanged(({ payload }) => apply(payload.size, payload.scaleFactor)),
    ];
    // Subscribe first, and never overwrite a newer resize with the initial read.
    void Promise.allSettled(listeners).then(async () => {
      if (disposed || current) return;
      const size = await panel.innerSize();
      if (!current) apply(size);
    }).catch(() => { /* Keep the CSS bounds when native size is unavailable. */ });

    // WebView zoom and a change of monitor can update the DPR after the native event.
    const updateScale = () => { if (current) apply(current); };
    window.addEventListener("resize", updateScale);
    return () => {
      disposed = true;
      window.removeEventListener("resize", updateScale);
      for (const listener of listeners) void listener.then(off => off()).catch(() => {});
      style.removeProperty("--outline-width");
      style.removeProperty("--outline-height");
    };
  }, []);
}
