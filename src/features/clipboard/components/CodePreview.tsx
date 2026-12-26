import type { ReactNode } from "react";
import Prism from "prismjs";
import "prismjs/components/prism-json";

// Keep Prism out of the document. Clipboard text is rendered only as React text nodes.
Prism.manual = true;

const CARD_LIMIT = 640;
const POPOVER_LIMIT = 8192;

function isJson(text: string) {
    if (!text.startsWith("{") && !text.startsWith("[")) return false;
    // History IPC may have sent only the first 2,000 characters.
    if (text.length > POPOVER_LIMIT || text.endsWith("... [Truncated for speed]")) {
        return /^\{\s*"|^\[\s*(?:\{|\[|"|-?\d|true|false|null)/.test(text);
    }
    try {
        JSON.parse(text);
        return true;
    } catch {
        return false;
    }
}

function renderTokens(tokens: Prism.TokenStream, key = 0): ReactNode {
    if (typeof tokens === "string") return tokens;
    if (Array.isArray(tokens)) return tokens.map(renderTokens);
    return <span className={"code-" + tokens.type} key={key}>{renderTokens(tokens.content)}</span>;
}

export function renderCodePreview(type: string, source: string, mode: "card" | "popover") {
    if (type !== "code" && type !== "text" && type !== "rich_text") return null;
    const text = source.trimStart();
    const json = isJson(text);
    if (!json && type !== "code") return null;
    const grammar = json ? Prism.languages.json :
        text.startsWith("<") ? Prism.languages.markup : Prism.languages.javascript;

    // Preserve source spelling, line breaks, duplicate keys and large integers. Bound
    // work per card; the selectable popover retains the entire unhighlighted tail.
    const display = mode === "card" ? text : source;
    const limit = mode === "card" ? CARD_LIMIT : POPOVER_LIMIT;
    const head = display.slice(0, limit).replace(/[\uD800-\uDBFF]$/, "");
    const tail = mode === "card" && display.length > limit ? "…" : display.slice(head.length);
    try {
        return <code className="clipboard-code">{renderTokens(Prism.tokenize(head, grammar))}{tail}</code>;
    } catch {
        return null;
    }
}
