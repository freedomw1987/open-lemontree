import { useEffect, useState } from "react";
import { applyFontScale, readFontScale, type FontScale } from "../fontScale";

const OPTIONS: { id: FontScale; label: string }[] = [
  { id: "normal", label: "標準" },
  { id: "large", label: "大字" },
  { id: "xlarge", label: "特大" },
];

export function FontScaleControl() {
  const [scale, setScale] = useState<FontScale>(readFontScale);
  useEffect(() => applyFontScale(scale), [scale]);
  return <div role="group" aria-label="調整字體大小" className="inline-flex rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-1">
    {OPTIONS.map((option) => <button key={option.id} type="button" aria-pressed={scale === option.id}
      onClick={() => setScale(option.id)}
      className={`min-h-[44px] rounded-[6px] px-3 text-sm font-semibold transition ${scale === option.id ? "bg-[var(--color-brand-primary)] text-[var(--color-bg-surface)]" : "text-[var(--color-text-secondary)] hover:bg-[var(--color-bg-subtle)]"}`}>
      {option.label}
    </button>)}
  </div>;
}
