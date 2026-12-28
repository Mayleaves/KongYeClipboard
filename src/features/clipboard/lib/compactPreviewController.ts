import { listen } from "@tauri-apps/api/event";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import {
    PhysicalPosition,
    PhysicalSize,
    currentMonitor,
    getCurrentWindow,
    monitorFromPoint
} from "@tauri-apps/api/window";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useSettingsStore } from "../../../shared/store/settingsStore";
import type { Locale } from "../../../shared/types";

export type CompactPreviewPayload = {
    entryId?: number;
    contentType: string;
    content: string;
    preview?: string;
    htmlContent?: string;
    sourceApp?: string;
    sourceAppIcon?: string | null;
    showTypeBadge?: boolean;
    pinned?: boolean;
    timestamp?: number;
    language?: Locale;
    vibrancyEnabled?: boolean;
    windowShadowEnabled?: boolean;
    windows10?: boolean;
    windows11?: boolean;
    colorMode?: "light" | "dark";
    richTextSnapshotPreview?: boolean;
    /** 敏感条目未解锁时为 true:预览窗只显示遮罩,payload 里不带任何明文内容 */
    masked?: boolean;
    clipboardItemFontSize?: number;
    clipboardTagFontSize?: number;
    maxWidth?: number;
    maxHeight?: number;
    mediaMaxWidth?: number;
    mediaMaxHeight?: number;
    minWidth?: number;
    requestId?: number;
};

export type CompactPreviewReadyPayload = {
    requestId: number;
    width: number;
    height: number;
};

export type CompactPreviewAnchor = {
    clientX: number;
    clientY: number;
    screenX: number;
    screenY: number;
    itemRect: {
        left: number;
        top: number;
        width: number;
        height: number;
    };
};

type PhysicalRect = {
    left: number;
    top: number;
    width: number;
    height: number;
    right: number;
    bottom: number;
};

type PlacementArea = PhysicalRect;

const PREVIEW_WINDOW_LABEL = "compact-preview";
const MOUNT_TIMEOUT_MS = 2500;
const READY_TIMEOUT_MS = 2000;
const LIFE_CYCLE_EVENTS = ["tauri://hide", "tauri://close-requested", "tauri://destroyed", "window-hidden"];

const setIgnoreBlurSafe = (ignore: boolean) => {
    invoke("set_ignore_blur", { ignore }).catch(() => {});
};

// tao 的 setAlwaysOnTop 是 diff 驱动的:窗口已经是 topmost 时是空操作,
// 无法把窗口重新抬到 topmost 带最上层(会被主面板/其它置顶窗口永久盖住)。
// 必须走一次 Win32 SetWindowPos(NOTOPMOST -> TOPMOST)。
const raisePreviewWindowTopmost = async (): Promise<void> => {
    try {
        await invoke("raise_window_topmost", { label: PREVIEW_WINDOW_LABEL });
    } catch {
        // 尽力而为;失败时退化为原有的 topmost 标志(至少不改变现状)。
        try {
            await WebviewWindow.getByLabel(PREVIEW_WINDOW_LABEL).then((w) => w?.setAlwaysOnTop(true));
        } catch {}
    }
};

const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

export const computePreviewPlacement = (
    anchor: PhysicalRect,
    preview: { width: number; height: number },
    area: PlacementArea,
    gap: number,
    margin: number
): { x: number; y: number; placement: "left" | "right" | "top" | "bottom" } => {
    // Floating-UI style placement: prefer sides, flip to the other side, then fall back vertically.
    const minX = area.left + margin;
    const minY = area.top + margin;
    const maxX = area.right - margin;
    const maxY = area.bottom - margin;

    const clampX = (x: number) => clamp(x, minX, Math.max(minX, maxX - preview.width));
    const clampY = (y: number) => clamp(y, minY, Math.max(minY, maxY - preview.height));
    const fits = (x: number, y: number) =>
        x >= minX && y >= minY && x + preview.width <= maxX && y + preview.height <= maxY;

    const centerX = clampX(anchor.left + Math.round((anchor.width - preview.width) / 2));
    const centerY = clampY(anchor.top + Math.round((anchor.height - preview.height) / 2));
    const rightSpace = area.right - anchor.right;
    const leftSpace = anchor.left - area.left;
    const bottomSpace = area.bottom - anchor.bottom;
    const topSpace = anchor.top - area.top;

    const primaryHorizontal: "left" | "right" = rightSpace >= leftSpace ? "right" : "left";
    const secondaryHorizontal: "left" | "right" = primaryHorizontal === "right" ? "left" : "right";
    const primaryVertical: "bottom" | "top" = bottomSpace >= topSpace ? "bottom" : "top";
    const secondaryVertical: "bottom" | "top" = primaryVertical === "bottom" ? "top" : "bottom";

    const horizontalCandidate = (placement: "left" | "right") => ({
        placement,
        x:
            placement === "right"
                ? anchor.right + gap
                : anchor.left - preview.width - gap,
        y: centerY
    });

    const verticalCandidate = (placement: "bottom" | "top") => ({
        placement,
        x: centerX,
        y:
            placement === "bottom"
                ? anchor.bottom + gap
                : anchor.top - preview.height - gap
    });

    const candidates = [
        horizontalCandidate(primaryHorizontal),
        horizontalCandidate(secondaryHorizontal),
        verticalCandidate(primaryVertical),
        verticalCandidate(secondaryVertical)
    ];

    for (const candidate of candidates) {
        if (fits(candidate.x, candidate.y)) return candidate;
    }

    const fallback = candidates[0];
    return {
        ...fallback,
        x: clampX(fallback.x),
        y: clampY(fallback.y)
    };
};

class CompactPreviewController {
    private ignoreBlurActive = false;
    private window: WebviewWindow | null = null;
    private creating = false;
    private creationPromise: Promise<WebviewWindow | null> | null = null;
    private mounted = false;
    private mountedPromise: Promise<boolean> | null = null;
    private mountedWaiters: Array<(ok: boolean) => void> = [];
    private mountedListenerPromise: Promise<UnlistenFn | null> | null = null;
    private listenersReady: Promise<void> | null = null;
    private readyListenerPromise: Promise<UnlistenFn | null> | null = null;
    private placement = Promise.resolve();
    private shown = false;
    private pending: { generation: number;
        geometry?: { anchorRect: PhysicalRect; area: PlacementArea; scale: number } } | null = null;
    private owner: string | null = null;
    private generation = 0;
    private requestSeq = 0;
    private readyRequestId = 0;
    private readyWaiters = new Map<number, { resolve: (size: { width: number; height: number } | null) => void }>();
    private hover: { owner: string; start: (current: () => boolean) => void } | null = null;
    private hoverTimer: ReturnType<typeof setTimeout> | null = null;
    private hoverVersion = 0;
    private resumeHoverAt = 0;
    private leaveTimer: ReturnType<typeof setTimeout> | null = null;

    keepOpen(owner?: string) {
        if (owner && owner !== this.owner) return;
        if (this.leaveTimer) clearTimeout(this.leaveTimer);
        this.leaveTimer = null;
    }

    // Allow crossing the gap to scroll the preview or copy recognized text.
    leave(owner?: string) {
        if (owner) this.cancelHover(owner);
        if (!this.pending || (owner && owner !== this.owner)) return;
        // Nothing to cross over to during a cold start. Invalidate the
        // request now so a late mount cannot flash after the pointer left.
        if (!this.shown) {
            void this.hide(owner);
            return;
        }
        this.keepOpen();
        this.leaveTimer = setTimeout(() => void this.hide(owner), 220);
    }

    private setIgnoreBlur(ignore: boolean) {
        if (this.ignoreBlurActive === ignore) return;
        this.ignoreBlurActive = ignore;
        setIgnoreBlurSafe(ignore);
    }

    private async ensureMountedListener(): Promise<void> {
        if (this.mounted) return;
        if (this.mountedListenerPromise) { await this.mountedListenerPromise; return; }
        this.mountedListenerPromise = listen("compact-preview-mounted", () => {
            this.mounted = true;
            const waiters = this.mountedWaiters.splice(0);
            waiters.forEach((resolve) => resolve(true));
        })
            .then((unlisten) => unlisten)
            .catch(() => null);
        await this.mountedListenerPromise;
    }

    private async ensureReadyListener(): Promise<void> {
        if (this.readyListenerPromise) { await this.readyListenerPromise; return; }
        this.readyListenerPromise = (async () => {
            const unlisteners: UnlistenFn[] = [];
            try {
                const offReady = await listen<CompactPreviewReadyPayload>("compact-preview-ready", (event) => {
                    const payload = event.payload;
                    if (!payload || payload.width <= 0 || payload.height <= 0) return;
                    this.acceptSize(payload.requestId, { width: payload.width, height: payload.height });
                });
                unlisteners.push(offReady);
                unlisteners.push(await listen<{ id: number; inside: boolean }>("compact-preview-pointer", ({ payload }) => {
                    if (payload.id !== this.readyRequestId) return;
                    if (payload.inside) this.keepOpen();
                    else this.leave();
                }));
            } catch {
                // Ignore listener failures; the controller falls back to the legacy event below.
            }
            return () => unlisteners.forEach((off) => off());
        })();
        await this.readyListenerPromise;
    }

    private acceptSize(requestId: number, size: { width: number; height: number }) {
        if (requestId !== this.readyRequestId || !this.pending) return;

        const waiter = this.readyWaiters.get(requestId);
        if (waiter) {
            this.readyWaiters.delete(requestId);
            waiter.resolve(size);
            return;
        }

        const pending = this.pending;
        if (pending && pending.generation === this.generation) {
            void this.placeAndShow(size, pending.generation).catch(() => {});
        }
    }

    private async ensureLifecycleListeners(): Promise<void> {
        if (this.listenersReady) return this.listenersReady;
        this.listenersReady = (async () => {
            await Promise.all(
                LIFE_CYCLE_EVENTS.map(async (eventName) => {
                    try {
                        await listen(
                            eventName,
                            () => {
                                void this.hide();
                            },
                            { target: { kind: "Window", label: "main" } }
                        );
                    } catch {
                        // The window may already be closed; ignore listener failures.
                    }
                })
            );
        })();
        await this.listenersReady;
    }

    private async armDestroyedReset(previewWindow: WebviewWindow) {
        // The backend may destroy this window out from under the controller
        // (e.g. lightweight-mode teardown destroys transient webviews to
        // release WebView2). Drop the cached handle so the next show()
        // recreates the preview instead of emitting into a dead window.
        try {
            await previewWindow.once("tauri://destroyed", () => {
                if (this.window === previewWindow) {
                    this.window = null;
                    this.shown = false;
                    this.mounted = false;
                    this.mountedPromise = null;
                }
            });
        } catch {
            // Listener registration can fail if the backend already closed it.
        }
    }

    private async tryReuseExistingWindow(): Promise<WebviewWindow | null> {
        try {
            const existing = await WebviewWindow.getByLabel(PREVIEW_WINDOW_LABEL);
            if (!existing) return null;
            this.window = existing;
            this.mounted = true;
            this.mountedPromise = Promise.resolve(true);
            try { await existing.setIgnoreCursorEvents(false); } catch {}
            try { await existing.setAlwaysOnTop(true); } catch {}
            await this.armDestroyedReset(existing);
            return existing;
        } catch {
            return null;
        }
    }

    private async recreatePreviewWindow(): Promise<WebviewWindow | null> {
        this.shown = false;
        const old = this.window;
        if (old) {
            try { await old.destroy(); } catch {}
        }
        // 缓存句柄失效时,按 label 兜底清掉残留窗口,避免新窗口因 label 冲突创建失败。
        try {
            const zombie = await WebviewWindow.getByLabel(PREVIEW_WINDOW_LABEL);
            if (zombie && zombie !== old) {
                try { await zombie.destroy(); } catch {}
            }
        } catch {}
        this.window = null;
        this.mounted = false;
        this.mountedPromise = null;
        return this.ensureWindow();
    }

    private async ensureWindow(): Promise<WebviewWindow | null> {
        if (this.creationPromise) return this.creationPromise;
        if (this.window) return this.window;
        if (this.creating) return null;

        this.creating = true;
        this.creationPromise = (async () => {
            try {
                const reused = await this.tryReuseExistingWindow();
                if (reused) return reused;

                const previewWindow = new WebviewWindow(PREVIEW_WINDOW_LABEL, {
                    url: "index.html?window=compact-preview",
                    // Created hidden. The first visible frame uses the final
                    // position and dimensions from position_compact_preview.
                    width: 360,
                    height: 120,
                    decorations: false,
                    transparent: true,
                    resizable: false,
                    skipTaskbar: true,
                    alwaysOnTop: true,
                    visible: false,
                    focus: false,
                    focusable: false,
                    shadow: false
                });
                this.window = previewWindow;
                this.mounted = false;
                this.mountedPromise = null;

                const created = await new Promise<boolean>((resolve) => {
                    const timeout = setTimeout(() => resolve(false), MOUNT_TIMEOUT_MS);
                    previewWindow.once("tauri://created", () => {
                        clearTimeout(timeout);
                        resolve(true);
                    });
                    previewWindow.once("tauri://error", () => {
                        clearTimeout(timeout);
                        resolve(false);
                    });
                });

                if (!created) {
                    this.window = null;
                    const reusedAfterFailure = await this.tryReuseExistingWindow();
                    if (reusedAfterFailure) return reusedAfterFailure;
                    return null;
                }

                await this.armDestroyedReset(previewWindow);
                return previewWindow;
            } catch {
                this.window = null;
                return null;
            } finally {
                this.creating = false;
                this.creationPromise = null;
            }
        })();
        return this.creationPromise;
    }

    private waitForMounted(): Promise<boolean> {
        if (this.mounted) return Promise.resolve(true);
        if (this.mountedPromise) return this.mountedPromise;
        this.mountedPromise = new Promise<boolean>((resolve) => {
            let timeout: ReturnType<typeof setTimeout> | null = setTimeout(() => {
                const waiters = this.mountedWaiters.splice(0);
                waiters.forEach((waiter) => waiter(false));
                this.mountedPromise = null;
            }, MOUNT_TIMEOUT_MS);
            this.mountedWaiters.push((ok) => {
                if (timeout) {
                    clearTimeout(timeout);
                    timeout = null;
                }
                resolve(ok);
            });
        });
        return this.mountedPromise;
    }

    private waitForReady(
        requestId: number,
        timeoutMs: number = READY_TIMEOUT_MS
    ): Promise<{ width: number; height: number } | null> {
        return new Promise((resolve) => {
            const timeout = setTimeout(() => {
                this.readyWaiters.delete(requestId);
                resolve(null);
            }, timeoutMs);
            this.readyWaiters.set(requestId, {
                resolve: (size) => {
                    clearTimeout(timeout);
                    resolve(size);
                }
            });
        });
    }

    private async resolveAnchorPhysical(
        anchor: CompactPreviewAnchor,
        scale: number,
        appWindow: ReturnType<typeof getCurrentWindow>
    ): Promise<PhysicalRect> {
        // getBoundingClientRect is CSS px; Tauri position/size APIs are physical px.
        const width = Math.max(1, Math.round(anchor.itemRect.width * scale));
        const height = Math.max(1, Math.round(anchor.itemRect.height * scale));

        try {
            const inner = await appWindow.innerPosition();
            const left = Math.round(inner.x + anchor.itemRect.left * scale);
            const top = Math.round(inner.y + anchor.itemRect.top * scale);
            return { left, top, width, height, right: left + width, bottom: top + height };
        } catch {
            try {
                const outer = await appWindow.outerPosition();
                const left = Math.round(outer.x + anchor.itemRect.left * scale);
                const top = Math.round(outer.y + anchor.itemRect.top * scale);
                return { left, top, width, height, right: left + width, bottom: top + height };
            } catch {
                const left = Math.round((anchor.screenX - anchor.clientX + anchor.itemRect.left) * scale);
                const top = Math.round((anchor.screenY - anchor.clientY + anchor.itemRect.top) * scale);
                return { left, top, width, height, right: left + width, bottom: top + height };
            }
        }
    }

    private async findAnchorMonitor(anchor: PhysicalRect) {
        try {
            const monitor = await monitorFromPoint(
                Math.round(anchor.left + anchor.width / 2),
                Math.round(anchor.top + anchor.height / 2)
            );
            if (monitor) return monitor;
        } catch {
            // Fall through to currentMonitor below.
        }
        return currentMonitor();
    }

    private placeAndShow(
        size: { width: number; height: number },
        generation: number
    ): Promise<void> {
        const latest = () => generation === this.generation && !!this.pending;
        // Keep late media measurements in order. Discard jobs belonging to a
        // previous card before they can move or show the shared window.
        const place = this.placement.then(async () => {
            const preview = this.window;
            const geometry = this.pending?.geometry;
            if (!preview || !geometry || !latest()) return;
            const { anchorRect, area, scale } = geometry;
            const margin = Math.max(8, Math.round(12 * scale));
            const bounded = {
                width: Math.min(Math.ceil(size.width * scale), Math.max(1, area.width - margin * 2)),
                height: Math.min(Math.ceil(size.height * scale), Math.max(1, area.height - margin * 2))
            };
            const { x, y } = computePreviewPlacement(anchorRect, bounded, area, Math.round(14 * scale), margin);
            try {
                await invoke("position_compact_preview", { x, y, ...bounded });
            } catch {
                if (!latest()) return;
                await preview.setPosition(new PhysicalPosition(x, y));
                if (!latest()) return;
                await preview.setSize(new PhysicalSize(bounded.width, bounded.height));
            }
            if (!latest() || this.shown) return;
            this.setIgnoreBlur(true);
            try {
                await preview.show();
                if (!latest()) {
                    if (!this.pending) await preview.hide();
                    else await this.hideIfPanelHidden();
                    return;
                }
                this.shown = true;
                await raisePreviewWindowTopmost();
            } finally {
                this.setIgnoreBlur(false);
            }
        });
        this.placement = place.catch(() => {});
        return place;
    }

    /**
     * #54:show()/setSize() 落地之后才发现流程已过期时,预览窗可能刚好是在
     * hide() 之后才被 show() 拉起来的 —— 它成了桌面上唯一可见的窗口。
     *
     * 光看"过期"无法判断能不能关:上次修复因此选择不动它(怕误伤接管它的
     * 新流程)。但"主面板是否可见"可以作为判据 —— 悬停预览的前提就是面板
     * 可见,面板都不可见了不可能有新的预览流程启动,所以此时关掉绝不会
     * 打断别人。真正接管流程的新情况也会在面板可见时才继续,不受影响。
     */
    private async hideIfPanelHidden(): Promise<void> {
        try {
            const panelVisible = await getCurrentWindow().isVisible();
            if (panelVisible) return;
            const previewWindow = this.window;
            if (previewWindow) await previewWindow.hide();
        } catch {
            // 面板可见性查不到就保持原样:大不了残留一次,不要在正常路径上加风险
        }
    }

    async prepareForPanel() {
        if (this.window || this.creationPromise) return;
        if (await getCurrentWindow().isVisible()) await this.warmUp();
    }

    beginHover(owner: string, start: (current: () => boolean) => void) {
        this.keepOpen(owner);
        this.hover = { owner, start };
        if (!this.window) void this.warmUp().catch(() => {});
        this.scheduleHover();
    }

    private cancelHover(owner?: string) {
        if (owner && this.hover?.owner !== owner) return;
        if (this.hoverTimer !== null) clearTimeout(this.hoverTimer);
        this.hoverTimer = null;
        this.hover = null;
        this.hoverVersion++;
    }

    private scheduleHover() {
        const hover = this.hover;
        if (!hover) return;
        if (this.hoverTimer !== null) clearTimeout(this.hoverTimer);
        // Invalidate slow image loads as soon as a new wheel event arrives.
        const version = ++this.hoverVersion;
        const delay = Math.max(this.shown ? 55 : 100, this.resumeHoverAt - performance.now());
        this.hoverTimer = setTimeout(() => {
            this.hoverTimer = null;
            if (version === this.hoverVersion) hover.start(() => version === this.hoverVersion);
        }, delay);
    }

    // Wheel also fires at the ends of the list. Scroll covers inertia and
    // virtual rows moving underneath an otherwise stationary pointer.
    pauseForScroll() {
        this.resumeHoverAt = performance.now() + 500;
        if (this.pending || this.shown || this.owner) void this.dismiss();
        this.scheduleHover();
    }

    private async warmUp() {
        await Promise.all([this.ensureMountedListener(), this.ensureReadyListener(), this.ensureLifecycleListeners()]);
        return this.ensureWindow();
    }

    async show(anchor: CompactPreviewAnchor, payload: CompactPreviewPayload, owner?: string): Promise<void> {
        this.keepOpen();
        const generation = ++this.generation;
        const requestId = ++this.requestSeq;
        this.pending = { generation };
        this.owner = owner ?? null;
        this.readyRequestId = requestId;
        const previewWindow = await this.warmUp();
        if (!previewWindow || generation !== this.generation || !this.pending) return;

        await this.waitForMounted();
        if (generation !== this.generation || !this.pending) return;

        const appWindow = getCurrentWindow();
        const scale = await appWindow.scaleFactor();
        const anchorRect = await this.resolveAnchorPhysical(anchor, scale, appWindow);
        const monitor = await this.findAnchorMonitor(anchorRect);
        const rawWorkArea = monitor?.workArea ?? monitor;
        const boundsPayload: Partial<CompactPreviewPayload> = {};
        if (generation !== this.generation || !this.pending) return;
        if (rawWorkArea) {
            const targetScale = monitor?.scaleFactor ?? scale;
            this.pending.geometry = {
                scale: targetScale, anchorRect,
                area: {
                    left: rawWorkArea.position.x, top: rawWorkArea.position.y,
                    width: rawWorkArea.size.width, height: rawWorkArea.size.height,
                    right: rawWorkArea.position.x + rawWorkArea.size.width,
                    bottom: rawWorkArea.position.y + rawWorkArea.size.height
                }
            };
            const maxWidth = Math.max(280, Math.min(560, Math.floor((rawWorkArea.size.width / targetScale) * 0.6)));
            const maxHeight = Math.max(240, Math.min(620, Math.floor((rawWorkArea.size.height / targetScale) * 0.8)));
            const mediaMaxWidth = Math.max(260, Math.min(520, maxWidth));
            const mediaMaxHeight = payload.contentType === "image"
                ? Math.max(64, Math.min(420, maxHeight - 168))
                : Math.max(120, Math.min(360, maxHeight - 80));
            const minWidth = Math.max(280, Math.min(360, Math.floor(maxWidth * 0.7)));
            Object.assign(boundsPayload, {
                maxWidth,
                maxHeight,
                mediaMaxWidth,
                mediaMaxHeight,
                minWidth
            });
        }

        // Read the requested settings again on retry. The main window can be
        // temporarily opaque while waiting for its own native backdrop.
        const preview = (id: number) => {
            const classes = document.documentElement.classList;
            const { windowShadowEnabled, vibrancyEnabled, showTypeBadge } = useSettingsStore.getState();
            return {
                ...payload,
                ...boundsPayload,
                requestId: id,
                showTypeBadge,
                windowShadowEnabled,
                vibrancyEnabled,
                windows10: classes.contains("windows-10"),
                windows11: classes.contains("windows-11")
            };
        };
        const sizePromise = this.waitForReady(requestId, 700);
        let emitOk = true;
        try {
            await previewWindow.emitTo(PREVIEW_WINDOW_LABEL, "compact-preview-update", preview(requestId));
        } catch {
            emitOk = false;
            this.window = null;
            this.mounted = false;
            this.mountedPromise = null;
            console.warn("[compact-preview] update emit failed; recreating preview window");
        }

        const size = emitOk ? await sizePromise : null;
        if (generation !== this.generation || !this.pending) return;
        if (!size && generation === this.generation && this.pending) {
            // A reused window may still be running the old preview protocol.
            // Recreate it once so the new component gets a chance to report its size.
            const freshWindow = await this.recreatePreviewWindow();
            if (freshWindow && generation === this.generation && this.pending) {
                await this.waitForMounted();
                if (generation !== this.generation || !this.pending) return;
                const retryRequestId = ++this.requestSeq;
                this.readyRequestId = retryRequestId;
                const retryPromise = this.waitForReady(retryRequestId, 1500);
                try {
                    await freshWindow.emitTo(PREVIEW_WINDOW_LABEL, "compact-preview-update", preview(retryRequestId));
                } catch {
                    // Fall through to the default-size fallback below.
                }
                const retrySize = await retryPromise;
                if (retrySize && generation === this.generation && this.pending) {
                    try {
                        await this.placeAndShow(retrySize, generation);
                    } catch {
                        this.window = null;
                        this.mounted = false;
                        this.mountedPromise = null;
                    }
                    return;
                }
            }
            // The hidden preview window can report 0/1 physical px on some WebView2
            // versions. Show a sane default first, then let the next ready event
            // reposition once the real size is known.
            try {
                await this.placeAndShow({
                    width: 320, height: 220
                }, generation);
            } catch {
                this.window = null;
                this.mounted = false;
                this.mountedPromise = null;
            }
            return;
        }
        if (!size || generation !== this.generation || !this.pending) return;
        try {
            await this.placeAndShow(size, generation);
        } catch {
            this.window = null;
            this.mounted = false;
            this.mountedPromise = null;
        }
    }

    hide(owner?: string): Promise<void> {
        this.cancelHover(owner);
        return this.dismiss(owner);
    }

    private async dismiss(owner?: string): Promise<void> {
        // 归属保护:虚拟列表 unmount / 相邻条目 leave 时,不要把别的条目正在展示的预览关掉
        if (owner && this.owner !== owner) return;
        this.keepOpen();
        this.owner = null;
        this.generation++;
        this.pending = null;
        this.shown = false;
        for (const waiter of this.readyWaiters.values()) {
            waiter.resolve(null);
        }
        this.readyWaiters.clear();
        this.setIgnoreBlur(false);

        const previewWindow = this.window;
        if (!previewWindow) return;
        try {
            void previewWindow.emitTo(PREVIEW_WINDOW_LABEL, "compact-preview-clear", this.readyRequestId).catch(() => {});
            await previewWindow.hide();
        } catch {
            // The window may already be gone; the next show will recreate it.
        }
    }
}

export const compactPreviewController = new CompactPreviewController();
