import { useEffect, useState } from "react";
import { currentMonitor, getCurrentWindow, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window";
import { FoldHorizontal, UnfoldHorizontal } from "lucide-react";

const NARROW = 306;
const WIDE = 760;
const MIN_WIDTH = 250;
const BREAKPOINT = 640;

// On small displays the whole work area may be narrower than the wide layout.
function isWide(width: number, available: number) {
  const split = available >= BREAKPOINT ? BREAKPOINT : (Math.min(NARROW, available - 40) + available) / 2;
  return width >= split;
}

function viewportIsWide() {
  return isWide(window.innerWidth, window.screen.availWidth || WIDE);
}

const storageKey = (wide: boolean) => wide ? "winpaste_window_wide_width" : "winpaste_window_narrow_width";

function preferredWidth(wide: boolean, available: number) {
  try {
    const saved = Number(localStorage.getItem(storageKey(wide)));
    if (Number.isFinite(saved) && saved >= MIN_WIDTH && isWide(saved, available) === wide) return saved;
  } catch { /* Storage can be unavailable in WebView2. */ }
  return wide ? WIDE : Math.max(MIN_WIDTH, Math.min(NARROW, available - 40));
}

async function toggleWidth() {
  const panel = getCurrentWindow();
  const [monitor, scale, position, outer, inner] = await Promise.all([
    currentMonitor(), panel.scaleFactor(), panel.outerPosition(), panel.outerSize(), panel.innerSize()
  ]);
  if (!monitor || !scale) throw new Error("No monitor for the clipboard window");
  const area = monitor.workArea;
  const maxWidth = area.size.width - (outer.width - inner.width);
  const available = maxWidth / scale;
  const current = inner.width / scale;
  const wide = isWide(Math.round(current), Math.round(available));
  const width = Math.min(maxWidth, Math.round(preferredWidth(!wide, Math.round(available)) * scale));
  if (width < Math.round(MIN_WIDTH * scale) || width === inner.width) throw new Error("No room to resize");

  // Preserve the horizontal alignment, including on displays left of the primary one.
  const span = maxWidth - inner.width;
  const anchor = span > 0 ? Math.max(0, Math.min(1, (position.x - area.position.x) / span)) : 0.5;
  const x = area.position.x + Math.round((maxWidth - width) * anchor);
  const move = () => x !== position.x && panel.setPosition(new PhysicalPosition(x, position.y));
  // Move first when expanding so the window never crosses onto a different DPI display.
  if (width > inner.width) await move();
  await panel.setSize(new PhysicalSize(width, inner.height));
  if (width < inner.width) await move();

  // Tauri persists the active size. Only remember the other width when switching,
  // without replacing a user's wider preference with a small monitor's limit.
  if (!wide || inner.width < maxWidth || available >= WIDE) {
    try { localStorage.setItem(storageKey(wide), String(current)); } catch { /* optional */ }
  }
}

interface WindowWidthButtonProps {
  t: (key: string) => string;
  pushToast: (message: string) => void;
}

export default function WindowWidthButton({ t, pushToast }: WindowWidthButtonProps) {
  const [wide, setWide] = useState(viewportIsWide);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const resize = () => setWide(viewportIsWide());
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  const label = t(wide ? "window_narrow" : "window_expand");
  const Icon = wide ? FoldHorizontal : UnfoldHorizontal;
  return (
    <button type="button" className="btn-icon window-width-button" title={label} aria-label={label}
      disabled={busy} onClick={async () => {
        setBusy(true);
        try { await toggleWidth(); }
        catch { pushToast(t("window_resize_failed")); }
        finally { setBusy(false); }
      }}>
      <Icon size={16} aria-hidden />
    </button>
  );
}
