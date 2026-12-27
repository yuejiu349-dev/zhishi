import { useCallback, useEffect, useState } from "react";
import { CoreCommandError, core, isAppInfo } from "@/lib/commands";
import type { AppInfo } from "@/types/contracts";

export function useAppInfo() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<CoreCommandError | null>(null);
  const [loading, setLoading] = useState(true);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result: unknown = await core.appInfo();
      if (!isAppInfo(result)) {
        throw new CoreCommandError("E_INTERNAL", "app_info 返回字段不符合接口契约");
      }
      setInfo(result);
    } catch (reason) {
      setInfo(null);
      setError(
        reason instanceof CoreCommandError
          ? reason
          : new CoreCommandError("E_INTERNAL", "读取本地核心状态时发生未知错误"),
      );
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  return { info, error, loading, refresh };
}
