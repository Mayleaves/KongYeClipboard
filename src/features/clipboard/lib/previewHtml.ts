// QQ serializes the chat selection as an inline background on text spans.
// Work on a detached preview fragment only. The stored HTML is also used
// for formatted paste, drag and export and must remain byte-for-byte intact.
export function previewHtml(source: string, html?: string): string | undefined {
    if (!html || source?.toLowerCase() !== "qq.exe" || !/background/i.test(html)) return html;
    const template = document.createElement("template");
    template.innerHTML = html;
    let changed = false;
    for (const span of template.content.querySelectorAll<HTMLSpanElement>("span[style]")) {
        if (span.style.backgroundColor !== "rgb(204, 235, 255)") continue;
        span.style.removeProperty("background-color");
        changed = true;
    }
    return changed ? template.innerHTML : html;
}
