import { useEffect } from "react";

/** Prevent the page behind a modal from scrolling while it is open. */
export function useDialogLock(open: boolean) {
  useEffect(() => {
    if (!open) return;
    const body = document.body;
    const previous = body.style.overflow;
    body.style.overflow = "hidden";
    return () => {
      body.style.overflow = previous;
    };
  }, [open]);
}
