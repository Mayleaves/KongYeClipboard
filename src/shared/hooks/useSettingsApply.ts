import { useEffect, useLayoutEffect } from "react";
import { applyWindowTheme } from "../lib/windowTheme";
import { invoke } from "@tauri-apps/api/core";
import { emit, emitTo } from "@tauri-apps/api/event";
type PlatformInfo = {
  platform: string;
  is_windows_10: boolean;
  is_windows_11: boolean;
};

interface UseSettingsApplyOptions {
  windowShadowEnabled: boolean;
  compactMode: boolean;
  settingsLoaded: boolean;
  clipboardItemFontSize: number;
  clipboardTagFontSize: number;
  vibrancyEnabled: boolean;
  colorMode: 'dark' | 'light' | 'system';
}

export const useSettingsApply = ({
  windowShadowEnabled,
  compactMode,
  settingsLoaded,
  clipboardItemFontSize,
  clipboardTagFontSize,
  vibrancyEnabled,
  colorMode
}: UseSettingsApplyOptions) => {
  useLayoutEffect(() => {
    if (!settingsLoaded) return;

    const root = document.documentElement;
    const body = document.body;

    let disposed = false;

    const updateColorMode = () => {
      const actualMode: "light" | "dark" = colorMode === 'system'
        ? (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
        : colorMode;
      const appearance = { colorMode: actualMode, windowShadowEnabled, vibrancyEnabled };
      applyWindowTheme(appearance);
      void emitTo("compact-preview", "compact-preview-theme", appearance).catch(() => {});

      // Notify sticky windows of the theme change
      emit("theme-changed", { colorMode: actualMode }).catch(() => {});
    };

    updateColorMode();

    // Listen for system theme changes if mode is system
    const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    const listener = () => {
      if (colorMode === 'system') {
        updateColorMode();
      }
    };

    mediaQuery.addEventListener('change', listener);

    invoke<PlatformInfo>("get_platform_info")
      .then((info) => {
        if (disposed) return;
        root.classList.toggle("windows-10", !!info?.is_windows_10);
        body.classList.toggle("windows-10", !!info?.is_windows_10);
        root.classList.toggle("windows-11", !!info?.is_windows_11);
        body.classList.toggle("windows-11", !!info?.is_windows_11);
      })
      .catch(() => {
        if (disposed) return;
        root.classList.remove("windows-10", "windows-11");
        body.classList.remove("windows-10", "windows-11");
      });
      

    if (compactMode) {
      body.classList.add("compact-mode");
    } else {
      body.classList.remove("compact-mode");
    }

    return () => {
      disposed = true;
      mediaQuery.removeEventListener('change', listener);
    };
  }, [windowShadowEnabled, compactMode, settingsLoaded, vibrancyEnabled, colorMode]);

  useEffect(() => {
    if (!settingsLoaded) return;
    const root = document.documentElement;
    root.style.setProperty("--clipboard-item-font-size", `${clipboardItemFontSize}px`);
    root.style.setProperty("--clipboard-tag-font-size", `${clipboardTagFontSize}px`);
  }, [clipboardItemFontSize, clipboardTagFontSize, settingsLoaded]);
};
