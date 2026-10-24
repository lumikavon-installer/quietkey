import { useRef, useState } from "react";
import { useLanguage } from "./desktop";
export function Pattern({
  onComplete,
  disabled = false,
}: {
  onComplete: (pattern: string) => void;
  disabled?: boolean;
}) {
  const t = useLanguage();
  const path = useRef<number[]>([]);
  const drawing = useRef(false);
  const [points, setPoints] = useState<number[]>([]);
  function add(n: number) {
    if (path.current.includes(n)) return;
    const previous = path.current.at(-1);
    if (previous !== undefined) {
      const x = previous % 3,
        y = Math.floor(previous / 3),
        nx = n % 3,
        ny = Math.floor(n / 3);
      if (
        (Math.abs(nx - x) === 2 && (ny === y || Math.abs(ny - y) === 2)) ||
        (Math.abs(ny - y) === 2 && nx === x)
      ) {
        const middle = ((y + ny) / 2) * 3 + (x + nx) / 2;
        if (!path.current.includes(middle)) path.current.push(middle);
      }
    }
    path.current.push(n);
    setPoints([...path.current]);
  }
  function finish() {
    if (!drawing.current) return;
    drawing.current = false;
    const pattern = path.current.map((n) => n + 1).join("");
    path.current = [];
    setPoints([]);
    onComplete(pattern);
  }
  return (
    <div className="pattern-wrap">
      <div
        className="pattern-grid"
        role="group"
        aria-label={t("3 by 3 unlock pattern", "九宫格解锁手势")}
        onPointerDown={(e) => {
          if (disabled || e.button !== 0) return;
          path.current = [];
          setPoints([]);
          drawing.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          const r = e.currentTarget.getBoundingClientRect();
          const x = ((e.clientX - r.left) / r.width) * 300,
            y = ((e.clientY - r.top) / r.height) * 300;
          for (let n = 0; n < 9; n++)
            if (
              Math.hypot(
                x - (50 + (n % 3) * 100),
                y - (50 + Math.floor(n / 3) * 100),
              ) < 32
            )
              add(n);
        }}
        onPointerMove={(e) => {
          if (!drawing.current || disabled) return;
          const r = e.currentTarget.getBoundingClientRect();
          const x = ((e.clientX - r.left) / r.width) * 300,
            y = ((e.clientY - r.top) / r.height) * 300;
          for (let n = 0; n < 9; n++)
            if (
              Math.hypot(
                x - (50 + (n % 3) * 100),
                y - (50 + Math.floor(n / 3) * 100),
              ) < 32
            )
              add(n);
        }}
        onPointerUp={finish}
        onPointerCancel={() => {
          drawing.current = false;
          path.current = [];
          setPoints([]);
        }}
      >
        <svg viewBox="0 0 300 300" aria-hidden="true">
          <polyline
            points={points
              .map(
                (n) => `${50 + (n % 3) * 100},${50 + Math.floor(n / 3) * 100}`,
              )
              .join(" ")}
          />
        </svg>
        {Array.from({ length: 9 }, (_, n) => (
          <button
            type="button"
            key={n}
            disabled={disabled}
            aria-label={`${t("Point", "点")} ${n + 1}`}
            aria-pressed={points.includes(n)}
            onClick={(e) => {
              if (e.detail === 0) add(n);
            }}
          >
            <span />
          </button>
        ))}
      </div>
      <p className="hint">
        {t(
          "Connect at least 4 points. Keyboard: select points, then confirm.",
          "连接至少 4 个点。键盘操作：选择点后点击确认。",
        )}
      </p>
      <button
        type="button"
        className="button secondary"
        disabled={disabled || points.length < 4}
        onClick={() => {
          drawing.current = true;
          finish();
        }}
      >
        {t("Confirm pattern", "确认手势")}
      </button>
    </div>
  );
}
