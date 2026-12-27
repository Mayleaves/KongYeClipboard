import { useSyncExternalStore } from "react";

const wide = window.matchMedia("(min-width: 640px)");
const subscribe = (notify: () => void) => {
  wide.addEventListener("change", notify);
  return () => wide.removeEventListener("change", notify);
};
export const isWideLayout = () => wide.matches;
export const useWideLayout = () => useSyncExternalStore(subscribe, isWideLayout);
