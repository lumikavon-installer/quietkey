import {
  Children,
  cloneElement,
  isValidElement,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import type { ReactElement, ReactNode } from "react";
import { createPortal } from "react-dom";
import { errorOf } from "./session";
import { useLanguage } from "./desktop";
import { localizeMessage } from "./messages";
const modalInert = new WeakMap<
  HTMLElement,
  { count: number; original: boolean; originalHidden: string | null }
>();
let modalCount = 0;
let originalOverflow = "";
export function useTask() {
  const [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  const running = useRef(false),
    mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  async function run<T>(fn: () => Promise<T>): Promise<T | undefined> {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError("");
    try {
      return await fn();
    } catch (e) {
      if (mounted.current) setError(errorOf(e).message);
      return undefined;
    } finally {
      running.current = false;
      if (mounted.current) setBusy(false);
    }
  }
  return { busy, error, run, clearError: () => setError("") };
}
export function Field({
  label,
  children,
  hint,
  requirement,
}: {
  label: string;
  children: ReactNode;
  hint?: string;
  requirement?: "required" | "optional";
}) {
  const id = useId();
  let assigned = false;
  function attach(nodes: ReactNode): ReactNode {
    return Children.map(nodes, (node) => {
      if (!isValidElement(node)) return node;
      const element = node as ReactElement<{
        id?: string;
        children?: ReactNode;
        "aria-describedby"?: string;
      }>;
      if (
        !assigned &&
        typeof element.type === "string" &&
        ["input", "select", "textarea"].includes(element.type)
      ) {
        assigned = true;
        return cloneElement(element, {
          id,
          "aria-describedby": hint ? `${id}-hint` : undefined,
        });
      }
      if (element.props.children)
        return cloneElement(element, {}, attach(element.props.children));
      return element;
    });
  }
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      {requirement && (
        <span className={`field-requirement ${requirement}`} aria-hidden="true">
          {requirement === "required"
            ? document.documentElement.lang === "zh-CN"
              ? "必填"
              : "Required"
            : document.documentElement.lang === "zh-CN"
              ? "选填"
              : "Optional"}
        </span>
      )}
      {attach(children)}
      {hint && (
        <span className="hint" id={`${id}-hint`}>
          {hint}
        </span>
      )}
    </div>
  );
}
export function Notice({
  children,
  tone = "error",
}: {
  children: ReactNode;
  tone?: string;
}) {
  return children ? (
    <div
      className={`notice ${tone}`}
      role={tone === "error" ? "alert" : "status"}
    >
      {typeof children === "string" ? localizeMessage(children) : children}
    </div>
  ) : null;
}
export function Heading({
  eyebrow,
  title,
  children,
  actions,
}: {
  eyebrow: string;
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <header className="page-heading">
      <div>
        <p className="eyebrow">{eyebrow}</p>
        <h1 className="page-title">{title}</h1>
        {children && <p className="subtitle">{children}</p>}
      </div>
      {actions}
    </header>
  );
}
export function Empty({
  title,
  children,
  action,
}: {
  title: string;
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="empty">
      <div className="empty-symbol" aria-hidden="true">
        ◇
      </div>
      <h2>{title}</h2>
      <p>{children}</p>
      {action}
    </div>
  );
}
export function Modal({
  title,
  children,
  onClose,
  busy = false,
  headerless = false,
  placement = "center",
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  busy?: boolean;
  headerless?: boolean;
  placement?: "center" | "search" | "drawer" | "window";
}) {
  const t = useLanguage();
  const ref = useRef<HTMLDivElement>(null),
    previous = useRef(document.activeElement as HTMLElement | null),
    id = useId();
  useEffect(() => {
    const el = ref.current;
    const background: HTMLElement[] = [];
    if (modalCount++ === 0) {
      originalOverflow = document.body.style.overflow;
      document.body.style.overflow = "hidden";
    }
    let branch: HTMLElement | null = el?.parentElement ?? null;
    while (branch && branch !== document.body) {
      for (const sibling of branch.parentElement?.children ?? []) {
        if (sibling !== branch && sibling instanceof HTMLElement) {
          background.push(sibling);
          const entry = modalInert.get(sibling) ?? {
            count: 0,
            original: sibling.inert,
            originalHidden: sibling.getAttribute("aria-hidden"),
          };
          entry.count++;
          modalInert.set(sibling, entry);
          sibling.inert = true;
          if (sibling.classList.contains("modal-backdrop"))
            sibling.setAttribute("aria-hidden", "true");
        }
      }
      branch = branch.parentElement;
    }
    const first = el?.querySelector<HTMLElement>(
      'input:not(:disabled),button:not(:disabled),select:not(:disabled),textarea:not(:disabled),[tabindex="0"]',
    );
    (first ?? el)?.focus();
    return () => {
      for (const element of background) {
        const entry = modalInert.get(element);
        if (entry && --entry.count === 0) {
          element.inert = entry.original;
          if (entry.originalHidden === null)
            element.removeAttribute("aria-hidden");
          else element.setAttribute("aria-hidden", entry.originalHidden);
          modalInert.delete(element);
        }
      }
      if (--modalCount === 0) document.body.style.overflow = originalOverflow;
      if (previous.current?.isConnected) previous.current.focus();
    };
  }, []);
  return createPortal(
    <div
      className={`modal-backdrop modal-backdrop-${placement}`}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <div
        className={`modal modal-${placement}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={headerless ? undefined : id}
        aria-label={headerless ? title : undefined}
        tabIndex={-1}
        ref={ref}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") {
            e.preventDefault();
            if (!busy) onClose();
          }
          if (e.key === "Tab") {
            const nodes = Array.from(
              ref.current?.querySelectorAll<HTMLElement>(
                'button:not(:disabled),input:not(:disabled),select:not(:disabled),textarea:not(:disabled),[tabindex="0"]',
              ) ?? [],
            );
            const first = nodes[0],
              last = nodes.at(-1);
            if (!first) {
              e.preventDefault();
              ref.current?.focus();
            } else if (e.shiftKey && document.activeElement === first) {
              e.preventDefault();
              last?.focus();
            } else if (!e.shiftKey && document.activeElement === last) {
              e.preventDefault();
              first.focus();
            }
          }
        }}
      >
        {!headerless && (
          <div className="modal-header">
            <h2 id={id}>{title}</h2>
            <button
              className="icon-button"
              aria-label={t("Close dialog", "关闭对话框")}
              onClick={onClose}
              disabled={busy}
            >
              ×
            </button>
          </div>
        )}
        {children}
      </div>
    </div>,
    document.body,
  );
}
export function CopySuccessToast({ sequence }: { sequence: number }) {
  const t = useLanguage();
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    if (!sequence) return;
    setVisible(true);
    const timer = setTimeout(() => setVisible(false), 4000);
    return () => clearTimeout(timer);
  }, [sequence]);
  return visible
    ? createPortal(
        <div
          className="copy-success-toast"
          role="status"
          aria-live="polite"
          aria-atomic="true"
        >
          <span aria-hidden="true">✓</span>{" "}
          {t("Password copied successfully.", "密码复制成功。")}
        </div>,
        document.body,
      )
    : null;
}
export function relativeDate(value: number | null) {
  return value === null
    ? document.documentElement.lang === "zh-CN"
      ? "无到期时间"
      : "No expiry"
    : new Intl.DateTimeFormat(document.documentElement.lang || undefined, {
        dateStyle: "medium",
      }).format(new Date(value));
}
export function toDateInput(value: number | null) {
  if (value === null) return "";
  const d = new Date(value);
  return `${String(d.getFullYear()).padStart(4, "0")}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
export function fromDateInput(value: string): number | null {
  if (!value) return null;
  const [y, m, d] = value.split("-").map(Number);
  const date = new Date(0);
  date.setFullYear(y, m - 1, d);
  date.setHours(23, 59, 59, 999);
  return date.getTime();
}
export const passwordLength = (value: string) => Array.from(value).length;
export const utf8Length = (value: string) =>
  new TextEncoder().encode(value).length;
