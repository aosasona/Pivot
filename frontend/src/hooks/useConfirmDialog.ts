import { useCallback, useEffect, useRef, useState } from "react";
import type { Confirmation } from "../components/ConfirmDialog";

export type ConfirmationRequest = Omit<
  Confirmation,
  "onConfirm" | "onAlternate"
>;

/** Presents Pivot's confirmation dialog and resolves with the user's choice. */
export function useConfirmDialog() {
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const pending = useRef<((confirmed: boolean) => void) | null>(null);

  const settle = useCallback((confirmed: boolean) => {
    const resolve = pending.current;
    pending.current = null;
    setConfirmation(null);
    resolve?.(confirmed);
  }, []);

  const requestConfirmation = useCallback(
    (request: ConfirmationRequest) =>
      new Promise<boolean>((resolve) => {
        pending.current?.(false);
        pending.current = resolve;
        setConfirmation({
          ...request,
          onConfirm: () => settle(true),
        });
      }),
    [settle],
  );

  useEffect(() => () => pending.current?.(false), []);

  return {
    confirmation,
    requestConfirmation,
    closeConfirmation: () => settle(false),
  };
}
