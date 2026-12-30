import { useCallback, useEffect, useMemo, useState } from "react";
import { posApi } from "../api";
import { ErrorMessage } from "../components/ErrorMessage";
import { InfiniteSentinel } from "../components/InfiniteSentinel";
import { SummaryReport } from "../components/SummaryReport";
import { useInfinitePage } from "../hooks/useInfinitePage";
import { localDayUtcRange } from "../localDayRange";
import type { DayClose, TerminalConfig } from "../types";

function today(): string {
  const date = new Date();
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

export function SummaryPage({ config }: { config: TerminalConfig }) {
  const [date, setDate] = useState(today);
  const [search, setSearch] = useState("");
  const [summary, setSummary] = useState<DayClose | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<Error | null>(null);
  const range = useMemo(() => date ? localDayUtcRange(date) : null, [date]);

  const loadSummary = useCallback(async () => {
    if (!range) {
      setError(new Error("請選擇日結日期"));
      return;
    }
    if (!config.storeId) {
      setError(new Error("請先綁定門店，再讀取日結單"));
      return;
    }
    setLoading(true);
    setError(null);
    try {
      setSummary(await posApi.dayClose(range, config.storeId));
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error(String(cause)));
    } finally {
      setLoading(false);
    }
  }, [config.storeId, range]);
  // 日期／門店改變時同步外部日結 API；setState 發生喺非同步回應或 loading 狀態。
  // oxlint-disable-next-line react/set-state-in-effect
  useEffect(() => { void loadSummary(); }, [loadSummary]);

  const fetchOrders = useCallback((page: number) => {
    if (!range) return Promise.reject(new Error("請選擇日結日期"));
    if (!config.storeId) return Promise.reject(new Error("請先綁定門店，再讀取日結明細"));
    return posApi.dayCloseEntries(range, config.storeId, page, 20);
  }, [config.storeId, range]);
  const details = useInfinitePage(fetchOrders);
  const normalizedSearch = search.trim().toLowerCase();
  const visible = details.items.filter((entry) => !normalizedSearch
    || [entry.order_no, entry.return_no ?? "", entry.id, entry.journal_entry_id ?? ""].some((value) => value.toLowerCase().includes(normalizedSearch)));

  return <div className="space-y-5">
    {loading && <p role="status">日結資料載入中…</p>}
    {error && <ErrorMessage error={error} onRetry={() => void loadSummary()} />}
    {summary && <SummaryReport summary={summary} date={date} />}
    <section className="no-print rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-4">
      <header className="mb-3"><h2 className="text-lg font-bold">日結明細（無限捲動）</h2><p className="text-xs text-[var(--color-text-secondary)]">總數由 `/pos/day-close` 即時聚合；明細由 `/pos/day-close/entries` 以同一對 `occurred_from` 及 `occurred_to` 做伺服器端篩選，只列已入帳銷售及本窗實際退款；所選瀏覽器本地日由 00:00:00.000 至 23:59:59.999（含界線），請求前已換算成 UTC instants。換日期只會按新範圍由 page 1 重載，不會先擈取全部歷史單再於瀏覽器過濾。</p></header>
      <div className="no-print mb-3 flex flex-wrap gap-2">
        <label className="text-sm">日結日期<input aria-label="日結日期" type="date" value={date} onChange={(event) => setDate(event.target.value)} className="ml-2 min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3" /></label>
        <input aria-label="搜尋日結明細" value={search} onChange={(event) => setSearch(event.target.value)} placeholder="單號／分錄 ID" className="min-h-[44px] min-w-52 flex-1 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3" />
        <button type="button" onClick={() => { setSearch(""); void loadSummary(); }} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-4">清除搜尋並刷新</button>
      </div>
      {details.error && <ErrorMessage error={details.error} onRetry={details.reload} />}
      <div className="overflow-x-auto">
        <table className="w-full min-w-[680px] border-collapse text-sm">
          <thead><tr className="bg-[var(--color-bg-subtle)] text-left"><th className="p-3">類型／單號／時間</th><th className="p-3">付款</th><th className="p-3">分錄</th><th className="p-3">狀態</th><th className="p-3 text-right">淨收入／退款</th></tr></thead>
          <tbody>{visible.map((entry) => <tr key={entry.id} className="border-t border-[var(--color-border-default)]">
            <td className="p-3"><strong>{entry.kind === "sale" ? "銷售" : "退貨"}</strong><strong className="ml-2 font-mono">{entry.return_no ?? entry.order_no}</strong><span className="block text-xs">{entry.kind === "return" ? `原單 ${entry.order_no} · ` : ""}{entry.occurred_at}</span></td>
            <td className="p-3">{entry.payment_method}</td><td className="p-3 font-mono text-xs">{entry.journal_entry_id ?? "—"}</td><td className="p-3">{entry.status}</td>
            <td className="p-3 text-right font-mono tabular-nums">{entry.net_income}<span className="block text-xs">{entry.kind === "sale" ? `銷售 ${entry.gross_sales} · 折扣 ${entry.discount_total}` : `退款 ${entry.refund_total}`}</span></td>
          </tr>)}</tbody>
        </table>
      </div>
      <InfiniteSentinel loaded={details.loaded} itemCount={visible.length} hasNext={details.nextPage !== null} loading={details.loading}
        onLoadMore={() => void details.loadMore()} emptyText="此日期暫無交易明細" />
    </section>
  </div>;
}
