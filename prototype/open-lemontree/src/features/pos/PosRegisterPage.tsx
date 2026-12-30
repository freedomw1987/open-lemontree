import { useCallback, useState } from "react"
import { useNavigate } from "react-router-dom"
import {
  Barcode,
  CheckCircle2,
  ChevronUp,
  CreditCard,
  Minus,
  Plus,
  Printer,
  ShoppingCart,
  Sparkles,
  Trash2,
} from "lucide-react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet"
import { InfiniteScrollSentinel } from "@/components/ui/data-table-controls"
import { computeStockBalance, useDemoStore } from "@/mock/store"
import type { PosOrder, PosOrderItem } from "@/mock/db"

const INITIAL_BATCH = 4
const BATCH_STEP = 4

export function PosRegisterPage() {
  const navigate = useNavigate()
  const products = useDemoStore((s) => s.products)
  const clients = useDemoStore((s) => s.clients)
  const schemas = useDemoStore((s) => s.customFieldSchemas)
  const stockLedger = useDemoStore((s) => s.stockLedger)
  const posCheckout = useDemoStore((s) => s.posCheckout)

  const posProductSchemas = schemas.filter((sc) => sc.active && sc.entity === "product" && sc.showInPos)
  const posClientSchemas = schemas.filter((sc) => sc.active && sc.entity === "client" && sc.showInPos)

  const warehouseId = "WH-CENTRAL"
  const [search, setSearch] = useState("")
  const [stockFilter, setStockFilter] = useState("ALL")
  const [categoryFilter, setCategoryFilter] = useState("ALL")
  const [visibleCount, setVisibleCount] = useState(INITIAL_BATCH)

  const activeClients = clients.filter((c) => c.active)
  const [clientId, setClientId] = useState(activeClients[0]?.id ?? "CLI-001")
  const [cart, setCart] = useState<PosOrderItem[]>([])
  const [discount, setDiscount] = useState("0")
  const [paymentMethod, setPaymentMethod] = useState<"cash" | "card" | "ar">("card")
  const [idempotencyKey, setIdempotencyKey] = useState(() => `pos-${Date.now()}`)
  const [errorMsg, setErrorMsg] = useState<string | null>(null)
  const [receiptOrder, setReceiptOrder] = useState<PosOrder | null>(null)

  // Mobile cart sheet + Add-to-cart visual feedback animations
  const [mobileCartOpen, setMobileCartOpen] = useState(false)
  const [justAddedId, setJustAddedId] = useState<string | null>(null)
  const [cartBumpTick, setCartBumpTick] = useState(0)
  const [toastText, setToastText] = useState<string | null>(null)

  const filteredProducts = products.filter((p) => {
    if (!p.active) return false
    const q = search.trim().toLowerCase()
    const matchSearch =
      !q ||
      p.name.toLowerCase().includes(q) ||
      p.sku.toLowerCase().includes(q) ||
      p.barcode.includes(q)
    const bal = computeStockBalance(stockLedger, warehouseId, p.id)
    const matchStock = stockFilter === "ALL" || (stockFilter === "IN_STOCK" && bal > 0)
    const matchCat =
      categoryFilter === "ALL" ||
      (categoryFilter === "JWL" && p.sku.startsWith("JWL")) ||
      (categoryFilter === "OTHER" && !p.sku.startsWith("JWL"))
    return matchSearch && matchStock && matchCat
  })

  const visibleProducts = filteredProducts.slice(0, visibleCount)

  const handleLoadMore = useCallback(() => {
    setVisibleCount((prev) => Math.min(filteredProducts.length, prev + BATCH_STEP))
  }, [filteredProducts.length])

  const addToCart = (productId: string) => {
    const prod = products.find((p) => p.id === productId)
    if (!prod) return
    setErrorMsg(null)
    setCart((prev) => {
      const existing = prev.find((i) => i.productId === productId)
      if (existing) {
        return prev.map((i) => (i.productId === productId ? { ...i, qty: i.qty + 1 } : i))
      }
      return [...prev, { productId: prod.id, sku: prod.sku, name: prod.name, qty: 1, unitPrice: prod.price }]
    })

    // Trigger pop + cart bump animation & brief toast
    setJustAddedId(productId)
    setCartBumpTick((t) => t + 1)
    setToastText(`已加入「${prod.name}」至購物車`)
    window.setTimeout(() => {
      setJustAddedId((curr) => (curr === productId ? null : curr))
    }, 650)
    window.setTimeout(() => {
      setToastText((curr) => (curr === `已加入「${prod.name}」至購物車` ? null : curr))
    }, 1800)
  }

  const updateQty = (productId: string, delta: number) => {
    setCart((prev) =>
      prev
        .map((i) => (i.productId === productId ? { ...i, qty: i.qty + delta } : i))
        .filter((i) => i.qty > 0),
    )
  }

  const totalItemCount = cart.reduce((sum, i) => sum + i.qty, 0)
  const subtotal = Number(cart.reduce((s, i) => s + i.unitPrice * i.qty, 0).toFixed(2))
  const discountNum = Math.max(0, Math.min(subtotal, Number(discount || 0)))
  const total = Number((subtotal - discountNum).toFixed(2))

  const handleCheckout = () => {
    const res = posCheckout({
      clientId,
      warehouseId,
      items: cart,
      discount: discountNum,
      paymentMethod,
      idempotencyKey,
    })
    if (!res.ok) {
      setErrorMsg(res.message)
      return
    }
    setErrorMsg(null)
    setMobileCartOpen(false)
    if (res.order) setReceiptOrder(res.order)
    setCart([])
    setDiscount("0")
    setIdempotencyKey(`pos-${Date.now()}`)
  }

  const selectedClient = activeClients.find((c) => c.id === clientId)
  const shownClientAlerts = selectedClient
    ? posClientSchemas
        .map((sc) => ({ sc, val: selectedClient.customFields[sc.key] }))
        .filter((item) => item.val && item.val !== "false")
    : []

  const renderCartBody = () => (
    <div className="flex flex-col flex-1 justify-between space-y-3">
      <div className="space-y-3">
        <div className="space-y-2">
          <label className="text-xs font-semibold text-[var(--color-text-secondary)]">選擇結帳客戶</label>
          <select
            className="w-full h-11 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
            value={clientId}
            onChange={(e) => setClientId(e.target.value)}
          >
            {activeClients.map((c) => (
              <option key={c.id} value={c.id}>
                客戶：{c.name} ({c.code})
              </option>
            ))}
          </select>
          {shownClientAlerts.length > 0 && (
            <div className="flex flex-wrap gap-2 rounded-[var(--radius-sm)] bg-amber-50 border border-amber-300 px-3 py-2 text-xs text-amber-950 font-semibold">
              {shownClientAlerts.map(({ sc, val }) => (
                <span key={sc.key}>
                  {sc.label}: {val === "true" ? "是" : val}
                </span>
              ))}
            </div>
          )}
        </div>

        {cart.length === 0 ? (
          <div className="py-10 px-4 text-center rounded-[var(--radius-md)] border border-dashed border-[var(--color-border-default)] bg-[var(--color-bg-subtle)]/60 text-sm text-[var(--color-text-secondary)]">
            點擊商品卡或掃碼加入購物車，結帳將原子同步扣減 FIFO 存貨並過帳收入與 COGS。
          </div>
        ) : (
          <div className="space-y-2.5 max-h-[300px] overflow-y-auto pr-1">
            {cart.map((item) => (
              <div
                key={item.productId}
                className="flex items-center justify-between gap-2.5 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-subtle)]/70 p-3"
              >
                <div className="min-w-0 flex-1">
                  <div className="text-sm font-bold truncate">{item.name}</div>
                  <div className="text-xs font-mono-code text-[var(--color-text-secondary)]">
                    HK${item.unitPrice.toFixed(2)} × {item.qty} ={" "}
                    <strong className="text-[var(--color-text-primary)]">
                      HK${(item.unitPrice * item.qty).toFixed(2)}
                    </strong>
                  </div>
                </div>
                <div className="flex items-center gap-1.5">
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label="減少數量"
                    className="h-9 w-9 bg-white"
                    onClick={() => updateQty(item.productId, -1)}
                  >
                    <Minus className="h-4 w-4" aria-hidden="true" />
                  </Button>
                  <span className="w-7 text-center tabular-nums text-sm font-bold">{item.qty}</span>
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label="增加數量"
                    className="h-9 w-9 bg-white"
                    onClick={() => updateQty(item.productId, 1)}
                  >
                    <Plus className="h-4 w-4" aria-hidden="true" />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label="移除商品"
                    className="h-9 w-9 text-red-600"
                    onClick={() => updateQty(item.productId, -item.qty)}
                  >
                    <Trash2 className="h-4 w-4" aria-hidden="true" />
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="border-t border-[var(--color-border-default)] pt-3.5 space-y-3 text-sm">
        <div className="flex items-center justify-between gap-2">
          <span className="text-sm font-medium text-[var(--color-text-secondary)]">定額折扣 (HKD)</span>
          <Input
            type="number"
            min={0}
            className="w-32 h-10 text-right text-sm font-mono-code font-semibold"
            value={discount}
            onChange={(e) => setDiscount(e.target.value)}
          />
        </div>

        <div className="grid grid-cols-3 gap-2 pt-1">
          {(
            [
              { id: "card", label: "銀行／刷卡" },
              { id: "cash", label: "現金" },
              { id: "ar", label: "應收掛帳" },
            ] as const
          ).map((pm) => (
            <button
              key={pm.id}
              type="button"
              onClick={() => setPaymentMethod(pm.id)}
              className={`min-h-[46px] rounded-[var(--radius-sm)] border-2 px-2 py-2 text-xs font-bold transition ${
                paymentMethod === pm.id
                  ? "border-[var(--color-brand-primary)] bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)]"
                  : "border-[var(--color-border-default)] bg-white text-[var(--color-text-secondary)] hover:border-slate-300"
              }`}
            >
              {pm.label}
            </button>
          ))}
        </div>

        <div className="flex items-center justify-between pt-2.5 border-t border-[var(--color-border-default)]">
          <span className="text-base font-bold">應收總計（{totalItemCount} 件）</span>
          <span className="text-2xl font-extrabold tabular-nums font-mono-code text-[var(--color-brand-primary)]">
            HK${total.toFixed(2)}
          </span>
        </div>

        {errorMsg && (
          <div className="rounded-[var(--radius-sm)] bg-red-50 border border-red-300 p-3 text-sm font-medium text-[var(--color-semantic-danger)]">
            {errorMsg}
          </div>
        )}

        <Button
          disabled={cart.length === 0}
          onClick={handleCheckout}
          className="w-full min-h-[54px] text-base font-bold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-sm gap-2"
        >
          <CreditCard className="h-5 w-5" aria-hidden="true" />
          確認結帳（扣庫存 ＋ 自動入帳）
        </Button>
      </div>
    </div>
  )

  return (
    <div className="relative pb-24 lg:pb-0">
      {/* Subtle floating feedback banner when an item is added */}
      {toastText && (
        <div className="fixed top-16 right-4 z-50 flex items-center gap-1.5 rounded-full bg-[var(--color-brand-primary)] px-3.5 py-1.5 text-xs font-semibold text-white shadow-lg">
          <Sparkles className="h-3.5 w-3.5" />
          {toastText}
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
        <div className="lg:col-span-7 space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative flex-1 min-w-[200px]">
              <Barcode className="h-4 w-4 absolute left-3 top-1/2 -translate-y-1/2 text-[var(--color-text-muted)]" />
              <Input
                className="pl-9 h-10 bg-[var(--color-bg-surface)] text-sm"
                placeholder="掃描條碼、輸入 SKU 或商品名稱..."
                value={search}
                onChange={(e) => {
                  setSearch(e.target.value)
                  setVisibleCount(INITIAL_BATCH)
                }}
              />
            </div>
            <select
              className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2.5 text-xs"
              value={categoryFilter}
              onChange={(e) => {
                setCategoryFilter(e.target.value)
                setVisibleCount(INITIAL_BATCH)
              }}
            >
              <option value="ALL">全部分類</option>
              <option value="JWL">珠寶類別 (JWL)</option>
              <option value="OTHER">養生／配件</option>
            </select>
            <select
              className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2.5 text-xs"
              value={stockFilter}
              onChange={(e) => {
                setStockFilter(e.target.value)
                setVisibleCount(INITIAL_BATCH)
              }}
            >
              <option value="ALL">全部庫存</option>
              <option value="IN_STOCK">僅顯示有庫存</option>
            </select>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
            {visibleProducts.map((p) => {
              const bal = computeStockBalance(stockLedger, warehouseId, p.id)
              const inCartQty = cart.find((i) => i.productId === p.id)?.qty ?? 0
              const isJustAdded = justAddedId === p.id
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => addToCart(p.id)}
                  className={`relative text-left rounded-[var(--radius-md)] border bg-[var(--color-bg-surface)] p-4 shadow-[var(--shadow-card)] transition-all duration-150 active:scale-[0.985] min-h-[140px] flex flex-col justify-between ${
                    isJustAdded
                      ? "border-[var(--color-brand-primary)] ring-2 ring-[var(--color-brand-primary)]/40 bg-[var(--color-brand-soft)]/50"
                      : inCartQty > 0
                        ? "border-[var(--color-brand-primary)]/70 hover:border-[var(--color-brand-primary)] hover:shadow-[var(--shadow-card-hover)]"
                        : "border-[var(--color-border-default)] hover:border-[var(--color-brand-primary)] hover:shadow-[var(--shadow-card-hover)]"
                  }`}
                >
                  {isJustAdded && (
                    <span className="animate-float-up pointer-events-none absolute right-3 top-2.5 rounded-full bg-[var(--color-brand-primary)] px-2.5 py-1 text-xs font-bold text-white shadow">
                      +1 加入購物車
                    </span>
                  )}

                  <div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono-code text-xs font-medium text-[var(--color-text-secondary)]">
                        {p.sku}
                      </span>
                      <div className="flex items-center gap-1.5">
                        {inCartQty > 0 && (
                          <Badge className="bg-[var(--color-brand-primary)] text-white font-mono-code text-xs">
                            已選 {inCartQty}
                          </Badge>
                        )}
                        <Badge
                          variant={bal > 0 ? "secondary" : "destructive"}
                          className="font-mono-code text-xs"
                        >
                          庫存 {bal}
                        </Badge>
                      </div>
                    </div>
                    <div className="mt-1.5 font-bold text-base leading-snug text-[var(--color-text-primary)]">
                      {p.name}
                    </div>
                    <div className="mt-1.5 flex flex-wrap gap-1.5">
                      {posProductSchemas.map((sc) => {
                        const val = p.customFields[sc.key]
                        if (!val || val === "N/A") return null
                        return (
                          <span
                            key={sc.key}
                            className="font-mono-code text-xs rounded bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] px-2 py-0.5 font-medium"
                          >
                            {sc.label}: {val}
                          </span>
                        )
                      })}
                    </div>
                  </div>
                  <div className="mt-3 pt-2 border-t border-[var(--color-border-default)]/70 flex items-center justify-between">
                    <span className="tabular-nums font-mono-code font-extrabold text-lg text-[var(--color-brand-primary)]">
                      HK${p.price.toFixed(2)}
                    </span>
                    <span className="rounded-[var(--radius-sm)] bg-[var(--color-brand-soft)] px-2.5 py-1 text-xs font-bold text-[var(--color-brand-primary)]">
                      + 加入
                    </span>
                  </div>
                </button>
              )
            })}
          </div>

          <InfiniteScrollSentinel
            loadedCount={visibleProducts.length}
            totalItems={filteredProducts.length}
            onLoadMore={handleLoadMore}
          />
        </div>

        {/* Desktop / Landscape Tablet Right Cart */}
        <Card
          key={`desktop-cart-${cartBumpTick}`}
          className={`hidden lg:flex lg:col-span-5 flex-col justify-between ${
            cartBumpTick > 0 ? "animate-cart-bump" : ""
          }`}
        >
          <CardHeader className="pb-3 border-b border-[var(--color-border-default)]">
            <CardTitle className="text-base flex items-center justify-between">
              <span className="flex items-center gap-2">
                <ShoppingCart className="h-4 w-4 text-[var(--color-brand-primary)]" />
                結帳購物車
                {totalItemCount > 0 && (
                  <Badge className="bg-[var(--color-brand-primary)] text-white tabular-nums">
                    {totalItemCount} 件
                  </Badge>
                )}
              </span>
              <span className="font-mono-code text-[11px] font-normal text-[var(--color-text-secondary)]">
                Key: {idempotencyKey}
              </span>
            </CardTitle>
          </CardHeader>
          <CardContent className="flex-1 py-3 flex flex-col">{renderCartBody()}</CardContent>
        </Card>
      </div>

      {/* Mobile / Narrow Screen Sticky Floating Cart Bar (Always visible!) */}
      <div className="lg:hidden fixed bottom-3 left-3 right-3 z-40">
        <button
          key={`mobile-bar-${cartBumpTick}`}
          type="button"
          onClick={() => setMobileCartOpen(true)}
          className={`w-full rounded-[var(--radius-lg)] bg-[var(--color-bg-terminal)] text-white px-4 py-3 shadow-xl border border-slate-700 flex items-center justify-between gap-3 ${
            cartBumpTick > 0 ? "animate-cart-bump" : ""
          }`}
        >
          <div className="flex items-center gap-3">
            <div className="relative h-10 w-10 rounded-full bg-[var(--color-brand-primary)] flex items-center justify-center">
              <ShoppingCart className="h-5 w-5 text-white" />
              <span className="absolute -top-1 -right-1 min-w-[20px] h-5 px-1 rounded-full bg-amber-400 text-slate-950 text-[11px] font-bold flex items-center justify-center tabular-nums">
                {totalItemCount}
              </span>
            </div>
            <div className="text-left">
              <div className="text-[11px] text-slate-300">
                結帳購物車 · {selectedClient?.name ?? "門市散客"}
              </div>
              <div className="text-base font-bold font-mono-code tabular-nums text-emerald-400">
                HK${total.toFixed(2)}
              </div>
            </div>
          </div>
          <span className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] px-3 py-2 text-xs font-bold text-white">
            開啟結帳
            <ChevronUp className="h-4 w-4" />
          </span>
        </button>
      </div>

      {/* Mobile Cart Sheet Drawer */}
      <Sheet open={mobileCartOpen} onOpenChange={setMobileCartOpen}>
        <SheetContent
          side="bottom"
          className="gap-0 max-h-[88vh] rounded-t-[var(--radius-lg)] bg-[var(--color-bg-surface)]"
        >
          <SheetHeader className="px-4 pt-4 pb-3 border-b border-[var(--color-border-default)]">
            <SheetTitle className="flex items-center gap-2 pr-8">
              <ShoppingCart className="h-5 w-5 text-[var(--color-brand-primary)]" />
              結帳購物車（{totalItemCount} 件）
            </SheetTitle>
            <SheetDescription className="font-mono-code text-[11px]">
              Idempotency-Key: {idempotencyKey}
            </SheetDescription>
          </SheetHeader>
          <div className="px-4 pt-3 pb-6 overflow-y-auto">{renderCartBody()}</div>
        </SheetContent>
      </Sheet>

      <Dialog open={Boolean(receiptOrder)} onOpenChange={() => setReceiptOrder(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2 text-[var(--color-semantic-success)]">
              <CheckCircle2 className="h-5 w-5" />
              結帳成功 — 可列印收據
            </DialogTitle>
            <DialogDescription>
              單一原子交易已完成：銷售單、Stock Ledger 出庫、Double-Entry Journal 過帳與示範插件 Webhook 派送。
            </DialogDescription>
          </DialogHeader>
          {receiptOrder && (
            <div className="rounded-[var(--radius-sm)] border border-dashed border-slate-300 bg-[var(--color-bg-subtle)] p-4 font-mono-code text-xs space-y-2">
              <div className="flex justify-between font-bold">
                <span>單號：{receiptOrder.id}</span>
                <span>{receiptOrder.timestamp}</span>
              </div>
              <div className="border-t border-slate-300 pt-2 space-y-1">
                {receiptOrder.items.map((i) => (
                  <div key={i.productId} className="flex justify-between">
                    <span>
                      {i.name} × {i.qty}
                    </span>
                    <span className="tabular-nums">HK${(i.unitPrice * i.qty).toFixed(2)}</span>
                  </div>
                ))}
              </div>
              <div className="border-t border-slate-300 pt-2 flex justify-between font-bold text-sm">
                <span>實收金額</span>
                <span>HK${receiptOrder.total.toFixed(2)}</span>
              </div>
              <div className="border-t border-slate-300 pt-2 text-[11px] text-[var(--color-text-secondary)] space-y-0.5">
                <div>Stock Ledger: {receiptOrder.stockLedgerIds.join(", ")}</div>
                <div>Journal Entry: {receiptOrder.journalEntryId}（收入＋FIFO COGS 借貸平衡）</div>
                <div>FIFO 銷貨成本 (5101): HK${receiptOrder.totalCogs.toFixed(2)}</div>
                {receiptOrder.fifoBreakdown.length > 0 && (
                  <div className="text-[10px]">批次扣減: {receiptOrder.fifoBreakdown.join(" ; ")}</div>
                )}
                <div>Webhook: order.completed → plugin-jewelry-gia</div>
              </div>
            </div>
          )}
          <DialogFooter className="flex-wrap gap-2">
            <Button variant="outline" size="sm" onClick={() => window.print()} className="gap-1">
              <Printer className="h-4 w-4" />
              列印收據
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                setReceiptOrder(null)
                navigate("/p/summary")
              }}
            >
              查看當日結帳總結
            </Button>
            <Button
              size="sm"
              className="bg-[var(--color-brand-primary)] text-white"
              onClick={() => {
                setReceiptOrder(null)
                navigate("/w/accounting")
              }}
            >
              驗證複式分錄 →
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
