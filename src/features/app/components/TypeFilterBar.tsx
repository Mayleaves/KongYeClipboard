import { useLayoutEffect, useRef } from "react";
import { useHistoryStore } from "../../../shared/store/historyStore";

const types = ["text", "image", "file", "url", "code", "video", "rich_text"];

// Scroll only this row, leaving the search box and the history list in place.
function reveal(button: HTMLElement) {
  const row = button.parentElement!;
  const left = button.offsetLeft;
  const right = left + button.offsetWidth;
  if (left < row.scrollLeft) row.scrollLeft = left;
  else if (right > row.scrollLeft + row.clientWidth) row.scrollLeft = right - row.clientWidth;
}

export default function TypeFilterBar({ t }: { t: (key: string) => string }) {
  const typeFilter = useHistoryStore(s => s.typeFilter);
  const setTypeFilter = useHistoryStore(s => s.setTypeFilter);
  const rowRef = useRef<HTMLDivElement>(null);
  const origin = useRef<{ id: number; x: number; y: number; left: number } | null>(null);
  const dragged = useRef(false);

  useLayoutEffect(() => {
    const row = rowRef.current!;
    // React's delegated wheel listener is passive. Consume the wheel here to
    // avoid also applying the browser's default horizontal scroll.
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey) return;
      e.preventDefault();
      e.stopPropagation();
      const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      const unit = e.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 :
        e.deltaMode === WheelEvent.DOM_DELTA_PAGE ? row.clientWidth : 1;
      row.scrollLeft += delta * unit;
    };
    row.addEventListener("wheel", onWheel, { passive: false });
    return () => row.removeEventListener("wheel", onWheel);
  }, []);

  useLayoutEffect(() => {
    const row = rowRef.current!;
    const active = row.querySelector<HTMLButtonElement>('[aria-pressed="true"]');
    if (!active) return;
    reveal(active);
    const observer = new ResizeObserver(() => reveal(active));
    observer.observe(row);
    return () => observer.disconnect();
  }, [typeFilter, t]);

  const finishDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (origin.current?.id !== e.pointerId) return;
    origin.current = null;
    delete e.currentTarget.dataset.dragging;
  };

  return (
    <div
      ref={rowRef}
      className="type-filters hide-scrollbar"
      onMouseDown={e => { e.stopPropagation(); e.preventDefault(); }}
      onPointerDown={e => {
        if (!e.isPrimary || e.button !== 0) return;
        dragged.current = false;
        if (e.pointerType !== "mouse") return;
        origin.current = { id: e.pointerId, x: e.clientX, y: e.clientY, left: e.currentTarget.scrollLeft };
        // Capture on the original button so a short press still clicks it.
        (e.target as Element).setPointerCapture(e.pointerId);
      }}
      onPointerMove={e => {
        const start = origin.current;
        if (!start || start.id !== e.pointerId || !(e.buttons & 1)) return;
        const dx = e.clientX - start.x;
        if (!dragged.current && Math.hypot(dx, e.clientY - start.y) < 5) return;
        dragged.current = true;
        e.currentTarget.dataset.dragging = "";
        e.currentTarget.scrollLeft = start.left - dx;
      }}
      onPointerUp={finishDrag}
      onPointerCancel={finishDrag}
      onLostPointerCapture={finishDrag}
      onKeyDown={e => {
        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
        e.stopPropagation();
        e.preventDefault();
        const button = e.target as HTMLElement;
        const next = e.key === "ArrowLeft" ? button.previousElementSibling : button.nextElementSibling;
        if (next instanceof HTMLButtonElement) next.focus({ preventScroll: true });
      }}
    >
      {types.map(type => {
        const active = typeFilter === type;
        const label = t(`type_${type}`);
        return (
          <button
            key={type}
            className={`btn-icon ${active ? "active" : ""}`}
            title={label}
            aria-pressed={active}
            onFocus={e => reveal(e.currentTarget)}
            onClick={e => {
              if (dragged.current && e.detail > 0) return;
              setTypeFilter(active ? null : type);
            }}
          >
            {label}
          </button>
        );
      })}
    </div>
  );
}
