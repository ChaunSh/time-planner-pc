import { useCallback, useEffect, useState } from "react";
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

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setDashboard(await api.getDashboard());
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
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
