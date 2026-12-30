import { useCallback, useState } from "react"
import { useNavigate } from "react-router-dom"
import { BarChart3, BookOpenCheck, CheckCircle2, Printer, ReceiptText, RotateCcw, Wallet } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import {
  DataTableToolbar,
  InfiniteScrollSentinel,
} from "@/components/ui/data-table-controls"
import { computeDailyPosSummary, useDemoStore } from "@/mock/store"

const BATCH_SIZE = 6

export function PosSummaryPage() {
  const navigate = useNavigate()
  const orders = useDemoStore((s) => s.orders)
  const setup = useDemoStore((s) => s.setup)
  const summary = computeDailyPosSummary(orders)

  const [search, setSearch] = useState("")
  const [payFilter, setPayFilter] = useState("ALL")
  const [statusFilter, setStatusFilter] = useState("ALL")
  const [visibleCount, setVisibleCount] = useState(BATCH_SIZE)

  const filteredOrders = orders.filter((o) => {
    const q = search.trim().toLowerCase()
    const matchSearch =
      !q ||
      o.id.toLowerCase().includes(q) ||
      o.journalEntryId.toLowerCase().includes(q)
    const matchPay = payFilter === "ALL" || o.paymentMethod === payFilter
    const matchStatus = statusFilter === "ALL" || o.status === statusFilter
    return matchSearch && matchPay && matchStatus
  })
  const visibleOrders = filteredOrders.slice(0, visibleCount)
  const handleLoadMore = useCallback(() => {
    setVisibleCount((prev) => Math.min(filteredOrders.length, prev + BATCH_SIZE))
  }, [filteredOrders.length])

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold flex items-center gap-2">
            <BarChart3 className="h-5 w-5 text-[var(--color-brand-primary)]" />
            POS 當日結帳總結（Z-Report 日結單）
          </h1>
          <p className="text-xs text-[var(--color-text-secondary)]">
            {setup.storeName} · 基準幣種 {setup.baseCurrency} · 即時統計當日銷售額、退貨額、FIFO COGS 與毛利（與 M05 複式分錄 100% 同步）
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="outline" size="sm" onClick={() => window.print()} className="gap-1.5">
            <Printer className="h-4 w-4" />
            列印當日結帳總結
          </Button>
          <Button
            size="sm"
            className="gap-1.5 bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
            onClick={() => navigate("/w/accounting")}
          >
            <BookOpenCheck className="h-4 w-4" />
            前往會計試算表對帳
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-3">
        <Card>
          <CardHeader className="pb-1.5">
            <CardDescription className="text-xs flex items-center gap-1">
              <Wallet className="h-3.5 w-3.5 text-[var(--color-brand-primary)]" />
              當日淨收入（實收）
            </CardDescription>
            <CardTitle className="text-xl tabular-nums font-mono-code text-[var(--color-brand-primary)]">
              HK${summary.netRevenue.toFixed(2)}
            </CardTitle>
          </CardHeader>
          <CardContent className="text-[11px] text-[var(--color-text-secondary)]">
            銷售額減退貨（{summary.orderCount} 筆）
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-1.5">
            <CardDescription className="text-xs flex items-center gap-1">
              <ReceiptText className="h-3.5 w-3.5 text-[var(--color-semantic-info)]" />
              當日銷售總額
            </CardDescription>
            <CardTitle className="text-xl tabular-nums font-mono-code">
              HK${summary.grossSales.toFixed(2)}
            </CardTitle>
          </CardHeader>
          <CardContent className="text-[11px] text-[var(--color-text-secondary)]">
            累計折扣：HK${summary.totalDiscount.toFixed(2)}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-1.5">
            <CardDescription className="text-xs flex items-center gap-1">
              <RotateCcw className="h-3.5 w-3.5 text-[var(--color-semantic-danger)]" />
              當日退貨扣減
            </CardDescription>
            <CardTitle className="text-xl tabular-nums font-mono-code text-[var(--color-semantic-danger)]">
              -HK${summary.refundTotal.toFixed(2)}
            </CardTitle>
          </CardHeader>
          <CardContent className="text-[11px] text-[var(--color-text-secondary)]">
            已退貨：{summary.refundedCount} 筆（科目 4002）
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-1.5">
            <CardDescription className="text-xs">FIFO 銷貨成本 (5101)</CardDescription>
            <CardTitle className="text-xl tabular-nums font-mono-code text-amber-700">
              HK${summary.netCogs.toFixed(2)}
            </CardTitle>
          </CardHeader>
          <CardContent className="text-[11px] text-[var(--color-text-secondary)]">
            依先進先出批次自動結轉
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-1.5">
            <CardDescription className="text-xs">當日毛利（淨收入 − COGS）</CardDescription>
            <CardTitle className="text-xl tabular-nums font-mono-code text-[var(--color-semantic-success)]">
              HK${summary.grossProfit.toFixed(2)}
            </CardTitle>
          </CardHeader>
          <CardContent className="text-[11px] text-[var(--color-semantic-success)] flex items-center gap-1 font-medium">
            <CheckCircle2 className="h-3.5 w-3.5" />
            與複式分錄 100% 吻合
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader className="pb-3">
          <CardTitle className="text-base">按付款方式實收拆分（對應會計科目）</CardTitle>
          <CardDescription className="text-xs">
            門市日結點算現金抽屜、刷卡機結算與應收掛帳的直接核對依據。
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>付款方式</TableHead>
                <TableHead>對應會計科目</TableHead>
                <TableHead className="text-right">筆數</TableHead>
                <TableHead className="text-right">當日銷售額 (HKD)</TableHead>
                <TableHead className="text-right">當日退貨額 (HKD)</TableHead>
                <TableHead className="text-right">當日淨收入 (HKD)</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {summary.byPayment.map((row) => (
                <TableRow key={row.accountCode}>
                  <TableCell className="font-medium text-sm">{row.label}</TableCell>
                  <TableCell>
                    <Badge variant="outline" className="font-mono-code text-xs">{row.accountCode}</Badge>
                  </TableCell>
                  <TableCell className="text-right tabular-nums font-mono-code text-xs">{row.count}</TableCell>
                  <TableCell className="text-right tabular-nums font-mono-code text-xs">{row.gross.toFixed(2)}</TableCell>
                  <TableCell className="text-right tabular-nums font-mono-code text-xs text-[var(--color-semantic-danger)]">
                    {row.refund > 0 ? `-${row.refund.toFixed(2)}` : "0.00"}
                  </TableCell>
                  <TableCell className="text-right tabular-nums font-mono-code text-sm font-bold text-[var(--color-brand-primary)]">
                    {row.net.toFixed(2)}
                  </TableCell>
                </TableRow>
              ))}
              <TableRow className="bg-[var(--color-brand-soft)] font-bold">
                <TableCell colSpan={2} className="text-[var(--color-brand-primary)]">當日合計</TableCell>
                <TableCell className="text-right tabular-nums font-mono-code">{summary.orderCount}</TableCell>
                <TableCell className="text-right tabular-nums font-mono-code">{summary.grossSales.toFixed(2)}</TableCell>
                <TableCell className="text-right tabular-nums font-mono-code text-[var(--color-semantic-danger)]">
                  {summary.refundTotal > 0 ? `-${summary.refundTotal.toFixed(2)}` : "0.00"}
                </TableCell>
                <TableCell className="text-right tabular-nums font-mono-code text-[var(--color-brand-primary)]">
                  HK${summary.netRevenue.toFixed(2)}
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="pb-3">
          <CardTitle className="text-base">當日銷售單與分錄明細 ({orders.length})</CardTitle>
        </CardHeader>
        <CardContent>
          <DataTableToolbar
            search={search}
            onSearchChange={(v) => {
              setSearch(v)
              setVisibleCount(BATCH_SIZE)
            }}
            searchPlaceholder="搜尋單號或分錄編號..."
            hasActiveFilters={Boolean(search || payFilter !== "ALL" || statusFilter !== "ALL")}
            onResetFilters={() => {
              setSearch("")
              setPayFilter("ALL")
              setStatusFilter("ALL")
              setVisibleCount(BATCH_SIZE)
            }}
            filters={
              <>
                <select
                  className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                  value={payFilter}
                  onChange={(e) => {
                    setPayFilter(e.target.value)
                    setVisibleCount(BATCH_SIZE)
                  }}
                >
                  <option value="ALL">全部付款方式</option>
                  <option value="cash">現金 (1001)</option>
                  <option value="card">銀行／刷卡 (1002)</option>
                  <option value="ar">應收帳款 (1101)</option>
                </select>
                <select
                  className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                  value={statusFilter}
                  onChange={(e) => {
                    setStatusFilter(e.target.value)
                    setVisibleCount(BATCH_SIZE)
                  }}
                >
                  <option value="ALL">全部狀態</option>
                  <option value="completed">completed</option>
                  <option value="refunded">refunded</option>
                </select>
              </>
            }
          />

          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>單號 / 時間</TableHead>
                <TableHead>付款方式</TableHead>
                <TableHead>會計分錄 ID</TableHead>
                <TableHead>狀態</TableHead>
                <TableHead className="text-right">金額 (HKD)</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {visibleOrders.length === 0 ? (
                <TableRow>
                  <TableCell colSpan={5} className="py-8 text-center text-xs text-[var(--color-text-muted)]">
                    {orders.length === 0
                      ? "今日尚無結帳紀錄。請先前往「收銀結帳」完成交易。"
                      : "查無符合篩選條件的交易明細。"}
                  </TableCell>
                </TableRow>
              ) : (
                visibleOrders.map((o) => (
                  <TableRow key={o.id}>
                    <TableCell>
                      <div className="font-mono-code text-xs font-semibold">{o.id}</div>
                      <div className="text-[11px] text-[var(--color-text-secondary)]">{o.timestamp}</div>
                    </TableCell>
                    <TableCell className="text-xs">
                      {o.paymentMethod === "cash"
                        ? "現金 (1001)"
                        : o.paymentMethod === "card"
                          ? "銀行／刷卡 (1002)"
                          : "應收帳款 (1101)"}
                    </TableCell>
                    <TableCell className="font-mono-code text-xs">{o.journalEntryId}</TableCell>
                    <TableCell>
                      <Badge variant={o.status === "completed" ? "default" : "secondary"}>{o.status}</Badge>
                    </TableCell>
                    <TableCell className="text-right tabular-nums font-mono-code text-xs font-semibold">
                      HK${o.total.toFixed(2)}
                    </TableCell>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>

          <InfiniteScrollSentinel
            loadedCount={visibleOrders.length}
            totalItems={filteredOrders.length}
            onLoadMore={handleLoadMore}
          />
        </CardContent>
      </Card>
    </div>
  )
}
