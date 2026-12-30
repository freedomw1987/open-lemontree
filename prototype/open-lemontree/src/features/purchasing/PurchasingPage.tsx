import { useState } from "react"
import { Pencil, Plus, Power, RotateCcw, Trash2, Truck } from "lucide-react"
import { Card, CardContent } from "@/components/ui/card"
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
import type { PurchaseOrder, Supplier } from "@/mock/db"
import { computeInventoryValuation, useDemoStore } from "@/mock/store"

export function PurchasingPage() {
  const suppliers = useDemoStore((s) => s.suppliers)
  const products = useDemoStore((s) => s.products)
  const warehouses = useDemoStore((s) => s.warehouses)
  const fifoLayers = useDemoStore((s) => s.fifoLayers)
  const purchaseOrders = useDemoStore((s) => s.purchaseOrders)
  const addSupplier = useDemoStore((s) => s.addSupplier)
  const updateSupplier = useDemoStore((s) => s.updateSupplier)
  const toggleSupplierActive = useDemoStore((s) => s.toggleSupplierActive)
  const createPurchaseOrder = useDemoStore((s) => s.createPurchaseOrder)
  const returnPurchaseOrder = useDemoStore((s) => s.returnPurchaseOrder)

  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)

  // PO table filter & pagination
  const [poSearch, setPoSearch] = useState("")
  const [poSupplierFilter, setPoSupplierFilter] = useState("ALL")
  const [poStatusFilter, setPoStatusFilter] = useState("ALL")
  const [poPage, setPoPage] = useState(1)
  const [poPageSize, setPoPageSize] = useState(5)

  // Supplier table filter & pagination
  const [supSearch, setSupSearch] = useState("")
  const [supStatusFilter, setSupStatusFilter] = useState("ALL")
  const [supPage, setSupPage] = useState(1)
  const [supPageSize, setSupPageSize] = useState(5)

  // Create PO dialog (multi-line items!)
  const activeSuppliers = suppliers.filter((s) => s.active)
  const activeProducts = products.filter((p) => p.active)
  const defaultDraftLine = (prodIndex = 0) => {
    const prod = activeProducts[prodIndex] ?? activeProducts[0]
    const val = prod ? computeInventoryValuation(fifoLayers, undefined, prod.id) : { avgUnitCost: 0 }
    const suggestedCost = val.avgUnitCost > 0 ? val.avgUnitCost : prod ? Math.round(prod.price * 0.6) : 100
    return {
      rowId: `row-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      productId: prod?.id ?? "PRD-001",
      qty: "2",
      unitCost: String(suggestedCost),
    }
  }
  const [poModalOpen, setPoModalOpen] = useState(false)
  const [poSupplierId, setPoSupplierId] = useState(activeSuppliers[0]?.id ?? "SUP-001")
  const [poWarehouseId, setPoWarehouseId] = useState(warehouses[0]?.id ?? "WH-CENTRAL")
  const [poPayment, setPoPayment] = useState<"ap" | "bank" | "cash">("ap")
  const [poLines, setPoLines] = useState(() => [defaultDraftLine(0), defaultDraftLine(1)])
  const [poNote, setPoNote] = useState("")
  const [confirmReturnPo, setConfirmReturnPo] = useState<PurchaseOrder | null>(null)

  // Supplier CRUD dialog
  const [supModalOpen, setSupModalOpen] = useState(false)
  const [editingSup, setEditingSup] = useState<Supplier | null>(null)
  const [supCode, setSupCode] = useState("")
  const [supName, setSupName] = useState("")
  const [supContact, setSupContact] = useState("")
  const [supPhone, setSupPhone] = useState("")
  const [supTerms, setSupTerms] = useState("Net 30（月結 30 日）")
  const [confirmSupToggle, setConfirmSupToggle] = useState<Supplier | null>(null)

  const filteredPos = purchaseOrders.filter((po) => {
    const sup = suppliers.find((s) => s.id === po.supplierId)
    const q = poSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      po.id.toLowerCase().includes(q) ||
      po.note.toLowerCase().includes(q) ||
      (sup?.name.toLowerCase().includes(q) ?? false) ||
      po.items.some((i) => i.name.toLowerCase().includes(q) || i.sku.toLowerCase().includes(q))
    const matchSup = poSupplierFilter === "ALL" || po.supplierId === poSupplierFilter
    const matchStatus = poStatusFilter === "ALL" || po.status === poStatusFilter
    return matchSearch && matchSup && matchStatus
  })
  const poRows = paginate(filteredPos, poPage, poPageSize)

  const filteredSuppliers = suppliers.filter((sp) => {
    const q = supSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      sp.code.toLowerCase().includes(q) ||
      sp.name.toLowerCase().includes(q) ||
      sp.contactName.toLowerCase().includes(q) ||
      sp.phone.includes(q)
    const matchStatus =
      supStatusFilter === "ALL" ||
      (supStatusFilter === "ACTIVE" && sp.active) ||
      (supStatusFilter === "INACTIVE" && !sp.active)
    return matchSearch && matchStatus
  })
  const supRows = paginate(filteredSuppliers, supPage, supPageSize)

  const poPreviewTotal = Number(
    poLines.reduce((sum, l) => sum + Number(l.qty || 0) * Number(l.unitCost || 0), 0).toFixed(2),
  )

  const addPoLine = () => {
    const usedIds = new Set(poLines.map((l) => l.productId))
    const nextIdx = activeProducts.findIndex((p) => !usedIds.has(p.id))
    setPoLines((prev) => [...prev, defaultDraftLine(nextIdx >= 0 ? nextIdx : 0)])
  }

  const updatePoLine = (rowId: string, patch: { productId?: string; qty?: string; unitCost?: string }) => {
    setPoLines((prev) =>
      prev.map((l) => {
        if (l.rowId !== rowId) return l
        if (patch.productId && patch.productId !== l.productId) {
          const prod = products.find((p) => p.id === patch.productId)
          const val = prod ? computeInventoryValuation(fifoLayers, undefined, prod.id) : { avgUnitCost: 0 }
          const suggested = val.avgUnitCost > 0 ? val.avgUnitCost : prod ? Math.round(prod.price * 0.6) : 100
          return { ...l, productId: patch.productId, unitCost: String(suggested) }
        }
        return { ...l, ...patch }
      }),
    )
  }

  const removePoLine = (rowId: string) => {
    setPoLines((prev) => (prev.length > 1 ? prev.filter((l) => l.rowId !== rowId) : prev))
  }

  const handleCreatePo = (e: React.FormEvent) => {
    e.preventDefault()
    const items = poLines
      .map((line) => {
        const prod = products.find((p) => p.id === line.productId)
        if (!prod) return null
        return {
          productId: prod.id,
          sku: prod.sku,
          name: prod.name,
          qty: Number(line.qty),
          unitCost: Number(line.unitCost),
        }
      })
      .filter((x): x is NonNullable<typeof x> => x !== null)

    const res = createPurchaseOrder({
      supplierId: poSupplierId,
      warehouseId: poWarehouseId,
      paymentMethod: poPayment,
      items,
      note: poNote,
    })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) {
      setPoModalOpen(false)
      setPoNote("")
      setPoLines([defaultDraftLine(0), defaultDraftLine(1)])
    }
  }

  const openCreateSup = () => {
    setEditingSup(null)
    setSupCode("")
    setSupName("")
    setSupContact("")
    setSupPhone("")
    setSupTerms("Net 30（月結 30 日）")
    setSupModalOpen(true)
  }

  const openEditSup = (sp: Supplier) => {
    setEditingSup(sp)
    setSupCode(sp.code)
    setSupName(sp.name)
    setSupContact(sp.contactName)
    setSupPhone(sp.phone)
    setSupTerms(sp.paymentTerms)
    setSupModalOpen(true)
  }

  const handleSupSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = editingSup
      ? updateSupplier(editingSup.id, {
          name: supName.trim(),
          contactName: supContact.trim(),
          phone: supPhone.trim(),
          paymentTerms: supTerms.trim(),
        })
      : addSupplier({
          code: supCode,
          name: supName,
          contactName: supContact,
          phone: supPhone,
          paymentTerms: supTerms,
        })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setSupModalOpen(false)
  }

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-bold flex items-center gap-2">
          <Truck className="h-6 w-6 text-[var(--color-brand-primary)]" />
          供應商管理、入貨單與入貨退貨（FIFO 成本入帳）
        </h1>
        <p className="text-sm text-[var(--color-text-secondary)]">
          M09-purchasing · 入貨收貨自動建立 FIFO 成本層並過帳 Debit 1201 存貨資產 / Credit 2001 應付帳款；退貨同步沖回雙帳本
        </p>
      </div>

      {msg && (
        <div
          className={`rounded-[var(--radius-sm)] border px-3 py-2 text-xs font-medium ${
            msg.ok
              ? "bg-[var(--color-brand-soft)] border-emerald-200 text-[var(--color-brand-primary)]"
              : "bg-red-50 border-red-200 text-[var(--color-semantic-danger)]"
          }`}
        >
          {msg.text}
        </div>
      )}

      <Tabs defaultValue="po">
        <TabsList>
          <TabsTrigger value="po">入貨單與入貨退貨 ({purchaseOrders.length})</TabsTrigger>
          <TabsTrigger value="suppliers">供應商主檔 CRUD ({suppliers.length})</TabsTrigger>
        </TabsList>

        <TabsContent value="po" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={poSearch}
                onSearchChange={(v) => {
                  setPoSearch(v)
                  setPoPage(1)
                }}
                searchPlaceholder="搜尋入貨單號、供應商、商品或備註..."
                hasActiveFilters={Boolean(poSearch || poSupplierFilter !== "ALL" || poStatusFilter !== "ALL")}
                onResetFilters={() => {
                  setPoSearch("")
                  setPoSupplierFilter("ALL")
                  setPoStatusFilter("ALL")
                  setPoPage(1)
                }}
                filters={
                  <>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={poSupplierFilter}
                      onChange={(e) => {
                        setPoSupplierFilter(e.target.value)
                        setPoPage(1)
                      }}
                    >
                      <option value="ALL">全部供應商</option>
                      {suppliers.map((sp) => (
                        <option key={sp.id} value={sp.id}>
                          {sp.name}
                        </option>
                      ))}
                    </select>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={poStatusFilter}
                      onChange={(e) => {
                        setPoStatusFilter(e.target.value)
                        setPoPage(1)
                      }}
                    >
                      <option value="ALL">全部狀態</option>
                      <option value="received">已收貨 (received)</option>
                      <option value="returned">已退貨 (returned)</option>
                    </select>
                  </>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={() => setPoModalOpen(true)}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    新增入貨單（收貨入帳）
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>入貨單號 / 時間</TableHead>
                    <TableHead>供應商 / 目標倉</TableHead>
                    <TableHead>入貨明細（單位成本）</TableHead>
                    <TableHead>會計分錄 / 付款</TableHead>
                    <TableHead className="text-right">總成本 (HKD)</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {poRows.map((po) => {
                    const sup = suppliers.find((s) => s.id === po.supplierId)
                    return (
                      <TableRow key={po.id}>
                        <TableCell>
                          <div className="font-mono-code text-xs font-bold">{po.id}</div>
                          <div className="text-[11px] text-[var(--color-text-secondary)]">{po.timestamp}</div>
                        </TableCell>
                        <TableCell>
                          <div className="text-xs font-medium">{sup?.name ?? po.supplierId}</div>
                          <div className="font-mono-code text-[11px] text-[var(--color-text-secondary)]">
                            倉：{po.warehouseId}
                          </div>
                        </TableCell>
                        <TableCell className="text-xs">
                          {po.items.map((i) => (
                            <div key={i.productId}>
                              {i.name} × <strong>{i.qty}</strong>{" "}
                              <span className="font-mono-code text-[11px] text-[var(--color-brand-primary)]">
                                (@ HK${i.unitCost.toFixed(2)})
                              </span>
                            </div>
                          ))}
                          {po.note && (
                            <div className="text-[11px] text-[var(--color-text-muted)]">{po.note}</div>
                          )}
                        </TableCell>
                        <TableCell className="font-mono-code text-[11px]">
                          <div>
                            {po.journalEntryId} (
                            {po.paymentMethod === "ap"
                              ? "2001 應付"
                              : po.paymentMethod === "bank"
                                ? "1002 銀行"
                                : "1001 現金"}
                            )
                          </div>
                          {po.returnJournalEntryId && (
                            <div className="text-[var(--color-semantic-danger)]">
                              退貨沖回：{po.returnJournalEntryId}
                            </div>
                          )}
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code font-bold">
                          HK${po.totalCost.toFixed(2)}
                        </TableCell>
                        <TableCell>
                          <Badge variant={po.status === "received" ? "default" : "secondary"}>
                            {po.status === "received" ? "已收貨" : "已退貨"}
                          </Badge>
                        </TableCell>
                        <TableCell className="text-right">
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={po.status === "returned"}
                            className="h-7 px-2 text-xs gap-1 text-red-600"
                            onClick={() => setConfirmReturnPo(po)}
                          >
                            <RotateCcw className="h-3 w-3" />
                            入貨退貨
                          </Button>
                        </TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>

              <DataTablePagination
                page={poPage}
                pageSize={poPageSize}
                totalItems={filteredPos.length}
                onPageChange={setPoPage}
                onPageSizeChange={setPoPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="suppliers" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={supSearch}
                onSearchChange={(v) => {
                  setSupSearch(v)
                  setSupPage(1)
                }}
                searchPlaceholder="搜尋供應商編號、名稱、聯絡人或電話..."
                hasActiveFilters={Boolean(supSearch || supStatusFilter !== "ALL")}
                onResetFilters={() => {
                  setSupSearch("")
                  setSupStatusFilter("ALL")
                  setSupPage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={supStatusFilter}
                    onChange={(e) => {
                      setSupStatusFilter(e.target.value)
                      setSupPage(1)
                    }}
                  >
                    <option value="ALL">全部狀態</option>
                    <option value="ACTIVE">合作中（啟用）</option>
                    <option value="INACTIVE">已停用</option>
                  </select>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateSup}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    新增供應商
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>編號</TableHead>
                    <TableHead>供應商名稱</TableHead>
                    <TableHead>聯絡人 / 電話</TableHead>
                    <TableHead>付款條件</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {supRows.map((sp) => (
                    <TableRow key={sp.id} className={sp.active ? "" : "opacity-60"}>
                      <TableCell className="font-mono-code text-xs font-semibold">{sp.code}</TableCell>
                      <TableCell className="font-medium text-sm">{sp.name}</TableCell>
                      <TableCell className="text-xs">
                        <div>{sp.contactName}</div>
                        <div className="font-mono-code text-[11px] text-[var(--color-text-secondary)]">{sp.phone}</div>
                      </TableCell>
                      <TableCell className="text-xs">{sp.paymentTerms}</TableCell>
                      <TableCell>
                        <Badge variant={sp.active ? "outline" : "destructive"} className="text-[11px]">
                          {sp.active ? "啟用" : "軟刪除停用"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditSup(sp)}>
                            <Pencil className="h-3 w-3" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className={`h-7 px-2 text-xs gap-1 ${sp.active ? "text-red-600" : "text-emerald-700"}`}
                            onClick={() => setConfirmSupToggle(sp)}
                          >
                            <Power className="h-3 w-3" />
                            {sp.active ? "停用" : "恢復"}
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={supPage}
                pageSize={supPageSize}
                totalItems={filteredSuppliers.length}
                onPageChange={setSupPage}
                onPageSizeChange={setSupPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>

      {/* Create Purchase Order Dialog (Multi-Item) */}
      <Dialog open={poModalOpen} onOpenChange={setPoModalOpen}>
        <DialogContent className="sm:max-w-3xl max-h-[90vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle className="text-lg">新增入貨單（多商品收貨 ＋ 建立 FIFO 批次 ＋ 自動過帳）</DialogTitle>
            <DialogDescription className="text-sm">
              同一張入貨單可包含多項商品與各自進貨成本；確認收貨後將在單一原子交易寫入 Stock Ledger、建立各商品 FIFO 成本層並合併過帳。
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleCreatePo} className="space-y-4">
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">供應商 *</label>
                <select
                  className="w-full h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm"
                  value={poSupplierId}
                  onChange={(e) => setPoSupplierId(e.target.value)}
                >
                  {activeSuppliers.map((sp) => (
                    <option key={sp.id} value={sp.id}>{sp.name}</option>
                  ))}
                </select>
              </div>
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">入庫目標倉 *</label>
                <select
                  className="w-full h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm"
                  value={poWarehouseId}
                  onChange={(e) => setPoWarehouseId(e.target.value)}
                >
                  {warehouses.map((w) => (
                    <option key={w.id} value={w.id}>{w.name} ({w.code})</option>
                  ))}
                </select>
              </div>
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">結算科目 *</label>
                <select
                  className="w-full h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm"
                  value={poPayment}
                  onChange={(e) => setPoPayment(e.target.value as "ap" | "bank" | "cash")}
                >
                  <option value="ap">應付帳款 (2001)</option>
                  <option value="bank">銀行轉帳 (1002)</option>
                  <option value="cash">現金支付 (1001)</option>
                </select>
              </div>
            </div>

            <div className="space-y-3 border-t border-[var(--color-border-default)] pt-4">
              <div className="flex items-center justify-between">
                <span className="text-sm font-bold text-[var(--color-text-primary)]">
                  入貨商品明細（共 {poLines.length} 項）
                </span>
                <Button type="button" variant="outline" size="sm" className="h-9 px-3 text-sm font-semibold gap-1.5" onClick={addPoLine}>
                  <Plus className="h-4 w-4" />
                  新增一項商品
                </Button>
              </div>

              <div className="space-y-3">
                {poLines.map((line, index) => {
                  const lineSub = Number((Number(line.qty || 0) * Number(line.unitCost || 0)).toFixed(2))
                  return (
                    <div
                      key={line.rowId}
                      className="rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-subtle)] p-3.5 space-y-2.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-xs font-bold text-[var(--color-text-secondary)]">
                          商品 #{index + 1}
                        </span>
                        <div className="flex items-center gap-2.5">
                          <span className="font-mono-code tabular-nums text-sm font-bold text-[var(--color-brand-primary)]">
                            小計 HK${lineSub.toFixed(2)}
                          </span>
                          {poLines.length > 1 && (
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon"
                              aria-label="移除商品行"
                              className="h-8 w-8 text-red-600"
                              onClick={() => removePoLine(line.rowId)}
                            >
                              <Trash2 className="h-4 w-4" />
                            </Button>
                          )}
                        </div>
                      </div>

                      <div className="grid grid-cols-1 sm:grid-cols-12 gap-2.5">
                        <select
                          className="sm:col-span-6 h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm"
                          value={line.productId}
                          onChange={(e) => updatePoLine(line.rowId, { productId: e.target.value })}
                        >
                          {activeProducts.map((p) => (
                            <option key={p.id} value={p.id}>
                              {p.sku} · {p.name}
                            </option>
                          ))}
                        </select>
                        <div className="sm:col-span-3 flex items-center gap-1.5">
                          <span className="text-xs font-medium text-[var(--color-text-secondary)] shrink-0">數量</span>
                          <Input
                            type="number"
                            min={1}
                            className="h-10 text-sm font-mono-code bg-white"
                            value={line.qty}
                            onChange={(e) => updatePoLine(line.rowId, { qty: e.target.value })}
                          />
                        </div>
                        <div className="sm:col-span-3 flex items-center gap-1.5">
                          <span className="text-xs font-medium text-[var(--color-text-secondary)] shrink-0">單價</span>
                          <Input
                            type="number"
                            step="0.01"
                            min={0.01}
                            className="h-10 text-sm font-mono-code bg-white"
                            value={line.unitCost}
                            onChange={(e) => updatePoLine(line.rowId, { unitCost: e.target.value })}
                          />
                        </div>
                      </div>
                    </div>
                  )
                })}
              </div>
            </div>

            <div className="space-y-1.5">
              <label className="text-sm font-semibold">備註</label>
              <Input className="h-10 text-sm" value={poNote} onChange={(e) => setPoNote(e.target.value)} placeholder="例：2026 年底混合補貨批次" />
            </div>

            <div className="rounded-[var(--radius-md)] bg-[var(--color-brand-soft)] border border-emerald-200 p-4 text-sm space-y-1">
              <div className="font-bold text-[var(--color-brand-primary)]">
                預計自動過帳分錄（共 {poLines.length} 項商品 · 借貸平衡 HK${poPreviewTotal.toFixed(2)}）：
              </div>
              <div className="font-mono-code text-xs">
                • Debit 1201 存貨資產：HK${poPreviewTotal.toFixed(2)}（同時建立 {poLines.length} 條獨立 FIFO 成本層）
              </div>
              <div className="font-mono-code text-xs">
                • Credit {poPayment === "ap" ? "2001 應付帳款" : poPayment === "bank" ? "1002 銀行／電子支付" : "1001 現金"}：HK${poPreviewTotal.toFixed(2)}
              </div>
            </div>

            <DialogFooter className="gap-2 pt-2">
              <Button type="button" variant="outline" className="h-10 px-4 text-sm" onClick={() => setPoModalOpen(false)}>取消</Button>
              <Button type="submit" className="h-10 px-5 text-sm font-bold bg-[var(--color-brand-primary)] text-white">
                確認多品項收貨並過帳
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Confirm Purchase Return */}
      <Dialog open={Boolean(confirmReturnPo)} onOpenChange={() => setConfirmReturnPo(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認執行入貨退貨（{confirmReturnPo?.id}）？</DialogTitle>
            <DialogDescription>
              確認後將從 {confirmReturnPo?.warehouseId} 扣減對應 FIFO 存貨層並自動過帳退貨沖回分錄（Debit 應付／資金，Credit 1201 存貨資產）。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmReturnPo(null)}>取消</Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (confirmReturnPo) {
                  const res = returnPurchaseOrder(confirmReturnPo.id)
                  setMsg({ ok: res.ok, text: res.message })
                }
                setConfirmReturnPo(null)
              }}
            >
              確認退貨並沖回雙帳本
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Supplier Create/Edit Dialog */}
      <Dialog open={supModalOpen} onOpenChange={setSupModalOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{editingSup ? `編輯供應商 — ${editingSup.code}` : "新增供應商"}</DialogTitle>
          </DialogHeader>
          <form onSubmit={handleSupSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <label className="text-xs font-medium">供應商編號 *</label>
                <Input disabled={Boolean(editingSup)} value={supCode} onChange={(e) => setSupCode(e.target.value)} placeholder="V-NEW01" />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">付款條件</label>
                <Input value={supTerms} onChange={(e) => setSupTerms(e.target.value)} />
              </div>
            </div>
            <div className="space-y-1">
              <label className="text-xs font-medium">供應商名稱 *</label>
              <Input value={supName} onChange={(e) => setSupName(e.target.value)} placeholder="公司名稱" />
            </div>
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <label className="text-xs font-medium">聯絡人</label>
                <Input value={supContact} onChange={(e) => setSupContact(e.target.value)} />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">電話</label>
                <Input value={supPhone} onChange={(e) => setSupPhone(e.target.value)} />
              </div>
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setSupModalOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingSup ? "儲存變更" : "建立供應商"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Supplier Soft Delete Confirm */}
      <Dialog open={Boolean(confirmSupToggle)} onOpenChange={() => setConfirmSupToggle(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認{confirmSupToggle?.active ? "軟刪除停用" : "恢復啟用"}供應商？</DialogTitle>
            <DialogDescription>
              已關聯入貨單與應付帳款之供應商受軟刪除保護，停用後歷史採購與分錄仍完整可追溯。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmSupToggle(null)}>取消</Button>
            <Button
              variant={confirmSupToggle?.active ? "destructive" : "default"}
              onClick={() => {
                if (confirmSupToggle) {
                  const res = toggleSupplierActive(confirmSupToggle.id)
                  setMsg({ ok: res.ok, text: res.message })
                }
                setConfirmSupToggle(null)
              }}
            >
              確認
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
