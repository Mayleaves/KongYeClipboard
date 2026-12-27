import { AnimatePresence, motion } from "framer-motion";
import { Info } from "lucide-react";
import type { ToastItem } from "../types";

interface ToastContainerProps {
  toasts: ToastItem[];
}

const ToastContainer = ({ toasts }: ToastContainerProps) => (
  <div className="toast-container" role="status">
    <AnimatePresence>
      {toasts.map((toast) => (
        <motion.div
          key={toast.msg}
          initial={{ opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 4 }}
          transition={{ duration: 0.15 }}
          className="toast-item"
        >
          <Info size={15} aria-hidden="true" />
          <span>{toast.msg}</span>
        </motion.div>
      ))}
    </AnimatePresence>
  </div>
);

export default ToastContainer;
