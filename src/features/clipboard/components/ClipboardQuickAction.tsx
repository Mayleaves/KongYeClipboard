import { useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emitTo } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Link, ScanText } from "lucide-react";
import { useUIStore } from "../../../shared/store/uiStore";
import type { ClipboardEntry } from "../../../shared/types";

const truncation = "... [Truncated for speed]";

function webAddress(content: string) {
    const value = content.trim();
    if (!/^(https?:\/\/|www\.)[^\s/\\]/i.test(value) || /[\s\\]/.test(value)) return null;
    try {
        const url = new URL(/^www\./i.test(value) ? "https://" + value : value);
        return url.hostname ? url.href : null;
    } catch {
        return null;
    }
}

export default function ClipboardQuickAction({ item, t }: {
    item: ClipboardEntry;
    t: (key: string) => string;
}) {
    const press = useRef<{ x: number; y: number } | null>(null);
    const isImage = item.content_type === "image";
    const truncated = !isImage && item.content.endsWith(truncation);
    if (!isImage) {
        if (!["url", "link", "text", "rich_text"].includes(item.content_type)) return null;
        if (!webAddress(truncated ? item.content.slice(0, -truncation.length) : item.content)) return null;
    }

    const label = t(isImage ? "recognize_image" : "open_link");
    const activate = async () => {
        if (isImage) {
            useUIStore.getState().setOcrEntryId(item.id);
            return;
        }
        try {
            const content = truncated ? await invoke<string>("get_clipboard_content", { id: item.id }) : item.content;
            const url = webAddress(content);
            if (!url) throw new Error("Invalid URL");
            await openUrl(url);
        } catch {
            void emitTo("main", "toast", t("open_link_failed")).catch(() => {});
            return;
        }
        if (!useUIStore.getState().isWindowPinned) {
            void invoke("hide_window_cmd", { restoreFocus: false }).catch(console.error);
        }
    };

    return (
        <button
            className="btn-icon"
            type="button"
            title={label}
            aria-label={label}
            onPointerDown={e => {
                if (e.button !== 0) return;
                press.current = { x: e.clientX, y: e.clientY };
                e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={e => {
                const start = press.current;
                if (start && Math.hypot(e.clientX - start.x, e.clientY - start.y) >= 5) press.current = null;
            }}
            onPointerCancel={() => { press.current = null; }}
            onClick={e => {
                e.stopPropagation();
                if (e.detail > 0 && !press.current) return;
                press.current = null;
                void activate();
            }}
        >
            {isImage ? <ScanText size={13} /> : <Link size={13} />}
        </button>
    );
}
