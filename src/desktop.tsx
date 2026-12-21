import {
  useEffect,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BrandMark } from "./BrandMark";
import { isDesktop, nativeBridge } from "./bridge";
import type { Preferences } from "./types";
let preferences: Preferences = {
  autoStart: false,
  silentStart: false,
  closeToTray: true,
  language: "en",
  quickSearchShortcut: "Ctrl+Alt+K",
};
const subscribers = new Set<() => void>();
export function applyPreferences(next: Preferences) {
  preferences = next;
  document.documentElement.lang = next.language;
  document.title = productName(next.language);
  subscribers.forEach((fn) => fn());
}
export const MAIN_WINDOW_SHORTCUT = "Alt+K";
export function productName(language: Preferences["language"]) {
  return language === "zh-CN" ? "密钥管家" : "quiet-key";
}
export function usePreferences() {
  return useSyncExternalStore(
    (fn) => {
      subscribers.add(fn);
      return () => {
        subscribers.delete(fn);
      };
    },
    () => preferences,
  );
}
export function useLanguage() {
  const { language } = usePreferences();
  return (en: string, zh: string) => (language === "zh-CN" ? zh : en);
}
export function DesktopChrome({ status }: { status?: ReactNode }) {
  const t = useLanguage();
  const [error, setError] = useState("");
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    if (!isDesktop()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let stopWindowState: (() => void) | undefined;
    void nativeBridge
      .listen("window-maximized", setMaximized)
      .then((stop) => {
        if (disposed) stop();
        else {
          stopWindowState = stop;
          void nativeBridge
            .invoke("window_action", { action: "state" })
            .then((state) => {
              if (!disposed && typeof state === "boolean") setMaximized(state);
            })
            .catch(() => {});
        }
      })
      .catch(() => {});
    void nativeBridge
      .listen("preferences-updated", applyPreferences)
      .then((fn) => {
        if (disposed) fn();
        else {
          unlisten = fn;
          void nativeBridge
            .invoke("get_preferences", undefined)
            .then((next) => {
              if (!disposed) applyPreferences(next);
            })
            .catch(() => {});
        }
      })
      .catch(() =>
        setError("Desktop preferences unavailable / 桌面设置不可用"),
      );
    return () => {
      disposed = true;
      unlisten?.();
      stopWindowState?.();
    };
  }, []);
  if (!isDesktop()) return null;
  function action(
    action: "minimize" | "maximize" | "close" | "drag" | "devtools",
  ) {
    void nativeBridge
      .invoke("window_action", { action })
      .then((state) => {
        if (typeof state === "boolean") setMaximized(state);
      })
      .catch(() => setError(t("Window action failed", "窗口操作失败")));
  }
  return (
    <>
      {!maximized &&
        [
          "North",
          "NorthEast",
          "East",
          "SouthEast",
          "South",
          "SouthWest",
          "West",
          "NorthWest",
        ].map((direction) => (
          <div
            key={direction}
            className={`window-resize resize-${direction}`}
            onPointerDown={(event) => {
              if (event.button === 0)
                void getCurrentWindow()
                  .startResizeDragging(
                    direction as
                      | "North"
                      | "NorthEast"
                      | "East"
                      | "SouthEast"
                      | "South"
                      | "SouthWest"
                      | "West"
                      | "NorthWest",
                  )
                  .catch(() => {});
            }}
          />
        ))}
      <header className="window-chrome">
        <div
          className="window-drag"
          onPointerDown={(e) => {
            if (e.button === 0 && e.detail !== 2) action("drag");
          }}
          onDoubleClick={() => action("maximize")}
        >
          <BrandMark />
          <span>{t("quiet-key", "密钥管家")}</span>
        </div>
        {error && <span role="alert">{error}</span>}
        {status}
        <div className="window-controls">
          {import.meta.env.DEV && (
            <button
              type="button"
              aria-label={t("Toggle Chrome DevTools", "切换 Chrome 开发者工具")}
              onClick={() => action("devtools")}
            >
              DevTools
            </button>
          )}
          <button
            aria-label={t("Minimize", "最小化")}
            onClick={() => action("minimize")}
          >
            −
          </button>
          <button
            aria-label={
              maximized ? t("Restore", "还原") : t("Maximize", "最大化")
            }
            onClick={() => action("maximize")}
          >
            {maximized ? "❐" : "□"}
          </button>
          <button
            className="window-close"
            aria-label={t("Close", "关闭")}
            onClick={() => action("close")}
          >
            ×
          </button>
        </div>
      </header>
    </>
  );
}
