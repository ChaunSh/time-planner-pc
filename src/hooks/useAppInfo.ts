import { useEffect, useState } from "react";
import { api, errorMessage } from "../services/tauri";
import type { AppInfo } from "../types";

let cachedInfo: AppInfo | null = null;
let pendingRequest: Promise<AppInfo> | null = null;

function loadAppInfo(): Promise<AppInfo> {
  if (cachedInfo) return Promise.resolve(cachedInfo);
  if (!pendingRequest) {
    pendingRequest = api
      .getAppInfo()
      .then((value) => {
        cachedInfo = value;
        return value;
      })
      .finally(() => {
        pendingRequest = null;
      });
  }
  return pendingRequest;
}

export function useAppInfo(): { info: AppInfo | null; error: string | null } {
  const [info, setInfo] = useState<AppInfo | null>(cachedInfo);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (cachedInfo) {
      setInfo(cachedInfo);
      return;
    }
    let cancelled = false;
    loadAppInfo()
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
