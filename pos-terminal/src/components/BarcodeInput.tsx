import { useEffect, useRef, useState } from "react";
import { focusBarcode, registerBarcodeInput } from "../barcodeFocus";

function isTextEntry(element: Element | null): boolean {
  return Boolean(element?.matches("input, textarea, select, [contenteditable]:not([contenteditable='false'])"));
}

export function BarcodeInput({ onScan }: { onScan: (value: string) => Promise<void> }) {
  const [value, setValue] = useState("");
  const [scanning, setScanning] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!inputRef.current) return;
    inputRef.current.focus();
    return registerBarcodeInput(inputRef.current);
  }, []);

  useEffect(() => {
    let tabNavigation = false;
    let frame: number | null = null;
    const shouldRestore = () => {
      if (tabNavigation) return false;
      const active = document.activeElement;
      const modal = document.querySelector('[role="dialog"][aria-modal="true"]');
      // Modal 未關時唔准聚焦背景；body／null／已卸載元素在 modal 關閉後一律要還焦。
      if (modal) return false;
      if (!active || active === document.body || !active.isConnected) return true;
      if (active === inputRef.current || isTextEntry(active)) return false;
      return true;
    };
    const schedule = () => {
      if (frame !== null) return;
      frame = window.requestAnimationFrame(() => {
        frame = null;
        if (shouldRestore()) focusBarcode();
      });
    };
    const keydown = (event: KeyboardEvent) => {
      if (event.key === "Tab") tabNavigation = true;
      if (event.key === "Enter" || event.key === " ") tabNavigation = false;
    };
    const pointerdown = () => { tabNavigation = false; schedule(); };
    const keyup = (event: KeyboardEvent) => {
      if (event.key === "Enter" || event.key === " ") tabNavigation = false;
      // Tab keyup 刻意保留 tabNavigation，避免守衛把 Tab 目的地搶走。
      schedule();
    };
    document.addEventListener("keydown", keydown, true);
    document.addEventListener("keyup", keyup, true);
    document.addEventListener("pointerdown", pointerdown, true);
    document.addEventListener("pointerup", schedule, true);
    document.addEventListener("click", schedule, true);
    document.addEventListener("focusin", schedule, true);
    document.addEventListener("focusout", schedule, true);
    return () => {
      if (frame !== null) window.cancelAnimationFrame(frame);
      document.removeEventListener("keydown", keydown, true);
      document.removeEventListener("keyup", keyup, true);
      document.removeEventListener("pointerdown", pointerdown, true);
      document.removeEventListener("pointerup", schedule, true);
      document.removeEventListener("click", schedule, true);
      document.removeEventListener("focusin", schedule, true);
      document.removeEventListener("focusout", schedule, true);
    };
  }, []);

  const scan = async () => {
    const barcode = value.trim();
    if (!barcode || scanning) return;
    setScanning(true);
    try {
      await onScan(barcode);
      setValue("");
    } finally {
      setScanning(false);
      inputRef.current?.focus();
    }
  };

  return <input ref={inputRef} aria-label="條碼掃描" value={value} readOnly={scanning}
    onChange={(event) => setValue(event.target.value)}
    onKeyDown={(event) => { if (event.key === "Enter") { event.preventDefault(); void scan(); } }}
    placeholder="掃描條碼後 Enter（可連續掃碼）" autoComplete="off"
    className="min-h-[48px] w-full rounded-[var(--radius-sm)] border-2 border-[var(--color-brand-primary)] bg-[var(--color-bg-surface)] px-4 font-mono text-base outline-none focus:ring-4 focus:ring-[var(--color-brand-ring)]" />;
}
