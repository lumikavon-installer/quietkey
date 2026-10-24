import { useDeferredValue, useState } from "react";
import { Modal, Notice, CopySuccessToast, useTask } from "./ui";
import { useLanguage } from "./desktop";
import type { Snapshot } from "./types";
import type { VaultSession } from "./session";
export function QuickSearch({
  snapshot,
  session,
  onClose,
  onOpen,
}: {
  snapshot: Snapshot;
  session: VaultSession;
  onClose: () => void;
  onOpen: (id: string) => void;
}) {
  const t = useLanguage();
  const [query, setQuery] = useState("");
  const search = useDeferredValue(query.trim().toLocaleLowerCase());
  const [selected, setSelected] = useState(0);
  const [copySequence, setCopySequence] = useState(0);
  const task = useTask();
  const results = snapshot.entries
    .filter((e) =>
      [
        e.title,
        e.username,
        e.url,
        e.notes,
        snapshot.groups.find((g) => g.id === e.groupId)?.name ?? "",
      ].some((v) => v.toLocaleLowerCase().includes(search)),
    )
    .slice(0, 50);
  return (
    <Modal
      title={t("Quick search", "快速搜索")}
      onClose={onClose}
      headerless
      placement="search"
    >
      <input
        autoFocus
        aria-label={t("Search vault", "搜索密码库")}
        placeholder={t(
          "Search title, username, URL, notes or group…",
          "搜索标题、用户名、网址、备注或分组…",
        )}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setSelected(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setSelected((n) =>
              Math.max(0, Math.min(n + 1, results.length - 1)),
            );
          }
          if (e.key === "ArrowUp") {
            e.preventDefault();
            setSelected((n) => Math.max(n - 1, 0));
          }
          if (e.key === "Enter" && search && results[selected]) {
            e.preventDefault();
            onOpen(results[selected].id);
          }
        }}
      />
      {query.trim() && search && (
        <div className="quick-results">
          {results.map((e, i) => (
            <div
              className={`quick-result ${selected === i ? "selected" : ""}`}
              key={e.id}
            >
              <button
                className="quick-result-open"
                onClick={() => onOpen(e.id)}
              >
                <strong>{e.title}</strong>
                <small>
                  {e.username} {e.url}
                </small>
              </button>
              <button
                className="button secondary"
                disabled={task.busy}
                onClick={() =>
                  void task.run(async () => {
                    const result = await session.read("copy_secret", {
                      entryId: e.id,
                      field: "password",
                    });
                    if (result !== undefined) setCopySequence((v) => v + 1);
                  })
                }
              >
                {t("Copy password", "复制密码")}
              </button>
            </div>
          ))}
          {!results.length && (
            <p>{t("No matching entries.", "没有匹配的条目。")}</p>
          )}
        </div>
      )}
      <CopySuccessToast sequence={copySequence} />
      <Notice>{task.error}</Notice>
    </Modal>
  );
}
