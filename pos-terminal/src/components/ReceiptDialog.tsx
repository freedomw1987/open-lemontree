import type { SalesOrder } from "../types";
import { BodyPortal } from "./BodyPortal";

export function ReceiptDialog({ order, productNames, onClose }: {
  order: SalesOrder;
  productNames: Record<string, string>;
  onClose: () => void;
}) {
  return <BodyPortal><div role="dialog" aria-modal="true" aria-label="結帳成功收據" className="surface-overlay fixed inset-0 z-50 overflow-y-auto p-4">
    <div className="mx-auto my-8 max-w-2xl rounded-[var(--radius-lg)] bg-[var(--color-bg-surface)] p-6 shadow-[var(--shadow-popover)]">
      <div className="no-print mb-4 flex items-center justify-between gap-3">
        <h2 className="text-xl font-bold text-[var(--color-semantic-success)]">結帳成功 — 收據</h2>
        <button type="button" onClick={onClose} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-4">關閉</button>
      </div>
      <article data-print-area className="font-mono text-sm">
        <header className="border-b border-dashed border-[var(--color-border-default)] pb-3">
          <h1 className="text-lg font-bold">Open LemonTree POS 收據</h1>
          <p>單號：<strong>{order.order_no}</strong></p>
          <p>訂單 ID：{order.id}</p>
          <p>時間：{order.occurred_at}</p>
          <p>幣種：{order.currency}</p>
        </header>
        <div className="space-y-3 border-b border-dashed border-[var(--color-border-default)] py-3">
          {order.lines.map((line) => <section key={line.id}>
            <div className="flex justify-between gap-3">
              <span>{productNames[line.product_id] ?? line.product_id} × {line.quantity}</span>
              <span className="tabular-nums">{line.line_total}</span>
            </div>
            <p>單價 {line.unit_price} · 行折扣 {line.discount_amount} · 整單折扣分攤 {line.order_discount_amount}</p>
            <p>稅 {line.tax_amount} · 運費分攤 {line.shipping_amount} · FIFO COGS <span className="tabular-nums">{line.cogs_total}</span></p>
            {line.fifo_allocations.map((fifo) => <p key={fifo.layer_id ?? `${line.id}-${fifo.received_at}`} className="pl-3 text-xs">
              FIFO 層 {fifo.layer_id ?? "未提供"} · 數量 {fifo.quantity} × 成本 {fifo.unit_cost} = {fifo.cost}
            </p>)}
          </section>)}
        </div>
        <dl className="space-y-1 py-3">
          <div className="flex justify-between"><dt>小計</dt><dd>{order.subtotal}</dd></div>
          <div className="flex justify-between"><dt>折扣總額</dt><dd>{order.discount_total}</dd></div>
          <div className="flex justify-between"><dt>稅項</dt><dd>{order.tax_total}</dd></div>
          <div className="flex justify-between"><dt>運費</dt><dd>{order.shipping_total}</dd></div>
          <div className="flex justify-between text-lg font-bold"><dt>應付／實收</dt><dd>{order.total}</dd></div>
          <div className="flex justify-between"><dt>已付款</dt><dd>{order.paid_total}</dd></div>
          <div className="flex justify-between"><dt>已退貨</dt><dd>{order.refunded_total}</dd></div>
        </dl>
        <footer className="border-t border-dashed border-[var(--color-border-default)] pt-3 text-xs">
          <p>付款：{order.payment.method} · {order.payment.amount}</p>
          <p>Journal Entry：{order.journal_entry_id ?? "未提供"}</p>
          <p>Idempotency-Key：{order.idempotency_key}</p>
        </footer>
      </article>
      <div className="no-print mt-5 flex justify-end">
        <button type="button" onClick={() => window.print()} className="min-h-[48px] rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] px-5 font-bold text-[var(--color-bg-surface)]">列印收據</button>
      </div>
    </div>
  </div></BodyPortal>;
}
