import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../services/tauri";
import type { CreateSemesterInput, DashboardState, Semester } from "../types";

interface DashboardHook {
  dashboard: DashboardState | null;
  loading: boolean;
  error: string | null;
  refresh: () => Promise<void>;
  createSemester: (input: CreateSemesterInput) => Promise<Semester>;
}

export function useDashboard(): DashboardHook {
  const [dashboard, setDashboard] = useState<DashboardState | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const requestId = useRef(0);
  const hasLoaded = useRef(false);

  const refresh = useCallback(async () => {
    const id = ++requestId.current;
    if (!hasLoaded.current) setLoading(true);
    setError(null);
    try {
      const next = await api.getDashboard();
      if (id === requestId.current) {
        hasLoaded.current = true;
        setDashboard(next);
      }
    } catch (cause) {
      if (id === requestId.current) setError(errorMessage(cause));
    } finally {
      if (id === requestId.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
    return () => {
      requestId.current++;
    };
  }, [refresh]);

  const createSemester = useCallback(
    async (input: CreateSemesterInput) => {
      const semester = await api.createSemester(input);
      await refresh();
      return semester;
    },
    [refresh],
  );

  return { dashboard, loading, error, refresh, createSemester };
}
