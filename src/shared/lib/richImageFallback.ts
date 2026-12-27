import { toTauriLocalImageSrc } from "./localImageSrc";

// Older history can still contain the original attachment marker.
export function extractRichImageFallback(html: string) {
  const prefix = /<!--(?:KongYeClipboard|WINPASTE)_RICH_IMAGE:/g;
  let imagePayload: string | undefined;
  let cursor = 0;
  let cleanHtml = "";
  for (let match = prefix.exec(html); match; match = prefix.exec(html)) {
    const end = html.indexOf("-->", prefix.lastIndex);
    if (end < 0) break;
    const payload = html.slice(prefix.lastIndex, end).trim();
    if (payload) imagePayload = payload;
    cleanHtml += html.slice(cursor, match.index);
    cursor = end + 3;
    prefix.lastIndex = cursor;
  }
  return { cleanHtml: cursor ? (cleanHtml + html.slice(cursor)).trim() : html, imagePayload };
}

export function richImagePreview(html: string) {
  const { cleanHtml, imagePayload } = extractRichImageFallback(html);
  if (!imagePayload) return { cleanHtml, imageSrc: null };
  const imageSrc = imagePayload.startsWith("data:image/") || /^https?:\/\/asset\.localhost\//i.test(imagePayload)
    ? imagePayload
    : toTauriLocalImageSrc(imagePayload);
  return { cleanHtml, imageSrc };
}
