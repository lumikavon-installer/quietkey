import {
  Fragment,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { isDesktop, nativeBridge } from "./bridge";
import { VaultSession } from "./session";
import { Auth } from "./views/Auth";
import { Entries } from "./views/Entries";
import { ImportView } from "./views/Import";
import {
  Backups,
  Generator,
  Groups,
  Help,
  Security,
  SettingsView,
} from "./views/Tools";
import { Notice } from "./ui";
import { DesktopChrome, useLanguage } from "./desktop";
import { QuickSearch } from "./QuickSearch";
import { localizeMessage } from "./messages";
import type { Snapshot } from "./types";
const defaultSession = new VaultSession(nativeBridge);
type Page =
  | "entries"
  | "favorites"
  | "groups"
  | "generator"
  | "import"
  | "backups"
  | "security"
  | "settings"
  | "help";
const navigation: { id: Page; icon: string; label: string }[] = [
  { id: "entries", icon: "▦", label: "All entries" },
  { id: "favorites", icon: "☆", label: "Favorites" },
  { id: "groups", icon: "▱", label: "Groups" },
  { id: "generator", icon: "✳", label: "Password generator" },
  { id: "import", icon: "↙", label: "Import" },
  { id: "backups", icon: "◴", label: "Backups" },
  { id: "security", icon: "◇", label: "Security check" },
  { id: "settings", icon: "⚙", label: "Settings" },
  { id: "help", icon: "?", label: "Help & about" },
];
function Workspace({
  session,
  snapshot,
}: {
  session: VaultSession;
  snapshot: Snapshot;
}) {
  const t = useLanguage();
  const [quickSearch, setQuickSearch] = useState(false);
  const [groupsExpanded, setGroupsExpanded] = useState(true);
  const [entryView, setEntryView] = useState<"table" | "grid">("table");
  const viewChanged = useRef(false);
  const viewWrites = useRef(Promise.resolve());
  useEffect(() => {
    let active = true;
    void session
      .read("entry_view", {})
      .then((view) => {
        if (active && !viewChanged.current && view) setEntryView(view);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [session]);
  function changeEntryView(view: "table" | "grid") {
    viewChanged.current = true;
    setEntryView(view);
    viewWrites.current = viewWrites.current
      .then(async () => {
        await session.read("entry_view", { view });
      })
      .catch(() => {});
  }
  const groupCounts = new Map<string | null, number>();
  for (const item of snapshot.entries)
    groupCounts.set(item.groupId, (groupCounts.get(item.groupId) ?? 0) + 1);
  function openGroup(id: string | null) {
    setGroup(id);
    setPage("entries");
    setEntry(null);
    setEntryShortcut(null);
    setMenu(false);
  }
  const labels: Record<Page, string> = {
    entries: "全部条目",
    favorites: "收藏",
    groups: "分组",
    generator: "密码生成器",
    import: "导入",
    backups: "备份",
    security: "安全检查",
    settings: "设置",
    help: "帮助与关于",
  };
  const [page, setPage] = useState<Page>("entries"),
    [group, setGroup] = useState<string | null>(null),
    [entry, setEntry] = useState<string | null>(null),
    [menu, setMenu] = useState(false),
    [narrow, setNarrow] = useState(
      () => window.matchMedia?.("(max-width: 760px)").matches ?? false,
    );
  const sidebar = useRef<HTMLElement>(null),
    menuButton = useRef<HTMLButtonElement>(null);
  const [entryShortcut, setEntryShortcut] = useState<"search" | "new" | null>(
    null,
  );
  function navigate(next: Page) {
    setEntryShortcut(null);
    setPage(next);
    setGroup(null);
    setEntry(null);
    setMenu(false);
  }
  useEffect(() => {
    const mq = window.matchMedia?.("(max-width: 760px)");
    if (!mq) return;
    const change = () => {
      setNarrow(mq.matches);
      if (!mq.matches) setMenu(false);
    };
    mq.addEventListener("change", change);
    return () => mq.removeEventListener("change", change);
  }, []);
  useEffect(() => {
    if (!menu || !narrow) return;
    const previous = document.activeElement as HTMLElement | null;
    sidebar.current?.querySelector<HTMLElement>("button")?.focus();
    return () => {
      if (previous?.isConnected) previous.focus();
      else menuButton.current?.focus();
    };
  }, [menu, narrow]);
  useEffect(() => {
    let last = 0;
    function activity(event: Event) {
      if (!event.isTrusted) return;
      const now = Date.now();
      if (now - last > 5000) {
        last = now;
        session.activity();
      }
    }
    function key(event: KeyboardEvent) {
      if (
        event.target instanceof Element &&
        event.target.closest("[data-shortcut-recorder]")
      )
        return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "p") {
        event.preventDefault();
        if (!document.querySelector('[role="dialog"]')) setQuickSearch(true);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "l") {
        event.preventDefault();
        void session.lock();
      }
      if (
        (event.ctrlKey || event.metaKey) &&
        ["k", "n"].includes(event.key.toLowerCase()) &&
        page !== "entries" &&
        page !== "favorites" &&
        !document.querySelector('[role="dialog"]')
      ) {
        event.preventDefault();
        navigate("entries");
        setEntryShortcut(event.key.toLowerCase() === "k" ? "search" : "new");
      }
    }
    window.addEventListener("pointerdown", activity);
    window.addEventListener("keydown", activity);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", activity);
      window.removeEventListener("keydown", activity);
      window.removeEventListener("keydown", key, true);
    };
  }, [session, page]);
  useEffect(() => {
    document.documentElement.dataset.theme = snapshot.settings.theme;
    return () => {
      delete document.documentElement.dataset.theme;
    };
  }, [snapshot.settings.theme]);
  return (
    <div className="app-shell">
      {narrow && menu && (
        <div className="nav-backdrop" onClick={() => setMenu(false)} />
      )}
      <aside
        id="vault-navigation"
        className="sidebar"
        data-open={menu}
        inert={narrow && !menu}
        ref={sidebar}
        role={narrow && menu ? "dialog" : undefined}
        aria-modal={narrow && menu ? true : undefined}
        aria-label={t("Vault navigation", "密码库导航")}
        onKeyDown={(event) => {
          if (!narrow || !menu) return;
          if (event.key === "Escape") {
            event.preventDefault();
            setMenu(false);
          }
          if (event.key === "Tab") {
            const buttons = Array.from(
                sidebar.current?.querySelectorAll<HTMLButtonElement>(
                  "button:not(:disabled)",
                ) ?? [],
              ),
              first = buttons[0],
              last = buttons.at(-1);
            if (event.shiftKey && document.activeElement === first) {
              event.preventDefault();
              last?.focus();
            } else if (!event.shiftKey && document.activeElement === last) {
              event.preventDefault();
              first?.focus();
            }
          }
        }}
      >
        <div className="sidebar-close-row">
          <button
            className="icon-button mobile-close"
            onClick={() => setMenu(false)}
            aria-label={t("Close navigation", "关闭导航")}
          >
            ×
          </button>
        </div>
        <div className="vault-identity">
          <span className="vault-dot" />
          <span>{snapshot.name}</span>
          <span className="badge">{t("LOCAL", "本地")}</span>
        </div>
        <p className="nav-label">{t("YOUR VAULT", "我的密码库")}</p>
        <nav>
          {navigation.map((item, index) => (
            <Fragment key={item.id}>
              <div className="nav-item-wrap">
                <button
                  className={`nav-item ${page === item.id && !group ? "active" : ""} ${index === 3 || index === 7 ? "nav-divider" : ""}`}
                  key={item.id}
                  onClick={() => navigate(item.id)}
                  aria-current={page === item.id && !group ? "page" : undefined}
                >
                  <span className="nav-icon" aria-hidden="true">
                    {item.icon}
                  </span>
                  {t(item.label, labels[item.id])}
                  {item.id === "entries" && (
                    <span className="nav-count">{snapshot.entries.length}</span>
                  )}
                </button>
                {item.id === "entries" && (
                  <button
                    className="group-expand"
                    aria-label={t("Toggle group list", "展开或收起分组列表")}
                    aria-expanded={groupsExpanded}
                    aria-controls="sidebar-groups"
                    onClick={() => setGroupsExpanded((v) => !v)}
                  >
                    {groupsExpanded ? "⌄" : "›"}
                  </button>
                )}
              </div>
              {item.id === "entries" && groupsExpanded && (
                <div
                  id="sidebar-groups"
                  className="sidebar-groups"
                  role="group"
                  aria-label={t("Entry groups", "条目分组")}
                >
                  {[
                    {
                      id: null,
                      name: t("All groups", "全部分组"),
                      count: snapshot.entries.length,
                    },
                    {
                      id: "__ungrouped__",
                      name: t("Ungrouped", "未分组"),
                      count: groupCounts.get(null) ?? 0,
                    },
                    ...snapshot.groups.map((g) => ({
                      ...g,
                      count: groupCounts.get(g.id) ?? 0,
                    })),
                  ].map((g) => (
                    <button
                      key={g.id ?? "all"}
                      className={`nav-group ${page === "entries" && group === g.id ? "active" : ""}`}
                      aria-current={
                        page === "entries" && group === g.id
                          ? "page"
                          : undefined
                      }
                      onClick={() => openGroup(g.id)}
                    >
                      <span>{g.name}</span>
                      <small>{g.count}</small>
                    </button>
                  ))}
                </div>
              )}
            </Fragment>
          ))}
        </nav>
        <div className="sidebar-footer">
          <div className="private-note">
            <span aria-hidden="true">◇</span>
            <span>
              {t("Only on this device", "仅保存在本设备")}
              <br />
              <small>{t("No cloud. No noise.", "无需云端，安心使用。")}</small>
            </span>
          </div>
          <button
            className="button secondary"
            onClick={() => void session.lock()}
          >
            {t("Lock vault", "锁定密码库")} <kbd>Ctrl / ⌘ L</kbd>
          </button>
        </div>
      </aside>
      <main className="main" inert={narrow && menu}>
        <header className="topbar">
          <button
            ref={menuButton}
            className="icon-button mobile-menu"
            aria-label={t("Open navigation", "打开导航")}
            aria-expanded={menu}
            aria-controls="vault-navigation"
            onClick={() => setMenu(true)}
          >
            ☰
          </button>
          <span className="breadcrumb">
            {t("Your quiet space", "我的密码库")} <span>/</span>{" "}
            {group
              ? t("Group", "分组")
              : t(
                  navigation.find((n) => n.id === page)?.label ?? "",
                  labels[page],
                )}
          </span>
          <span className="protected">
            <span /> {t("Encrypted & local", "本地加密")}
          </span>
        </header>
        <button
          className="quick-search-trigger"
          onClick={() => setQuickSearch(true)}
        >
          {t("Quick search", "快速搜索")} <kbd>Ctrl P</kbd>
        </button>
        <div className="page-content">
          {page === "entries" || page === "favorites" ? (
            <Entries
              key={`${page}-${group ?? ""}-${entry ?? ""}`}
              session={session}
              snapshot={snapshot}
              favorites={page === "favorites"}
              groupId={group}
              initialSelected={entry}
              initialAction={entryShortcut}
              view={entryView}
              onViewChange={changeEntryView}
            />
          ) : page === "groups" ? (
            <Groups
              session={session}
              snapshot={snapshot}
              onOpen={(id) => {
                setGroup(id);
                setPage("entries");
              }}
            />
          ) : page === "generator" ? (
            <Generator session={session} />
          ) : page === "import" ? (
            <ImportView session={session} snapshot={snapshot} />
          ) : page === "backups" ? (
            <Backups session={session} />
          ) : page === "settings" ? (
            <SettingsView session={session} snapshot={snapshot} />
          ) : page === "security" ? (
            <Security
              session={session}
              snapshot={snapshot}
              onEntry={(id) => {
                setEntry(id);
                setPage("entries");
              }}
            />
          ) : (
            <Help />
          )}
        </div>
      </main>
      {quickSearch && (
        <QuickSearch
          snapshot={snapshot}
          session={session}
          onClose={() => setQuickSearch(false)}
          onOpen={(id) => {
            setEntry(id);
            setGroup(null);
            setPage("entries");
            setQuickSearch(false);
          }}
        />
      )}
    </div>
  );
}
export function App(props: { session?: VaultSession }) {
  return (
    <>
      <DesktopChrome />
      <AppContent {...props} />
    </>
  );
}
function AppContent({ session: provided }: { session?: VaultSession }) {
  const t = useLanguage();
  const session = provided ?? defaultSession;
  const state = useSyncExternalStore(
    session.subscribe,
    session.getState,
    session.getState,
  );
  const available = !!provided || isDesktop();
  useEffect(() => {
    if (available) void session.initialize();
  }, [session, available]);
  if (!available)
    return (
      <main className="desktop-required">
        <div className="brand">
          <span className="brand-mark">KEY</span>quiet-key · 提示词
        </div>
        <h1>Your vault belongs on your device.</h1>
        <p>
          Open quiet-key in the desktop application to create or unlock a local
          encrypted vault.
        </p>
        <p>
          This browser build does not store passwords or provide a demonstration
          vault.
        </p>
      </main>
    );
  if (state.error && !state.status)
    return (
      <main className="desktop-required">
        <div className="brand">
          <span className="brand-mark">KEY</span>quiet-key · 提示词
        </div>
        <h1>We could not safely connect.</h1>
        <Notice>{state.error}</Notice>
        <p>
          Reload the application before opening your vault. Private data stays
          hidden while the native session connection is unavailable.
        </p>
        <button
          className="button primary"
          onClick={() => window.location.reload()}
        >
          Reload application
        </button>
      </main>
    );
  return (
    <>
      {state.notice && (
        <div className="global-notice" role="alert">
          <span>{localizeMessage(state.notice)}</span>
          <button
            className="icon-button"
            onClick={() => session.dismissNotice()}
            aria-label={t("Dismiss notice", "关闭提示")}
          >
            ×
          </button>
        </div>
      )}
      {state.phase === "initializing" ? (
        <main className="loading-screen">
          <div className="brand-mark">KEY</div>
          <p role="status">
            {t("Preparing your private space…", "正在准备私密空间…")}
          </p>
        </main>
      ) : state.phase === "unlocked" && state.snapshot ? (
        <Workspace
          key={state.epoch}
          session={session}
          snapshot={state.snapshot}
        />
      ) : (
        <>
          <Notice>{state.error}</Notice>
          <Auth
            key={state.epoch}
            session={session}
            exists={state.status?.exists ?? true}
          />
        </>
      )}
    </>
  );
}
