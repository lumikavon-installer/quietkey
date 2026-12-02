import { useEffect, useState } from "react";
import { useLanguage } from "../desktop";
import { Notice, useTask } from "../ui";
import type { VaultSession } from "../session";
import type { ConfigSyncStatus } from "../types";

export function ConfigSync({ session }: { session: VaultSession }) {
  const t = useLanguage(),
    task = useTask();
  const [status, setStatus] = useState<ConfigSyncStatus | null>(null);
  async function run(
    action: "status" | "run" | "enable" | "auto" = "status",
    enabled?: boolean,
  ) {
    await task.run(async () => {
      const next = await session.read("config_sync", { action, enabled });
      if (next) setStatus(next);
    });
  }
  useEffect(() => {
    void run();
  }, [session]);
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
        {status?.error_code === "AGENT_UNAVAILABLE"
          ? t("Manager unavailable", "管理器不可用")
          : status
            ? t("Manager connected", "管理器已连接")
            : "…"}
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
          disabled={task.busy || !status}
          onChange={(e) => void run("enable", e.target.checked)}
        />
        {t("Enable configuration sync", "启用配置同步")}
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={status?.auto_sync === true}
          disabled={task.busy || !status}
          onChange={(e) => void run("auto", e.target.checked)}
        />
        {t("Participate in automatic sync", "参与自动同步")}
      </label>
      <div className="row">
        <button
          type="button"
          className="button secondary"
          disabled={task.busy}
          onClick={() => void run("run")}
        >
          {t("Sync now", "立即同步")}
        </button>
        <button
          type="button"
          className="button secondary"
          disabled={task.busy}
          onClick={() => void run()}
        >
          {t("Refresh sync status", "刷新同步状态")}
        </button>
      </div>
      <Notice>{task.error || status?.error_code}</Notice>
    </section>
  );
}
