import { useEffect, useState } from "react";
import { Pattern } from "../Pattern";
import { PinInput, validPin } from "../Pin";
import { useLanguage } from "../desktop";
import type { FormEvent } from "react";
import { VaultSession } from "../session";
import {
  Field,
  Modal,
  Notice,
  passwordLength,
  useTask,
  utf8Length,
} from "../ui";
import type { SelectedFile } from "../types";
export function Restore({
  session,
  onClose,
}: {
  session: VaultSession;
  onClose: () => void;
}) {
  const t = useLanguage();
  const task = useTask();
  const [file, setFile] = useState<SelectedFile | null>(null),
    [password, setPassword] = useState(""),
    [confirmed, setConfirmed] = useState(false);
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!file || !confirmed) return;
    await task.run(async () => {
      const result = await session.restore({
        selectionId: file.selectionId,
        masterPassword: password,
      });
      if (result) {
        setPassword("");
        onClose();
      }
    });
  }
  return (
    <Modal
      title={t("Restore an encrypted backup", "恢复加密备份")}
      onClose={onClose}
      busy={task.busy}
    >
      <form className="stack" onSubmit={submit}>
        <p>
          {t(
            "Your current vault will be replaced. Use the master password that protected this backup when it was made.",
            "当前密码库将被替换，请输入创建此备份时使用的主密码。",
          )}
        </p>
        <button
          type="button"
          className="button secondary"
          disabled={task.busy}
          onClick={() =>
            void task.run(async () => {
              const selected = await session.read(
                "choose_restore_file",
                undefined,
              );
              if (selected) {
                setFile(selected);
                setPassword("");
                setConfirmed(false);
              }
            })
          }
        >
          {file
            ? t(`Selected: ${file.name}`, `已选择：${file.name}`)
            : t("Choose encrypted backup", "选择加密备份")}
        </button>
        {file && (
          <>
            <Field label={t("Backup master password", "备份主密码")}>
              <input
                type="password"
                autoComplete="off"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
                disabled={task.busy}
              />
            </Field>
            <label className="check">
              <input
                type="checkbox"
                checked={confirmed}
                onChange={(e) => setConfirmed(e.target.checked)}
                disabled={task.busy}
              />
              {t(
                "I understand this replaces the current vault.",
                "我理解此操作将替换当前密码库。",
              )}
            </label>
          </>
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
            disabled={task.busy || !file || !confirmed || !password}
          >
            {task.busy
              ? t("Restoring…", "正在恢复…")
              : t("Restore vault", "恢复密码库")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
export function Auth({
  session,
  exists,
}: {
  session: VaultSession;
  exists: boolean;
}) {
  const t = useLanguage();
  const [gesture, setGesture] = useState(false);
  const [usePin, setUsePin] = useState(false);
  const [pin, setPin] = useState("");
  const [gestureError, setGestureError] = useState("");
  useEffect(() => {
    let disposed = false;
    if (exists)
      void session
        .read("gesture_status", undefined)
        .then((result) => {
          if (!disposed) {
            setGesture(result?.enabled ?? false);
            setUsePin(result?.pinEnabled ?? false);
          }
        })
        .catch(() => {});
    return () => {
      disposed = true;
    };
  }, [session, exists]);
  const [creating, setCreating] = useState(false),
    [restore, setRestore] = useState(false),
    [password, setPassword] = useState(""),
    [confirm, setConfirm] = useState(""),
    [name, setName] = useState("My quiet space"),
    [show, setShow] = useState(false);
  const task = useTask();
  const create = !exists && creating;
  const passwordBytes = utf8Length(password);
  const nameBytes = utf8Length(name.trim());
  const valid =
    passwordBytes <= 4096 &&
    (!create ||
      (passwordLength(password) >= 12 &&
        password === confirm &&
        name.trim().length > 0 &&
        nameBytes <= 128));
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!valid || restore) return;
    await task.run(async () => {
      const result = await session.authenticate(
        create ? "create_vault" : "unlock_vault",
        password,
        name,
      );
      if (result) {
        setPassword("");
        setConfirm("");
      }
    });
  }
  return (
    <main className="auth-shell">
      <aside className="auth-aside">
        <div className="brand">
          <span className="brand-mark">KEY</span>
          <span>
            quiet-key <small>提示词</small>
          </span>
        </div>
        <div className="auth-art" aria-hidden="true">
          <div className="auth-orbit orbit-one" />
          <div className="auth-orbit orbit-two" />
          <div className="auth-stone">
            q<span>{t("PRIVATE BY DESIGN", "为隐私而设计")}</span>
          </div>
          <span className="art-label">
            {t("A little less noise.", "少一点打扰。")}
            <br />
            {t("A lot more peace of mind.", "多一份安心。")}
          </span>
        </div>
        <p className="auth-caption">
          {t("Your digital life, held quietly.", "妥善守护你的数字生活。")}
          <br />
          {t(
            "One encrypted file. Only on your device.",
            "一个加密文件，仅存于本机。",
          )}
        </p>
      </aside>
      <section className="auth-card">
        <p className="eyebrow">
          {t("YOUR PERSONAL SAFE SPACE", "你的专属安全空间")}
        </p>
        <h1>
          {exists
            ? t("Welcome back.", "欢迎回来。")
            : create
              ? t("Make room for peace.", "创建私密空间。")
              : t("Keep what matters, close.", "妥善保管重要信息。")}
        </h1>
        <p className="subtitle">
          {exists
            ? t(
                "Unlock your private vault. Nothing leaves this device.",
                "解锁本地加密密码库，数据保存在此设备。",
              )
            : create
              ? t(
                  "Choose a memorable master password. It cannot be recovered if you forget it.",
                  "设置便于记忆的主密码，遗忘后无法找回。",
                )
              : t(
                  "A calm home for your passwords, private notes, and everyday essentials.",
                  "安全保存密码、私密备注与日常重要信息。",
                )}
        </p>
        {exists && gesture ? (
          <div className="stack">
            <Pattern
              disabled={task.busy}
              onComplete={(pattern) => {
                void task.run(async () => {
                  try {
                    await session.unlockGesture(pattern);
                  } catch {
                    setGestureError(
                      t(
                        "Incorrect pattern. Enter your master password.",
                        "手势错误，请使用主密码解锁。",
                      ),
                    );
                    setGesture(false);
                  }
                });
              }}
            />
            <button
              className="button secondary"
              onClick={() => setGesture(false)}
            >
              {t("Use master password", "使用主密码")}
            </button>
          </div>
        ) : exists && usePin ? (
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              if (!validPin(pin) || restore) return;
              void task.run(async () => {
                try {
                  await session.unlockPin(pin);
                } catch {
                  setGestureError(
                    t(
                      "Incorrect PIN. Enter your master password.",
                      "PIN 错误，请使用主密码解锁。",
                    ),
                  );
                  setUsePin(false);
                } finally {
                  setPin("");
                }
              });
            }}
          >
            <PinInput
              value={pin}
              onChange={setPin}
              disabled={task.busy || restore}
              autoFocus
            />
            <button
              className="button primary"
              disabled={task.busy || restore || !validPin(pin)}
            >
              {task.busy
                ? t("Opening your vault…", "正在打开密码库…")
                : t("Unlock vault", "解锁密码库")}
            </button>
            <button
              type="button"
              className="button secondary"
              disabled={task.busy}
              onClick={() => {
                setPin("");
                setUsePin(false);
              }}
            >
              {t("Use master password", "使用主密码")}
            </button>
          </form>
        ) : !exists && !creating ? (
          <div className="stack">
            <div className="feature-line">
              <span>01</span>
              <div>
                <strong>{t("Local, always", "始终保存在本机")}</strong>
                <p>
                  {t(
                    "No account, no cloud, no tracking.",
                    "无需账号，无云端，无追踪。",
                  )}
                </p>
              </div>
            </div>
            <div className="feature-line">
              <span>02</span>
              <div>
                <strong>{t("One strong key", "一把安全的钥匙")}</strong>
                <p>
                  {t(
                    "Your master password protects everything.",
                    "主密码守护你的全部信息。",
                  )}
                </p>
              </div>
            </div>
            <button
              className="button primary"
              onClick={() => {
                setShow(false);
                task.clearError();
                setCreating(true);
              }}
            >
              {t("Create a vault", "创建密码库")}{" "}
              <span aria-hidden="true">↗</span>
            </button>
          </div>
        ) : (
          <form className="stack" onSubmit={submit}>
            {create && (
              <Field label={t("Vault name", "密码库名称")}>
                <input
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  maxLength={128}
                  required
                  disabled={task.busy}
                />
              </Field>
            )}
            <Field
              label={t("Master password", "主密码")}
              hint={
                create
                  ? t(
                      "At least 12 characters. Spaces and Unicode are preserved exactly.",
                      "至少 12 个字符，空格与 Unicode 字符原样保留。",
                    )
                  : undefined
              }
            >
              <div className="input-action">
                <input
                  autoFocus
                  type={show ? "text" : "password"}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  autoComplete="off"
                  required
                  disabled={task.busy || restore}
                />
                <button
                  type="button"
                  aria-label={
                    show
                      ? t("Hide master password", "隐藏主密码")
                      : t("Show master password", "显示主密码")
                  }
                  onClick={() => setShow(!show)}
                >
                  {show ? t("Hide", "隐藏") : t("Show", "显示")}
                </button>
              </div>
            </Field>
            {create && (
              <Field label={t("Confirm master password", "确认主密码")}>
                <input
                  type="password"
                  value={confirm}
                  onChange={(e) => setConfirm(e.target.value)}
                  autoComplete="off"
                  required
                  disabled={task.busy}
                />
              </Field>
            )}
            {create && confirm && password !== confirm && (
              <Notice>
                {t("Passwords do not match.", "两次输入的密码不一致。")}
              </Notice>
            )}
            {create && nameBytes > 128 && (
              <Notice>
                {t(
                  "Vault name must be at most 128 UTF-8 bytes.",
                  "密码库名称不能超过 128 个 UTF-8 字节。",
                )}
              </Notice>
            )}
            {passwordBytes > 4096 && (
              <Notice>
                {t(
                  "Master password must be at most 4096 UTF-8 bytes.",
                  "主密码不能超过 4096 个 UTF-8 字节。",
                )}
              </Notice>
            )}
            <Notice>{task.error}</Notice>
            <button
              className="button primary"
              disabled={task.busy || restore || !password || !valid}
            >
              {task.busy
                ? t("Opening your vault…", "正在打开密码库…")
                : create
                  ? t("Create encrypted vault", "创建加密密码库")
                  : t("Unlock vault", "解锁密码库")}
            </button>
            {create && (
              <button
                type="button"
                className="button ghost"
                disabled={task.busy}
                onClick={() => {
                  setPassword("");
                  setConfirm("");
                  setShow(false);
                  task.clearError();
                  setCreating(false);
                }}
              >
                {t("Back", "返回")}
              </button>
            )}
          </form>
        )}
        <Notice>{gestureError}</Notice>
        <button
          className="text-button restore-link"
          disabled={task.busy}
          onClick={() => setRestore(true)}
        >
          {t("Restore from an encrypted backup", "从加密备份恢复")}
        </button>
        <div className="auth-footnote">
          <span aria-hidden="true">◇</span>{" "}
          {t(
            "Your master password stays on this device.",
            "主密码仅在此设备使用。",
          )}
        </div>
      </section>
      {restore && (
        <Restore session={session} onClose={() => setRestore(false)} />
      )}
    </main>
  );
}
