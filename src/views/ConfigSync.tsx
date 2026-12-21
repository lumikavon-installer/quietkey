import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useLanguage } from "../desktop";
import { Notice } from "../ui";
import { errorOf, type VaultSession } from "../session";
import type { ConfigSyncStatus } from "../types";

type Action = "status" | "run" | "enable" | "auto";
const SyncContext = createContext<{
  status: ConfigSyncStatus | null;
  error: string | null;
  active: Action | null;
  run: (action?: Action, enabled?: boolean) => Promise<void>;
}>({ status: null, error: null, active: null, run: async () => {} });

export function ConfigSyncProvider({
  session,
  children,
}: {
  session: VaultSession;
  children: ReactNode;
}) {
  const [status, setStatus] = useState<ConfigSyncStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [active, setActive] = useState<Action | null>(null);
  const actionInProgress = useRef(false);
  const request = useRef(0);
  const run = useCallback(
    async (action: Action = "status", enabled?: boolean) => {
      if (actionInProgress.current) return;
      const generation = ++request.current;
      if (action !== "status") {
        actionInProgress.current = true;
        setActive(action);
      }
      try {
        const next = await session.read("config_sync", { action, enabled });
        if (next && generation === request.current) {
          setStatus(next);
          setError(null);
        }
      } catch (value) {
        if (generation === request.current) setError(errorOf(value).code);
      } finally {
        if (action !== "status") {
          actionInProgress.current = false;
          setActive(null);
        }
      }
    },
    [session],
  );
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function refresh() {
      await run();
      if (active) timer = setTimeout(refresh, 5000);
    }
    void refresh();
    return () => {
      active = false;
      clearTimeout(timer);
      request.current++;
    };
  }, [run]);
  return (
    <SyncContext.Provider value={{ status, error, active, run }}>
      {children}
    </SyncContext.Provider>
  );
}

function useSyncPhase() {
  const t = useLanguage();
  const { status, error, active } = useContext(SyncContext);
  const code = error || status?.error_code;
  if (active === "run" || (status?.application_running ?? status?.running))
    return { phase: "running", label: t("Syncing…", "同步中…") };
  if (
    code === "AGENT_UNAVAILABLE" ||
    (!code && (!status || status.connected === false))
  )
    return { phase: "offline", label: t("Sync disconnected", "同步未连接") };
  if (code) return { phase: "error", label: t("Sync failed", "同步失败") };
  if (!status?.registered)
    return {
      phase: "offline",
      label: t("Waiting for registration", "等待注册"),
    };
  if (!status.enabled)
    return { phase: "offline", label: t("Sync disabled", "同步已停用") };
  if (status.pending)
    return {
      phase: "ready",
      label: t("Changes waiting for sync", "更改待同步"),
    };
  if (status.last_synced_at)
    return { phase: "success", label: t("Synced", "已同步") };
  return { phase: "ready", label: t("Waiting for sync", "等待同步") };
}

export function SyncIndicator() {
  const { status, error } = useContext(SyncContext);
  const { phase, label } = useSyncPhase();
  const detail = error || status?.error_code || status?.last_synced_at;
  return (
    <span
      className={`sync-indicator sync-${phase}`}
      role="status"
      title={detail ?? label}
    >
      {label}
    </span>
  );
}

export function ConfigSync() {
  const t = useLanguage();
  const { status, error, active, run } = useContext(SyncContext);
  const { label } = useSyncPhase();
  useEffect(() => {
    void run();
  }, [run]);
  return (
    <section className="stack" aria-label="AI Config Manager">
      <h3>AI Config Manager</h3>
      <p>
        {t(
          "Sync desktop preferences. The manager controls the automatic schedule.",
          "同步桌面偏好；自动同步时间由管理器设置。",
        )}
      </p>
      <p role="status">
        {status?.registered
          ? t("Registered", "已注册")
          : t("Waiting for registration", "等待注册")}
        {" · "}
        {label}
        {" · "}
        {t("Last sync: ", "上次同步：")}
        {status?.last_synced_at || t("Never", "尚无记录")}
        {" · "}
        {status?.manager_auto_sync
          ? t("Manager schedule enabled", "管理器自动同步已开启")
          : t("Manager schedule disabled", "管理器自动同步未开启")}
      </p>
      <label className="check">
        <input
          type="checkbox"
          checked={status?.enabled === true}
          disabled={!!active || !status}
          onChange={(e) => void run("enable", e.target.checked)}
        />
        {t("Enable configuration sync", "启用配置同步")}
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={status?.auto_sync === true}
          disabled={!!active || !status}
          onChange={(e) => void run("auto", e.target.checked)}
        />
        {t("Participate in automatic sync", "参与自动同步")}
      </label>
      <div className="row">
        <button
          type="button"
          className="button secondary"
          disabled={!!active}
          onClick={() => void run("run")}
        >
          {t("Sync now", "立即同步")}
        </button>
        <button
          type="button"
          className="button secondary"
          disabled={!!active}
          onClick={() => void run()}
        >
          {t("Refresh sync status", "刷新同步状态")}
        </button>
      </div>
      <Notice>{error || status?.error_code}</Notice>
    </section>
  );
}
