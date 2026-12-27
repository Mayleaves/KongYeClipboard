import { create } from 'zustand';
import { isWideLayout } from "../hooks/useWideLayout";

export type SettingsSection = "history" | "paste" | "shortcuts" | "privacy" | "general" | "appearance" | "apps" | "data";
export type SettingsPage = "home" | "changes" | SettingsSection;

export interface SettingsRoute {
  page: SettingsPage;
  target?: string;
}

interface UIState {
  ocrEntryId: number | null;
  setOcrEntryId: (id: number | null) => void;
  showSettings: boolean;
  showTagManager: boolean;
  tagManagerEnabled: boolean;
  settingsRoute: SettingsRoute;
  settingsHistory: SettingsRoute[];
  settingsChangeCount: number;
  visitSettings: (page: SettingsPage, target?: string) => void;
  backSettings: () => void;
  showAppSelector: string | null;
  isWindowPinned: boolean;
  showSearchBox: boolean;
  scrollTopButtonEnabled: boolean;
  showHotkeyHint: boolean;
  isRecording: boolean;
  isRecordingSequential: boolean;
  isRecordingRich: boolean;
  isRecordingSearch: boolean;
  // 面板每次显示时递增，用于触发条目级“源文件失效检测”的重新执行
  windowShowTick: number;

  // Actions
  setShowSettings: (show: boolean) => void;
  setShowTagManager: (show: boolean) => void;
  setTagManagerEnabled: (enabled: boolean) => void;
  setShowAppSelector: (selector: string | null) => void;
  setIsWindowPinned: (pinned: boolean) => void;
  setShowSearchBox: (show: boolean) => void;
  setScrollTopButtonEnabled: (enabled: boolean) => void;
  setShowHotkeyHint: (show: boolean) => void;
  setIsRecording: (isRecording: boolean) => void;
  setIsRecordingSequential: (isRecordingSequential: boolean) => void;
  setIsRecordingRich: (isRecordingRich: boolean) => void;
  setIsRecordingSearch: (isRecordingSearch: boolean) => void;
  bumpWindowShowTick: () => void;
}

export function selectMainView(state: UIState) {
  if (state.showTagManager && state.tagManagerEnabled) return "tags";
  return state.showSettings ? "settings" : "history";
}

export const useUIStore = create<UIState>((set) => ({
  ocrEntryId: null,
  setOcrEntryId: (ocrEntryId) => set({ ocrEntryId }),
  showSettings: false,
  showTagManager: false,
  tagManagerEnabled: true,
  settingsRoute: { page: "home" },
  settingsHistory: [],
  settingsChangeCount: 0,
  visitSettings: (page, target) => set(state => {
    // Only the changes list adds a detour. Switching sidebar sections
    // should not create a back stack or a cycle through the changes list.
    let history: SettingsRoute[] = [];
    if (page === "changes") history = [state.settingsRoute];
    else if (state.settingsRoute.page === "changes" && page !== "home") {
      history = [state.settingsRoute, ...state.settingsHistory];
    }
    return {
      settingsRoute: { page, target }, settingsHistory: history,
      isRecording: false, isRecordingSequential: false, isRecordingRich: false, isRecordingSearch: false,
    };
  }),
  backSettings: () => set(state => {
    const [previous, ...history] = state.settingsHistory;
    return {
      showSettings: !!previous || (state.settingsRoute.page !== "home" && !isWideLayout()),
      settingsRoute: previous ?? { page: "home" },
      settingsHistory: history, showAppSelector: null,
      isRecording: false, isRecordingSequential: false, isRecordingRich: false, isRecordingSearch: false,
    };
  }),
  showAppSelector: null,
  isWindowPinned: false,
  showSearchBox: true,
  scrollTopButtonEnabled: true,
  showHotkeyHint: false,
  isRecording: false,
  isRecordingSequential: false,
  isRecordingRich: false,
  isRecordingSearch: false,
  windowShowTick: 0,

  setShowSettings: (showSettings) => set(state => showSettings === state.showSettings ? state : ({
    showSettings, settingsRoute: { page: "home" }, settingsHistory: [],
    settingsChangeCount: 0, showAppSelector: null,
    isRecording: false, isRecordingSequential: false, isRecordingRich: false, isRecordingSearch: false
  })),
  setShowTagManager: (showTagManager) => set({ showTagManager }),
  setTagManagerEnabled: (tagManagerEnabled) => set({ tagManagerEnabled }),
  setShowAppSelector: (showAppSelector) => set({ showAppSelector }),
  setIsWindowPinned: (isWindowPinned) => set({ isWindowPinned }),
  setShowSearchBox: (showSearchBox) => set({ showSearchBox }),
  setScrollTopButtonEnabled: (scrollTopButtonEnabled) => set({ scrollTopButtonEnabled }),
  setShowHotkeyHint: (showHotkeyHint) => set({ showHotkeyHint }),
  setIsRecording: (isRecording) => set({ isRecording }),
  setIsRecordingSequential: (isRecordingSequential) => set({ isRecordingSequential }),
  setIsRecordingRich: (isRecordingRich) => set({ isRecordingRich }),
  setIsRecordingSearch: (isRecordingSearch) => set({ isRecordingSearch }),
  bumpWindowShowTick: () => set((state) => ({ windowShowTick: state.windowShowTick + 1, ocrEntryId: null })),
}));
