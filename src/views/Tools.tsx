import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import type {
  BackupReceipt,
  GeneratorOptions,
  Group,
  SecurityReport,
  Settings,
  Snapshot,
} from "../types";
import { VaultSession, errorOf } from "../session";
import {
  Empty,
  Field,
  Heading,
  Modal,
  Notice,
  passwordLength,
  relativeDate,
  useTask,
  utf8Length,
} from "../ui";
import { Restore } from "./Auth";
import { DesktopSettings, GestureSettings } from "./DesktopSettings";
import { useLanguage } from "../desktop";
export function Generator({ session }: { session: VaultSession }) {
  const t = useLanguage();
  const [options, setOptions] = useState<GeneratorOptions>({
      length: 12,
      uppercase: true,
      lowercase: true,
      digits: true,
      symbols: true,
      excludeAmbiguous: true,
    }),
    [password, setPassword] = useState("");
  const task = useTask();
  return (
    <>
      <Heading
        eyebrow={t("A STRONGER START", "更安全的开始")}
        title={t("Something hard to guess.", "生成难以猜测的密码。")}
      >
        {t(
          "Create a strong, random password on your device.",
          "在本机生成安全的随机密码。",
        )}
      </Heading>
      <section className="card stack generator">
        <div
          className="generated-value"
          aria-label={t("Generated password", "生成的密码")}
          aria-live="polite"
        >
          {password || t("Your next strong password", "在这里生成高强度密码")}
        </div>
        <div className="row">
          <button
            className="button primary"
            disabled={
              task.busy ||
              ![
                options.uppercase,
                options.lowercase,
                options.digits,
                options.symbols,
              ].some(Boolean)
            }
            onClick={() =>
              void task.run(async () => {
                setPassword("");
                const value = await session.read("generate_password", options);
                if (value) setPassword(value);
              })
            }
          >
            {t("Generate password", "生成密码")}
          </button>
          <button
            className="button secondary"
            disabled={task.busy || !password}
            onClick={() =>
              void task.run(() => session.read("copy_generated", { password }))
            }
          >
            {t("Copy generated password", "复制生成的密码")}
          </button>
        </div>
        <Field
          label={t(
            `Length · ${options.length} characters`,
            `长度 · ${options.length} 个字符`,
          )}
        >
          <input
            type="range"
            min={8}
            max={128}
            disabled={task.busy}
            value={options.length}
            onChange={(e) => {
              setPassword("");
              task.clearError();
              setOptions((o) => ({ ...o, length: Number(e.target.value) }));
            }}
          />
        </Field>
        <div className="form-grid">
          {(
            [
              "uppercase",
              "lowercase",
              "digits",
              "symbols",
              "excludeAmbiguous",
            ] as const
          ).map((key) => (
            <label className="check" key={key}>
              <input
                type="checkbox"
                disabled={task.busy}
                checked={options[key]}
                onChange={(e) => {
                  setPassword("");
                  task.clearError();
                  setOptions((o) => ({ ...o, [key]: e.target.checked }));
                }}
              />
              {
                {
                  uppercase: t("Uppercase A–Z", "大写字母 A–Z"),
                  lowercase: t("Lowercase a–z", "小写字母 a–z"),
                  digits: t("Numbers 0–9", "数字 0–9"),
                  symbols: t("Symbols !@#", "符号 !@#"),
                  excludeAmbiguous: t(
                    "Avoid lookalike characters",
                    "排除易混淆字符",
                  ),
                }[key]
              }
            </label>
          ))}
        </div>
        <Notice>{task.error}</Notice>
        <p className="hint">
          {t(
            "Generated values remain only in memory until you save one to an entry. Locking clears this view.",
            "生成的密码在保存到条目前仅保留在内存中，锁定后会清除此视图。",
          )}
        </p>
      </section>
    </>
  );
}
export function Groups({
  session,
  snapshot,
  onOpen,
}: {
  session: VaultSession;
  snapshot: Snapshot;
  onOpen: (id: string) => void;
}) {
  const t = useLanguage();
  const [editing, setEditing] = useState<Group | null | undefined>(undefined),
    [name, setName] = useState(""),
    [deleting, setDeleting] = useState<Group | null>(null),
    [query, setQuery] = useState(""),
    [page, setPage] = useState(0);
  const task = useTask();
  const editRevision = useRef(snapshot.revision);
  const deleteRevision = useRef(snapshot.revision);
  const groups = snapshot.groups
    .filter((g) =>
      g.name.toLocaleLowerCase().includes(query.toLocaleLowerCase()),
    )
    .sort((a, b) => a.name.localeCompare(b.name));
  const current = Math.min(
    page,
    Math.max(0, Math.ceil(groups.length / 60) - 1),
  );
  const nameValid =
    !!name.trim() && utf8Length(name.trim()) <= 512 && !name.includes("\0");
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!nameValid) return;
    await task.run(async () => {
      const value = await session.mutate("save_group", {
        group: { id: editing?.id ?? "", name },
        revision: editRevision.current,
      });
      if (value) setEditing(undefined);
    });
  }
  return (
    <>
      <Heading
        eyebrow={t("A LITTLE ORGANIZATION", "有序整理")}
        title={t("Give everything a place.", "为每个条目找到归属。")}
        actions={
          <button
            className="button primary"
            onClick={() => {
              task.clearError();
              editRevision.current = snapshot.revision;
              setName("");
              setEditing(null);
            }}
          >
            {t("＋ New group", "＋ 新建分组")}
          </button>
        }
      >
        {t(
          "Simple named groups for the different parts of your life.",
          "用分组整理生活和工作中的不同条目。",
        )}
      </Heading>
      <Field label={t("Find a group", "查找分组")}>
        <input
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setPage(0);
          }}
          placeholder={t("Search groups…", "搜索分组…")}
        />
      </Field>
      {!groups.length ? (
        <Empty
          title={
            query
              ? t("No matching groups", "没有匹配的分组")
              : t("Room to organize", "开始整理分组")
          }
        >
          {query
            ? t(
                "Try a different name or clear the search.",
                "请更换关键词或清空搜索。",
              )
            : t(
                "Create a group such as Personal, Work, or Personal / Travel.",
                "创建分组，例如：个人、工作或个人 / 旅行。",
              )}
        </Empty>
      ) : (
        <>
          <div className="group-grid">
            {groups.slice(current * 60, current * 60 + 60).map((group) => (
              <article className="group-card" key={group.id}>
                <span className="group-symbol" aria-hidden="true">
                  ▱
                </span>
                <h2>
                  <button
                    className="text-button"
                    onClick={() => onOpen(group.id)}
                  >
                    {group.name}
                  </button>
                </h2>
                <p>
                  {
                    snapshot.entries.filter((e) => e.groupId === group.id)
                      .length
                  }{" "}
                  {t("entries", "个条目")}
                </p>
                <div className="row">
                  <button
                    className="text-button"
                    onClick={() => {
                      task.clearError();
                      editRevision.current = snapshot.revision;
                      setName(group.name);
                      setEditing(group);
                    }}
                  >
                    {t("Rename", "重命名")}
                  </button>
                  <button
                    className="text-button danger"
                    onClick={() => {
                      task.clearError();
                      deleteRevision.current = snapshot.revision;
                      setDeleting(group);
                    }}
                  >
                    {t("Delete group", "删除分组")}
                  </button>
                </div>
              </article>
            ))}
          </div>
          <div className="pagination">
            <button disabled={!current} onClick={() => setPage(current - 1)}>
              {t("Previous", "上一页")}
            </button>
            <span>{t(`Page ${current + 1}`, `第 ${current + 1} 页`)}</span>
            <button
              disabled={(current + 1) * 60 >= groups.length}
              onClick={() => setPage(current + 1)}
            >
              {t("Next", "下一页")}
            </button>
          </div>
        </>
      )}
      {editing !== undefined && (
        <Modal
          title={
            editing
              ? t("Rename group", "重命名分组")
              : t("New group", "新建分组")
          }
          onClose={() => setEditing(undefined)}
          busy={task.busy}
        >
          <form className="stack" onSubmit={submit}>
            <Field
              label={t("Group name", "分组名称")}
              hint={t(
                "Use / to name a nested path.",
                "使用 / 表示嵌套的分组路径。",
              )}
            >
              <input
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                maxLength={512}
                disabled={task.busy}
              />
            </Field>
            {name && !nameValid && (
              <Notice>
                {t(
                  "Group name must contain 1–512 UTF-8 bytes and no null characters.",
                  "分组名称须为 1–512 个 UTF-8 字节，且不含空字符。",
                )}
              </Notice>
            )}
            <Notice>{task.error}</Notice>
            <button
              className="button primary"
              disabled={task.busy || !nameValid}
            >
              {t("Save group", "保存分组")}
            </button>
          </form>
        </Modal>
      )}
      {deleting && (
        <Modal
          title={t("Delete this group?", "删除此分组？")}
          onClose={() => setDeleting(null)}
          busy={task.busy}
        >
          <p>
            {t(
              `“${deleting.name}” will be removed. Its entries will be kept and moved to Ungrouped.`,
              `将删除“${deleting.name}”。其中条目会保留，并移至未分组。`,
            )}
          </p>
          <Notice>{task.error}</Notice>
          <div className="modal-footer">
            <button
              className="button secondary"
              disabled={task.busy}
              onClick={() => setDeleting(null)}
            >
              {t("Cancel", "取消")}
            </button>
            <button
              className="button danger"
              disabled={task.busy}
              onClick={() =>
                void task.run(async () => {
                  const result = await session.mutate("delete_group", {
                    id: deleting.id,
                    revision: deleteRevision.current,
                  });
                  if (result) setDeleting(null);
                })
              }
            >
              {t("Delete group, keep entries", "删除分组并保留条目")}
            </button>
          </div>
        </Modal>
      )}
    </>
  );
}
export function Backups({ session }: { session: VaultSession }) {
  const t = useLanguage();
  const [receipt, setReceipt] = useState<BackupReceipt | null>(null),
    [restore, setRestore] = useState(false);
  const task = useTask();
  return (
    <>
      <Heading
        eyebrow={t("A LITTLE EXTRA PEACE", "多一份安心")}
        title={t("Keep a safe copy.", "保留一份安全备份。")}
      >
        {t(
          "An encrypted backup is your way back from a lost or damaged device.",
          "设备丢失或损坏时，可以通过加密备份恢复数据。",
        )}
      </Heading>
      <div className="two-cards">
        <section className="card stack">
          <span className="card-icon" aria-hidden="true">
            ↗
          </span>
          <h2>{t("Save an encrypted backup", "保存加密备份")}</h2>
          <p>
            {t(
              "Choose a private location, ideally on a separate drive. This copy uses your current master password.",
              "请选择私密位置，建议保存在另一块磁盘上。此备份使用当前主密码。",
            )}
          </p>
          <button
            className="button primary"
            disabled={task.busy}
            onClick={() =>
              void task.run(async () => {
                setReceipt(null);
                const value = await session.read("backup_vault", undefined);
                if (value) setReceipt(value);
              })
            }
          >
            {task.busy
              ? t("Saving…", "正在保存…")
              : t("Create encrypted backup", "创建加密备份")}
          </button>
          {receipt && (
            <Notice tone="success">
              {t(
                `Backup saved at ${relativeDate(receipt.createdAt)}.`,
                `备份已保存，时间：${relativeDate(receipt.createdAt)}。`,
              )}
              <br />
              <span className="break-anywhere">{receipt.path}</span>
            </Notice>
          )}
          <Notice>{task.error}</Notice>
        </section>
        <section className="card stack">
          <span className="card-icon" aria-hidden="true">
            ↙
          </span>
          <h2>{t("Restore a previous copy", "恢复已有备份")}</h2>
          <p>
            {t(
              "Replace this vault with an encrypted backup. You will need the password used when that copy was created.",
              "使用加密备份替换当前密码库。恢复时需要备份创建时使用的主密码。",
            )}
          </p>
          <button className="button secondary" onClick={() => setRestore(true)}>
            {t("Restore backup", "恢复备份")}
          </button>
        </section>
      </div>
      <Notice tone="warning">
        {t(
          "Changing your master password does not update external backups. Keep track of the password for each copy.",
          "修改主密码不会更新外部备份，请记住各份备份对应的密码。",
        )}
      </Notice>
      {restore && (
        <Restore session={session} onClose={() => setRestore(false)} />
      )}
    </>
  );
}
export function SettingsView({
  session,
  snapshot,
}: {
  session: VaultSession;
  snapshot: Snapshot;
}) {
  const t = useLanguage();
  const [tab, setTab] = useState("general");
  const [passwordDialog, setPasswordDialog] = useState(false);
  function closePasswordDialog() {
    setPasswordDialog(false);
    setCurrent("");
    setNext("");
    setConfirm("");
    task.clearError();
  }
  const [settings, setSettings] = useState<Settings>(snapshot.settings),
    [current, setCurrent] = useState(""),
    [next, setNext] = useState(""),
    [confirm, setConfirm] = useState("");
  const task = useTask();
  const baseRevision = useRef(snapshot.revision);
  const [saved, setSaved] = useState(false);
  return (
    <>
      <Heading
        eyebrow={t("MADE FOR YOUR ROUTINE", "按习惯设置")}
        title={t("Your space, your settings.", "设置")}
      >
        {t(
          "Thoughtful defaults. A few choices to make them yours.",
          "按使用习惯调整启动、隐私和解锁方式。",
        )}
      </Heading>
      <div
        className="settings-tabs"
        role="tablist"
        aria-label={t("Settings", "设置")}
        inert={task.busy}
      >
        {[
          ["general", "General", "常规"],
          ["privacy", "Privacy & appearance", "隐私与外观"],
          ["gesture", "Unlock methods", "解锁方式"],
          ["password", "Master password", "主密码"],
        ].map(([id, en, zh]) => (
          <button
            key={id}
            type="button"
            id={`tab-${id}`}
            role="tab"
            aria-selected={tab === id}
            aria-controls={`panel-${id}`}
            tabIndex={tab === id ? 0 : -1}
            onClick={() => setTab(id)}
            onKeyDown={(e) => {
              const tabs = ["general", "privacy", "gesture", "password"];
              if (["ArrowRight", "ArrowLeft", "Home", "End"].includes(e.key)) {
                e.preventDefault();
                const next =
                  e.key === "Home"
                    ? tabs[0]
                    : e.key === "End"
                      ? tabs[tabs.length - 1]
                      : tabs[
                          (tabs.indexOf(id) +
                            (e.key === "ArrowRight" ? 1 : tabs.length - 1)) %
                            tabs.length
                        ];
                setTab(next);
                document.getElementById(`tab-${next}`)?.focus();
              }
            }}
          >
            {t(en, zh)}
          </button>
        ))}
      </div>
      <div
        role="tabpanel"
        id="panel-general"
        aria-labelledby="tab-general"
        hidden={tab !== "general"}
        tabIndex={0}
      >
        {tab === "general" && <DesktopSettings session={session} />}
      </div>
      <div
        role="tabpanel"
        id="panel-gesture"
        aria-labelledby="tab-gesture"
        hidden={tab !== "gesture"}
        tabIndex={0}
      >
        {tab === "gesture" && <GestureSettings session={session} />}
      </div>
      <div
        role="tabpanel"
        id="panel-privacy"
        aria-labelledby="tab-privacy"
        hidden={tab !== "privacy"}
        tabIndex={0}
      >
        {tab === "privacy" && (
          <section className="card stack">
            <h2>{t("Privacy & appearance", "隐私与外观")}</h2>
            <form
              className="stack"
              onSubmit={(e) => {
                e.preventDefault();
                void task.run(async () => {
                  setSaved(false);
                  const result = await session.mutate("update_settings", {
                    settings,
                    revision: baseRevision.current,
                  });
                  if (result) {
                    baseRevision.current = result.revision;
                    setSaved(true);
                  }
                });
              }}
            >
              <div className="form-grid">
                <Field
                  label={t(
                    "Auto-lock after inactivity (minutes)",
                    "闲置自动锁定（分钟）",
                  )}
                >
                  <input
                    type="number"
                    min={1}
                    max={120}
                    required
                    disabled={task.busy}
                    value={settings.autoLockMinutes}
                    onChange={(e) => {
                      setSaved(false);
                      setSettings((s) => ({
                        ...s,
                        autoLockMinutes: Number(e.target.value),
                      }));
                    }}
                  />
                </Field>
                <Field
                  label={t(
                    "Clear clipboard after (seconds)",
                    "用户名和网址剪贴板清除时间（秒）",
                  )}
                  hint={t(
                    "Copied passwords always clear after 30 seconds.",
                    "密码复制后固定 30 秒清除。此项仅控制用户名和网址。",
                  )}
                >
                  <input
                    type="number"
                    min={5}
                    max={120}
                    required
                    disabled={task.busy}
                    value={settings.clipboardSeconds}
                    onChange={(e) => {
                      setSaved(false);
                      setSettings((s) => ({
                        ...s,
                        clipboardSeconds: Number(e.target.value),
                      }));
                    }}
                  />
                </Field>
                <Field
                  label={t(
                    "Hide revealed passwords after (seconds)",
                    "已显示密码的隐藏时间（秒）",
                  )}
                >
                  <input
                    type="number"
                    min={5}
                    max={60}
                    required
                    disabled={task.busy}
                    value={settings.revealSeconds}
                    onChange={(e) => {
                      setSaved(false);
                      setSettings((s) => ({
                        ...s,
                        revealSeconds: Number(e.target.value),
                      }));
                    }}
                  />
                </Field>
                <Field label={t("Appearance", "外观")}>
                  <select
                    disabled={task.busy}
                    value={settings.theme}
                    onChange={(e) => {
                      setSaved(false);
                      setSettings((s) => ({
                        ...s,
                        theme: e.target.value as Settings["theme"],
                      }));
                    }}
                  >
                    <option value="system">
                      {t("Follow system", "跟随系统")}
                    </option>
                    <option value="light">{t("Light", "浅色")}</option>
                    <option value="dark">{t("Dark", "深色")}</option>
                  </select>
                </Field>
              </div>
              <label className="check">
                <input
                  type="checkbox"
                  disabled={task.busy}
                  checked={settings.lockOnBlur}
                  onChange={(e) => {
                    setSaved(false);
                    setSettings((s) => ({
                      ...s,
                      lockOnBlur: e.target.checked,
                    }));
                  }}
                />
                {t("Lock when the app loses focus", "窗口失去焦点时锁定")}
              </label>
              <button className="button primary" disabled={task.busy}>
                {t("Save settings", "保存设置")}
              </button>
              {saved && (
                <Notice tone="success">
                  {t("Settings saved.", "设置已保存。")}
                </Notice>
              )}
            </form>
          </section>
        )}
      </div>
      <div
        role="tabpanel"
        id="panel-password"
        aria-labelledby="tab-password"
        hidden={tab !== "password"}
        tabIndex={0}
      >
        {tab === "password" && (
          <section className="card stack">
            <h2>{t("Change master password", "修改主密码")}</h2>
            <p>
              {t(
                "Use the new password for this vault after the change. Existing external backups keep their original password.",
                "修改后请使用新密码解锁当前密码库。已有外部备份仍使用备份时的密码。",
              )}
            </p>
            <button
              className="button primary"
              onClick={() => setPasswordDialog(true)}
            >
              {t("Change master password", "修改主密码")}
            </button>
            {passwordDialog && (
              <Modal
                title={t("Change master password", "修改主密码")}
                onClose={closePasswordDialog}
                busy={task.busy}
              >
                <form
                  className="stack"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (
                      passwordLength(next) < 12 ||
                      next !== confirm ||
                      utf8Length(next) > 4096 ||
                      utf8Length(current) > 4096
                    )
                      return;
                    void task.run(async () => {
                      const result = await session.changePassword({
                        currentPassword: current,
                        newPassword: next,
                      });
                      if (result) closePasswordDialog();
                    });
                  }}
                >
                  <Field label={t("Current master password", "当前主密码")}>
                    <input
                      type="password"
                      autoComplete="off"
                      required
                      value={current}
                      onChange={(e) => setCurrent(e.target.value)}
                      disabled={task.busy}
                    />
                  </Field>
                  <div className="form-grid">
                    <Field
                      label={t("New master password", "新主密码")}
                      hint={t(
                        "At least 12 Unicode characters. Never trimmed or normalized.",
                        "至少 12 个字符，空格与 Unicode 字符原样保留。",
                      )}
                    >
                      <input
                        type="password"
                        autoComplete="off"
                        required
                        value={next}
                        onChange={(e) => setNext(e.target.value)}
                        disabled={task.busy}
                      />
                    </Field>
                    <Field
                      label={t("Confirm new master password", "确认新主密码")}
                    >
                      <input
                        type="password"
                        autoComplete="off"
                        required
                        value={confirm}
                        onChange={(e) => setConfirm(e.target.value)}
                        disabled={task.busy}
                      />
                    </Field>
                  </div>
                  <button
                    className="button secondary"
                    disabled={
                      task.busy ||
                      !current ||
                      passwordLength(next) < 12 ||
                      utf8Length(next) > 4096 ||
                      utf8Length(current) > 4096 ||
                      next !== confirm
                    }
                  >
                    {t("Change master password", "修改主密码")}
                  </button>
                  <Notice>{task.error}</Notice>
                </form>
              </Modal>
            )}
          </section>
        )}
      </div>
      {!passwordDialog && <Notice>{task.error}</Notice>}
    </>
  );
}
export function Security({
  session,
  snapshot,
  onEntry,
}: {
  session: VaultSession;
  snapshot: Snapshot;
  onEntry?: (id: string) => void;
}) {
  const t = useLanguage();
  const [report, setReport] = useState<SecurityReport | null>(null),
    [error, setError] = useState(""),
    [category, setCategory] = useState<keyof SecurityReport>("weak"),
    [page, setPage] = useState(0),
    [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    setReport(null);
    setError("");
    void session
      .read("security_report", undefined)
      .then((value) => {
        if (active) {
          if (value) setReport(value);
          else
            setError(
              t(
                "The security check was interrupted. Please try again.",
                "安全检查已中断，请重试。",
              ),
            );
        }
      })
      .catch((e) => {
        if (active) setError(errorOf(e).message);
      });
    return () => {
      active = false;
    };
  }, [session, snapshot.revision, attempt]);
  const labels = {
    weak: t("Weak passwords", "弱密码"),
    reused: t("Reused passwords", "重复密码"),
    expired: t("Expired entries", "已到期条目"),
    old: t("Older passwords", "长期未更换的密码"),
  };
  const ids = report?.[category] ?? [],
    current = Math.min(page, Math.max(0, Math.ceil(ids.length / 100) - 1));
  return (
    <>
      <Heading
        eyebrow={t("SMALL STEPS, MORE CONFIDENCE", "定期检查，安心使用")}
        title={t("A quiet security check.", "密码库安全检查。")}
      >
        {t(
          "Calculated locally. No passwords are sent to a breach-checking service.",
          "所有检查均在本机完成，不会向泄露检测服务发送密码。",
        )}
      </Heading>
      <Notice>{error}</Notice>
      {error && (
        <button
          className="button secondary"
          onClick={() => setAttempt((n) => n + 1)}
        >
          {t("Retry security check", "重试安全检查")}
        </button>
      )}
      {!report && !error ? (
        <p role="status">{t("Checking your vault…", "正在检查密码库…")}</p>
      ) : (
        report && (
          <>
            <div className="stats-grid four">
              {(Object.keys(labels) as (keyof SecurityReport)[]).map((key) => (
                <button
                  className={`stat ${category === key ? "active" : ""}`}
                  key={key}
                  aria-label={`${report[key].length} ${labels[key]}`}
                  onClick={() => {
                    setCategory(key);
                    setPage(0);
                  }}
                >
                  <strong>{report[key].length}</strong>
                  <span>{labels[key]}</span>
                </button>
              ))}
            </div>
            <section className="card">
              <h2>{labels[category]}</h2>
              {category === "old" && (
                <p className="hint">
                  {t(
                    "Older than 180 days. Age alone does not mean a strong, unique password is unsafe.",
                    "超过 180 天未更换。仅凭使用时间，不能认定一个高强度且唯一的密码不安全。",
                  )}
                </p>
              )}
              {ids.length ? (
                ids.slice(current * 100, current * 100 + 100).map((id) => (
                  <div className="security-row" key={id}>
                    <span>
                      {snapshot.entries.find((e) => e.id === id)?.title ??
                        t("Entry", "条目")}
                    </span>
                    {onEntry && (
                      <button
                        className="text-button"
                        onClick={() => onEntry(id)}
                      >
                        {t("Review entry", "查看条目")}
                      </button>
                    )}
                  </div>
                ))
              ) : (
                <Empty title={t("Looking good here", "此项检查正常")}>
                  {t(
                    "No entries need attention in this category.",
                    "此类别中没有需要处理的条目。",
                  )}
                </Empty>
              )}
              {ids.length > 100 && (
                <div className="pagination">
                  <button
                    disabled={!current}
                    onClick={() => setPage(current - 1)}
                  >
                    {t("Previous", "上一页")}
                  </button>
                  <span>
                    {t(`Page ${current + 1}`, `第 ${current + 1} 页`)}
                  </span>
                  <button
                    disabled={(current + 1) * 100 >= ids.length}
                    onClick={() => setPage(current + 1)}
                  >
                    {t("Next", "下一页")}
                  </button>
                </div>
              )}
            </section>
          </>
        )
      )}
    </>
  );
}
export function Help() {
  const t = useLanguage();
  return (
    <>
      <Heading
        eyebrow={t("A FEW USEFUL THINGS", "使用帮助")}
        title={t("Make yourself at home.", "轻松使用提示词。")}
      >
        {t(
          "A private vault works best with a few simple habits.",
          "养成几个简单习惯，让私密密码库更好用。",
        )}
      </Heading>
      <div className="two-cards">
        <section className="card stack">
          <h2>{t("Everyday essentials", "常用操作")}</h2>
          <p>
            <kbd>Ctrl / ⌘ K</kbd> {t("Find an entry", "查找条目")}
          </p>
          <p>
            <kbd>Ctrl / ⌘ N</kbd> {t("Create an entry", "创建条目")}
          </p>
          <p>
            <kbd>Ctrl / ⌘ L</kbd> {t("Lock your vault", "锁定密码库")}
          </p>
          <p>
            {t(
              "Use groups and favorites to keep important entries close. Search includes title, username, website and notes while unlocked.",
              "使用分组和收藏整理重要条目。解锁后可按标题、用户名、网址和备注搜索。",
            )}
          </p>
        </section>
        <section className="card stack">
          <h2>{t("Your master password", "主密码")}</h2>
          <p>
            {t(
              "Choose a long, unique phrase you can remember. quiet-key has no reset service and cannot recover a forgotten password.",
              "请选择较长、唯一且容易记忆的密码短语。提示词不提供密码重置服务，遗忘后无法找回。",
            )}
          </p>
          <p>
            {t(
              "Spaces, Unicode and capitalization are preserved exactly.",
              "空格、Unicode 字符和大小写均原样保留。",
            )}
          </p>
        </section>
        <section className="card stack">
          <h2>{t("Backups that help", "备份建议")}</h2>
          <p>
            {t(
              "Create encrypted copies regularly and keep one on a separate device. Test a restore with fictional data before depending on your backup routine.",
              "定期创建加密备份，并将至少一份保存在另一台设备上。正式依赖备份前，请先用虚构数据测试恢复流程。",
            )}
          </p>
          <p>
            {t(
              "Older backups may require an older master password.",
              "较早的备份可能需要当时的旧主密码。",
            )}
          </p>
        </section>
        <section className="card stack">
          <h2>{t("Local does not mean invulnerable", "本地存储的安全边界")}</h2>
          <p>
            {t(
              "Keep your operating system secure. Malware, screen capture, clipboard history and an unlocked computer can expose secrets.",
              "请维护操作系统安全。恶意软件、截屏、剪贴板历史和未锁定的电脑都可能导致秘密泄露。",
            )}
          </p>
          <p>
            {t(
              "Locking removes private views from JavaScript references, but managed runtimes cannot guarantee physical memory zeroization.",
              "锁定会移除 JavaScript 中的私密视图引用，但托管运行时无法保证物理内存中的所有副本都被清零。",
            )}
          </p>
        </section>
      </div>
      <section className="card">
        <h2>{t("About quiet-key · 提示词", "关于 quiet-key · 提示词")}</h2>
        <p>
          {t(
            "Version 0.2.3. Original interface. No account, telemetry, external fonts, cloud sync or production browser vault.",
            "版本 0.2.3。原创界面，无需账号，不使用遥测、外部字体或云同步；普通浏览器不提供正式密码库功能。",
          )}
        </p>
      </section>
    </>
  );
}
