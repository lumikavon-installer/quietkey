import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useLanguage } from "./desktop";

export function EntryMoreMenu({
  title,
  disabled,
  onDelete,
  hasUsername = false,
  hasUrl = false,
  onCopyUsername,
  onCopyUrl,
  onOpenUrl,
}: {
  title: string;
  disabled: boolean;
  onDelete: () => void;
  hasUsername?: boolean;
  hasUrl?: boolean;
  onCopyUsername?: () => void;
  onCopyUrl?: () => void;
  onOpenUrl?: () => void;
}) {
  const t = useLanguage();
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{
    top: number;
    left: number;
  } | null>(null);
  function open() {
    const bounds = trigger.current?.getBoundingClientRect();
    if (bounds)
      setPosition({ top: bounds.bottom + 6, left: bounds.right - 164 });
  }
  useLayoutEffect(() => {
    if (!position) return;
    const bounds = menu.current?.getBoundingClientRect();
    if (bounds) {
      const top = Math.max(
        8,
        Math.min(position.top, window.innerHeight - bounds.height - 8),
      );
      const left = Math.max(
        8,
        Math.min(position.left, window.innerWidth - bounds.width - 8),
      );
      if (top !== position.top || left !== position.left)
        setPosition({ top, left });
    }
    menu.current
      ?.querySelector<HTMLButtonElement>("button:not(:disabled)")
      ?.focus();
  }, [position]);
  useEffect(() => {
    if (!position) return;
    const outside = (event: PointerEvent) => {
      if (
        event.target instanceof Node &&
        !trigger.current?.contains(event.target) &&
        !menu.current?.contains(event.target)
      )
        setPosition(null);
    };
    const close = () => setPosition(null);
    document.addEventListener("pointerdown", outside);
    window.addEventListener("resize", close);
    window.addEventListener("scroll", close, true);
    return () => {
      document.removeEventListener("pointerdown", outside);
      window.removeEventListener("resize", close);
      window.removeEventListener("scroll", close, true);
    };
  }, [position]);
  useEffect(() => {
    if (disabled) setPosition(null);
  }, [disabled]);
  return (
    <>
      <button
        ref={trigger}
        disabled={disabled}
        aria-haspopup="menu"
        aria-expanded={!!position}
        aria-controls={position ? id : undefined}
        onClick={() => (position ? setPosition(null) : open())}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            open();
          }
        }}
      >
        {t("More", "更多")} <span aria-hidden="true">⌄</span>
      </button>
      {position &&
        createPortal(
          <div
            id={id}
            ref={menu}
            role="menu"
            className="entry-more-menu"
            aria-label={t(`More actions for ${title}`, `${title} 的更多操作`)}
            style={position}
            onBlur={(event) => {
              if (!event.currentTarget.contains(event.relatedTarget))
                setPosition(null);
            }}
            onKeyDown={(event) => {
              if (event.key === "Escape" || event.key === "Tab") {
                if (event.key === "Escape") {
                  event.preventDefault();
                  event.stopPropagation();
                }
                trigger.current?.focus();
                setPosition(null);
              }
              if (["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
                event.preventDefault();
                const items = Array.from(
                  menu.current?.querySelectorAll<HTMLButtonElement>(
                    "button:not(:disabled)",
                  ) ?? [],
                );
                const current = items.indexOf(
                  document.activeElement as HTMLButtonElement,
                );
                const index =
                  event.key === "Home"
                    ? 0
                    : event.key === "End"
                      ? items.length - 1
                      : (current +
                          (event.key === "ArrowDown" ? 1 : -1) +
                          items.length) %
                        items.length;
                items[index]?.focus();
              }
            }}
          >
            {onCopyUsername && (
              <button
                role="menuitem"
                disabled={!hasUsername}
                onClick={() => {
                  trigger.current?.focus();
                  setPosition(null);
                  onCopyUsername();
                }}
              >
                {t("Copy username", "复制用户名")}
              </button>
            )}
            {onCopyUrl && (
              <button
                role="menuitem"
                disabled={!hasUrl}
                onClick={() => {
                  trigger.current?.focus();
                  setPosition(null);
                  onCopyUrl();
                }}
              >
                {t("Copy website", "复制网址")}
              </button>
            )}
            {onOpenUrl && (
              <button
                role="menuitem"
                disabled={!hasUrl}
                onClick={() => {
                  trigger.current?.focus();
                  setPosition(null);
                  onOpenUrl();
                }}
              >
                {t("Open website", "打开网址")}
              </button>
            )}
            <button
              role="menuitem"
              className="danger"
              onClick={() => {
                trigger.current?.focus();
                setPosition(null);
                onDelete();
              }}
            >
              {t("Delete", "删除")}
            </button>
          </div>,
          document.body,
        )}
    </>
  );
}
