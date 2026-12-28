import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

const HOVER_DELAY = 250;
const SWITCH_GRACE = 150;

type ActionGroupProps = { children: ReactNode } & (
    { legend: true; inert?: never } | { legend?: false; inert: boolean }
);

export default function ClipboardItemActions({ inert, children, legend }: ActionGroupProps) {
    const [button, setButton] = useState<HTMLElement | null>(null);
    const tipRef = useRef<HTMLDivElement>(null);
    const switchUntil = useRef(0);
    const dismiss = () => setButton(null);

    useLayoutEffect(() => {
        const tip = tipRef.current;
        if (!button || !tip || inert) return;

        const show = () => {
            if (!button.isConnected || !button.matches(":hover, :focus-visible")) return;
            const rect = button.getBoundingClientRect();
            tip.hidden = false;
            const { width, height } = tip.getBoundingClientRect();
            const gap = 6;
            const x = rect.left + (rect.width - width) / 2;
            tip.style.left = Math.max(gap, Math.min(x, window.innerWidth - width - gap)) + "px";
            tip.style.top = (rect.top >= height + gap * 2
                ? rect.top - height - gap : rect.bottom + gap) + "px";
        };

        const instant = button.matches(":focus-visible") || performance.now() < switchUntil.current;
        const timer = window.setTimeout(show, instant ? 0 : HOVER_DELAY);
        const listeners = new AbortController();
        const options = { capture: true, signal: listeners.signal };
        for (const event of ["scroll", "resize", "keydown", "pointerdown", "visibilitychange"]) {
            window.addEventListener(event, dismiss, options);
        }
        window.addEventListener("blur", dismiss, { signal: listeners.signal });
        return () => {
            listeners.abort();
            clearTimeout(timer);
            if (!tip.hidden) switchUntil.current = performance.now() + SWITCH_GRACE;
            tip.hidden = true;
        };
    }, [button, inert]);

    const Group = legend ? "span" : "div";
    return (
        <Group className={legend ? "move-action-icons" : "item-actions"} inert={inert}
            onPointerOver={event => {
                if (event.pointerType !== "touch" && !event.buttons) {
                    const next = (event.target as Element).closest<HTMLElement>(legend ? ".move-action-icon" : "button[aria-label]");
                    // Releasing pointer capture over the icon can fire another
                    // pointerover inside the same button after a click.
                    if (next && event.relatedTarget instanceof Node && next.contains(event.relatedTarget)) return;
                    setButton(next);
                }
            }}
            onClickCapture={dismiss}
            onPointerLeave={dismiss}
            onFocus={event => {
                if (event.target instanceof HTMLButtonElement && event.target.matches(":focus-visible")) {
                    setButton(event.target);
                }
            }}
            onBlur={dismiss}
        >
            {children}
            {button && !inert && createPortal(
                <div role="tooltip" className="clipboard-action-tip" ref={tipRef} hidden>
                    {button.getAttribute("aria-label")}
                </div>, document.body
            )}
        </Group>
    );
}
