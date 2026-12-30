/**
 * 共用 UI 元件（精簡版；完整 Design System 見 docs/DESIGN.md）。
 */

import type { ReactNode } from "react";

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <section
      className={`rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-6 shadow-[var(--shadow-card)] ${className}`}
    >
      {children}
    </section>
  );
}

export function Field({
  label,
  hint,
  error,
  children,
}: {
  label: string;
  hint?: string;
  error?: string;
  children: ReactNode;
}) {
  return (
    <label className="block space-y-1.5">
      <span className="text-xs font-medium text-[var(--color-text-secondary)]">{label}</span>
      {children}
      {hint && !error && <span className="block text-xs text-[var(--color-text-muted)]">{hint}</span>}
      {error && (
        <span className="block text-xs font-medium text-[var(--color-semantic-danger)]">{error}</span>
      )}
    </label>
  );
}

export const inputClass =
  "w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 py-2 text-sm outline-none focus:border-[var(--color-brand-primary)] focus:ring-2 focus:ring-[var(--color-brand-soft)]";

export function Button({
  children,
  type = "button",
  disabled,
  onClick,
  variant = "primary",
  className = "",
}: {
  children: ReactNode;
  type?: "button" | "submit";
  disabled?: boolean;
  onClick?: () => void;
  variant?: "primary" | "secondary" | "danger";
  className?: string;
}) {
  const variants = {
    primary: "bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]",
    secondary: "border border-[var(--color-border-default)] bg-white text-[var(--color-text-primary)] hover:bg-[var(--color-bg-subtle)]",
    danger: "bg-[var(--color-semantic-danger)] text-white hover:opacity-90",
  };
  return (
    <button
      type={type}
      disabled={disabled}
      onClick={onClick}
      className={`rounded-[var(--radius-sm)] px-4 py-2 text-sm font-semibold transition disabled:cursor-not-allowed disabled:opacity-50 ${variants[variant]} ${className}`}
    >
      {children}
    </button>
  );
}

export function ConfirmDialog({
  title,
  description,
  confirmLabel,
  busy = false,
  onCancel,
  onConfirm,
}: {
  title: string;
  description: string;
  confirmLabel: string;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/40 p-4" role="dialog" aria-modal="true" aria-label={title}>
      <Card className="w-full max-w-lg space-y-5">
        <div className="space-y-2">
          <h2 className="text-lg font-bold">{title}</h2>
          <p className="whitespace-pre-line text-sm text-[var(--color-text-secondary)]">{description}</p>
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="secondary" disabled={busy} onClick={onCancel}>取消</Button>
          <Button variant="danger" disabled={busy} onClick={onConfirm}>{busy ? "處理中…" : confirmLabel}</Button>
        </div>
      </Card>
    </div>
  );
}

export function Badge({
  children,
  tone = "brand",
}: {
  children: ReactNode;
  tone?: "brand" | "success" | "danger" | "warning" | "info";
}) {
  const tones: Record<string, string> = {
    brand: "bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)]",
    success: "bg-[var(--color-brand-soft)] text-[var(--color-semantic-success)]",
    danger: "bg-red-50 text-[var(--color-semantic-danger)]",
    warning: "bg-amber-50 text-[var(--color-semantic-warning)]",
    info: "bg-blue-50 text-[var(--color-semantic-info)]",
  };
  return (
    <span className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-medium ${tones[tone]}`}>
      {children}
    </span>
  );
}

export function StatusRow({ label, value, tone }: { label: string; value: string; tone?: string }) {
  return (
    <div className="flex items-center justify-between border-b border-[var(--color-border-default)] py-2 last:border-b-0">
      <span className="text-sm text-[var(--color-text-secondary)]">{label}</span>
      <span className={`tabular text-sm font-semibold ${tone ?? ""}`}>{value}</span>
    </div>
  );
}
