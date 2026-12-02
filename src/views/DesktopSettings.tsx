import { useEffect, useRef, useState } from "react";
import { ConfigSync } from "./ConfigSync";
import { applyPreferences, useLanguage, usePreferences } from "../desktop";
import { Field, Modal, Notice, useTask } from "../ui";
import { Pattern } from "../Pattern";
import { PinInput, validPin } from "../Pin";
import type { VaultSession } from "../session";
import type { UnlockMethod } from "../types";
export function DesktopSettings({ session }: { session: VaultSession }) {
  const current = usePreferences();
  const [preferences, setPreferences] = useState(current);
  const baseline = useRef(current);
  useEffect(() => {
    if (JSON.stringify(preferences) === JSON.stringify(baseline.current)) {
      setPreferences(current);
      baseline.current = current;
    }
  }, [current]);
  const t = useLanguage();
  const task = useTask();
  const [saved, setSaved] = useState(false);
  const [registered, setRegistered] = useState(true);
  useEffect(() => {
    void session
      .read("quick_shortcut_status", undefined)
      .then((value) => {
        if (value) setRegistered(value.registered);
      })
      .catch(() => {});
  }, [session]);
  return (
    <section className="card stack">
      <h2>{t("Desktop & startup", "桌面与启动")}</h2>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void task.run(async () => {
            const merged = { ...current };
            for (const key of Object.keys(
              preferences,
            ) as (keyof typeof preferences)[]) {
              if (preferences[key] !== baseline.current[key])
                Object.assign(merged, { [key]: preferences[key] });
            }
            const result = await session.read("update_preferences", merged);
            if (result) {
              baseline.current = result;
              setPreferences(result);
              applyPreferences(result);
              setRegistered(true);
              setSaved(true);
            }
          });
        }}
      >
        {(
          [
            ["autoStart", "Start at login", "开机自启动"],
            ["silentStart", "Start silently in the tray", "静默启动到托盘"],
            [
              "closeToTray",
              "Close to tray (locks the vault)",
              "关闭到托盘（同时锁定密码库）",
            ],
          ] as const
        ).map(([key, en, zh]) => (
          <label className="check" key={key}>
            <input
              type="checkbox"
              checked={preferences[key]}
              disabled={task.busy}
              onChange={(e) => {
                setSaved(false);
                setPreferences({ ...preferences, [key]: e.target.checked });
              }}
            />
            {t(en, zh)}
          </label>
        ))}
        <Field label={t("Language", "语言")}>
          <select
            value={preferences.language}
            disabled={task.busy}
            onChange={(e) => {
              setSaved(false);
              setPreferences({
                ...preferences,
                language: e.target.value as "en" | "zh-CN",
              });
            }}
          >
            <option value="en">English</option>
            <option value="zh-CN">简体中文</option>
          </select>
        </Field>
        <Field
          label={t("Quick search shortcut", "快捷搜索快捷键")}
          hint={t(
            "Press a combination, or type one such as Ctrl+Alt+K. Authenticate each time the window opens.",
            "按下快捷键组合，或输入如 Ctrl+Alt+K。每次打开快捷窗口均需认证。",
          )}
        >
          <input
            data-shortcut-recorder
            value={preferences.quickSearchShortcut ?? "Ctrl+Alt+K"}
            disabled={task.busy}
            required
            maxLength={128}
            onChange={(e) => {
              setSaved(false);
              setPreferences({
                ...preferences,
                quickSearchShortcut: e.target.value,
              });
            }}
            onKeyDown={(e) => {
              if (
                e.key === "Tab" ||
                e.key === "Escape" ||
                ["Control", "Alt", "Shift", "Meta"].includes(e.key)
              )
                return;
              if (!e.ctrlKey && !e.altKey && !e.metaKey) return;
              e.preventDefault();
              const key = e.code.startsWith("Key")
                ? e.code.slice(3)
                : e.code.startsWith("Digit")
                  ? e.code.slice(5)
                  : e.code;
              setSaved(false);
              setPreferences({
                ...preferences,
                quickSearchShortcut: [
                  e.ctrlKey && "Ctrl",
                  e.altKey && "Alt",
                  e.shiftKey && "Shift",
                  e.metaKey && "Super",
                  key,
                ]
                  .filter(Boolean)
                  .join("+"),
              });
            }}
          />
        </Field>
        {!registered && (
          <Notice>
            {t(
              "The shortcut could not be registered. Choose another combination and save.",
              "快捷键注册失败，请更换组合后保存。",
            )}
          </Notice>
        )}
        <button
          type="button"
          className="button secondary"
          disabled={task.busy}
          onClick={() =>
            void task.run(() =>
              session.read("quick_window", { action: "toggle" }),
            )
          }
        >
          {t("Open quick search", "打开快捷搜索")}
        </button>
        <button className="button primary" disabled={task.busy}>
          {t("Save settings", "保存设置")}
        </button>
        {saved && (
          <Notice tone="success">{t("Settings saved.", "设置已保存。")}</Notice>
        )}
      </form>
      <Notice>{task.error}</Notice>
      <ConfigSync session={session} />
    </section>
  );
}
export function GestureSettings({ session }: { session: VaultSession }) {
  const t = useLanguage(),
    task = useTask();
  const [status, setStatus] = useState({
    configured: false,
    pinConfigured: false,
    method: "password" as UnlockMethod,
  });
  const [open, setOpen] = useState(false);
  const [pinOpen, setPinOpen] = useState(false);
  const [message, setMessage] = useState("");
  async function refresh() {
    const result = await session.read("gesture_status", undefined);
    if (result)
      setStatus({
        configured: result.configured ?? result.enabled,
        pinConfigured: result.pinConfigured ?? false,
        method: result.method ?? (result.enabled ? "gesture" : "password"),
      });
  }
  useEffect(() => {
    void task.run(refresh);
  }, [session]);
  return (
    <section className="card stack">
      <h2>{t("Unlock method", "解锁方式")}</h2>
      <Field label={t("Default unlock method", "默认解锁方式")}>
        <select
          value={status.method}
          disabled={task.busy}
          onChange={(e) => {
            const method = e.target.value as UnlockMethod;
            setMessage("");
            if (method === "gesture" && !status.configured) {
              setOpen(true);
              return;
            }
            if (method === "pin" && !status.pinConfigured) {
              setPinOpen(true);
              return;
            }
            void task.run(async () => {
              if (
                (await session.read("set_unlock_method", { method })) !==
                undefined
              ) {
                await refresh();
                setMessage(t("Unlock method saved.", "解锁方式已保存。"));
              }
            });
          }}
        >
          <option value="password">{t("Password unlock", "密码解锁")}</option>
          <option value="gesture">{t("Gesture unlock", "手势解锁")}</option>
          <option value="pin">{t("PIN unlock", "PIN 解锁")}</option>
        </select>
      </Field>
      <p>
        {t(
          "An incorrect pattern or PIN requires your master password. Changing the master password removes both credentials.",
          "手势或 PIN 错误后需要主密码；修改主密码后需重新设置手势和 PIN。",
        )}
      </p>
      <button
        className="button primary"
        disabled={task.busy}
        onClick={() => {
          setMessage("");
          setOpen(true);
        }}
      >
        {status.configured
          ? t("Change pattern", "修改手势")
          : t("Set up pattern", "设置手势")}
      </button>
      {status.configured && (
        <button
          className="button secondary"
          disabled={task.busy}
          onClick={() =>
            void task.run(async () => {
              if (
                (await session.read("remove_gesture", undefined)) !== undefined
              )
                await refresh();
            })
          }
        >
          {t("Remove pattern", "移除手势")}
        </button>
      )}
      <button
        className="button primary"
        disabled={task.busy}
        onClick={() => {
          setMessage("");
          setPinOpen(true);
        }}
      >
        {status.pinConfigured
          ? t("Change PIN", "修改 PIN")
          : t("Set up PIN", "设置 PIN")}
      </button>
      {status.pinConfigured && (
        <button
          className="button secondary"
          disabled={task.busy}
          onClick={() =>
            void task.run(async () => {
              if ((await session.read("remove_pin", undefined)) !== undefined) {
                await refresh();
                setMessage(t("PIN removed.", "PIN 已移除。"));
              }
            })
          }
        >
          {t("Remove PIN", "移除 PIN")}
        </button>
      )}
      <Notice tone="success">{message}</Notice>
      <Notice>{task.error}</Notice>
      {open && (
        <GestureDialog
          session={session}
          onClose={() => setOpen(false)}
          onSaved={() => {
            setOpen(false);
            setMessage(t("Pattern saved.", "手势已保存。"));
            void task.run(refresh);
          }}
        />
      )}
      {pinOpen && (
        <PinDialog
          session={session}
          onClose={() => setPinOpen(false)}
          onSaved={() => {
            setPinOpen(false);
            setMessage(t("PIN saved.", "PIN 已保存。"));
            void task.run(refresh);
          }}
        />
      )}
    </section>
  );
}
function PinDialog({
  session,
  onClose,
  onSaved,
}: {
  session: VaultSession;
  onClose: () => void;
  onSaved: () => void;
}) {
  const t = useLanguage();
  const task = useTask();
  const [master, setMaster] = useState("");
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  return (
    <Modal
      title={t("Set up PIN", "设置 PIN")}
      onClose={onClose}
      busy={task.busy}
    >
      <form
        className="stack"
        onSubmit={(event) => {
          event.preventDefault();
          if (!validPin(pin) || pin !== confirm || !master) return;
          void task.run(async () => {
            if (
              (await session.read("set_pin", {
                masterPassword: master,
                pin,
              })) !== undefined
            ) {
              setMaster("");
              setPin("");
              setConfirm("");
              onSaved();
            }
          });
        }}
      >
        <p>
          {t(
            "Verify your master password and choose a PIN for this device. An incorrect PIN requires your master password.",
            "验证主密码，并为此设备设置 PIN。PIN 输入错误后需要使用主密码。",
          )}
        </p>
        <Field label={t("Current master password", "当前主密码")}>
          <input
            type="password"
            autoComplete="off"
            required
            maxLength={4096}
            value={master}
            disabled={task.busy}
            onChange={(event) => setMaster(event.target.value)}
          />
        </Field>
        <PinInput value={pin} onChange={setPin} disabled={task.busy} />
        <PinInput
          value={confirm}
          onChange={setConfirm}
          disabled={task.busy}
          confirm
        />
        {confirm && pin !== confirm && (
          <Notice>{t("PINs do not match.", "两次输入的 PIN 不一致。")}</Notice>
        )}
        <Notice>{task.error}</Notice>
        <div className="modal-footer">
          <button
            type="button"
            className="button secondary"
            disabled={task.busy}
            onClick={onClose}
          >
            {t("Cancel", "取消")}
          </button>
          <button
            className="button primary"
            disabled={task.busy || !master || !validPin(pin) || pin !== confirm}
          >
            {t("Save PIN", "保存 PIN")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
function GestureDialog({
  session,
  onClose,
  onSaved,
}: {
  session: VaultSession;
  onClose: () => void;
  onSaved: () => void;
}) {
  const t = useLanguage(),
    task = useTask();
  const [master, setMaster] = useState(""),
    [first, setFirst] = useState(""),
    [message, setMessage] = useState("");
  const [verified, setVerified] = useState(false);
  return (
    <Modal
      title={t("Set up pattern", "设置手势")}
      onClose={onClose}
      busy={task.busy}
    >
      {!verified ? (
        <form
          className="stack"
          onSubmit={(e) => {
            e.preventDefault();
            void task.run(async () => {
              if (
                (await session.read("verify_master_password", {
                  masterPassword: master,
                })) !== undefined
              )
                setVerified(true);
            });
          }}
        >
          <p>
            {t(
              "Verify your current master password before drawing a pattern.",
              "请先验证当前主密码，再绘制新手势。",
            )}
          </p>
          <Field label={t("Current master password", "当前主密码")}>
            <input
              type="password"
              autoComplete="off"
              required
              value={master}
              disabled={task.busy}
              onChange={(e) => setMaster(e.target.value)}
            />
          </Field>
          <Notice>{task.error}</Notice>
          <button className="button primary" disabled={task.busy || !master}>
            {t("Continue", "下一步")}
          </button>
        </form>
      ) : (
        <div className="stack">
          <p>
            {t(
              "Set a pattern of 4–9 points, then repeat it. A wrong pattern requires your master password. Changing the master password removes the pattern.",
              "连接 4–9 个点，并重复确认。手势错误后需要主密码，修改主密码后需重新设置手势。",
            )}
          </p>
          <p>
            {first
              ? t("Repeat your pattern", "请再次绘制手势")
              : t("Draw your new pattern", "请绘制新手势")}
          </p>
          <Pattern
            disabled={task.busy || !master}
            onComplete={(pattern) => {
              setMessage("");
              if (pattern.length < 4) {
                setMessage(t("Use at least 4 points.", "请连接至少 4 个点。"));
                return;
              }
              if (!first) {
                setFirst(pattern);
                return;
              }
              if (first !== pattern) {
                setFirst("");
                setMessage(
                  t(
                    "Patterns differ. Try again.",
                    "两次手势不同，请重新绘制。",
                  ),
                );
                return;
              }
              void task.run(async () => {
                const result = await session.read("set_gesture", {
                  masterPassword: master,
                  pattern,
                });
                if (result !== undefined) {
                  setMessage(t("Pattern saved.", "手势已保存。"));
                  setMaster("");
                  setFirst("");
                  onSaved();
                }
              });
            }}
          />
          <div className="row">
            <button
              className="button secondary"
              disabled={task.busy}
              onClick={() => {
                setFirst("");
                setMessage("");
              }}
            >
              {t("Reset drawing", "重新绘制")}
            </button>
          </div>
          <Notice tone="success">{message}</Notice>
          <Notice>{task.error}</Notice>
        </div>
      )}
    </Modal>
  );
}
