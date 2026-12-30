import { useState } from "react"
import { ArrowLeftRight, Boxes, Layers, Plus, PlusCircle, Warehouse as WarehouseIcon } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import {
  DataTablePagination,
  DataTableToolbar,
  paginate,
} from "@/components/ui/data-table-controls"
import { computeInventoryValuation, computeStockBalance, useDemoStore } from "@/mock/store"

export function InventoryPage() {
  const warehouses = useDemoStore((s) => s.warehouses)
  const products = useDemoStore((s) => s.products)
  const stockLedger = useDemoStore((s) => s.stockLedger)
  const fifoLayers = useDemoStore((s) => s.fifoLayers)
  const stockTransfers = useDemoStore((s) => s.stockTransfers)
  const postStockMovement = useDemoStore((s) => s.postStockMovement)
  const transferStock = useDemoStore((s) => s.transferStock)
  const addWarehouse = useDemoStore((s) => s.addWarehouse)
  const toggleWarehouseNegative = useDemoStore((s) => s.toggleWarehouseNegative)

  const totalValuation = computeInventoryValuation(fifoLayers)

  // Manual movement form
  const [warehouseId, setWarehouseId] = useState(warehouses[0]?.id ?? "WH-CENTRAL")
  const [productId, setProductId] = useState(products[0]?.id ?? "PRD-001")
  const [direction, setDirection] = useState<"in" | "out">("in")
  const [qty, setQty] = useState("2")
  const [unitCostInput, setUnitCostInput] = useState("")
  const [note, setNote] = useState("")
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)

  // Balances filter & pagination
  const [balSearch, setBalSearch] = useState("")
  const [balPage, setBalPage] = useState(1)
  const [balPageSize, setBalPageSize] = useState(5)

  // Ledger filter & pagination
  const [ledSearch, setLedSearch] = useState("")
  const [ledWh, setLedWh] = useState("ALL")
  const [ledDir, setLedDir] = useState("ALL")
  const [ledSource, setLedSource] = useState("ALL")
  const [ledPage, setLedPage] = useState(1)
  const [ledPageSize, setLedPageSize] = useState(5)

  // FIFO layers filter & pagination
  const [fifoWh, setFifoWh] = useState("ALL")
  const [fifoOnlyRemaining, setFifoOnlyRemaining] = useState(true)
  const [fifoSearch, setFifoSearch] = useState("")
  const [fifoPage, setFifoPage] = useState(1)
  const [fifoPageSize, setFifoPageSize] = useState(5)

  // Transfers modal + filter & pagination
  const [trfOpen, setTrfOpen] = useState(false)
  const [trfFrom, setTrfFrom] = useState(warehouses[0]?.id ?? "WH-CENTRAL")
  const [trfTo, setTrfTo] = useState(warehouses[1]?.id ?? "WH-KOWLOON")
  const [trfProd, setTrfProd] = useState(products[0]?.id ?? "PRD-001")
  const [trfQty, setTrfQty] = useState("2")
  const [trfNote, setTrfNote] = useState("")
  const [trfSearch, setTrfSearch] = useState("")
  const [trfPage, setTrfPage] = useState(1)
  const [trfPageSize, setTrfPageSize] = useState(5)

  // Add warehouse dialog
  const [whOpen, setWhOpen] = useState(false)
  const [whCode, setWhCode] = useState("")
  const [whName, setWhName] = useState("")
  const [whAllowNeg, setWhAllowNeg] = useState(false)

  const filteredProducts = products.filter((p) => {
    const q = balSearch.trim().toLowerCase()
    return !q || p.name.toLowerCase().includes(q) || p.sku.toLowerCase().includes(q)
  })
  const balRows = paginate(filteredProducts, balPage, balPageSize)

  const filteredLedger = stockLedger.filter((entry) => {
    const prod = products.find((p) => p.id === entry.productId)
    const q = ledSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      entry.id.toLowerCase().includes(q) ||
      entry.sourceId.toLowerCase().includes(q) ||
      entry.note.toLowerCase().includes(q) ||
      (prod?.name.toLowerCase().includes(q) ?? false)
    const matchWh = ledWh === "ALL" || entry.warehouseId === ledWh
    const matchDir = ledDir === "ALL" || entry.direction === ledDir
    const matchSource = ledSource === "ALL" || entry.sourceType === ledSource
    return matchSearch && matchWh && matchDir && matchSource
  })
  const ledRows = paginate(filteredLedger, ledPage, ledPageSize)

  const filteredLayers = fifoLayers
    .filter((l) => {
      const prod = products.find((p) => p.id === l.productId)
      const q = fifoSearch.trim().toLowerCase()
      const matchSearch =
        !q ||
        l.id.toLowerCase().includes(q) ||
        l.sourceId.toLowerCase().includes(q) ||
        (prod?.name.toLowerCase().includes(q) ?? false) ||
        (prod?.sku.toLowerCase().includes(q) ?? false)
      const matchWh = fifoWh === "ALL" || l.warehouseId === fifoWh
      const matchRem = !fifoOnlyRemaining || l.remainingQty > 0
      return matchSearch && matchWh && matchRem
    })
    .sort((a, b) => a.receivedAt.localeCompare(b.receivedAt))
  const fifoRows = paginate(filteredLayers, fifoPage, fifoPageSize)

  const filteredTransfers = stockTransfers.filter((t) => {
    const prod = products.find((p) => p.id === t.productId)
    const q = trfSearch.trim().toLowerCase()
    return (
      !q ||
      t.id.toLowerCase().includes(q) ||
      t.note.toLowerCase().includes(q) ||
      (prod?.name.toLowerCase().includes(q) ?? false)
    )
  })
  const trfRows = paginate(filteredTransfers, trfPage, trfPageSize)

  const handleMove = (e: React.FormEvent) => {
    e.preventDefault()
    const res = postStockMovement({
      warehouseId,
      productId,
      direction,
      quantity: Number(qty),
      unitCost: unitCostInput ? Number(unitCostInput) : undefined,
      note,
    })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) {
      setNote("")
      setUnitCostInput("")
    }
  }

  const handleTransferSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = transferStock({
      fromWarehouseId: trfFrom,
      toWarehouseId: trfTo,
      productId: trfProd,
      quantity: Number(trfQty),
      note: trfNote,
    })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) {
      setTrfOpen(false)
      setTrfNote("")
    }
  }

  const handleAddWh = (e: React.FormEvent) => {
    e.preventDefault()
    const res = addWarehouse({ code: whCode, name: whName, allowNegative: whAllowNeg })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) {
      setWhOpen(false)
      setWhCode("")
      setWhName("")
      setWhAllowNeg(false)
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold">不可變 Stock Ledger、FIFO 成本層與調貨管理</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M04-inventory · 貨流與 FIFO 存貨成本唯一事實來源（全倉存貨總值與會計科目 `1201 存貨資產` 100% 對齊）
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Badge className="bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] border border-[var(--color-brand-primary)]/30 py-1 px-2.5 font-mono-code tabular-nums">
            FIFO 存貨總值 (1201)：HK${totalValuation.totalValue.toFixed(2)}
          </Badge>
          <Button variant="outline" size="sm" onClick={() => setTrfOpen(true)} className="gap-1.5">
            <ArrowLeftRight className="h-4 w-4" />
            建立調貨單
          </Button>
          <Button
            size="sm"
            className="gap-1.5 bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
            onClick={() => setWhOpen(true)}
          >
            <Plus className="h-4 w-4" />
            新增倉庫
          </Button>
        </div>
      </div>

      <Card>
        <CardHeader>
          <CardTitle className="text-base flex items-center gap-2">
            <PlusCircle className="h-4 w-4 text-[var(--color-brand-primary)]" />
            新增不可變出入庫流水（手動調整／盤點）
          </CardTitle>
          <CardDescription>
            入庫可指定單位成本建立新 FIFO 批次；出庫自動依 FIFO 最舊批次結轉成本；中環主倉預設禁止負庫存（HTTP 409）。
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleMove} className="grid grid-cols-1 md:grid-cols-7 gap-2.5">
            <select
              className="h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
              value={warehouseId}
              onChange={(e) => setWarehouseId(e.target.value)}
            >
              {warehouses.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name} ({w.allowNegative ? "可負" : "禁負"})
                </option>
              ))}
            </select>
            <select
              className="h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs md:col-span-2"
              value={productId}
              onChange={(e) => setProductId(e.target.value)}
            >
              {products.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.sku} · {p.name}
                </option>
              ))}
            </select>
            <select
              className="h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
              value={direction}
              onChange={(e) => setDirection(e.target.value as "in" | "out")}
            >
              <option value="in">入庫 (+)</option>
              <option value="out">出庫 (-)</option>
            </select>
            <Input type="number" min={1} value={qty} onChange={(e) => setQty(e.target.value)} placeholder="數量" />
            <Input
              type="number"
              step="0.01"
              disabled={direction === "out"}
              value={unitCostInput}
              onChange={(e) => setUnitCostInput(e.target.value)}
              placeholder={direction === "in" ? "入庫單價 (選填)" : "自動 FIFO 計算"}
            />
            <Input value={note} onChange={(e) => setNote(e.target.value)} placeholder="備註" />
            <div className="md:col-span-7 flex items-center gap-3">
              <Button
                type="submit"
                size="sm"
                className="bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
              >
                確認過帳流水
              </Button>
              {msg && (
                <span className={`text-xs font-medium ${msg.ok ? "text-[var(--color-semantic-success)]" : "text-[var(--color-semantic-danger)]"}`}>
                  {msg.text}
                </span>
              )}
            </div>
          </form>
        </CardContent>
      </Card>

      <Tabs defaultValue="balances">
        <TabsList className="flex-wrap">
          <TabsTrigger value="balances">多倉庫存與成本估值 ({products.length})</TabsTrigger>
          <TabsTrigger value="fifo">FIFO 批次成本層 ({fifoLayers.filter((l) => l.remainingQty > 0).length})</TabsTrigger>
          <TabsTrigger value="transfers">跨倉調貨單 ({stockTransfers.length})</TabsTrigger>
          <TabsTrigger value="ledger">Stock Ledger 流水 ({stockLedger.length})</TabsTrigger>
          <TabsTrigger value="warehouses">倉庫政策 ({warehouses.length})</TabsTrigger>
        </TabsList>

        <TabsContent value="balances" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={balSearch}
                onSearchChange={(v) => {
                  setBalSearch(v)
                  setBalPage(1)
                }}
                searchPlaceholder="搜尋 SKU 或商品名稱..."
                hasActiveFilters={Boolean(balSearch)}
                onResetFilters={() => {
                  setBalSearch("")
                  setBalPage(1)
                }}
              />
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>SKU / 商品</TableHead>
                    {warehouses.map((w) => (
                      <TableHead key={w.id} className="text-right">
                        {w.name}
                      </TableHead>
                    ))}
                    <TableHead className="text-right">總庫存</TableHead>
                    <TableHead className="text-right">FIFO 平均單位成本</TableHead>
                    <TableHead className="text-right">存貨總值 (HKD)</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {balRows.map((p) => {
                    const perWh = warehouses.map((w) => computeStockBalance(stockLedger, w.id, p.id))
                    const total = perWh.reduce((a, b) => a + b, 0)
                    const val = computeInventoryValuation(fifoLayers, undefined, p.id)
                    return (
                      <TableRow key={p.id}>
                        <TableCell>
                          <div className="font-medium flex items-center gap-2 text-sm">
                            <Boxes className="h-4 w-4 text-[var(--color-text-muted)]" />
                            {p.name}
                          </div>
                          <div className="font-mono-code text-xs text-[var(--color-text-secondary)] pl-6">
                            {p.sku}
                          </div>
                        </TableCell>
                        {perWh.map((bal, idx) => (
                          <TableCell
                            key={warehouses[idx].id}
                            className={`text-right tabular-nums font-mono-code font-semibold ${
                              bal < 0 ? "text-[var(--color-semantic-danger)]" : ""
                            }`}
                          >
                            {bal}
                          </TableCell>
                        ))}
                        <TableCell className="text-right tabular-nums font-mono-code font-bold">
                          {total} {p.unit}
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code text-xs">
                          HK${val.avgUnitCost.toFixed(2)}
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code font-bold text-[var(--color-brand-primary)]">
                          HK${val.totalValue.toFixed(2)}
                        </TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>
              <DataTablePagination
                page={balPage}
                pageSize={balPageSize}
                totalItems={filteredProducts.length}
                onPageChange={setBalPage}
                onPageSizeChange={setBalPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="fifo" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={fifoSearch}
                onSearchChange={(v) => {
                  setFifoSearch(v)
                  setFifoPage(1)
                }}
                searchPlaceholder="搜尋批次 ID、來源單號（如 PO-1001）或商品..."
                hasActiveFilters={Boolean(fifoSearch || fifoWh !== "ALL" || !fifoOnlyRemaining)}
                onResetFilters={() => {
                  setFifoSearch("")
                  setFifoWh("ALL")
                  setFifoOnlyRemaining(true)
                  setFifoPage(1)
                }}
                filters={
                  <>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={fifoWh}
                      onChange={(e) => {
                        setFifoWh(e.target.value)
                        setFifoPage(1)
                      }}
                    >
                      <option value="ALL">全部倉庫</option>
                      {warehouses.map((w) => (
                        <option key={w.id} value={w.id}>{w.name}</option>
                      ))}
                    </select>
                    <label className="flex items-center gap-1.5 text-xs px-2">
                      <input
                        type="checkbox"
                        checked={fifoOnlyRemaining}
                        onChange={(e) => {
                          setFifoOnlyRemaining(e.target.checked)
                          setFifoPage(1)
                        }}
                      />
                      僅顯示尚有餘量批次
                    </label>
                  </>
                }
              />
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>FIFO 批次 ID / 入倉時間</TableHead>
                    <TableHead>倉庫</TableHead>
                    <TableHead>商品</TableHead>
                    <TableHead>來源單據</TableHead>
                    <TableHead className="text-right">單位成本</TableHead>
                    <TableHead className="text-right">剩餘 / 原數量</TableHead>
                    <TableHead className="text-right">批次剩餘估值</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {fifoRows.map((l) => {
                    const prod = products.find((p) => p.id === l.productId)
                    return (
                      <TableRow key={l.id} className={l.remainingQty === 0 ? "opacity-55" : ""}>
                        <TableCell>
                          <div className="font-mono-code text-xs font-semibold flex items-center gap-1">
                            <Layers className="h-3.5 w-3.5 text-[var(--color-brand-primary)]" />
                            {l.id}
                          </div>
                          <div className="text-[11px] text-[var(--color-text-secondary)]">{l.receivedAt}</div>
                        </TableCell>
                        <TableCell className="font-mono-code text-xs">{l.warehouseId}</TableCell>
                        <TableCell className="text-xs font-medium">{prod?.name ?? l.productId}</TableCell>
                        <TableCell>
                          <Badge variant="outline" className="font-mono-code text-[11px]">
                            {l.sourceType}: {l.sourceId}
                          </Badge>
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code text-xs font-semibold">
                          HK${l.unitCost.toFixed(2)}
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code text-xs">
                          <strong>{l.remainingQty}</strong> / {l.initialQty}
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code text-xs font-bold text-[var(--color-brand-primary)]">
                          HK${(l.remainingQty * l.unitCost).toFixed(2)}
                        </TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>
              <DataTablePagination
                page={fifoPage}
                pageSize={fifoPageSize}
                totalItems={filteredLayers.length}
                onPageChange={setFifoPage}
                onPageSizeChange={setFifoPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="transfers" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={trfSearch}
                onSearchChange={(v) => {
                  setTrfSearch(v)
                  setTrfPage(1)
                }}
                searchPlaceholder="搜尋調貨單號、商品或備註..."
                hasActiveFilters={Boolean(trfSearch)}
                onResetFilters={() => {
                  setTrfSearch("")
                  setTrfPage(1)
                }}
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white shadow-xs"
                    onClick={() => setTrfOpen(true)}
                  >
                    <ArrowLeftRight className="h-3.5 w-3.5" />
                    建立跨倉調貨單
                  </Button>
                }
              />
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>調貨單號 / 時間</TableHead>
                    <TableHead>調撥路線</TableHead>
                    <TableHead>商品</TableHead>
                    <TableHead className="text-right">數量</TableHead>
                    <TableHead className="text-right">平移 FIFO 成本</TableHead>
                    <TableHead>備註</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {trfRows.length === 0 ? (
                    <TableRow>
                      <TableCell colSpan={6} className="py-8 text-center text-xs text-[var(--color-text-muted)]">
                        尚無調貨單記錄，點擊右上角「建立跨倉調貨單」測試 FIFO 批次成本平移。
                      </TableCell>
                    </TableRow>
                  ) : (
                    trfRows.map((t) => {
                      const prod = products.find((p) => p.id === t.productId)
                      return (
                        <TableRow key={t.id}>
                          <TableCell>
                            <div className="font-mono-code text-xs font-bold">{t.id}</div>
                            <div className="text-[11px] text-[var(--color-text-secondary)]">{t.timestamp}</div>
                          </TableCell>
                          <TableCell className="font-mono-code text-xs">
                            {t.fromWarehouseId} → {t.toWarehouseId}
                          </TableCell>
                          <TableCell className="text-xs font-medium">{prod?.name ?? t.productId}</TableCell>
                          <TableCell className="text-right tabular-nums font-mono-code font-bold">{t.quantity}</TableCell>
                          <TableCell className="text-right tabular-nums font-mono-code text-xs font-semibold text-[var(--color-brand-primary)]">
                            HK${t.totalCostMoved.toFixed(2)}
                          </TableCell>
                          <TableCell className="text-xs text-[var(--color-text-secondary)]">{t.note}</TableCell>
                        </TableRow>
                      )
                    })
                  )}
                </TableBody>
              </Table>
              <DataTablePagination
                page={trfPage}
                pageSize={trfPageSize}
                totalItems={filteredTransfers.length}
                onPageChange={setTrfPage}
                onPageSizeChange={setTrfPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="ledger" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={ledSearch}
                onSearchChange={(v) => {
                  setLedSearch(v)
                  setLedPage(1)
                }}
                searchPlaceholder="搜尋流水 ID、來源單號、商品或備註..."
                hasActiveFilters={Boolean(ledSearch || ledWh !== "ALL" || ledDir !== "ALL" || ledSource !== "ALL")}
                onResetFilters={() => {
                  setLedSearch("")
                  setLedWh("ALL")
                  setLedDir("ALL")
                  setLedSource("ALL")
                  setLedPage(1)
                }}
                filters={
                  <>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={ledWh}
                      onChange={(e) => {
                        setLedWh(e.target.value)
                        setLedPage(1)
                      }}
                    >
                      <option value="ALL">全部倉庫</option>
                      {warehouses.map((w) => (
                        <option key={w.id} value={w.id}>{w.name}</option>
                      ))}
                    </select>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={ledDir}
                      onChange={(e) => {
                        setLedDir(e.target.value)
                        setLedPage(1)
                      }}
                    >
                      <option value="ALL">全部方向</option>
                      <option value="in">入庫 (+)</option>
                      <option value="out">出庫 (-)</option>
                    </select>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={ledSource}
                      onChange={(e) => {
                        setLedSource(e.target.value)
                        setLedPage(1)
                      }}
                    >
                      <option value="ALL">全部來源</option>
                      <option value="purchase_receipt">入貨收貨</option>
                      <option value="purchase_return">入貨退貨</option>
                      <option value="pos_sale">POS 銷售</option>
                      <option value="pos_return">POS 退貨</option>
                      <option value="transfer">跨倉調貨</option>
                      <option value="opening_balance">期初餘額</option>
                      <option value="stock_in">手動入庫</option>
                      <option value="stock_out">手動出庫</option>
                    </select>
                  </>
                }
              />
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>流水 ID / 時間</TableHead>
                    <TableHead>倉庫</TableHead>
                    <TableHead>商品</TableHead>
                    <TableHead>來源類型</TableHead>
                    <TableHead className="text-right">變動量</TableHead>
                    <TableHead className="text-right">FIFO 總成本</TableHead>
                    <TableHead>備註</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {ledRows.map((entry) => {
                    const prod = products.find((p) => p.id === entry.productId)
                    return (
                      <TableRow key={entry.id}>
                        <TableCell>
                          <div className="font-mono-code text-xs font-semibold">{entry.id}</div>
                          <div className="text-[11px] text-[var(--color-text-secondary)]">{entry.timestamp}</div>
                        </TableCell>
                        <TableCell className="font-mono-code text-xs">{entry.warehouseId}</TableCell>
                        <TableCell className="text-xs">{prod?.name ?? entry.productId}</TableCell>
                        <TableCell>
                          <Badge variant="outline" className="font-mono-code text-[11px]">
                            {entry.sourceType}
                          </Badge>
                        </TableCell>
                        <TableCell
                          className={`text-right tabular-nums font-mono-code font-bold ${
                            entry.direction === "in"
                              ? "text-[var(--color-semantic-success)]"
                              : "text-[var(--color-semantic-danger)]"
                          }`}
                        >
                          {entry.direction === "in" ? `+${entry.quantity}` : `-${entry.quantity}`}
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code text-xs">
                          HK${entry.totalCost.toFixed(2)}
                        </TableCell>
                        <TableCell className="text-xs text-[var(--color-text-secondary)]">
                          {entry.note}
                        </TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>
              <DataTablePagination
                page={ledPage}
                pageSize={ledPageSize}
                totalItems={filteredLedger.length}
                onPageChange={setLedPage}
                onPageSizeChange={setLedPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="warehouses" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>倉庫代碼</TableHead>
                    <TableHead>倉庫名稱</TableHead>
                    <TableHead>負庫存政策</TableHead>
                    <TableHead className="text-right">政策操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {warehouses.map((w) => (
                    <TableRow key={w.id}>
                      <TableCell className="font-mono-code text-xs font-semibold flex items-center gap-1.5">
                        <WarehouseIcon className="h-4 w-4 text-[var(--color-text-muted)]" />
                        {w.code}
                      </TableCell>
                      <TableCell className="font-medium text-sm">{w.name}</TableCell>
                      <TableCell>
                        <Badge variant={w.allowNegative ? "secondary" : "default"}>
                          {w.allowNegative ? "允許負庫存（超賣告警）" : "嚴格禁止負庫存（預設）"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-7 text-xs"
                          onClick={() => setMsg({ ok: true, text: toggleWarehouseNegative(w.id).message })}
                        >
                          切換負庫存政策
                        </Button>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>

      {/* Create Stock Transfer Dialog */}
      <Dialog open={trfOpen} onOpenChange={setTrfOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>建立跨倉調貨單（保留 FIFO 批次成本）</DialogTitle>
            <DialogDescription>
              單一原子交易從來源倉依 FIFO 順序出庫，並將原始批次成本層平移至目標倉，總存貨估值不變。
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleTransferSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="text-xs font-medium">來源倉 *</label>
                <select
                  className="w-full h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
                  value={trfFrom}
                  onChange={(e) => setTrfFrom(e.target.value)}
                >
                  {warehouses.map((w) => (
                    <option key={w.id} value={w.id}>{w.name} ({w.code})</option>
                  ))}
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">目標倉 *</label>
                <select
                  className="w-full h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
                  value={trfTo}
                  onChange={(e) => setTrfTo(e.target.value)}
                >
                  {warehouses.map((w) => (
                    <option key={w.id} value={w.id}>{w.name} ({w.code})</option>
                  ))}
                </select>
              </div>
            </div>
            <div className="space-y-1">
              <label className="text-xs font-medium">調撥商品 *</label>
              <select
                className="w-full h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
                value={trfProd}
                onChange={(e) => setTrfProd(e.target.value)}
              >
                {products.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.sku} · {p.name}（來源倉餘額 {computeStockBalance(stockLedger, trfFrom, p.id)}）
                  </option>
                ))}
              </select>
            </div>
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="text-xs font-medium">調撥數量 *</label>
                <Input type="number" min={1} value={trfQty} onChange={(e) => setTrfQty(e.target.value)} />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">備註</label>
                <Input value={trfNote} onChange={(e) => setTrfNote(e.target.value)} placeholder="分店週末補貨" />
              </div>
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setTrfOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">確認調貨</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Add Warehouse Dialog */}
      <Dialog open={whOpen} onOpenChange={setWhOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>新增倉庫</DialogTitle>
            <DialogDescription>建立新門店／區域倉庫並設定其負庫存攔截政策。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleAddWh} className="space-y-3">
            <div className="space-y-1">
              <label className="text-xs font-medium">倉庫代碼 *</label>
              <Input value={whCode} onChange={(e) => setWhCode(e.target.value)} placeholder="WH-TSUENWAN" />
            </div>
            <div className="space-y-1">
              <label className="text-xs font-medium">倉庫名稱 *</label>
              <Input value={whName} onChange={(e) => setWhName(e.target.value)} placeholder="荃灣新界倉" />
            </div>
            <label className="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                checked={whAllowNeg}
                onChange={(e) => setWhAllowNeg(e.target.checked)}
              />
              允許負庫存並於超賣時觸發 `stock.negative_alert` 事件
            </label>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setWhOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">建立倉庫</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
