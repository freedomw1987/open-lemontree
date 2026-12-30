import type { DayClose } from "../types";

const METHODS: Record<string, string> = { "1001": "現金", "1002": "銀行／刷卡", "1101": "應收帳款" };

export function SummaryReport({ summary, date, onPrint = () => window.print() }: {
  summary: DayClose;
  date?: string;
  onPrint?: () => void;
}) {
  const cards = [
    ["當日銷售總額", summary.gross_sales],
    ["折扣總額", summary.discount_total],
    ["退貨總額", summary.refund_total],
    ["淨收入", summary.net_income],
    ["FIFO COGS（5101）", summary.cogs_total],
    ["毛利（淨收入 − COGS）", summary.gross_profit],
  ] as const;
  return <article data-print-area className="space-y-4">
    <header className="flex flex-wrap items-center justify-between gap-3">
      <div><h1 className="text-2xl font-bold">當日結帳總結（日結單）</h1><p className="text-sm text-[var(--color-text-secondary)]">{date ?? summary.date ?? "自訂時間窗"} · 門店 {summary.store_id}</p></div>
      <button type="button" onClick={onPrint} className="no-print min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-4 font-semibold">列印日結單</button>
    </header>
    <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
      {cards.map(([label, value]) => <section key={label} className="rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-4 shadow-[var(--shadow-card)]">
        <h2 className="text-sm text-[var(--color-text-secondary)]">{label}</h2>
        <p className="mt-1 font-mono text-2xl font-bold tabular-nums">{value}</p>
      </section>)}
    </div>
    <section className="rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-4">
      <h2 className="text-lg font-bold">成交／退貨筆數</h2>
      <div className="mt-2 flex gap-8"><p>成交：<strong className="font-mono">{summary.sale_count}</strong></p><p>退貨：<strong className="font-mono">{summary.return_count}</strong></p></div>
    </section>
    <section className="overflow-x-auto rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-4">
      <h2 className="mb-3 text-lg font-bold">按付款方式實收拆分</h2>
      <table className="w-full min-w-[680px] border-collapse text-sm">
        <thead><tr className="bg-[var(--color-bg-subtle)] text-left"><th className="p-3">付款方式</th><th className="p-3">科目</th><th className="p-3 text-right">實收（未扣退）</th><th className="p-3 text-right">退款</th><th className="p-3 text-right">淨實收</th></tr></thead>
        <tbody>{summary.payments.map((payment) => <tr key={payment.account_code} className="border-t border-[var(--color-border-default)]">
          <td data-label="付款方式" className="p-3">{METHODS[payment.account_code] ?? payment.method}</td><td data-label="科目" className="p-3 font-mono">{payment.account_code}</td>
          <td data-label="實收（未扣退）" className="p-3 text-right font-mono tabular-nums">{payment.gross_received}</td><td data-label="退款" className="p-3 text-right font-mono tabular-nums">{payment.refunded}</td><td data-label="淨實收" className="p-3 text-right font-mono font-bold tabular-nums">{payment.net_received}</td>
        </tr>)}</tbody>
      </table>
    </section>
  </article>;
}
