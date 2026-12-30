import { useCallback, useState } from "react";
import { posApi } from "../api";
import { BodyPortal } from "../components/BodyPortal";
import { ErrorMessage } from "../components/ErrorMessage";
import { InfiniteSentinel } from "../components/InfiniteSentinel";
import { notifyPosChanged } from "../events";
import { useInfinitePage } from "../hooks/useInfinitePage";
import { IdempotencyIntent, runWithIdempotency } from "../idempotency";
import { decimal, fixed } from "../money";
import type { RefundRequest, SalesOrder, TerminalConfig } from "../types";
import { validateRefundQuantities } from "../validation";

export function ReturnsPage({ config }: { config: TerminalConfig }) {
  const [status, setStatus] = useState("");
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [quantities, setQuantities] = useState<Record<string, string>>({});
  const [confirmation, setConfirmation] = useState<{ order: SalesOrder; lines: RefundRequest["lines"] } | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Error | null>(null);
  const [notice, setNotice] = useState("");
  const [intent] = useState(() => new IdempotencyIntent());

  const fetchOrders = useCallback((page: number) => {
    if (!config.storeId) return Promise.reject(new Error("請先綁定門店，再讀取歷史訂單"));
    return posApi.orders(config.storeId, status, page, 20);
  }, [config.storeId, status]);
  const list = useInfinitePage(fetchOrders);
  const normalizedSearch = search.trim().toLowerCase();
  const visible = list.items.filter((order) => !normalizedSearch || [order.order_no, order.id, order.journal_entry_id ?? ""]
    .some((value) => value.toLowerCase().includes(normalizedSearch)));

  const openRefund = (order: SalesOrder) => {
    setSelectedId((current) => current === order.id ? null : order.id);
    setQuantities({});
    setError(null);
  };

  const prepareRefund = (order: SalesOrder) => {
    setError(null);
    try {
      const requested = order.lines.map((line) => ({ originalLineId: line.id, quantity: quantities[line.id]?.trim() ?? "" }))
        .filter((line) => line.quantity !== "");
      const lines = validateRefundQuantities(order.lines, requested);
      setConfirmation({ order, lines });
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error(String(cause)));
    }
  };

  const executeRefund = async () => {
    if (!confirmation) return;
    const { order, lines } = confirmation;
    setError(null);
    const fingerprint = JSON.stringify({ orderId: order.id, lines });
    setPending(true);
    try {
      const returned = await runWithIdempotency(intent, fingerprint, (key) => posApi.refund(order.id, { lines }, key));
      setNotice(`退貨成功：${returned.return_no} · ${returned.refund_amount}`);
      setConfirmation(null);
      setSelectedId(null);
      setQuantities({});
      notifyPosChanged();
      list.reload();
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error(String(cause)));
    } finally {
      setPending(false);
    }
  };

  return <div className="space-y-4">
    <header><h1 className="text-2xl font-bold">歷史銷售單與退貨</h1><p className="text-sm text-[var(--color-text-secondary)]">可全額或部分退貨；前端先擋累計超退，API 仍會再次驗證。</p></header>
    <div className="no-print flex flex-wrap gap-2">
      <input aria-label="搜尋訂單" value={search} onChange={(event) => setSearch(event.target.value)} placeholder="單號／訂單 ID／分錄 ID"
        className="min-h-[44px] min-w-56 flex-1 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3" />
      <select aria-label="訂單狀態" value={status} onChange={(event) => setStatus(event.target.value)} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3">
        <option value="">全部狀態</option><option value="completed">已完成</option><option value="partially_refunded">部分退貨</option><option value="refunded">已全退</option><option value="pending">待結帳</option><option value="cancelled">已取消</option>
      </select>
      <button type="button" onClick={() => { setSearch(""); setStatus(""); }} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-4">清除篩選</button>
    </div>
    {notice && <p role="status" className="rounded-[var(--radius-sm)] bg-[var(--color-brand-soft)] p-3 text-sm text-[var(--color-brand-primary)]">{notice}</p>}
    {error && !confirmation && <ErrorMessage error={error} />}
    {list.error && <ErrorMessage error={list.error} onRetry={list.reload} />}
    <div className="space-y-3">
      {visible.map((order) => <article key={order.id} className="rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-4 shadow-[var(--shadow-card)]">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div><h2 className="font-mono text-lg font-bold">{order.order_no}</h2><p className="text-xs text-[var(--color-text-secondary)]">{order.occurred_at} · {order.status}</p></div>
          <div className="text-right"><p className="font-mono text-xl font-bold tabular-nums">{order.total} {order.currency}</p><p className="text-sm">已退 {order.refunded_total}</p></div>
        </div>
        <p className="mt-2 font-mono text-xs text-[var(--color-text-secondary)]">Journal：{order.journal_entry_id ?? "未過帳"} · 付款：{order.payment.method}</p>
        <div className="mt-3 space-y-1 text-sm">
          {order.lines.map((line) => <p key={line.id}>商品 {line.product_id} · 數量 {line.quantity} · 已退 {line.refunded_quantity}</p>)}
        </div>
        {!["refunded", "pending", "cancelled"].includes(order.status) && <button type="button" onClick={() => openRefund(order)}
          className="mt-3 min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-semantic-warning)] bg-[var(--color-bg-surface)] px-4 font-bold text-[var(--color-semantic-warning)]">
          {selectedId === order.id ? "收合退貨明細" : "全額／部分退貨"}
        </button>}
        {selectedId === order.id && <div className="mt-4 rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2"><h3 className="font-bold">輸入本次退貨數量</h3>
            <button type="button" onClick={() => setQuantities(Object.fromEntries(order.lines
              .filter((line) => decimal(line.quantity).greaterThan(line.refunded_quantity))
              .map((line) => [line.id, fixed(decimal(line.quantity).minus(line.refunded_quantity))])))}
              className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3">填入全部可退數量</button></div>
          {order.lines.map((line) => {
            const remaining = fixed(decimal(line.quantity).minus(line.refunded_quantity));
            return <label key={line.id} className="mb-3 block text-sm">商品 {line.product_id}<span className="block text-xs">最多可退 {remaining}（原 {line.quantity} − 已退 {line.refunded_quantity}）</span>
              <input aria-label={`商品 ${line.product_id} 退貨數量`} inputMode="decimal" value={quantities[line.id] ?? ""} placeholder="0"
                onChange={(event) => setQuantities((current) => ({ ...current, [line.id]: event.target.value }))}
                className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3 text-right font-mono" />
            </label>;
          })}
          <button type="button" disabled={pending} onClick={() => prepareRefund(order)} className="min-h-[48px] w-full rounded-[var(--radius-sm)] bg-[var(--color-semantic-danger)] font-bold text-[var(--color-bg-surface)] disabled:opacity-50">發起退貨確認</button>
        </div>}
      </article>)}
    </div>
    <InfiniteSentinel loaded={list.loaded} itemCount={visible.length} hasNext={list.nextPage !== null} loading={list.loading}
      onLoadMore={() => void list.loadMore()} emptyText="暫無歷史訂單，請先到收銀結帳完成銷售" />
    {confirmation && <BodyPortal><div role="dialog" aria-modal="true" aria-label="確認退貨" className="surface-overlay fixed inset-0 z-50 overflow-y-auto p-4">
      <div className="mx-auto mt-16 max-w-lg rounded-[var(--radius-lg)] bg-[var(--color-bg-surface)] p-6 shadow-[var(--shadow-popover)]">
        <h2 className="text-xl font-bold text-[var(--color-semantic-danger)]">確認退貨</h2>
        <p className="mt-2 text-sm">此操作會回沖庫存及複式分錄，不可直接復原。原單 <strong>{confirmation.order.order_no}</strong>，原單總額 {confirmation.order.total}；實際退款由 API 按原單比例計算。</p>
        <ul className="mt-3 space-y-1 text-sm">{confirmation.lines.map((line) => {
          const original = confirmation.order.lines.find((item) => item.id === line.original_line_id);
          return <li key={line.original_line_id}>商品 {original?.product_id ?? line.original_line_id} · 本次退貨 <strong>{line.quantity}</strong></li>;
        })}</ul>
        {error && <div className="mt-3"><ErrorMessage error={error} /></div>}
        <div className="mt-5 flex justify-end gap-2">
          <button type="button" disabled={pending} onClick={() => setConfirmation(null)} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-4">取消退貨</button>
          <button type="button" disabled={pending} onClick={() => void executeRefund()} className="min-h-[44px] rounded-[var(--radius-sm)] bg-[var(--color-semantic-danger)] px-4 font-bold text-[var(--color-bg-surface)] disabled:opacity-50">{pending ? "退貨處理中…" : "確認退貨"}</button>
        </div>
      </div>
    </div></BodyPortal>}
  </div>;
}
