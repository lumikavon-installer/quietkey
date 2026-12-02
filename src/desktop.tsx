import { useEffect, useState, useSyncExternalStore } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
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
  subscribers.forEach((fn) => fn());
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
export function DesktopChrome() {
  const t = useLanguage();
  const [error, setError] = useState("");
  useEffect(() => {
    if (!isDesktop()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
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
    };
  }, []);
  if (!isDesktop()) return null;
  function action(
    action: "minimize" | "maximize" | "close" | "devtools" | "drag",
  ) {
    void nativeBridge
      .invoke("window_action", { action })
      .catch(() => setError(t("Window action failed", "窗口操作失败")));
  }
  return (
    <>
      {[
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
          KEY <span>quiet-key · 提示词</span>
        </div>
        {error && <span role="alert">{error}</span>}
        <div className="window-controls">
          {import.meta.env.DEV && (
            <button
              onClick={() => action("devtools")}
              title="Toggle Chrome DevTools"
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
            aria-label={t("Maximize or restore", "最大化或还原")}
            onClick={() => action("maximize")}
          >
            □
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
