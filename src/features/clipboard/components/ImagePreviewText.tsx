import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, ScanText, X } from "lucide-react";

type OcrResult = {
    text: string;
    width: number;
    height: number;
    status: "ok" | "unavailable" | "failed";
};

// The parent keys this section by preview request, never by list position.
export default function ImagePreviewText({ id, t, onClose }: {
    id: number;
    t: (key: string) => string;
    onClose?: () => void;
}) {
    const [result, setResult] = useState<OcrResult | null>(null);
    const [copyState, setCopyState] = useState<"idle" | "copied" | "failed">("idle");

    useEffect(() => {
        let cancelled = false;
        const timer = window.setTimeout(() => {
            invoke<OcrResult>("get_image_ocr", { id })
                .then(value => { if (!cancelled) setResult(value); })
                .catch(() => {
                    if (!cancelled) setResult({ status: "failed", width: 0, height: 0, text: "" });
                });
        }, onClose ? 0 : 100);
        return () => { cancelled = true; window.clearTimeout(timer); };
    }, [id, onClose]);

    useEffect(() => {
        if (copyState === "idle") return;
        const timer = window.setTimeout(() => setCopyState("idle"), 1600);
        return () => window.clearTimeout(timer);
    }, [copyState]);

    const copyText = async () => {
        if (!result?.text) return;
        try {
            await invoke("copy_to_clipboard", {
                id: 0, content: result.text, contentType: "text", paste: false, deleteAfterUse: false
            });
            setCopyState("copied");
        } catch {
            setCopyState("failed");
        }
    };

    const message = !result ? "ocr_loading" : result.status === "unavailable"
        ? "ocr_unavailable" : result.status === "failed" ? "ocr_failed" : "ocr_empty";

    const copyButton = result?.text && (
        <button type="button" className={onClose ? "btn-icon active ocr-copy" : "btn-icon"}
            title={t("copy_text")} aria-label={t("copy_text")} onClick={copyText}>
            {copyState === "copied" ? <Check size={14} /> : <Copy size={14} />}
            {onClose && <span>{t(copyState === "copied" ? "ocr_copied" : "copy_text")}</span>}
        </button>
    );

    return (
        <section className="preview-ocr">
            <div className="preview-ocr-heading">
                <ScanText size={14} />
                <span>{t("ocr_text")}</span>
                {result && result.width > 0 && <span className="preview-dimensions">{result.width} × {result.height} px</span>}
                {onClose ? (
                    <button type="button" className="btn-icon" title={t("close")} aria-label={t("close")} onClick={onClose}>
                        <X size={14} />
                    </button>
                ) : copyButton}
            </div>
            <div className="preview-ocr-body" aria-live="polite">
                {copyState === "failed" ? t("copy_failed").replace(/[:：]\s*$/, "") :
                    result?.text || <span>{t(message)}</span>}
            </div>
            {onClose && copyButton}
        </section>
    );
}
