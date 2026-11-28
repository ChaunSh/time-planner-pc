import { useEffect, useState } from "react";
import { api, errorMessage } from "../services/tauri";
import type { AppInfo } from "../types";

export function useAppInfo(): { info: AppInfo | null; error: string | null } {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api
      .getAppInfo()
      .then((next) => {
        if (!cancelled) setInfo(next);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(errorMessage(cause));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return { info, error };
}
