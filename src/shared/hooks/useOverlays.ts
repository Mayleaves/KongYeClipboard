import { useCallback, useRef, useState } from "react";
import type { ConfirmDialogState, ConfirmOption, ToastItem } from "../types";

const emptyConfirm: ConfirmDialogState = {
  show: false,
  title: "",
  message: "",
  options: undefined,
  onConfirm: () => {},
  onCancel: undefined,
};

export const useOverlays = () => {
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const nextToastId = useRef(0);
  const [confirmDialog, setConfirmDialog] = useState<ConfirmDialogState>(emptyConfirm);

  const pushToast = useCallback((msg: string, duration = 3000) => {
    // A repeat extends the visible message. Older timeouts only remove their own id.
    const id = ++nextToastId.current;
    setToasts((prev) => [...prev.filter((toast) => toast.msg !== msg), { id, msg }]);
    if (duration > 0) {
      window.setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, duration);
    }
    return id;
  }, []);

  const openConfirm = useCallback(
    (opts: {
      title: string;
      message?: string;
      options?: ConfirmOption[];
      onConfirm: (selectedId?: string) => void;
      onCancel?: () => void;
    }) => {
      setConfirmDialog({
        show: true,
        title: opts.title,
        message: opts.message ?? "",
        options: opts.options,
        onConfirm: opts.onConfirm,
        onCancel: opts.onCancel,
      });
    },
    []
  );

  const closeConfirm = useCallback(() => {
    setConfirmDialog((prev) => {
      prev.onCancel?.();
      return { ...prev, show: false };
    });
  }, []);

  return {
    toasts,
    pushToast,
    confirmDialog,
    openConfirm,
    closeConfirm
  };
};
