import { create } from "zustand";
import type { ClipboardEntry } from "../types";
import { useHistoryStore } from "./historyStore";
import { useSettingsStore } from "./settingsStore";

export function hasSensitiveTag(item: ClipboardEntry) {
  return !!item.tags?.some(tag => /^(sensitive|密码|password)$/i.test(tag.trim()));
}

export function isSensitiveHiddenEntry(item: ClipboardEntry) {
  return useSettingsStore.getState().privacyProtection &&
    hasSensitiveTag(item) &&
    !useHistoryStore.getState().revealedIds.has(item.id);
}

interface BatchState {
  active: boolean;
  busy: boolean;
  confirming: boolean;
  visible: readonly number[];
  positions: ReadonlyMap<number, number>;
  anchor: number | null;
  setVisible: (ids: number[]) => void;
  enter: () => void;
  exit: () => void;
  escape: () => void;
  toggle: (id: number, range: boolean) => void;
  toggleAll: () => void;
}

const numbered = (ids: Iterable<number>) => {
  const positions = new Map<number, number>();
  for (const id of ids) {
    if (!positions.has(id)) positions.set(id, positions.size + 1);
  }
  return positions;
};

const empty = { positions: numbered([]), anchor: null, confirming: false };

export const useBatchStore = create<BatchState>((set, get) => ({
  ...empty,
  active: false,
  busy: false,
  visible: [],
  setVisible: visible => {
    const { positions, anchor } = get();
    if (!positions.size) return set({ visible });
    // Virtual rows are recycled. Limit actions to IDs still in the current
    // results, including pinned rows only while their group is expanded.
    const available = new Set(visible);
    const kept = [...positions.keys()].filter(id => available.has(id));
    if (kept.length === positions.size) return set({ visible });
    set({ visible, positions: numbered(kept), confirming: false,
      anchor: anchor !== null && available.has(anchor) ? anchor : null });
  },
  enter: () => {
    if (get().busy || get().active) return;
    useHistoryStore.getState().setEditingTagsId(null);
    useHistoryStore.getState().setIsKeyboardMode(false);
    set({ ...empty, active: true });
  },
  exit: () => set({ ...empty, active: false }),
  escape: () => {
    if (get().confirming) set({ confirming: false });
    else if (!get().busy) get().exit();
  },
  toggle: (id, range) => {
    const { busy, confirming, positions, anchor, visible } = get();
    if (busy || confirming || !visible.includes(id)) return;
    get().enter();
    const next = new Set(positions.keys());
    const start = range && anchor !== null ? visible.indexOf(anchor) : -1;
    if (start >= 0 && anchor !== id) {
      const end = visible.indexOf(id);
      const step = end > start ? 1 : -1;
      for (let i = start; i !== end; i += step) next.add(visible[i]);
      next.add(id);
    } else if (!next.delete(id)) {
      next.add(id);
    }
    set({ positions: numbered(next), anchor: next.has(id) ? id : null });
  },
  toggleAll: () => {
    const { visible, positions, active, busy, confirming } = get();
    if (!active || busy || confirming) return;
    set(positions.size === visible.length ? empty : { positions: numbered(visible), anchor: null });
  },
}));
