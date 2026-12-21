import { useEffect, useRef, useState } from "react";
import { BrandMark } from "./BrandMark";
import { nativeBridge } from "./bridge";
import { applyPreferences, useLanguage } from "./desktop";
import { errorOf } from "./session";
import { Pattern } from "./Pattern";
import { PinInput, validPin } from "./Pin";
import { Field, Modal, Notice, useTask } from "./ui";
import type { Bridge, QuickSearchResult } from "./types";

const empty: QuickSearchResult = { entries: [], total: 0, theme: "system" };
export function QuickAccess({ bridge = nativeBridge }: { bridge?: Bridge }) {
  const t = useLanguage();
  const [authenticated, setAuthenticated] = useState(false);
  const [ready, setReady] = useState(false);
  const [exists, setExists] = useState(true);
  const [gesture, setGesture] = useState(false);
  const [usePin, setUsePin] = useState(false);
  const [pin, setPin] = useState("");
  const [password, setPassword] = useState("");
  const [query, setQuery] = useState("");
  const [result, setResult] = useState<QuickSearchResult>(empty);
  const [selected, setSelected] = useState(0);
  const [searching, setSearching] = useState(false);
  const [details, setDetails] = useState<{ notes: string | null } | null>(null);
  const viewing = details !== null;
  const [error, setError] = useState("");
  const [copied, setCopied] = useState("");
  const task = useTask();
  const epoch = useRef(0),
    sequence = useRef(0);
  const input = useRef<HTMLInputElement>(null);
  const backButton = useRef<HTMLButtonElement>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  function clear() {
    epoch.current++;
    sequence.current++;
    setAuthenticated(false);
    setPassword("");
    setPin("");
    setQuery("");
    setResult(empty);
    setSelected(0);
    setDetails(null);
    setCopied("");
    setError("");
    setSearching(false);
    task.clearError();
  }
  async function reset() {
    clear();
    setReady(false);
    const current = epoch.current;
    try {
      const status = await bridge.invoke("quick_status", undefined);
      const pattern = await bridge.invoke("gesture_status", undefined);
      if (current !== epoch.current) return;
      setExists(status.exists);
      setGesture(pattern.enabled);
      setUsePin(pattern.pinEnabled ?? false);
      setReady(true);
    } catch (reason) {
      if (current === epoch.current) {
        setError(errorOf(reason).message);
        setReady(true);
      }
    }
  }
  useEffect(() => {
    document.body.classList.add("quick-access-body");
    let disposed = false;
    const removers: (() => void)[] = [];
    void (async () => {
      for (const registration of [
        () => bridge.listen("quick-reset", () => void reset()),
        () => bridge.listen("preferences-updated", applyPreferences),
      ]) {
        const remove = await registration();
        if (disposed) remove();
        else removers.push(remove);
      }
      if (disposed) return;
      try {
        applyPreferences(await bridge.invoke("get_preferences", undefined));
      } catch {
        /* Authentication remains available. */
      }
      if (!disposed) await reset();
    })().catch((reason) => {
      if (!disposed) {
        setError(errorOf(reason).message);
        setReady(true);
      }
    });
    return () => {
      disposed = true;
      epoch.current++;
      sequence.current++;
      removers.forEach((fn) => fn());
      document.body.classList.remove("quick-access-body");
      delete document.documentElement.dataset.theme;
    };
  }, [bridge]);
  useEffect(() => {
    if (authenticated) (viewing ? backButton : input).current?.focus();
    else if (ready && !gesture && !usePin) passwordInput.current?.focus();
  }, [authenticated, viewing, ready, gesture, usePin]);
  useEffect(() => {
    if (!authenticated) return;
    let last = 0;
    function activity(event: Event) {
      if (!event.isTrusted || Date.now() - last < 5000) return;
      last = Date.now();
      const current = epoch.current;
      void bridge.invoke("quick_activity", undefined).catch((reason) => {
        if (
          current === epoch.current &&
          errorOf(reason).code === "QUICK_AUTH_REQUIRED"
        )
          void reset();
      });
    }
    window.addEventListener("pointerdown", activity);
    window.addEventListener("keydown", activity);
    return () => {
      window.removeEventListener("pointerdown", activity);
      window.removeEventListener("keydown", activity);
    };
  }, [authenticated, bridge]);
  useEffect(() => {
    if (!authenticated) return;
    const current = epoch.current,
      request = ++sequence.current;
    setSearching(true);
    const timer = setTimeout(() => {
      void bridge
        .invoke("quick_search", { query })
        .then((value) => {
          if (current !== epoch.current || request !== sequence.current) return;
          setResult(value);
          setSelected(0);
          setSearching(false);
          document.documentElement.dataset.theme = value.theme;
        })
        .catch((reason) => {
          if (current !== epoch.current || request !== sequence.current) return;
          setSearching(false);
          if (errorOf(reason).code === "QUICK_AUTH_REQUIRED") void reset();
          else setError(errorOf(reason).message);
        });
    }, 100);
    return () => clearTimeout(timer);
  }, [authenticated, query, bridge]);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(""), 4000);
    return () => clearTimeout(timer);
  }, [copied]);
  useEffect(() => {
    document
      .getElementById(`quick-option-${selected}`)
      ?.scrollIntoView?.({ block: "nearest" });
  }, [selected, viewing]);
  function hide() {
    clear();
    void bridge
      .invoke("quick_window", { action: "hide" })
      .catch((reason) => setError(errorOf(reason).message));
  }
  function runWindowAction(action: "show-main" | "devtools" | "drag") {
    const current = epoch.current;
    void bridge
      .invoke("quick_window", { action })
      .then(() => {
        if (action === "show-main" && current === epoch.current) clear();
      })
      .catch((reason) => {
        if (action !== "drag" && current === epoch.current)
          setError(errorOf(reason).message);
      });
  }
  function windowControls(closeLabel: string) {
    return (
      <div className="quick-window-controls">
        <button type="button" onClick={() => runWindowAction("show-main")}>
          {t("Open main app", "打开主应用")}
        </button>
        {import.meta.env.DEV && (
          <button
            type="button"
            aria-label={t("Toggle Chrome DevTools", "切换 Chrome 开发者工具")}
            onClick={() => runWindowAction("devtools")}
          >
            DevTools
          </button>
        )}
        <button
          type="button"
          className="icon-button"
          aria-label={closeLabel}
          onClick={hide}
        >
          ×
        </button>
      </div>
    );
  }
  async function authenticate(pattern: string | null = null) {
    const current = epoch.current;
    await task.run(async () => {
      try {
        await bridge.invoke("quick_authenticate", {
          masterPassword: pattern === null && !usePin ? password : null,
          pattern,
          ...(usePin ? { pin } : {}),
        });
        if (current !== epoch.current) return;
        setPassword("");
        setPin("");
        setError("");
        setAuthenticated(true);
      } catch (reason) {
        if (current !== epoch.current) return;
        if (pattern !== null) setGesture(false);
        setUsePin(false);
        setPin("");
        setPassword("");
        throw reason;
      }
    });
  }
  const entry = !searching ? result.entries[selected] : undefined;
  function closeDetails() {
    sequence.current++;
    setDetails(null);
    task.clearError();
  }
  async function viewEntry(index: number) {
    const item = result.entries[index];
    if (!item || searching || task.busy) return;
    const current = epoch.current;
    const request = ++sequence.current;
    setSelected(index);
    setDetails({ notes: null });
    await task.run(async () => {
      try {
        const notes = await bridge.invoke("quick_entry_notes", { id: item.id });
        if (current === epoch.current && request === sequence.current)
          setDetails({ notes });
      } catch (reason) {
        if (current !== epoch.current || request !== sequence.current) return;
        if (errorOf(reason).code === "QUICK_AUTH_REQUIRED") void reset();
        else {
          setDetails(null);
          throw reason;
        }
      }
    });
  }
  async function copy(field: "password" | "username" | "url") {
    if (!entry || task.busy || (field !== "password" && !entry[field])) return;
    const current = epoch.current;
    setCopied("");
    await task.run(async () => {
      try {
        await bridge.invoke("quick_copy", { entryId: entry.id, field });
        if (current === epoch.current)
          setCopied(
            field === "password"
              ? t(
                  "Password copied. Clears after 30 seconds.",
                  "密码已复制，30 秒后自动清除。",
                )
              : field === "username"
                ? t("Username copied.", "用户名已复制。")
                : t("Website copied.", "网址已复制。"),
          );
      } catch (reason) {
        if (current !== epoch.current) return;
        if (errorOf(reason).code === "QUICK_AUTH_REQUIRED") {
          void reset();
          return;
        }
        throw reason;
      }
    });
  }
  async function openUrl() {
    if (!entry?.url || task.busy) return;
    const current = epoch.current;
    await task.run(async () => {
      try {
        await bridge.invoke("quick_open_url", { id: entry.id });
      } catch (reason) {
        if (current !== epoch.current) return;
        if (errorOf(reason).code === "QUICK_AUTH_REQUIRED") void reset();
        else throw reason;
      }
    });
  }
  return (
    <main
      className="quick-access"
      onKeyDown={(event) => {
        if (
          event.defaultPrevented ||
          event.nativeEvent.isComposing ||
          event.repeat
        )
          return;
        if (event.key === "Escape") {
          event.preventDefault();
          if (viewing) closeDetails();
          else hide();
          return;
        }
        if (!authenticated || event.key !== "Enter" || !entry) return;
        const command = event.ctrlKey || event.metaKey;
        if (event.altKey && (command || event.shiftKey)) return;
        if (!command && !event.altKey && !event.shiftKey) {
          if (!viewing && !(event.target as HTMLElement).closest("button")) {
            event.preventDefault();
            void viewEntry(selected);
          }
          return;
        }
        event.preventDefault();
        if (command && event.shiftKey) void copy("password");
        else if (command) void openUrl();
        else void copy(event.altKey ? "url" : "username");
      }}
    >
      {authenticated && (
        <div className="quick-access-bar">
          <div
            className="quick-window-title"
            onPointerDown={(event) => {
              if (event.button === 0) runWindowAction("drag");
            }}
          >
            <BrandMark className="quick-title-mark" />
            <span>{t("quiet-key · Quick search", "密钥管家 · 快捷搜索")}</span>
          </div>
          {windowControls(t("Hide quick search", "隐藏快捷搜索"))}
        </div>
      )}
      <label className="sr-only" htmlFor="quick-query" hidden={viewing}>
        {t("Search vault", "搜索密码库")}
      </label>
      <input
        id="quick-query"
        ref={input}
        className="quick-access-input"
        role="combobox"
        hidden={viewing}
        aria-expanded={authenticated && !viewing && !!query}
        aria-controls={authenticated && !viewing ? "quick-options" : undefined}
        aria-haspopup="grid"
        aria-autocomplete="list"
        aria-activedescendant={
          entry && !viewing ? `quick-option-${selected}` : undefined
        }
        placeholder={t("Type to search…", "输入任意字符搜索…")}
        value={query}
        disabled={!authenticated}
        autoComplete="off"
        spellCheck={false}
        maxLength={4096}
        onChange={(event) => {
          sequence.current++;
          setQuery(event.target.value);
          setResult(empty);
          setSelected(0);
          setCopied("");
          setError("");
        }}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (["ArrowDown", "ArrowUp"].includes(event.key)) {
            event.preventDefault();
            setSelected((value) =>
              Math.max(
                0,
                Math.min(
                  result.entries.length - 1,
                  value + (event.key === "ArrowDown" ? 1 : -1),
                ),
              ),
            );
          }
        }}
      />
      {authenticated && (
        <>
          {details && entry ? (
            <section
              className="quick-entry-details"
              aria-labelledby="quick-entry-title"
            >
              <button
                ref={backButton}
                type="button"
                className="text-button quick-entry-back"
                onClick={closeDetails}
              >
                <span aria-hidden="true">←</span>{" "}
                {t("Back to results", "返回搜索结果")}
              </button>
              <h2 id="quick-entry-title">{entry.title}</h2>
              <dl>
                {entry.username && (
                  <>
                    <dt>{t("Username", "用户名")}</dt>
                    <dd>{entry.username}</dd>
                  </>
                )}
                {entry.url && (
                  <>
                    <dt>{t("Website", "网址")}</dt>
                    <dd>{entry.url}</dd>
                  </>
                )}
                {entry.group && (
                  <>
                    <dt>{t("Group", "分组")}</dt>
                    <dd>{entry.group}</dd>
                  </>
                )}
                {details.notes && (
                  <>
                    <dt>{t("Notes", "备注")}</dt>
                    <dd className="quick-entry-notes">{details.notes}</dd>
                  </>
                )}
              </dl>
              {details.notes === null && (
                <p role="status">{t("Loading notes…", "正在加载备注…")}</p>
              )}
            </section>
          ) : (
            <>
              <div
                className="quick-access-results"
                id="quick-options"
                role="grid"
                aria-label={t("Search results", "搜索结果")}
                aria-busy={searching}
                aria-readonly="true"
              >
                {result.entries.map((item, index) => (
                  <div
                    key={item.id}
                    role="row"
                    aria-selected={selected === index}
                    className="quick-access-option"
                  >
                    <div
                      id={`quick-option-${index}`}
                      role="gridcell"
                      className="quick-access-option-label"
                      onClick={() => {
                        setSelected(index);
                        input.current?.focus();
                      }}
                    >
                      <strong>{item.title}</strong>
                      <span>{item.username || item.url}</span>
                      {item.group && <small>{item.group}</small>}
                    </div>
                    <div role="gridcell" className="quick-access-option-tool">
                      <button
                        type="button"
                        className="icon-button quick-view-button"
                        aria-label={t(
                          `View ${item.title}`,
                          `查看 ${item.title}`,
                        )}
                        title={t("View entry", "查看条目")}
                        tabIndex={selected === index ? 0 : -1}
                        disabled={task.busy}
                        onClick={() => void viewEntry(index)}
                      >
                        <BrandMark className="quick-view-mark" />
                        {t("View", "查看")}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
              <p className="quick-access-hint" role="status">
                {searching
                  ? t("Searching…", "正在检索…")
                  : !query
                    ? t(
                        "Search titles, usernames, URLs, notes and groups.",
                        "搜索标题、用户名、网址、备注和分组。",
                      )
                    : !result.total
                      ? t("No matching entries.", "没有匹配的条目。")
                      : t(
                          `${result.total} matches${result.total > 100 ? " · showing first 100" : ""} · Enter to view`,
                          `找到 ${result.total} 项${result.total > 100 ? " · 显示前 100 项" : ""} · 回车查看`,
                        )}
              </p>
            </>
          )}
          {entry && (
            <div
              className="quick-access-actions"
              role="group"
              aria-label={t("Selected entry actions", "所选条目操作")}
            >
              <button
                className="button primary"
                aria-label={t("Copy password", "复制密码")}
                aria-keyshortcuts="Control+Shift+Enter Meta+Shift+Enter"
                disabled={task.busy}
                onClick={() => void copy("password")}
              >
                {t("Copy password", "复制密码")}{" "}
                <kbd aria-hidden="true">Ctrl+Shift+Enter</kbd>
              </button>
              <button
                className="button secondary"
                aria-label={t("Copy username", "复制用户名")}
                aria-keyshortcuts="Shift+Enter"
                disabled={task.busy || !entry.username}
                onClick={() => void copy("username")}
              >
                {t("Copy username", "复制用户名")}
                <kbd aria-hidden="true">Shift+Enter</kbd>
              </button>
              <button
                className="button secondary"
                aria-label={t("Copy website", "复制网址")}
                aria-keyshortcuts="Alt+Enter"
                disabled={task.busy || !entry.url}
                onClick={() => void copy("url")}
              >
                {t("Copy website", "复制网址")}
                <kbd aria-hidden="true">Alt+Enter</kbd>
              </button>
              <button
                className="button secondary"
                aria-label={t("Open website", "打开网址")}
                aria-keyshortcuts="Control+Enter Meta+Enter"
                disabled={task.busy || !entry.url}
                onClick={() => void openUrl()}
              >
                {t("Open website", "打开网址")}
                <kbd aria-hidden="true">Ctrl+Enter</kbd>
              </button>
            </div>
          )}
          <Notice tone="success">{copied}</Notice>
        </>
      )}
      {authenticated && <Notice>{error || task.error}</Notice>}
      {!authenticated && (
        <Modal
          title={t("Authenticate quick search", "认证快捷搜索")}
          onClose={hide}
          headerless
          placement="window"
        >
          <header className="quick-auth-header">
            <h2
              className="quick-window-title"
              onPointerDown={(event) => {
                if (event.button === 0) runWindowAction("drag");
              }}
            >
              <BrandMark className="quick-title-mark" />
              <span>{t("Authenticate quick search", "认证快捷搜索")}</span>
            </h2>
            {windowControls(t("Close dialog", "关闭对话框"))}
          </header>
          <div className="quick-auth-body">
            <div className="quick-auth-content">
              {!ready ? (
                <p className="quick-auth-description" role="status">
                  {t("Preparing authentication…", "正在准备认证…")}
                </p>
              ) : !exists ? (
                <p className="quick-auth-description">
                  {t(
                    "Create a vault in the main quiet-key window first.",
                    "请先在密钥管家主窗口创建密码库。",
                  )}
                </p>
              ) : (
                <>
                  <p className="quick-auth-description">
                    {t(
                      "Authenticate before opening this search window.",
                      "请先认证，再进入快捷搜索。",
                    )}
                  </p>
                  {gesture ? (
                    <Pattern
                      disabled={task.busy}
                      onComplete={(pattern) => void authenticate(pattern)}
                    />
                  ) : usePin ? (
                    <form
                      className="stack"
                      onSubmit={(event) => {
                        event.preventDefault();
                        if (validPin(pin)) void authenticate();
                      }}
                    >
                      <PinInput
                        value={pin}
                        onChange={setPin}
                        disabled={task.busy}
                        autoFocus
                      />
                      <button
                        className="button primary"
                        disabled={task.busy || !validPin(pin)}
                      >
                        {task.busy
                          ? t("Authenticating…", "正在认证…")
                          : t("Authenticate", "认证")}
                      </button>
                    </form>
                  ) : (
                    <form
                      className="stack"
                      onSubmit={(event) => {
                        event.preventDefault();
                        void authenticate();
                      }}
                    >
                      <Field label={t("Master password", "主密码")}>
                        <input
                          ref={passwordInput}
                          type="password"
                          autoFocus
                          autoComplete="off"
                          value={password}
                          disabled={task.busy}
                          required
                          onChange={(event) => setPassword(event.target.value)}
                        />
                      </Field>
                      <button
                        className="button primary"
                        disabled={task.busy || !password}
                      >
                        {task.busy
                          ? t("Authenticating…", "正在认证…")
                          : t("Authenticate", "认证")}
                      </button>
                    </form>
                  )}
                </>
              )}
              <Notice>{task.error || error}</Notice>
            </div>
          </div>
          <footer className="quick-auth-footer">
            {ready && exists && (gesture || usePin) && (
              <button
                className="text-button"
                disabled={task.busy}
                onClick={() => {
                  setGesture(false);
                  setUsePin(false);
                  setPin("");
                  task.clearError();
                }}
              >
                {t("Use master password", "使用主密码")}
              </button>
            )}
            <button className="text-button quick-auth-cancel" onClick={hide}>
              {t("Cancel", "取消")}
            </button>
          </footer>
        </Modal>
      )}
    </main>
  );
}
