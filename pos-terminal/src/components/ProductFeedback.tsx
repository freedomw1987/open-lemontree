import type { PosProduct } from "../types";

export function ProductCard({ product, justAdded, inCartQuantity, onAdd }: {
  product: PosProduct;
  justAdded: boolean;
  inCartQuantity: string;
  onAdd: () => void;
}) {
  return <button type="button" aria-label={`加入 ${product.name}`} onClick={onAdd}
    className={`relative min-h-[132px] rounded-[var(--radius-md)] border bg-[var(--color-bg-surface)] p-4 text-left shadow-[var(--shadow-card)] transition active:scale-[0.985] ${justAdded ? "border-[var(--color-brand-primary)] bg-[var(--color-brand-soft)]" : "border-[var(--color-border-default)]"}`}>
    {justAdded && <span className="animate-float-up pointer-events-none absolute right-3 top-2 rounded-full bg-[var(--color-brand-primary)] px-2 py-1 text-xs font-bold text-[var(--color-bg-surface)]">+1 加入購物車</span>}
    <span className="block font-mono text-xs text-[var(--color-text-secondary)]">{product.sku} · {product.barcode}</span>
    <span className="mt-1 block text-base font-bold">{product.name}</span>
    {inCartQuantity !== "0.0000" && <span className="mt-1 block text-sm text-[var(--color-brand-primary)]">已選 {inCartQuantity}</span>}
    <span className="mt-3 block text-right font-mono text-lg font-bold tabular-nums text-[var(--color-brand-primary)]">{product.currency} {product.price}</span>
  </button>;
}

export function MobileCartLauncher({ itemCount, total, bumpTick, onClick }: {
  itemCount: string;
  total: string;
  bumpTick: number;
  onClick: () => void;
}) {
  return <button type="button" key={bumpTick} aria-label="開啟結帳購物車" onClick={onClick}
    className={`min-h-[44px] w-full rounded-[var(--radius-lg)] border border-[var(--color-bg-terminal)] bg-[var(--color-bg-terminal)] px-4 py-3 text-[var(--color-bg-surface)] shadow-xl ${bumpTick > 0 ? "animate-cart-bump" : ""}`}>
    <span className="flex items-center justify-between gap-3">
      <span>購物車 {itemCount} 件 · <strong className="font-mono tabular-nums">{total}</strong></span>
      <span className="rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] px-3 py-2 font-bold">開啟結帳 ↑</span>
    </span>
  </button>;
}
