import { useLayoutEffect, useRef, useState, type PointerEvent } from "react";
import { Pause, Play } from "lucide-react";
import { translations, type Locale } from "../../../locales";

function clock(seconds: number) {
    const value = Math.floor(seconds);
    const hours = Math.floor(value / 3600);
    const minutes = Math.floor(value / 60) % 60;
    const pad = (n: number) => String(n).padStart(2, "0");
    return (hours ? hours + ":" + pad(minutes) : minutes) + ":" + pad(value % 60);
}

// Only the floating preview plays. The list keeps lightweight still frames.
export default function HoverVideo({ src, language = "en", onSize }: {
    src: string; language?: Locale; onSize: () => void;
}) {
    const ref = useRef<HTMLVideoElement>(null);
    const [failed, setFailed] = useState(false);
    const [paused, setPaused] = useState(false);
    const [dragging, setDragging] = useState(false);
    const [duration, setDuration] = useState(0);
    const [time, setTime] = useState(0);
    const labels = translations[language];

    useLayoutEffect(() => {
        const video = ref.current;
        if (!video) return;
        video.src = src;
        return () => {
            video.pause();
            video.removeAttribute("src");
            video.load();
        };
    }, [src, failed]);

    // Keep the user's choice separate from temporary pauses while seeking or
    // while WebView2 is hidden waiting for the first measurement.
    useLayoutEffect(() => {
        const video = ref.current;
        if (!video) return;
        let disposed = false;
        const syncPlayback = () => {
            if (paused || dragging || document.hidden) {
                video.pause();
                return;
            }
            video.muted = true;
            void video.play().catch(error => {
                if (!disposed && error.name !== "AbortError") setFailed(true);
            });
        };
        document.addEventListener("visibilitychange", syncPlayback);
        syncPlayback();
        return () => {
            disposed = true;
            document.removeEventListener("visibilitychange", syncPlayback);
        };
    }, [src, failed, paused, dragging]);

    if (failed || !src) return <div className="preview-video-error">{labels.video_preview_unavailable}</div>;

    const seek = (seconds: number) => {
        if (!ref.current || !duration) return;
        const target = Math.max(0, Math.min(seconds, duration));
        ref.current.currentTime = target;
        setTime(target);
    };
    const seekPointer = (event: PointerEvent<HTMLInputElement>) => {
        const bar = event.currentTarget.getBoundingClientRect();
        // The thumb's center travels between the two track insets.
        seek((event.clientX - bar.left - 6) / Math.max(1, bar.width - 12) * duration);
    };
    const toggle = () => setPaused(value => !value);
    const elapsed = clock(time);
    const total = duration ? clock(duration) : "–:––";
    const progress = duration ? Math.min(100, time / duration * 100) : 0;
    return (
        <div className="preview-video-player">
            <video ref={ref} preload="metadata" muted playsInline loop disablePictureInPicture
                onLoadedMetadata={onSize} onResize={onSize} onError={() => setFailed(true)}
                onDurationChange={({ currentTarget: video }) =>
                    setDuration(Number.isFinite(video.duration) ? video.duration : 0)}
                onTimeUpdate={event => { if (!dragging) setTime(event.currentTarget.currentTime); }}
                onClick={toggle} />
            <div className="preview-video-controls">
                <button type="button" className="preview-video-toggle" onClick={toggle}
                    aria-label={paused ? labels.video_play : labels.video_pause}>
                    {paused ? <Play size={14} fill="currentColor" aria-hidden /> : <Pause size={14} fill="currentColor" aria-hidden />}
                </button>
                <input type="range" className="preview-video-seek" disabled={!duration}
                    aria-label={labels.video_seek} aria-valuetext={elapsed + " / " + total}
                    min={0} max={duration || 1} step={0.01} value={duration ? time : 0}
                    style={{ backgroundSize: progress + "% 4px, 100% 4px" }}
                    onChange={event => seek(event.currentTarget.valueAsNumber)}
                    onPointerDown={event => {
                        if (event.button !== 0 || !event.isPrimary || !duration) return;
                        event.preventDefault();
                        event.currentTarget.setPointerCapture(event.pointerId);
                        setDragging(true);
                        seekPointer(event);
                    }}
                    onPointerMove={event => {
                        if (event.currentTarget.hasPointerCapture(event.pointerId)) seekPointer(event);
                    }}
                    onLostPointerCapture={() => setDragging(false)}
                />
                <span className="preview-video-time">{elapsed} / {total}</span>
            </div>
        </div>
    );
}
