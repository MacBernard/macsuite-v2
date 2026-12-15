import { useMemo, useRef, useState } from "react";
import { NIGERIAN_STATES } from "../lib/nigeria";
import { cn } from "../lib/utils";

// Free-text state field that suggests Nigeria's 36 states and the FCT as the
// desk types (issue 10). Typing is never restricted: a guest from another
// country keeps whatever wording the desk enters. Keyboard works too
// (arrows + Enter to pick, click or tap otherwise).
export function StateAutocomplete({
  value,
  onChange,
  placeholder,
  className,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [dropUp, setDropUp] = useState(false);
  const boxRef = useRef<HTMLInputElement>(null);

  const options = useMemo(() => {
    const q = value.trim().toLowerCase();
    if (!q) return NIGERIAN_STATES;
    return NIGERIAN_STATES.filter(
      (s) => s.name.toLowerCase().includes(q) || (s.aliases ?? []).some((a) => a.includes(q))
    );
  }, [value]);

  const openList = () => {
    const box = boxRef.current;
    if (box) {
      const r = box.getBoundingClientRect();
      setDropUp(window.innerHeight - r.bottom < 280 && r.top > 280);
    }
    setActive(0);
    setOpen(true);
  };

  const pick = (name: string) => {
    onChange(name);
    setOpen(false);
    boxRef.current?.blur();
  };

  return (
    <div className="relative">
      <input
        ref={boxRef}
        type="text"
        value={value}
        onChange={(e) => { onChange(e.target.value); openList(); }}
        onFocus={openList}
        onBlur={() => setOpen(false)}
        onKeyDown={(e) => {
          if (!open) return;
          if (e.key === "ArrowDown") { e.preventDefault(); setActive((a) => Math.min(a + 1, options.length - 1)); }
          else if (e.key === "ArrowUp") { e.preventDefault(); setActive((a) => Math.max(a - 1, 0)); }
          else if (e.key === "Enter" && options[active]) { e.preventDefault(); pick(options[active].name); }
          else if (e.key === "Escape") setOpen(false);
        }}
        autoComplete="off"
        placeholder={placeholder}
        className={cn(
          "h-9 w-full rounded-[var(--radius-control)] border border-border bg-surface px-3 text-sm text-text placeholder:text-muted/60 focus:border-brand focus:outline-none",
          className
        )}
      />
      {open && (
        <div
          role="listbox"
          className={cn(
            "absolute z-30 max-h-64 w-full overflow-y-auto rounded-[var(--radius-control)] border border-border bg-surface py-1 shadow-lg",
            dropUp ? "bottom-full mb-1" : "top-full mt-1"
          )}
        >
          {options.map((s, i) => (
            <button
              key={s.name}
              type="button"
              role="option"
              aria-selected={i === active}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => pick(s.name)}
              className={cn(
                "block w-full px-3 py-1.5 text-left text-sm text-text",
                i === active ? "bg-brand-soft" : "hover:bg-brand-soft"
              )}
            >
              {s.name}
            </button>
          ))}
          {options.length === 0 && (
            <div className="px-3 py-1.5 text-sm text-muted">No state matches. You can still type it.</div>
          )}
        </div>
      )}
    </div>
  );
}
