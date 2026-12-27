import { create } from 'zustand';
import { isWideLayout } from "../hooks/useWideLayout";

export type SettingsSection = "history" | "paste" | "shortcuts" | "privacy" | "general" | "appearance" | "apps" | "data";
export type SettingsPage = "home" | "changes" | SettingsSection;

interface UIState {
  ocrEntryId: number | null;
  setOcrEntryId: (id: number | null) => void;
  showSettings: boolean;
  showTagManager: boolean;
  tagManagerEnabled: boolean;
  settingsPage: SettingsPage;
  settingsTarget?: string;
  settingsFromChanges: boolean;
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

export const useUIStore = create<UIState>((set) => ({
  ocrEntryId: null,
  setOcrEntryId: (ocrEntryId) => set({ ocrEntryId }),
  showSettings: false,
  showTagManager: false,
  tagManagerEnabled: true,
  settingsPage: "home",
  settingsFromChanges: false,
  settingsChangeCount: 0,
  visitSettings: (settingsPage, settingsTarget) => set(state => ({
    settingsPage, settingsTarget,
    settingsFromChanges: state.settingsPage === "changes" && settingsPage !== "home",
    isRecording: false, isRecordingSequential: false, isRecordingRich: false, isRecordingSearch: false,
  })),
  backSettings: () => set(state => ({
    showSettings: state.settingsPage !== "home" &&
      (!isWideLayout() || state.settingsPage === "changes" || state.settingsFromChanges),
    settingsPage: state.settingsFromChanges ? "changes" : "home",
    settingsTarget: undefined, settingsFromChanges: false, showAppSelector: null,
    isRecording: false, isRecordingSequential: false, isRecordingRich: false, isRecordingSearch: false,
  })),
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
    showSettings, settingsPage: "home", settingsTarget: undefined,
    settingsFromChanges: false, settingsChangeCount: 0, showAppSelector: null,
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
