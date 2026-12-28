import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useHistoryStore } from "../store/historyStore";
import { useSettingsStore } from "../store/settingsStore";
import type { ClipboardEntry } from "../types";

const PAGE_SIZE = 200;

interface UseHistoryFetchOptions {
  debouncedSearch: string;
  showTagManager: boolean;
}

export const useHistoryFetch = ({
  debouncedSearch, showTagManager
}: UseHistoryFetchOptions) => {
  const { search, isComposing, typeFilter, history, hasMore } = useHistoryStore();
  const { persistentLimitEnabled, persistentLimit, settingsLoaded, settingsLoadError } = useSettingsStore();
  const [needsPaging, setNeedsPaging] = useState(false);
  const [loadedKey, setLoadedKey] = useState<string | null>(null);
  const [failedKey, setFailedKey] = useState<string | null>(null);
  const fetchSeq = useRef(0);
  const loading = useRef(false);
  const lastRequestedOffset = useRef<number | null>(null);
  const query = debouncedSearch.trim();
  const tagOnly = /^tag:/i.test(query);

  // Keep the complete mixed list when it fits in one page. Filtering it is
  // synchronous, and clearing a filter can never leave a partial list behind.
  // For larger histories only the backend knows what lies beyond page one.
  const contentType = query || needsPaging ? typeFilter : null;
  const requestKey = JSON.stringify([query, contentType]);
  const ready = (settingsLoaded || !!settingsLoadError) && !showTagManager &&
    !isComposing && search.trim() === query;

  const fetchHistory = useCallback(async (reset = true): Promise<void> => {
    const state = useHistoryStore.getState();
    const offset = reset ? 0 : Math.min(state.currentOffset, state.history.length);
    if (!reset && (loading.current || !state.hasMore || query ||
        lastRequestedOffset.current === offset)) return;

    const seq = ++fetchSeq.current;
    loading.current = true;
    lastRequestedOffset.current = reset ? null : offset;
    setFailedKey(null);
    state.setIsLoadingMore(!reset);
    try {
      if (query) {
        const data = await invoke<ClipboardEntry[]>("search_clipboard_history", {
          searchTerm: tagOnly ? query.slice(4).trim() : query,
          contentType,
          includeOcr: !tagOnly,
          limit: PAGE_SIZE
        });
        if (seq !== fetchSeq.current) return;
        // A toolbar action committed while this snapshot was in flight.
        if (state.orderRevision !== useHistoryStore.getState().orderRevision) return fetchHistory(true);
        const imageMatchQuery = query.toLowerCase();
        useHistoryStore.setState({
          history: tagOnly ? data : data.map(item =>
            item.content_type === "image" ? { ...item, imageMatchQuery } : item
          ),
          currentOffset: data.length,
          hasMore: false
        });
      } else {
        const rows = await invoke<ClipboardEntry[]>("get_clipboard_history", {
          limit: PAGE_SIZE + 1, offset, contentType
        });
        if (seq !== fetchSeq.current) return;
        if (state.orderRevision !== useHistoryStore.getState().orderRevision) {
          lastRequestedOffset.current = null;
          loading.current = false;
          return fetchHistory(reset);
        }
        const hasMore = rows.length > PAGE_SIZE;
        const data = hasMore ? rows.slice(0, PAGE_SIZE) : rows;
        if (reset && !contentType) setNeedsPaging(hasMore);
        const currentOffset = offset + data.filter(item => item.id > 0).length;
        useHistoryStore.setState(prev => {
          if (reset) return { history: data, currentOffset, hasMore };
          const ids = new Set(prev.history.map(item => item.id));
          const next = data.filter(item => !ids.has(item.id) || item.id === 0);
          return { history: [...prev.history, ...next], currentOffset, hasMore };
        });
      }
      setLoadedKey(requestKey);
    } catch (error) {
      if (seq !== fetchSeq.current) return;
      console.error("无法获取历史记录", error);
      lastRequestedOffset.current = null;
      if (reset) setFailedKey(requestKey);
    } finally {
      if (seq === fetchSeq.current) {
        loading.current = false;
        state.setIsLoadingMore(false);
      }
    }
  }, [query, tagOnly, contentType, requestKey]);

  // A scope change has one owner. Invalidate any old page before another
  // response can replace the new list or append at the previous offset.
  useEffect(() => {
    if (ready) void fetchHistory(true);
    return () => {
      ++fetchSeq.current;
      loading.current = false;
      useHistoryStore.getState().setIsLoadingMore(false);
    };
  }, [ready, fetchHistory, persistentLimitEnabled, persistentLimit]);

  // Batch newly indexed screenshots only while they could affect this search.
  // A steady backfill should still surface new matches before it finishes.
  const watchOcr = !!query && !tagOnly && (!typeFilter || typeFilter === "image")
    && ready;
  useEffect(() => {
    if (!watchOcr) return;
    let disposed = false;
    let pending = false;
    let timer: number | undefined;
    const schedule = () => {
      if (disposed) return;
      pending = true;
      if (timer !== undefined) return;
      timer = window.setTimeout(async () => {
        pending = false;
        await fetchHistory(true);
        timer = undefined;
        // Even a slow search gets to finish before we query the next batch.
        if (pending) schedule();
      }, 750);
    };
    const unlisten = listen("clipboard-ocr-indexed", schedule);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      unlisten.then(stop => stop());
    };
  }, [watchOcr, fetchHistory]);

  const historyFailed = failedKey === requestKey;
  const historyPending = !historyFailed && (!ready || loadedKey !== requestKey);
  // Selecting and deleting every loaded row unmounts the virtual list, so
  // its endReached callback cannot request the next page.
  useEffect(() => {
    if (!historyPending && !historyFailed && !history.length && hasMore && !query && !loading.current) {
      void fetchHistory(true);
    }
  }, [historyPending, historyFailed, history.length, hasMore, query, fetchHistory]);
  const loadMoreHistory = useCallback(async () => {
    if (!historyPending && !historyFailed) await fetchHistory(false);
  }, [historyPending, historyFailed, fetchHistory]);

  return { fetchHistory, loadMoreHistory, historyPending, historyFailed,
    historyCurrent: loadedKey === requestKey };
};
