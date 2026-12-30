import { useCallback, useState } from "react"
import { RotateCcw } from "lucide-react"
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
import { useDemoStore } from "@/mock/store"

const BATCH_SIZE = 6

export function PosReturnsPage() {
  const orders = useDemoStore((s) => s.orders)
  const posReturn = useDemoStore((s) => s.posReturn)
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)

  const [search, setSearch] = useState("")
  const [statusFilter, setStatusFilter] = useState("ALL")
  const [payFilter, setPayFilter] = useState("ALL")
  const [visibleCount, setVisibleCount] = useState(BATCH_SIZE)

  const filtered = orders.filter((o) => {
    const q = search.trim().toLowerCase()
    const matchSearch =
      !q ||
      o.id.toLowerCase().includes(q) ||
      o.journalEntryId.toLowerCase().includes(q) ||
      o.items.some((i) => i.name.toLowerCase().includes(q) || i.sku.toLowerCase().includes(q))
    const matchStatus = statusFilter === "ALL" || o.status === statusFilter
    const matchPay = payFilter === "ALL" || o.paymentMethod === payFilter
    return matchSearch && matchStatus && matchPay
  })

  const visibleRows = filtered.slice(0, visibleCount)
  const handleLoadMore = useCallback(() => {
    setVisibleCount((prev) => Math.min(filtered.length, prev + BATCH_SIZE))
  }, [filtered.length])

  return (
    <Card>
      <CardHeader className="pb-3">
        <CardTitle className="text-lg">POS 銷售紀錄與原子退貨回沖</CardTitle>
        <CardDescription>
          M06-pos · 採 Infinite-Scrolling 無限捲動載入，免按翻頁鍵；退貨需 `pos:return` 權限，確認後同步回沖 FIFO 庫存與 COGS 分錄。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {msg && (
          <div
            className={`rounded-[var(--radius-sm)] border p-3 text-xs font-medium ${
              msg.ok
                ? "bg-[var(--color-brand-soft)] border-emerald-200 text-[var(--color-brand-primary)]"
                : "bg-red-50 border-red-200 text-[var(--color-semantic-danger)]"
            }`}
          >
            {msg.text}
          </div>
        )}

        <DataTableToolbar
          search={search}
          onSearchChange={(v) => {
            setSearch(v)
            setVisibleCount(BATCH_SIZE)
          }}
          searchPlaceholder="搜尋訂單編號、分錄編號或商品..."
          hasActiveFilters={Boolean(search || statusFilter !== "ALL" || payFilter !== "ALL")}
          onResetFilters={() => {
            setSearch("")
            setStatusFilter("ALL")
            setPayFilter("ALL")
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
                <option value="completed">已完成 (completed)</option>
                <option value="refunded">已退貨 (refunded)</option>
              </select>
            </>
          }
        />

        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>單號 / 時間</TableHead>
              <TableHead>商品明細</TableHead>
              <TableHead>付款方式</TableHead>
              <TableHead>關聯雙帳本</TableHead>
              <TableHead className="text-right">總額</TableHead>
              <TableHead>狀態</TableHead>
              <TableHead className="text-right">操作</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {visibleRows.length === 0 ? (
              <TableRow>
                <TableCell colSpan={7} className="py-10 text-center text-xs text-[var(--color-text-muted)]">
                  {orders.length === 0
                    ? "尚無 POS 結帳訂單。請先至「收銀結帳」完成一筆銷售單。"
                    : "查無符合篩選條件的訂單。"}
                </TableCell>
              </TableRow>
            ) : (
              visibleRows.map((o) => (
                <TableRow key={o.id}>
                  <TableCell>
                    <div className="font-mono-code font-bold text-xs">{o.id}</div>
                    <div className="text-[11px] text-[var(--color-text-secondary)]">{o.timestamp}</div>
                  </TableCell>
                  <TableCell className="text-xs">
                    {o.items.map((i) => `${i.name} ×${i.qty}`).join("、")}
                  </TableCell>
                  <TableCell className="text-xs">
                    {o.paymentMethod === "cash"
                      ? "現金 (1001)"
                      : o.paymentMethod === "card"
                        ? "銀行／刷卡 (1002)"
                        : "應收帳款 (1101)"}
                  </TableCell>
                  <TableCell className="font-mono-code text-[11px] text-[var(--color-text-secondary)]">
                    <div>SL: {o.stockLedgerIds.join(", ")}</div>
                    <div>JE: {o.journalEntryId}</div>
                  </TableCell>
                  <TableCell className="text-right tabular-nums font-mono-code font-semibold">
                    HK${o.total.toFixed(2)}
                  </TableCell>
                  <TableCell>
                    <Badge variant={o.status === "completed" ? "default" : "secondary"}>
                      {o.status}
                    </Badge>
                  </TableCell>
                  <TableCell className="text-right">
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={o.status === "refunded"}
                      className="gap-1 text-xs"
                      onClick={() => {
                        const res = posReturn(o.id)
                        setMsg({ ok: res.ok, text: res.message })
                      }}
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      退貨回沖
                    </Button>
                  </TableCell>
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>

        <InfiniteScrollSentinel
          loadedCount={visibleRows.length}
          totalItems={filtered.length}
          onLoadMore={handleLoadMore}
        />
      </CardContent>
    </Card>
  )
}
