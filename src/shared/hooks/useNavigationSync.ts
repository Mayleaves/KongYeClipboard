import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";

interface UseNavigationSyncOptions {
  showSettings: boolean;
  showTagManager: boolean;
}

export const useNavigationSync = ({
  showSettings,
  showTagManager
}: UseNavigationSyncOptions) => {
  useEffect(() => {
    const isNavMode = showSettings || showTagManager;
    invoke("set_navigation_mode", { active: isNavMode }).catch(console.error);
  }, [showSettings, showTagManager]);
};
