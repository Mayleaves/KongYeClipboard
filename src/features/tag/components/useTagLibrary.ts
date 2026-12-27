import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ClipboardEntry } from "../../../shared/types";

interface Tag { name: string; count: number; }

export function useTagLibrary() {
  const [tags, setTags] = useState<Tag[]>([]);
  const [colors, setColors] = useState<Record<string, string>>({});
  const [active, setActive] = useState<string | null>(null);
  const [items, setItems] = useState<ClipboardEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const current = useRef<string | null>(null);
  const revision = useRef(0);

  // Refreshes triggered by capture must never replace a newer choice of tag.
  const load = useCallback(async (name: string | null, refreshTags: boolean) => {
    const request = ++revision.current;
    setFailed(false);
    try {
      if (refreshTags) {
        const [counts, palette] = await Promise.all([
          invoke<Record<string, number>>("get_all_tags_info"),
          invoke<Record<string, string>>("get_tag_colors")
        ]);
        if (request !== revision.current) return;
        const next = Object.entries(counts).map(([name, count]) => ({ name, count }))
          .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
        setTags(next);
        setColors(palette ?? {});
        if (!next.some(tag => tag.name === name)) name = next[0]?.name ?? null;
      }
      if (name !== current.current) {
        current.current = name;
        setActive(name);
        setItems([]);
        setLoading(!!name);
      }
      const rows = name ? await invoke<ClipboardEntry[]>("get_tag_items", { tag: name }) : [];
      if (request === revision.current) setItems(rows ?? []);
    } catch {
      if (request === revision.current) setFailed(true);
    } finally {
      if (request === revision.current) setLoading(false);
    }
  }, []);

  const refresh = useCallback((name = current.current) => {
    // A save can also emit a global refresh before the tag list resolves.
    if (name !== current.current) {
      current.current = name;
      setActive(name);
      setItems([]);
      setLoading(true);
    }
    return load(name, true);
  }, [load]);
  useEffect(() => {
    void refresh();
    const off = ["clipboard-changed", "clipboard-updated", "clipboard-removed"].map(
      event => listen(event, () => { void refresh(); })
    );
    return () => {
      revision.current++;
      off.forEach(promise => void promise.then(unlisten => unlisten()));
    };
  }, [refresh]);

  // The list can arrive before thumbnails are ready. Coalesce deliveries into a single frame.
  useEffect(() => {
    let pending = new Map<number, string>();
    let frame = 0;
    const off = listen<[number, string]>("clipboard-thumbnail", ({ payload: [id, preview] }) => {
      pending.set(id, preview);
      if (!frame) frame = requestAnimationFrame(() => {
        const batch = pending;
        pending = new Map();
        frame = 0;
        setItems(rows => rows.some(row => batch.has(row.id))
          ? rows.map(row => batch.has(row.id) ? { ...row, preview: batch.get(row.id)! } : row)
          : rows);
      });
    });
    return () => {
      void off.then(unlisten => unlisten());
      cancelAnimationFrame(frame);
    };
  }, []);

  return { tags, colors, setColors, active, items, loading, failed, refresh,
    select: (name: string) => load(name, false) };
}
