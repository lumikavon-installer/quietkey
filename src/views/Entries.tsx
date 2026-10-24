import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import type { Entry, EntryDraft, Snapshot } from "../types";
import { VaultSession, errorOf } from "../session";
import { useLanguage } from "../desktop";
import { EntryMoreMenu } from "../EntryMoreMenu";
import {
  Empty,
  Field,
  Modal,
  Notice,
  CopySuccessToast,
  fromDateInput,
  relativeDate,
  toDateInput,
  useTask,
  utf8Length,
} from "../ui";
function toDraft(entry: Entry): EntryDraft {
  return {
    id: entry.id,
    title: entry.title,
    username: entry.username,
    password: entry.password,
    url: entry.url,
    notes: entry.notes,
    groupId: entry.groupId,
    favorite: entry.favorite,
    expiresAt: entry.expiresAt,
  };
}
export function EntryEditor({
  session,
  snapshot,
  entry,
  initialGroupId = null,
  initialFavorite = false,
  onClose,
}: {
  session: VaultSession;
  snapshot: Snapshot;
  entry: Entry | null;
  initialGroupId?: string | null;
  initialFavorite?: boolean;
  onClose: () => void;
}) {
  const t = useLanguage();
  const [draft, setDraft] = useState<EntryDraft>(() =>
    entry
      ? toDraft(entry)
      : {
          id: "",
          title: "",
          username: "",
          password: "",
          url: "",
          notes: "",
          groupId: initialGroupId,
          favorite: initialFavorite,
          expiresAt: null,
        },
  );
  const task = useTask();
  const baseRevision = useRef(snapshot.revision).current;
  const [show, setShow] = useState(false);
  const update = <K extends keyof EntryDraft>(key: K, value: EntryDraft[K]) =>
    setDraft((d) => ({ ...d, [key]: value }));
  const fieldLimits: [string, string, number][] = [
    [t("Title", "标题"), draft.title, 512],
    [t("Username", "用户名"), draft.username, 4096],
    [t("Password", "密码"), draft.password, 16384],
    [t("Website", "网址"), draft.url, 8192],
    [t("Notes", "备注"), draft.notes, 65536],
  ];
  const invalidField = fieldLimits.find(
    ([, value, limit]) => utf8Length(value) > limit || value.includes("\0"),
  );
  const validationError = invalidField
    ? t(
        `${invalidField[0]} must contain no null characters and fit within ${invalidField[2]} UTF-8 bytes.`,
        `${invalidField[0]}不能含空字符，且不能超过 ${invalidField[2]} 个 UTF-8 字节。`,
      )
    : draft.expiresAt !== null &&
        (!Number.isFinite(draft.expiresAt) ||
          draft.expiresAt < 0 ||
          draft.expiresAt > 8640000000000000)
      ? t(
          "Choose an expiry date on or after January 1, 1970.",
          "到期日期不能早于 1970 年 1 月 1 日。",
        )
      : "";
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!draft.title.trim() || validationError) return;
    await task.run(async () => {
      const result = await session.mutate("save_entry", {
        entry: draft,
        revision: baseRevision,
      });
      if (result) onClose();
    });
  }
  return (
    <Modal
      title={entry ? t("Edit entry", "编辑条目") : t("New entry", "新建条目")}
      onClose={onClose}
      busy={task.busy}
    >
      <form className="stack" onSubmit={submit}>
        <p className="hint">
          {t(
            "Title is required. All other fields are optional.",
            "标题为必填项，其他字段均为选填项。",
          )}
        </p>
        <Field label={t("Title", "标题")} requirement="required">
          <input
            autoFocus
            required
            maxLength={512}
            value={draft.title}
            onChange={(e) => update("title", e.target.value)}
            disabled={task.busy}
          />
        </Field>
        <div className="form-grid">
          <Field label={t("Username", "用户名")} requirement="optional">
            <input
              autoComplete="off"
              value={draft.username}
              onChange={(e) => update("username", e.target.value)}
              disabled={task.busy}
            />
          </Field>
          <Field label={t("Group", "分组")} requirement="optional">
            <select
              value={draft.groupId ?? ""}
              onChange={(e) => update("groupId", e.target.value || null)}
              disabled={task.busy}
            >
              <option value="">{t("Ungrouped", "未分组")}</option>
              {snapshot.groups.map((g) => (
                <option key={g.id} value={g.id}>
                  {g.name}
                </option>
              ))}
            </select>
          </Field>
        </div>
        <Field label={t("Password", "密码")} requirement="optional">
          <div className="input-action">
            <input
              type={show ? "text" : "password"}
              autoComplete="off"
              value={draft.password}
              onChange={(e) => update("password", e.target.value)}
              disabled={task.busy}
            />
            <button
              type="button"
              onClick={() => setShow(!show)}
              aria-label={
                show
                  ? t("Hide entry password", "隐藏条目密码")
                  : t("Show entry password", "显示条目密码")
              }
            >
              {show ? t("Hide", "隐藏") : t("Show", "显示")}
            </button>
          </div>
        </Field>
        <button
          type="button"
          className="text-button"
          disabled={task.busy}
          onClick={() =>
            void task.run(async () => {
              const password = await session.read("generate_password", {
                length: 12,
                uppercase: true,
                lowercase: true,
                digits: true,
                symbols: true,
                excludeAmbiguous: true,
              });
              if (password) update("password", password);
            })
          }
        >
          {t("Generate a strong password", "生成高强度密码")}
        </button>
        <Field label={t("Website", "网址")} requirement="optional">
          <input
            type="text"
            placeholder="https://example.com"
            value={draft.url}
            onChange={(e) => update("url", e.target.value)}
            disabled={task.busy}
          />
        </Field>
        <Field label={t("Notes", "备注")} requirement="optional">
          <textarea
            rows={4}
            value={draft.notes}
            onChange={(e) => update("notes", e.target.value)}
            disabled={task.busy}
          />
        </Field>
        <div className="form-grid">
          <Field
            label={t("Expiry date", "到期日期")}
            requirement="optional"
            hint={t(
              "Expires at the end of this date in your local timezone.",
              "按本地时区，在所选日期结束时到期。",
            )}
          >
            <input
              type="date"
              min="1970-01-01"
              value={toDateInput(draft.expiresAt)}
              onChange={(e) =>
                update("expiresAt", fromDateInput(e.target.value))
              }
              disabled={task.busy}
            />
          </Field>
          <label className="check">
            <input
              type="checkbox"
              aria-label={t("Keep in favorites", "加入收藏")}
              checked={draft.favorite}
              onChange={(e) => update("favorite", e.target.checked)}
              disabled={task.busy}
            />
            {t("Keep in favorites", "加入收藏")}
            <span className="field-requirement">{t("Optional", "选填")}</span>
          </label>
        </div>
        <Notice>{validationError}</Notice>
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
            disabled={task.busy || !draft.title.trim() || !!validationError}
          >
            {task.busy
              ? t("Saving…", "正在保存…")
              : t("Save entry", "保存条目")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
export function EntryDetails({
  session,
  snapshot,
  id,
  onEdit,
  onDeleted,
}: {
  session: VaultSession;
  snapshot: Snapshot;
  id: string;
  onEdit: (entry: Entry) => void;
  onDeleted: () => void;
}) {
  const t = useLanguage();
  const [entry, setEntry] = useState<Entry | null>(null),
    [loading, setLoading] = useState(true),
    [error, setError] = useState(""),
    [reveal, setReveal] = useState(false),
    [deleting, setDeleting] = useState(false),
    [attempt, setAttempt] = useState(0);
  const panel = useRef<HTMLElement>(null);
  const task = useTask();
  const [copySequence, setCopySequence] = useState(0);
  useEffect(() => {
    let active = true;
    setLoading(true);
    setEntry(null);
    setReveal(false);
    setError("");
    void session
      .read("get_entry", { id })
      .then((value) => {
        if (active) {
          if (value) setEntry(value);
          else
            setError(
              t(
                "Opening this entry was interrupted. Please try again.",
                "打开条目已中断，请重试。",
              ),
            );
        }
      })
      .catch((e) => {
        if (active) setError(errorOf(e).message);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [session, id, snapshot.revision, attempt]);
  useEffect(() => {
    if (!reveal) return;
    const timer = setTimeout(
      () => setReveal(false),
      snapshot.settings.revealSeconds * 1000,
    );
    return () => clearTimeout(timer);
  }, [reveal, snapshot.settings.revealSeconds]);
  if (loading)
    return (
      <section className="detail-panel" aria-busy="true">
        <p role="status">{t("Opening entry…", "正在打开条目…")}</p>
      </section>
    );
  if (!entry)
    return (
      <section className="detail-panel">
        <Notice>
          {error || t("This entry is no longer available.", "此条目已不可用。")}
        </Notice>
        <button
          className="button secondary"
          onClick={() => setAttempt((n) => n + 1)}
        >
          {t("Retry opening entry", "重新打开条目")}
        </button>
      </section>
    );
  return (
    <section
      className="detail-panel"
      ref={panel}
      tabIndex={-1}
      aria-label={t(`Details for ${entry.title}`, `${entry.title} 的详情`)}
    >
      <div className="detail-heading">
        <span className="entry-avatar large">
          {entry.title.slice(0, 1).toUpperCase()}
        </span>
        <div>
          <p className="eyebrow">
            {snapshot.groups.find((g) => g.id === entry.groupId)?.name ??
              t("UNGROUPED", "未分组")}
          </p>
          <h2>{entry.title}</h2>
        </div>
        <button
          className="icon-button"
          aria-label={
            entry.favorite
              ? t("Remove from favorites", "取消收藏")
              : t("Add to favorites", "加入收藏")
          }
          disabled={task.busy}
          onClick={() =>
            void task.run(() =>
              session.mutate("save_entry", {
                entry: { ...toDraft(entry), favorite: !entry.favorite },
                revision: snapshot.revision,
              }),
            )
          }
        >
          {entry.favorite ? "★" : "☆"}
        </button>
      </div>
      <div className="detail-field">
        <span className="field-label">{t("Username", "用户名")}</span>
        <div className="row">
          <span className="detail-value">
            {entry.username || t("Not set", "未设置")}
          </span>
          <button
            className="text-button"
            disabled={task.busy || !entry.username}
            onClick={() =>
              void task.run(() =>
                session.read("copy_secret", { entryId: id, field: "username" }),
              )
            }
          >
            {t("Copy username", "复制用户名")}
          </button>
        </div>
      </div>
      <div className="detail-field">
        <span className="field-label">{t("Password", "密码")}</span>
        <div className="secret">
          {reveal ? entry.password : "••••••••••••••••"}
        </div>
        <div className="row">
          <button className="text-button" onClick={() => setReveal(!reveal)}>
            {reveal
              ? t("Hide password", "隐藏密码")
              : t("Reveal password", "显示密码")}
          </button>
          <button
            className="text-button"
            disabled={task.busy}
            onClick={() =>
              void task.run(async () => {
                const result = await session.read("copy_secret", {
                  entryId: id,
                  field: "password",
                });
                if (result !== undefined) setCopySequence((v) => v + 1);
              })
            }
          >
            {t("Copy password", "复制密码")}
          </button>
        </div>
        {reveal && (
          <p className="hint">
            {t(
              `Hidden again after ${snapshot.settings.revealSeconds} seconds.`,
              `${snapshot.settings.revealSeconds} 秒后自动隐藏。`,
            )}
          </p>
        )}
      </div>
      <div className="detail-field">
        <span className="field-label">{t("Website", "网址")}</span>
        <div className="row">
          <span className="detail-value">
            {entry.url || t("Not set", "未设置")}
          </span>
          <button
            className="text-button"
            disabled={task.busy || !entry.url}
            onClick={() =>
              void task.run(() =>
                session.read("copy_secret", { entryId: id, field: "url" }),
              )
            }
          >
            {t("Copy website", "复制网址")}
          </button>
          <button
            className="text-button"
            disabled={task.busy || !entry.url}
            onClick={() =>
              void task.run(() => session.read("open_entry_url", { id }))
            }
          >
            {t("Open website", "打开网址")}
          </button>
        </div>
      </div>
      {entry.notes && (
        <div className="detail-field">
          <span className="field-label">{t("Notes", "备注")}</span>
          <p className="notes">{entry.notes}</p>
        </div>
      )}
      <dl className="metadata">
        <div>
          <dt>{t("Updated", "更新时间")}</dt>
          <dd>{relativeDate(entry.updatedAt)}</dd>
        </div>
        <div>
          <dt>{t("Expiry", "到期时间")}</dt>
          <dd>{relativeDate(entry.expiresAt)}</dd>
        </div>
      </dl>
      <Notice>{task.error}</Notice>
      <CopySuccessToast sequence={copySequence} />
      <div className="row">
        <button className="button secondary" onClick={() => onEdit(entry)}>
          {t("Edit entry", "编辑条目")}
        </button>
        <button
          className="text-button danger"
          onClick={() => setDeleting(true)}
        >
          {t("Delete entry", "删除条目")}
        </button>
      </div>
      {deleting && (
        <Modal
          title={t("Delete this entry?", "删除此条目？")}
          onClose={() => setDeleting(false)}
          busy={task.busy}
        >
          <p>
            {t(
              `“${entry.title}” will be removed from this vault. An existing encrypted backup is needed to recover it.`,
              `将从密码库中删除“${entry.title}”。只有已有的加密备份才能用于恢复。`,
            )}
          </p>
          <Notice>{task.error}</Notice>
          <div className="modal-footer">
            <button
              className="button secondary"
              disabled={task.busy}
              onClick={() => setDeleting(false)}
            >
              {t("Cancel", "取消")}
            </button>
            <button
              className="button danger"
              disabled={task.busy}
              onClick={() =>
                void task.run(async () => {
                  const result = await session.mutate("delete_entry", {
                    id,
                    revision: snapshot.revision,
                  });
                  if (result) onDeleted();
                })
              }
            >
              {task.busy
                ? t("Deleting…", "正在删除…")
                : t("Delete permanently", "永久删除")}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}
export function Entries({
  session,
  snapshot,
  favorites = false,
  groupId = null,
  initialSelected = null,
  initialAction = null,
  view = "table",
  onViewChange,
}: {
  session: VaultSession;
  snapshot: Snapshot;
  favorites?: boolean;
  groupId?: string | null;
  initialSelected?: string | null;
  initialAction?: "search" | "new" | null;
  view?: "table" | "grid";
  onViewChange?: (view: "table" | "grid") => void;
}) {
  const t = useLanguage();
  const task = useTask();
  const [deleteTarget, setDeleteTarget] = useState<string | null>(null);
  const [copySequence, setCopySequence] = useState(0);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const deleteRevision = useRef(snapshot.revision);
  const [checked, setChecked] = useState<Set<string>>(() => new Set());
  const [batchDelete, setBatchDelete] = useState<{
    ids: string[];
    revision: number;
  } | null>(null);
  const [query, setQuery] = useState(""),
    [sort, setSort] = useState("title"),
    [filter, setFilter] = useState("all"),
    [page, setPage] = useState(0),
    [selected, setSelected] = useState<string | null>(initialSelected),
    [editor, setEditor] = useState<Entry | null | undefined>(undefined);
  const [clock, setClock] = useState(0);
  useEffect(() => {
    if (filter !== "expired") return;
    const now = Date.now();
    let next = Infinity;
    for (const entry of snapshot.entries) {
      if (entry.expiresAt !== null && entry.expiresAt >= now)
        next = Math.min(next, entry.expiresAt);
    }
    if (!Number.isFinite(next)) return;
    const timer = setTimeout(
      () => setClock((n) => n + 1),
      Math.min(next - now + 1, 2147483647),
    );
    return () => clearTimeout(timer);
  }, [filter, snapshot.revision, snapshot.entries, clock]);
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (initialAction === "search") search.current?.focus();
    if (initialAction === "new") setEditor(null);
  }, [initialAction]);
  const entries = snapshot.entries
    .filter(
      (e) =>
        (!favorites || e.favorite) &&
        (!groupId ||
          (groupId === "__ungrouped__" ? !e.groupId : e.groupId === groupId)) &&
        (filter !== "expired" ||
          (e.expiresAt !== null && e.expiresAt < Date.now())) &&
        (filter !== "ungrouped" || !e.groupId) &&
        `${e.title} ${e.username} ${e.url} ${e.notes}`
          .toLocaleLowerCase()
          .includes(query.toLocaleLowerCase()),
    )
    .sort((a, b) =>
      sort === "updated"
        ? b.updatedAt - a.updatedAt
        : sort === "username"
          ? a.username.localeCompare(b.username) || a.id.localeCompare(b.id)
          : a.title.localeCompare(b.title) || a.id.localeCompare(b.id),
    );
  const pages = Math.max(1, Math.ceil(entries.length / 100)),
    current = Math.min(page, pages - 1);
  const selectedVisible =
    selected !== null && entries.some((e) => e.id === selected);
  useEffect(() => {
    if (selected && !selectedVisible) setSelected(null);
  }, [selected, selectedVisible]);
  const filtered = query.length > 0 || filter !== "all";
  const visibleEntries = entries.slice(current * 100, current * 100 + 100);
  const visibleIds = new Set(entries.map((e) => e.id));
  const selectedIds = [...checked].filter((id) => visibleIds.has(id));
  function checkEntry(id: string) {
    setChecked((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }
  const allPageChecked =
    visibleEntries.length > 0 && visibleEntries.every((e) => checked.has(e.id));
  function selectPage() {
    setChecked((previous) => {
      const next = new Set(previous);
      for (const e of visibleEntries) {
        if (allPageChecked) next.delete(e.id);
        else next.add(e.id);
      }
      return next;
    });
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (document.querySelector('[role="dialog"]')) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        search.current?.focus();
      }
      if (
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === "n" &&
        !document.querySelector('[role="dialog"]')
      ) {
        e.preventDefault();
        setEditor(null);
      }
      if (e.key === "Escape" && !document.querySelector('[role="dialog"]'))
        setSelected(null);
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  return (
    <>
      <div className="page-heading">
        <div>
          <p className="eyebrow">
            {t("YOUR PRIVATE COLLECTION", "我的私密收藏")}
          </p>
          <h1 className="page-title">
            {favorites
              ? t("Favorites", "收藏")
              : groupId
                ? groupId === "__ungrouped__"
                  ? t("Ungrouped", "未分组")
                  : snapshot.groups.find((g) => g.id === groupId)?.name
                : t("All entries", "全部条目")}
            <span className="count">{entries.length}</span>
          </h1>
          <p className="subtitle">
            {t(
              "Everything you need. A little easier to find.",
              "集中管理密码，轻松找到所需条目。",
            )}
          </p>
        </div>
        <button className="button primary" onClick={() => setEditor(null)}>
          {t("＋ New entry", "＋ 新建条目")}
        </button>
      </div>
      <div className="toolbar">
        <label className="search">
          <span className="sr-only">{t("Search entries", "搜索条目")}</span>
          <span aria-hidden="true">⌕</span>
          <input
            aria-label={t("Search entries", "搜索条目")}
            ref={search}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setPage(0);
            }}
            placeholder={t("Search your vault…", "搜索密码库…")}
          />
          <kbd>Ctrl / ⌘ K</kbd>
        </label>
        <label>
          <span className="sr-only">{t("Filter entries", "筛选条目")}</span>
          <select
            value={filter}
            onChange={(e) => {
              setFilter(e.target.value);
              setPage(0);
            }}
          >
            <option value="all">{t("All entries", "全部条目")}</option>
            <option value="expired">{t("Expired", "已到期")}</option>
            <option value="ungrouped">{t("Ungrouped", "未分组")}</option>
          </select>
        </label>
        <label>
          <span className="sr-only">{t("Sort entries", "条目排序")}</span>
          <select
            value={sort}
            onChange={(e) => {
              setSort(e.target.value);
              setPage(0);
            }}
          >
            <option value="title">{t("Title A–Z", "按标题排序")}</option>
            <option value="updated">{t("Recently updated", "最近更新")}</option>
            <option value="username">
              {t("Username A–Z", "按用户名排序")}
            </option>
          </select>
        </label>
        <div
          className="view-switch"
          role="group"
          aria-label={t("Entry view", "条目视图")}
        >
          <button
            aria-pressed={view === "table"}
            onClick={() => onViewChange?.("table")}
          >
            {t("Table", "表格")}
          </button>
          <button
            aria-pressed={view === "grid"}
            onClick={() => onViewChange?.("grid")}
          >
            {t("Grid", "九宫格")}
          </button>
        </div>
      </div>
      <Notice>{task.error}</Notice>
      {!!entries.length && (
        <div className="batch-toolbar">
          <label className="check">
            <input
              type="checkbox"
              checked={allPageChecked}
              onChange={selectPage}
              aria-label={t("Select current page", "选择当前页")}
            />
            {t("Select current page", "选择当前页")}
          </label>
          <span>
            {t(
              `${selectedIds.length} selected`,
              `已选择 ${selectedIds.length} 项`,
            )}
          </span>
          <button
            className="button secondary"
            disabled={!selectedIds.length || task.busy}
            onClick={() => {
              task.clearError();
              setBatchDelete({ ids: selectedIds, revision: snapshot.revision });
            }}
          >
            {t("Delete selected", "删除所选")}
          </button>
          <button
            className="text-button"
            disabled={!checked.size}
            onClick={() => setChecked(new Set())}
          >
            {t("Clear selection", "清空选择")}
          </button>
        </div>
      )}
      {!entries.length ? (
        <Empty
          title={
            filtered
              ? t("No matching entries", "没有匹配的条目")
              : favorites
                ? t("No favorites yet", "暂无收藏")
                : t("A little space for your essentials", "开始添加重要信息")
          }
          action={
            !filtered && (
              <button
                className="button primary"
                onClick={() => setEditor(null)}
              >
                {t("Add your first entry", "添加首个条目")}
              </button>
            )
          }
        >
          {filtered
            ? t(
                "Try a different word or clear the filters.",
                "请更换关键词或清空筛选条件。",
              )
            : favorites
              ? t(
                  "Mark an entry as a favorite or create one here to keep it close.",
                  "将条目加入收藏，或在这里新建收藏条目。",
                )
              : t(
                  "Add a password or import a collection. Your vault is ready when you are.",
                  "添加密码或导入已有条目，开始使用密码库。",
                )}
        </Empty>
      ) : (
        <div
          className={`vault-layout entries-layout ${selected ? "has-selection" : ""}`}
        >
          <section className="entry-list" aria-label={t("Entries", "条目")}>
            {view === "table" ? (
              <div className="entries-table-scroll">
                <table className="entries-table">
                  <thead>
                    <tr>
                      <th scope="col">
                        <span className="sr-only">{t("Select", "选择")}</span>
                      </th>
                      {[
                        t("Title", "标题"),
                        t("Username", "用户名"),
                        t("Website", "网址"),
                        t("Group", "分组"),
                        t("Updated", "更新时间"),
                        t("Actions", "操作"),
                      ].map((label) => (
                        <th key={label} scope="col">
                          {label}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {entries
                      .slice(current * 100, current * 100 + 100)
                      .map((entry) => (
                        <tr
                          key={entry.id}
                          className={selected === entry.id ? "selected" : ""}
                        >
                          <td>
                            <input
                              type="checkbox"
                              checked={checked.has(entry.id)}
                              onChange={() => checkEntry(entry.id)}
                              aria-label={t(
                                `Select ${entry.title}`,
                                `选择 ${entry.title}`,
                              )}
                            />
                          </td>
                          <td>
                            <button
                              className="entry-table-title"
                              onClick={() => setSelected(entry.id)}
                              aria-pressed={selected === entry.id}
                              aria-label={`${entry.title} ${entry.username || entry.url || t("Private entry", "私密条目")}${entry.favorite ? t(" Favorite", " 收藏") : ""}`}
                            >
                              {entry.favorite && (
                                <span aria-label={t("Favorite", "收藏")}>
                                  ★{" "}
                                </span>
                              )}
                              {entry.title}
                            </button>
                          </td>
                          <td>{entry.username || t("Not set", "未设置")}</td>
                          <td>{entry.url || t("Not set", "未设置")}</td>
                          <td>
                            {snapshot.groups.find((g) => g.id === entry.groupId)
                              ?.name ?? t("Ungrouped", "未分组")}
                          </td>
                          <td>{relativeDate(entry.updatedAt)}</td>
                          <td>
                            <div className="entry-actions">
                              <button
                                disabled={task.busy}
                                onClick={() => setSelected(entry.id)}
                              >
                                {t("View", "查看")}
                              </button>
                              <button
                                disabled={task.busy}
                                onClick={() =>
                                  void task.run(async () => {
                                    const full = await session.read(
                                      "get_entry",
                                      { id: entry.id },
                                    );
                                    if (full) setEditor(full);
                                  })
                                }
                              >
                                {t("Edit", "编辑")}
                              </button>
                              <button
                                disabled={task.busy}
                                onClick={() =>
                                  void task.run(async () => {
                                    const result = await session.read(
                                      "copy_secret",
                                      {
                                        entryId: entry.id,
                                        field: "password",
                                      },
                                    );
                                    if (result !== undefined && mounted.current)
                                      setCopySequence((value) => value + 1);
                                  })
                                }
                              >
                                {t("Copy password", "复制密码")}
                              </button>
                              <EntryMoreMenu
                                title={entry.title}
                                disabled={task.busy}
                                hasUsername={!!entry.username}
                                hasUrl={!!entry.url}
                                onCopyUsername={() =>
                                  void task.run(() =>
                                    session.read("copy_secret", {
                                      entryId: entry.id,
                                      field: "username",
                                    }),
                                  )
                                }
                                onCopyUrl={() =>
                                  void task.run(() =>
                                    session.read("copy_secret", {
                                      entryId: entry.id,
                                      field: "url",
                                    }),
                                  )
                                }
                                onOpenUrl={() =>
                                  void task.run(() =>
                                    session.read("open_entry_url", {
                                      id: entry.id,
                                    }),
                                  )
                                }
                                onDelete={() => {
                                  task.clearError();
                                  deleteRevision.current = snapshot.revision;
                                  setDeleteTarget(entry.id);
                                }}
                              />
                            </div>
                          </td>
                        </tr>
                      ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <div className="entries-card-grid">
                {entries
                  .slice(current * 100, current * 100 + 100)
                  .map((entry) => (
                    <div className="entry-card" key={entry.id}>
                      <input
                        className="entry-card-check"
                        type="checkbox"
                        checked={checked.has(entry.id)}
                        onChange={() => checkEntry(entry.id)}
                        aria-label={t(
                          `Select ${entry.title}`,
                          `选择 ${entry.title}`,
                        )}
                      />
                      <button
                        className={`entry-row ${selected === entry.id ? "selected" : ""}`}
                        onClick={() => setSelected(entry.id)}
                        aria-pressed={selected === entry.id}
                        aria-label={`${entry.title} ${entry.username || entry.url || t("Private entry", "私密条目")}${entry.favorite ? t(" Favorite", " 收藏") : ""}`}
                      >
                        <span className="entry-avatar">
                          {entry.title.slice(0, 1).toUpperCase()}
                        </span>
                        <span className="entry-meta">
                          <strong className="entry-title">{entry.title}</strong>
                          <span className="entry-subtitle">
                            {entry.username ||
                              entry.url ||
                              t("Private entry", "私密条目")}
                          </span>
                        </span>
                        {entry.favorite && (
                          <span aria-label={t("Favorite", "收藏")}>★</span>
                        )}
                        <span aria-hidden="true">›</span>
                      </button>
                    </div>
                  ))}
              </div>
            )}
            <div className="pagination">
              <button
                className="button ghost"
                disabled={current === 0}
                onClick={() => setPage(current - 1)}
              >
                {t("Previous", "上一页")}
              </button>
              <span>
                {t(
                  `Page ${current + 1} of ${pages}`,
                  `第 ${current + 1} / ${pages} 页`,
                )}
              </span>
              <button
                className="button ghost"
                disabled={current === pages - 1}
                onClick={() => setPage(current + 1)}
              >
                {t("Next", "下一页")}
              </button>
            </div>
          </section>
          {selectedVisible && selected && editor === undefined ? (
            <Modal
              title={t("Entry details", "条目详情")}
              placement="drawer"
              onClose={() => setSelected(null)}
            >
              <EntryDetails
                key={selected}
                session={session}
                snapshot={snapshot}
                id={selected}
                onEdit={setEditor}
                onDeleted={() => setSelected(null)}
              />
            </Modal>
          ) : null}
        </div>
      )}
      <CopySuccessToast sequence={copySequence} />
      {batchDelete && (
        <Modal
          title={t("Delete selected entries?", "删除所选条目？")}
          busy={task.busy}
          onClose={() => setBatchDelete(null)}
        >
          <p>
            {t(
              `Permanently delete ${batchDelete.ids.length} entries? This requires an encrypted backup to undo.`,
              `确定永久删除 ${batchDelete.ids.length} 个条目？删除后需要加密备份才能恢复。`,
            )}
          </p>
          <Notice>{task.error}</Notice>
          <div className="modal-footer">
            <button
              className="button secondary"
              disabled={task.busy}
              onClick={() => setBatchDelete(null)}
            >
              {t("Cancel", "取消")}
            </button>
            <button
              className="button danger"
              disabled={task.busy}
              onClick={() =>
                void task.run(async () => {
                  const result = await session.mutate(
                    "delete_entries",
                    batchDelete,
                  );
                  if (result) {
                    setBatchDelete(null);
                    setChecked(new Set());
                  }
                })
              }
            >
              {t("Delete permanently", "永久删除")}
            </button>
          </div>
        </Modal>
      )}
      {editor !== undefined && (
        <EntryEditor
          session={session}
          snapshot={snapshot}
          entry={editor}
          initialGroupId={groupId === "__ungrouped__" ? null : groupId}
          initialFavorite={favorites}
          onClose={() => setEditor(undefined)}
        />
      )}
      {deleteTarget && (
        <Modal
          title={t("Delete this entry?", "删除此条目？")}
          busy={task.busy}
          onClose={() => setDeleteTarget(null)}
        >
          <p>
            {t(
              "An encrypted backup is required to recover a deleted entry.",
              "删除后需要已有的加密备份才能恢复条目。",
            )}
          </p>
          <Notice>{task.error}</Notice>
          <div className="modal-footer">
            <button
              className="button secondary"
              disabled={task.busy}
              onClick={() => setDeleteTarget(null)}
            >
              {t("Cancel", "取消")}
            </button>
            <button
              className="button danger"
              disabled={task.busy}
              onClick={() =>
                void task.run(async () => {
                  const result = await session.mutate("delete_entry", {
                    id: deleteTarget,
                    revision: deleteRevision.current,
                  });
                  if (result) {
                    setDeleteTarget(null);
                    if (selected === deleteTarget) setSelected(null);
                  }
                })
              }
            >
              {t("Delete permanently", "永久删除")}
            </button>
          </div>
        </Modal>
      )}
    </>
  );
}
