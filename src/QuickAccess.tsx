import { useEffect, useRef, useState } from "react";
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
  const [error, setError] = useState("");
  const [copied, setCopied] = useState("");
  const task = useTask();
  const epoch = useRef(0),
    sequence = useRef(0);
  const input = useRef<HTMLInputElement>(null);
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
    if (authenticated) input.current?.focus();
    else if (ready && !gesture && !usePin) passwordInput.current?.focus();
  }, [authenticated, ready, gesture, usePin]);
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
  }, [selected]);
  function hide() {
    clear();
    void bridge
      .invoke("quick_window", { action: "hide" })
      .catch((reason) => setError(errorOf(reason).message));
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
        if (event.nativeEvent.isComposing || event.repeat) return;
        if (event.key === "Escape") {
          event.preventDefault();
          hide();
        }
        if (!authenticated || event.key !== "Enter" || !entry) return;
        const command = event.ctrlKey || event.metaKey;
        const modifiers =
          Number(command) + Number(event.altKey) + Number(event.shiftKey);
        if (modifiers > 1) return;
        if (!modifiers && (event.target as HTMLElement).closest("button"))
          return;
        event.preventDefault();
        if (command) void openUrl();
        else
          void copy(
            event.altKey ? "url" : event.shiftKey ? "username" : "password",
          );
      }}
    >
      <div className="quick-access-bar">
        <span
          onPointerDown={(event) => {
            if (event.button === 0)
              void bridge
                .invoke("quick_window", { action: "drag" })
                .catch(() => {});
          }}
        >
          quiet-key · {t("Quick search", "快捷搜索")}
        </span>
        <button
          className="icon-button"
          aria-label={t("Hide quick search", "隐藏快捷搜索")}
          onClick={hide}
        >
          ×
        </button>
      </div>
      <label className="sr-only" htmlFor="quick-query">
        {t("Search vault", "搜索密码库")}
      </label>
      <input
        id="quick-query"
        ref={input}
        className="quick-access-input"
        role="combobox"
        aria-expanded={authenticated && !!query}
        aria-controls="quick-options"
        aria-autocomplete="list"
        aria-activedescendant={entry ? `quick-option-${selected}` : undefined}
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
          <div
            className="quick-access-results"
            id="quick-options"
            role="listbox"
            aria-label={t("Search results", "搜索结果")}
            aria-busy={searching}
          >
            {result.entries.map((item, index) => (
              <button
                key={item.id}
                id={`quick-option-${index}`}
                role="option"
                aria-selected={selected === index}
                tabIndex={-1}
                className="quick-access-option"
                onClick={() => {
                  setSelected(index);
                  input.current?.focus();
                }}
              >
                <strong>{item.title}</strong>
                <span>{item.username || item.url}</span>
                {item.group && <small>{item.group}</small>}
              </button>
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
                      `${result.total} matches${result.total > 100 ? " · showing first 100" : ""}`,
                      `找到 ${result.total} 项${result.total > 100 ? " · 显示前 100 项" : ""}`,
                    )}
          </p>
          {entry && (
            <div
              className="quick-access-actions"
              aria-label={t("Selected entry actions", "所选条目操作")}
            >
              <button
                className="button primary"
                aria-label={t("Copy password", "复制密码")}
                aria-keyshortcuts="Enter"
                disabled={task.busy}
                onClick={() => void copy("password")}
              >
                {t("Copy password", "复制密码")}{" "}
                <kbd aria-hidden="true">Enter</kbd>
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
              onPointerDown={(event) => {
                if (event.button === 0)
                  void bridge
                    .invoke("quick_window", { action: "drag" })
                    .catch(() => {});
              }}
            >
              {t("Authenticate quick search", "认证快捷搜索")}
            </h2>
            <button
              className="icon-button"
              aria-label={t("Close dialog", "关闭对话框")}
              onClick={hide}
            >
              ×
            </button>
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
                    "请先在提示词主窗口创建密码库。",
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
