import { useEffect, useRef, useState } from "react";
import type {
  CsvMapping,
  DuplicatePolicy,
  ImportCommit,
  ImportFormat,
  ImportPreview,
  SelectedFile,
  Snapshot,
} from "../types";
import { VaultSession } from "../session";
import { useLanguage } from "../desktop";
import { localizeMessage } from "../messages";
import { Field, Heading, Modal, Notice, passwordLength, useTask } from "../ui";
const fields: (keyof CsvMapping)[] = [
  "title",
  "username",
  "password",
  "url",
  "notes",
  "group",
  "expiresAt",
];
export function ImportView({
  session,
  snapshot,
}: {
  session: VaultSession;
  snapshot: Snapshot;
}) {
  const t = useLanguage();
  const fieldNames = {
    title: "标题",
    username: "用户名",
    password: "密码",
    url: "网址",
    notes: "备注",
    group: "分组",
    expiresAt: "到期日期",
  };
  const [format, setFormat] = useState<ImportFormat>("csv"),
    [file, setFile] = useState<SelectedFile | null>(null),
    [preview, setPreview] = useState<ImportPreview | null>(null),
    [mapping, setMapping] = useState<CsvMapping | null>(null),
    [sourcePassword, setSourcePassword] = useState(""),
    [policy, setPolicy] = useState<DuplicatePolicy>("skip"),
    [confirmed, setConfirmed] = useState(false),
    [result, setResult] = useState<Omit<ImportCommit, "snapshot"> | null>(null),
    [mappingConfirmed, setMappingConfirmed] = useState(false);
  const task = useTask();
  const [exportOpen, setExportOpen] = useState(false);
  const [exportPassword, setExportPassword] = useState("");
  const [exportConfirm, setExportConfirm] = useState("");
  const [exportPath, setExportPath] = useState("");
  function closeExport() {
    setExportOpen(false);
    setExportPassword("");
    setExportConfirm("");
    task.clearError();
  }
  const token = useRef<string | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    const epoch = session.getState().epoch;
    return () => {
      alive.current = false;
      if (token.current && session.getState().epoch === epoch)
        void session.bridge
          .invoke("cancel_import", { token: token.current })
          .catch(() => {});
    };
  }, [session]);
  async function loadPreview(selected: SelectedFile, map: CsvMapping | null) {
    const epoch = session.getState().epoch;
    const value = await session.read("preview_import", {
      selectionId: selected.selectionId,
      format,
      mapping: map,
      sourcePassword: ["kdbx", "quietkey"].includes(format)
        ? sourcePassword
        : null,
    });
    if (value && !alive.current) {
      if (session.getState().epoch === epoch)
        void session.bridge
          .invoke("cancel_import", { token: value.token })
          .catch(() => {});
      return false;
    }
    if (value) {
      token.current = value.token;
      setPreview(value);
      if (!map) setMapping(value.suggestedMapping);
      setConfirmed(false);
      if (format !== "csv") setSourcePassword("");
      return true;
    }
    return false;
  }
  async function reset() {
    await task.run(async () => {
      await session.read("cancel_import", { token: token.current });
      token.current = null;
      setFile(null);
      setPreview(null);
      setMapping(null);
      setSourcePassword("");
      setConfirmed(false);
      setResult(null);
      setMappingConfirmed(false);
    });
  }
  const canCommit =
    !!preview &&
    (preview.valid > 0 || preview.newGroups > 0) &&
    (format !== "csv" || mappingConfirmed);
  return (
    <>
      <Heading
        eyebrow={t("BRING YOUR ESSENTIALS", "迁入已有信息")}
        title={t("Import, with care.", "安全导入条目。")}
        actions={
          <button
            className="button secondary"
            disabled={task.busy}
            onClick={() => {
              setExportPath("");
              setExportOpen(true);
            }}
          >
            {t("Export QuietKey file", "导出专有格式")}
          </button>
        }
      >
        {t(
          "Move a collection into quiet-key. Review it before anything is saved.",
          "将已有条目迁入提示词，保存前请核对导入预览。",
        )}
      </Heading>
      {exportPath && (
        <Notice tone="success">
          {t(
            `Encrypted export saved: ${exportPath}`,
            `加密导出已保存：${exportPath}`,
          )}
        </Notice>
      )}
      {exportOpen && (
        <Modal
          title={t("Export encrypted QuietKey file", "导出 QuietKey 加密文件")}
          onClose={closeExport}
          busy={task.busy}
        >
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              if (
                passwordLength(exportPassword) < 12 ||
                exportPassword !== exportConfirm
              )
                return;
              void task.run(async () => {
                const receipt = await session.read("export_collection", {
                  masterPassword: exportPassword,
                });
                if (receipt) {
                  setExportPath(receipt.path);
                  closeExport();
                }
              });
            }}
          >
            <p>
              {t(
                "Exports all entries and groups as a versioned .qkx encrypted file. Choose an export password of at least 12 characters. Import merges entries after preview; it does not replace vault settings.",
                "将全部条目和分组导出为带版本号的 .qkx 加密文件。请设置至少 12 个字符的导出密码。导入时预览并合并条目，不替换当前库设置。",
              )}
            </p>
            <Field label={t("Export password", "导出密码")}>
              <input
                type="password"
                autoComplete="off"
                required
                value={exportPassword}
                disabled={task.busy}
                onChange={(e) => setExportPassword(e.target.value)}
              />
            </Field>
            <Field label={t("Confirm export password", "确认导出密码")}>
              <input
                type="password"
                autoComplete="off"
                required
                value={exportConfirm}
                disabled={task.busy}
                onChange={(e) => setExportConfirm(e.target.value)}
              />
            </Field>
            <Notice>{task.error}</Notice>
            <button
              className="button primary"
              disabled={
                task.busy ||
                passwordLength(exportPassword) < 12 ||
                exportPassword !== exportConfirm
              }
            >
              {t("Choose export location", "选择导出位置")}
            </button>
          </form>
        </Modal>
      )}
      <ol className="import-steps">
        <li className={!file ? "active" : ""}>
          {t("01 Choose a file", "01 选择文件")}
        </li>
        <li className={file && !result ? "active" : ""}>
          {t("02 Review & map", "02 预览与字段映射")}
        </li>
        <li className={result ? "active" : ""}>
          {t("03 Make it yours", "03 完成导入")}
        </li>
      </ol>
      {result ? (
        <section className="card stack">
          <span className="success-mark" aria-hidden="true">
            ✓
          </span>
          <h2>
            {result.added || result.updated
              ? t("Your entries are home.", "条目已导入。")
              : result.groupsAdded
                ? t("Your groups are ready.", "分组已导入。")
                : t("Import complete.", "导入完成。")}
          </h2>
          <p>
            {result.added || result.updated
              ? t(
                  `${result.added} added · ${result.updated} updated · ${result.skipped} skipped`,
                  `新增 ${result.added} 项 · 更新 ${result.updated} 项 · 跳过 ${result.skipped} 项`,
                )
              : t("No entries were added or updated.", "没有新增或更新条目。")}
          </p>
          <p>
            {t(
              `${result.groupsAdded} ${result.groupsAdded === 1 ? "group" : "groups"} added`,
              `新增 ${result.groupsAdded} 个分组`,
            )}
          </p>
          <button className="button secondary" onClick={() => void reset()}>
            {t("Import another file", "导入其他文件")}
          </button>
        </section>
      ) : (
        <>
          <section className="card stack">
            <div className="card-header">
              <h2>{t("Choose your source", "选择数据来源")}</h2>
              <span className="badge">
                {t("LOCAL FILES ONLY", "仅限本地文件")}
              </span>
            </div>
            <Field label={t("File format", "文件格式")}>
              <select
                value={format}
                disabled={task.busy || !!file}
                onChange={(e) => setFormat(e.target.value as ImportFormat)}
              >
                <option value="quietkey">
                  {t(
                    "QuietKey encrypted export (.qkx)",
                    "QuietKey 加密导出文件（.qkx）",
                  )}
                </option>
                <option value="csv">{t("CSV spreadsheet", "CSV 表格")}</option>
                <option value="xml">
                  {t("KeePass XML export", "KeePass 2 XML 导出文件")}
                </option>
                <option value="kdbx">
                  {t("KeePass KDBX database", "KeePass 2 KDBX 数据库")}
                </option>
              </select>
            </Field>
            {["kdbx", "quietkey"].includes(format) && (
              <Field
                label={
                  format === "quietkey"
                    ? t("Export password", "导出密码")
                    : t("Source database password", "来源数据库密码")
                }
                hint={t(
                  "Used only to decrypt this import on your device.",
                  "仅在本机解密本次导入的数据。",
                )}
              >
                <input
                  type="password"
                  autoComplete="off"
                  value={sourcePassword}
                  onChange={(e) => setSourcePassword(e.target.value)}
                  disabled={task.busy}
                />
              </Field>
            )}
            <Notice tone="warning">
              {t(
                "CSV and XML exports can contain readable passwords. Keep source files private and remove unnecessary plaintext exports after verifying your import.",
                "CSV 和 XML 导出文件可能含明文密码。请妥善保管来源文件，并在验证导入结果后删除不再需要的明文导出文件。",
              )}
            </Notice>
            <div className="row">
              <button
                className="button primary"
                disabled={
                  task.busy ||
                  !!file ||
                  (["kdbx", "quietkey"].includes(format) && !sourcePassword)
                }
                onClick={() =>
                  void task.run(async () => {
                    const selected = await session.read("choose_import_file", {
                      format,
                    });
                    if (selected && alive.current) {
                      setFile(selected);
                      await loadPreview(selected, null);
                    }
                  })
                }
              >
                {task.busy
                  ? t("Reading file…", "正在读取文件…")
                  : file
                    ? file.name
                    : t("Choose local file", "选择本地文件")}
              </button>
              {file && (
                <button
                  className="button secondary"
                  disabled={task.busy}
                  onClick={() => void reset()}
                >
                  {t("Start over", "重新开始")}
                </button>
              )}
            </div>
            {file && !preview && (
              <button
                className="button secondary"
                disabled={task.busy}
                onClick={() => void task.run(() => loadPreview(file, mapping))}
              >
                {t("Retry preview", "重新预览")}
              </button>
            )}
          </section>
          {preview && (
            <section className="card stack">
              <h2>{t("Review your import", "核对导入内容")}</h2>
              {format === "csv" && (
                <>
                  <p>
                    {t(
                      "Match columns explicitly. Password values never appear in the preview.",
                      "请明确指定各字段对应的列。预览不会显示密码内容。",
                    )}
                  </p>
                  <div className="form-grid">
                    {fields.map((field) => (
                      <Field
                        key={field}
                        label={t(
                          `${field === "expiresAt" ? "Expiry" : field.charAt(0).toUpperCase() + field.slice(1)} column`,
                          `${fieldNames[field]}列`,
                        )}
                      >
                        <select
                          disabled={task.busy}
                          value={mapping?.[field] ?? ""}
                          onChange={(e) => {
                            setMappingConfirmed(false);
                            setConfirmed(false);
                            setMapping((m) => ({
                              ...(m ?? {
                                title: -1,
                                username: null,
                                password: null,
                                url: null,
                                notes: null,
                                group: null,
                                expiresAt: null,
                              }),
                              [field]:
                                e.target.value === ""
                                  ? field === "title"
                                    ? -1
                                    : null
                                  : Number(e.target.value),
                            }));
                          }}
                        >
                          <option value="">
                            {field === "title"
                              ? t("Choose title column", "选择标题列")
                              : t("Do not import", "不导入")}
                          </option>
                          {preview.headers.map((header, index) => (
                            <option key={index} value={index}>
                              {index + 1}. {header}
                            </option>
                          ))}
                        </select>
                      </Field>
                    ))}
                  </div>
                  <button
                    className="button secondary"
                    disabled={
                      task.busy ||
                      !mapping ||
                      mapping.title == null ||
                      mapping.title < 0
                    }
                    onClick={() =>
                      void task.run(async () => {
                        if (file && mapping) {
                          if (await loadPreview(file, mapping))
                            setMappingConfirmed(true);
                        }
                      })
                    }
                  >
                    {t("Apply column mapping", "应用字段映射")}
                  </button>
                </>
              )}
              <div className="stats-grid">
                <div className="stat">
                  <strong>{preview.total}</strong>
                  <span>{t("Source entries", "来源条目")}</span>
                </div>
                <div className="stat">
                  <strong>{preview.valid}</strong>
                  <span>{t("Valid entries", "有效条目")}</span>
                </div>
                <div className="stat">
                  <strong>{preview.duplicates}</strong>
                  <span>{t("Duplicates", "重复条目")}</span>
                </div>
              </div>
              <div
                className="stats-grid"
                role="group"
                aria-label={t("Group import counts", "分组导入统计")}
              >
                <div className="stat">
                  <strong>{preview.groupCount}</strong>
                  <span>{t("Source group paths", "来源分组路径")}</span>
                </div>
                <div className="stat">
                  <strong>{preview.validGroups}</strong>
                  <span>{t("Valid group paths", "有效分组路径")}</span>
                </div>
                <div className="stat">
                  <strong>{preview.newGroups}</strong>
                  <span>{t("New groups", "新增分组")}</span>
                </div>
              </div>
              <p className="hint">
                {t(
                  "Valid group paths are merged without case distinctions. Existing groups are reused. New named groups are created even when empty.",
                  "有效分组路径按不区分大小写的方式合并。已有分组将复用，新的命名分组即使为空也会创建。",
                )}
              </p>
              {preview.total === 0 && (
                <Notice tone="warning">
                  {t(
                    "No entry rows in this file. Named groups can still be imported.",
                    "文件中没有条目行，仍可导入命名分组。",
                  )}
                </Notice>
              )}
              {!preview.valid && !preview.newGroups && (
                <Notice tone="warning">
                  {t(
                    "There are no valid entries or new groups to import.",
                    "没有可导入的有效条目或新分组。",
                  )}
                </Notice>
              )}
              {preview.samples.length > 0 && (
                <div
                  className="preview-list"
                  aria-label={t("Import sample", "导入样本")}
                >
                  {preview.samples.slice(0, 20).map((sample, index) => (
                    <div className="row" key={index}>
                      <strong>{sample.title}</strong>
                      <span>{sample.username}</span>
                      {sample.duplicate && (
                        <span className="badge warning">
                          {t("Duplicate", "重复")}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              )}
              {preview.issues.length > 0 && (
                <div className="notice warning">
                  <strong>{t("Items to check", "待核对事项")}</strong>
                  <ul>
                    {preview.issues.slice(0, 30).map((issue, index) => (
                      <li key={index}>
                        {issue.row > 0
                          ? t(`Row ${issue.row}:`, `第 ${issue.row} 行：`)
                          : t("Source:", "来源：")}{" "}
                        {localizeMessage(issue.message)}
                      </li>
                    ))}
                  </ul>
                  {preview.issues.length > 30 && (
                    <p>
                      {t(
                        "Showing the first 30 issues.",
                        "仅显示前 30 项问题。",
                      )}
                    </p>
                  )}
                </div>
              )}
              <Field label={t("When an entry already exists", "条目已存在时")}>
                <select
                  value={policy}
                  onChange={(e) => {
                    setConfirmed(false);
                    setPolicy(e.target.value as DuplicatePolicy);
                  }}
                  disabled={task.busy}
                >
                  <option value="skip">
                    {t("Skip duplicates", "跳过重复条目")}
                  </option>
                  <option value="keepBoth">
                    {t("Keep both entries", "保留两份条目")}
                  </option>
                  <option value="overwrite">
                    {t("Replace matching entries", "替换匹配条目")}
                  </option>
                </select>
              </Field>
              {policy === "overwrite" && (
                <Notice tone="warning">
                  {t(
                    "Matching existing entries will be replaced. Make an encrypted backup first if you need to keep their original values.",
                    "匹配的已有条目将被替换。如需保留原始内容，请先创建加密备份。",
                  )}
                </Notice>
              )}
              <label className="check">
                <input
                  type="checkbox"
                  checked={confirmed}
                  onChange={(e) => setConfirmed(e.target.checked)}
                  disabled={task.busy}
                />
                {t("I reviewed this import.", "我已核对本次导入。")}{" "}
                {preview.newGroups > 0 &&
                  t(
                    "New valid groups will be created, including empty groups. ",
                    "将创建新的有效分组，包括空分组。",
                  )}
                {t(
                  "Invalid rows and group paths will be skipped.",
                  "无效行和分组路径将被跳过。",
                )}
              </label>
              <button
                className="button primary"
                disabled={task.busy || !confirmed || !canCommit}
                onClick={() =>
                  void task.run(async () => {
                    if (!preview || !canCommit || !confirmed) return;
                    const receipt = await session.importCommit({
                      token: preview.token,
                      policy,
                      revision: snapshot.revision,
                    });
                    if (receipt) {
                      token.current = null;
                      setPreview(null);
                      setSourcePassword("");
                      setResult({
                        added: receipt.added,
                        updated: receipt.updated,
                        skipped: receipt.skipped,
                        groupsAdded: receipt.groupsAdded,
                      });
                    }
                  })
                }
              >
                {task.busy
                  ? t("Importing…", "正在导入…")
                  : preview.valid
                    ? t("Import entries", "导入条目")
                    : t("Import groups", "导入分组")}
              </button>
            </section>
          )}
        </>
      )}
      <Notice>{task.error}</Notice>
    </>
  );
}
