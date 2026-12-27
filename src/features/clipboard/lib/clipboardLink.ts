export const truncation = "... [Truncated for speed]";
export type LinkPreview = { title: string; address: string; truncated: boolean };

export function webAddress(content: string) {
    const value = content.trim();
    if (!/^(https?:\/\/|www\.)[^\s/\\]/i.test(value) || /[\s\\]/.test(value)) return null;
    try {
        const url = new URL(/^www\./i.test(value) ? "https://" + value : value);
        return url.hostname ? url.href : null;
    } catch {
        return null;
    }
}

const normalizeTitle = (text: string) => text.replace(/\s+/g, " ").trim();

// Browsers can put the URL in plain text and the page title in a single HTML link.
// Use the original spelling for display, the normalized URL only for validation.
export function clipboardLink(type: string, content: string, html?: string): LinkPreview | null {
    if (!["url", "link", "text", "rich_text"].includes(type)) return null;
    const truncated = content.endsWith(truncation);
    const text = (truncated ? content.slice(0, -truncation.length) : content).trim();
    const url = webAddress(text);
    if (type !== "rich_text" || !html) {
        return url ? { title: "", address: text, truncated } : null;
    }
    if (!/<a\s/i.test(html)) return null;

    // Keep mixed selections, tables and image links in the rich-text renderer.
    const template = document.createElement("template");
    template.innerHTML = html;
    const fragment = template.content;
    const anchors = fragment.querySelectorAll("a[href]");
    if (anchors.length !== 1 || fragment.querySelector("img, svg, video, table")) return null;
    fragment.querySelectorAll("style, script, title").forEach(el => el.remove());
    const title = normalizeTitle(anchors[0].textContent ?? "");
    if (!title || normalizeTitle(fragment.textContent ?? "") !== title) return null;
    const href = anchors[0].getAttribute("href")?.trim() ?? "";
    if (!url && (!webAddress(href) || (text && normalizeTitle(text) !== title))) return null;
    const address = url ? text : href;
    const sameAddress = title === address || (url && webAddress(title) === url);
    return { title: sameAddress ? "" : title, address, truncated: !!url && truncated };
}
