import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { emitTo, listen } from "@tauri-apps/api/event";
import { Lock } from "lucide-react";
import ClipboardItemHeader from "./ClipboardItemHeader";
import { applyWindowTheme } from "../../../shared/lib/windowTheme";
import HtmlContent from "../../../shared/components/HtmlContent";
import ImagePreviewText from "./ImagePreviewText";
import { renderCodePreview } from "./CodePreview";
import { translations } from "../../../locales";
import type { CompactPreviewPayload, CompactPreviewReadyPayload } from "../lib/compactPreviewController";
import { toTauriLocalImageSrc } from "../../../shared/lib/localImageSrc";
import { getRichTextSnapshotDataUrl } from "../../../shared/lib/richTextSnapshot";

const translate = (key: string, language?: string) => {
    const k = key as keyof typeof translations["zh"];
    const table = (translations as any)[language ?? "en"];
    return (table && table[k]) || (translations as any).en[k] || key;
};

const RICH_IMAGE_FALLBACK_PREFIX = "<!--WINPASTE_RICH_IMAGE:";
const RICH_IMAGE_FALLBACK_SUFFIX = "-->";

const extractRichImageFallback = (html?: string): { cleanHtml?: string; imagePayload?: string } => {
    if (!html) return {};
    const start = html.lastIndexOf(RICH_IMAGE_FALLBACK_PREFIX);
    if (start < 0) return { cleanHtml: html };

    const markerStart = start + RICH_IMAGE_FALLBACK_PREFIX.length;
    const endRel = html.slice(markerStart).indexOf(RICH_IMAGE_FALLBACK_SUFFIX);
    if (endRel < 0) return { cleanHtml: html };

    const markerEnd = markerStart + endRel;
    const payload = html.slice(markerStart, markerEnd).trim();
    const cleanHtml = `${html.slice(0, start)}${html.slice(markerEnd + RICH_IMAGE_FALLBACK_SUFFIX.length)}`.trim();
    return {
        cleanHtml: cleanHtml || html,
        imagePayload: payload || undefined
    };
};

const resolveRichImageSrc = (payload: string): string | null => {
    const value = payload.trim();
    if (!value) return null;
    if (value.startsWith("data:image/")) return value;
    if (/^https?:\/\/asset\.localhost\//i.test(value)) return value;
    return toTauriLocalImageSrc(value);
};


const seekVideoPreviewFrame = (video: HTMLVideoElement | null) => {
    if (!video) return;
    const duration = video.duration;
    if (!Number.isFinite(duration) || duration <= 0) return;
    const maxSeek = Math.max(duration - 0.05, 0);
    if (maxSeek <= 0) return;
    const preferred = Math.min(duration * 0.1, 2);
    const target = Math.min(Math.max(preferred, 0.1), maxSeek);
    if (target <= 0) return;
    try {
        video.currentTime = target;
    } catch {
        // Ignore seek errors; the first frame remains a valid fallback.
    }
};

const applyTheme = (payload: CompactPreviewPayload) => {
    const root = document.documentElement;
    document.body.classList.add("compact-preview");
    root.classList.toggle("windows-11", !!payload.windows11);
    applyWindowTheme(payload.colorMode ?? "light", payload.showAppBorder !== false, payload.vibrancyEnabled !== false);
    root.style.setProperty("--clipboard-item-font-size", `${payload.clipboardItemFontSize ?? 13}px`);
    root.style.setProperty("--clipboard-tag-font-size", `${payload.clipboardTagFontSize ?? 11}px`);
};

const readCssPx = (name: string, fallback: number): number => {
    const raw = document.documentElement.style.getPropertyValue(name).trim();
    const value = raw ? Number.parseFloat(raw) : Number.NaN;
    return Number.isFinite(value) ? value : fallback;
};

const CompactPreviewWindow = () => {
    const [payload, setPayload] = useState<CompactPreviewPayload | null>(null);
    const [snapshotFailed, setSnapshotFailed] = useState(false);
    const [richImageFallbackFailed, setRichImageFallbackFailed] = useState(false);
    const containerRef = useRef<HTMLDivElement | null>(null);
    const contentRef = useRef<HTMLDivElement | null>(null);
    const richSnapshotImgRef = useRef<HTMLImageElement | null>(null);
    const richSnapshotFallbackTimerRef = useRef<number | null>(null);
    const requestIdRef = useRef(0);
    const lastEmittedSizeRef = useRef<{ width: number; height: number } | null>(null);
    const codePreview = useMemo(() => !payload || payload.masked ? null :
        renderCodePreview(payload.contentType, payload.content || payload.preview || "", "popover"), [payload]);

    const richImageFallbackSrc = useMemo(() => {
        if (codePreview || !payload || payload.contentType !== "rich_text" || !payload.htmlContent) return null;
        const { imagePayload } = extractRichImageFallback(payload.htmlContent);
        if (!imagePayload) return null;
        return resolveRichImageSrc(imagePayload);
    }, [payload, codePreview]);

    const richTextSnapshotSrc = useMemo(() => {
        if (codePreview || !payload || payload.contentType !== "rich_text" || !payload.htmlContent) return null;
        if (!payload.richTextSnapshotPreview) return null;
        const { cleanHtml } = extractRichImageFallback(payload.htmlContent);
        return getRichTextSnapshotDataUrl(cleanHtml || payload.htmlContent, {
            width: 560,
            maxHeight: 1200
        });
    }, [payload, codePreview]);

    const effectiveRichTextSnapshotSrc = snapshotFailed ? null : richTextSnapshotSrc;
    const effectiveRichImageFallbackSrc = richImageFallbackFailed ? null : richImageFallbackSrc;
    const useSnapshotPreviewImage = !effectiveRichImageFallbackSrc && !!effectiveRichTextSnapshotSrc;

    useEffect(() => {
        let cancelled = false;
        const offClear = listen<number>("compact-preview-clear", ({ payload: id }) => {
            if (id !== requestIdRef.current) return;
            setPayload(null);
        });
        const setupPromise = (async () => {
            try {
                const off = await listen<CompactPreviewPayload>("compact-preview-update", (event) => {
                    if (cancelled) return;
                    containerRef.current?.style.removeProperty("--media-card-width");
                    containerRef.current?.style.removeProperty("--media-height");
                    setPayload(event.payload);
                    if (event.payload.requestId) {
                        requestIdRef.current = event.payload.requestId;
                    }
                    const root = document.documentElement;
                    if (event.payload.maxWidth) {
                        root.style.setProperty("--preview-max-width", `${event.payload.maxWidth}px`);
                    }
                    if (event.payload.maxHeight) {
                        root.style.setProperty("--preview-max-height", `${event.payload.maxHeight}px`);
                    }
                    if (event.payload.mediaMaxWidth) {
                        root.style.setProperty("--preview-media-max-width", `${event.payload.mediaMaxWidth}px`);
                    }
                    if (event.payload.mediaMaxHeight) {
                        root.style.setProperty("--preview-media-max-height", `${event.payload.mediaMaxHeight}px`);
                    }
                    if (event.payload.minWidth) {
                        root.style.setProperty("--preview-min-width", `${event.payload.minWidth}px`);
                    }
                    applyTheme(event.payload);
                });
                if (cancelled) {
                    off();
                    return () => {};
                }
                emitTo("main", "compact-preview-mounted", true).catch(() => {});
                return off;
            } catch {
                return () => {};
            }
        })();

        return () => {
            cancelled = true;
            offClear.then(off => off()).catch(() => {});
            setupPromise.then((off) => off());
        };
    }, []);

    const measure = useCallback((allowPlaceholder = false) => {
        const container = containerRef.current;
        if (!container || container.dataset.request !== String(requestIdRef.current)) return;

        const maxWidth = readCssPx("--preview-max-width", 560);
        const maxHeight = readCssPx("--preview-max-height", 560);
        // The source icon also lives in the window. Only measure media inside
        // the content area, independent of the initial 1 × 1 native window.
        const content = contentRef.current;
        if (content && container.classList.contains("compact-preview-media")) {
            const media = content.querySelector<HTMLImageElement | HTMLVideoElement>("img, video");
            const nw = media instanceof HTMLVideoElement ? media.videoWidth : media?.naturalWidth;
            const nh = media instanceof HTMLVideoElement ? media.videoHeight : media?.naturalHeight;
            // Do not display a placeholder before the real image dimensions arrive.
            if (media && (!nw || !nh) && !allowPlaceholder) return;
            if (nw && nh) {
                const shell = container.getBoundingClientRect();
                const box = content.getBoundingClientRect();
                const chromeX = shell.width - box.width;
                const chromeY = shell.height - box.height;
                const hasOcr = !!container.querySelector(".preview-ocr");
                const maxCardWidth = Math.min(maxWidth, readCssPx("--preview-media-max-width", 520));
                const availableWidth = Math.max(1, maxCardWidth - chromeX);
                const availableHeight = Math.max(1, Math.min(maxHeight - chromeY, readCssPx("--preview-media-max-height", 360)));
                const scale = Math.min(hasOcr ? 2 : 1, availableWidth / nw, availableHeight / nh);
                const cardWidth = Math.min(maxCardWidth, Math.max(hasOcr ? 344 : 260, Math.ceil(nw * scale + chromeX)));
                container.style.setProperty("--media-card-width", `${cardWidth}px`);
                container.style.setProperty("--media-height", `${Math.max(1, Math.round(nh * scale))}px`);
            }
        }

        // The final DOM size includes header, insets, and OCR at the current
        // font size. No separate native-window padding or fixed OCR offsets.
        const rect = container.getBoundingClientRect();
        if (rect.width < 40 || rect.height < 40) return;
        const width = Math.min(Math.ceil(rect.width), maxWidth);
        const height = Math.min(Math.ceil(rect.height), maxHeight);

        const last = lastEmittedSizeRef.current;
        if (last && last.width === width && last.height === height) return;
        lastEmittedSizeRef.current = { width, height };

        // Hidden WebView2 windows can suspend animation frames. Send intrinsic
        // CSS dimensions immediately, without resizing or reading the old HWND.
        const ready: CompactPreviewReadyPayload = { requestId: requestIdRef.current, width, height };
        void emitTo("main", "compact-preview-ready", ready).catch(() => {});
    }, []);

    const requestResize = useCallback(() => measure(), [measure]);

    useLayoutEffect(() => {
        if (!payload) return;
        lastEmittedSizeRef.current = null;
        const observer = new ResizeObserver(requestResize);
        if (containerRef.current) observer.observe(containerRef.current);
        if (contentRef.current) observer.observe(contentRef.current);
        requestResize();
        const fallback = lastEmittedSizeRef.current ? undefined : window.setTimeout(() => {
            if (!lastEmittedSizeRef.current) measure(true);
        }, 160);
        return () => {
            observer.disconnect();
            window.clearTimeout(fallback);
        };
    }, [payload, requestResize, measure]);

    useEffect(() => {
        setSnapshotFailed(false);
        setRichImageFallbackFailed(false);
    }, [payload?.content, payload?.htmlContent, payload?.richTextSnapshotPreview]);

    useEffect(() => {
        if (richSnapshotFallbackTimerRef.current) {
            window.clearTimeout(richSnapshotFallbackTimerRef.current);
            richSnapshotFallbackTimerRef.current = null;
        }
        if (!useSnapshotPreviewImage) return;

        richSnapshotFallbackTimerRef.current = window.setTimeout(() => {
            const img = richSnapshotImgRef.current;
            if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) {
                setSnapshotFailed(true);
            }
        }, 700);

        return () => {
            if (richSnapshotFallbackTimerRef.current) {
                window.clearTimeout(richSnapshotFallbackTimerRef.current);
                richSnapshotFallbackTimerRef.current = null;
            }
        };
    }, [useSnapshotPreviewImage, effectiveRichTextSnapshotSrc, payload?.content, payload?.htmlContent]);

    const content = useMemo(() => {
        if (!payload) return null;
        // 敏感条目(隐私保护开启、未点眼睛解锁):只显示遮罩提示,
        // payload 里本来就没有任何明文内容。
        if (payload.masked) {
            return (
                <div className="compact-preview-masked">
                    <Lock size={18} />
                    <span>{translate("hidden", payload.language)}</span>
                </div>
            );
        }
        if (codePreview) return codePreview;
        if (payload.contentType === "image") {
            const src = payload.content.startsWith("data:")
                ? payload.content
                : (toTauriLocalImageSrc(payload.content) || payload.content);
            return (
                <img
                    src={src}
                    alt="preview"
                    onLoad={requestResize}
                />
            );
        }
        if (payload.contentType === "video") {
            const src = payload.content.startsWith("data:")
                ? payload.content
                : (toTauriLocalImageSrc(payload.content) || payload.content);
            return (
                <video
                    src={src}
                    preload="metadata"
                    muted
                    playsInline
                    onLoadedMetadata={(e) => {
                        seekVideoPreviewFrame(e.currentTarget);
                        requestResize();
                    }}
                />
            );
        }
        if (payload.contentType === "rich_text" && payload.htmlContent) {
            if (effectiveRichImageFallbackSrc) {
                return (
                    <img
                        src={effectiveRichImageFallbackSrc}
                        alt="rich text preview"
                        onLoad={requestResize}
                        onError={() => setRichImageFallbackFailed(true)}
                    />
                );
            }
            if (effectiveRichTextSnapshotSrc) {
                return (
                    <img
                        ref={richSnapshotImgRef}
                        src={effectiveRichTextSnapshotSrc}
                        alt="rich text snapshot preview"
                        onLoad={() => {
                            if (richSnapshotFallbackTimerRef.current) {
                                window.clearTimeout(richSnapshotFallbackTimerRef.current);
                                richSnapshotFallbackTimerRef.current = null;
                            }
                            requestResize();
                        }}
                        onError={() => {
                            if (richSnapshotFallbackTimerRef.current) {
                                window.clearTimeout(richSnapshotFallbackTimerRef.current);
                                richSnapshotFallbackTimerRef.current = null;
                            }
                            setSnapshotFailed(true);
                        }}
                        style={{ width: "100%", maxWidth: "100%", height: "auto", display: "block", borderRadius: "4px" }}
                    />
                );
            }
            const { cleanHtml } = extractRichImageFallback(payload.htmlContent);
            return (
                <HtmlContent
                    className="rich-text-preview"
                    htmlContent={cleanHtml || payload.htmlContent}
                    fallbackText={payload.preview || payload.content}
                    eager
                    style={{
                        maxHeight: "none",
                        overflow: "visible",
                        fontSize: "var(--clipboard-item-font-size)",
                        lineHeight: "1.5"
                    }}
                />
            );
        }
        return payload.content || payload.preview || "";
    }, [payload, codePreview, effectiveRichImageFallbackSrc, effectiveRichTextSnapshotSrc, requestResize]);

    if (!payload) return null;
    const isMedia = !payload.masked && (payload.contentType === "image" || payload.contentType === "video" || !!effectiveRichImageFallbackSrc);
    const reportPointer = (inside: boolean) => {
        void emitTo("main", "compact-preview-pointer", { id: payload.requestId, inside }).catch(() => {});
    };
    const classes = ["app-container", "compact-preview-window",
        isMedia && "compact-preview-media", payload.masked && "compact-preview-sensitive"
    ].filter(Boolean).join(" ");

    return (
        <div className="compact-preview-root"
            onMouseEnter={() => reportPointer(true)} onMouseLeave={() => reportPointer(false)}>
            <div ref={containerRef} data-request={payload.requestId} className={classes}>
                <div className="preview-sheet" role="group" aria-label={translate(`type_${payload.contentType}`, payload.language)}>
                    <ClipboardItemHeader sourceApp={payload.sourceApp} sourceAppIcon={payload.sourceAppIcon}
                        contentType={payload.contentType} timestamp={payload.timestamp} language={payload.language} pinned={payload.pinned} />
                    <div ref={contentRef} className="popover-content" key={payload.requestId}>{content}</div>
                    {!payload.masked && payload.contentType === "image" && payload.entryId != null && (
                        <ImagePreviewText key={`ocr-${payload.requestId}`} id={payload.entryId} t={key => translate(key, payload.language)} />
                    )}
                </div>
            </div>
        </div>
    );
};

export default CompactPreviewWindow;
