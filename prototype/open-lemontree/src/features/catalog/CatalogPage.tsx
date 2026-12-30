import { useState } from "react"
import { Pencil, Plus, Power, Sparkles, Trash2 } from "lucide-react"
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
import type { Client, CustomFieldSchema, Product } from "@/mock/db"
import { useDemoStore } from "@/mock/store"

function DynamicCustomFieldInputs({
  schemas,
  values,
  onChange,
}: {
  schemas: CustomFieldSchema[]
  values: Record<string, string>
  onChange: (key: string, val: string) => void
}) {
  if (schemas.length === 0) return null
  return (
    <div className="border-t border-[var(--color-border-default)] pt-3 space-y-2.5">
      <div className="text-xs font-semibold text-[var(--color-brand-primary)] flex items-center gap-1.5">
        <Sparkles className="h-3.5 w-3.5" />
        動態 Custom Fields（由已啟用 Schema 即時渲染）
      </div>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
        {schemas.map((sc) => {
          const val = values[sc.key] ?? sc.defaultValue ?? ""
          return (
            <div key={sc.key} className="space-y-1">
              <label className="text-xs font-medium flex items-center gap-1.5">
                <span>
                  {sc.label} {sc.required && <span className="text-red-600">*</span>}
                </span>
                <span className="font-mono-code text-[10px] text-[var(--color-text-muted)]">
                  {sc.key} ({sc.type})
                </span>
              </label>

              {sc.type === "enum" ? (
                <select
                  className="w-full h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
                  value={val}
                  onChange={(e) => onChange(sc.key, e.target.value)}
                >
                  <option value="">— 請選擇 —</option>
                  {sc.enumOptions.map((opt) => (
                    <option key={opt} value={opt}>
                      {opt}
                    </option>
                  ))}
                </select>
              ) : sc.type === "boolean" ? (
                <label className="flex items-center gap-2 h-9 px-2 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white text-xs">
                  <input
                    type="checkbox"
                    checked={val === "true"}
                    onChange={(e) => onChange(sc.key, e.target.checked ? "true" : "false")}
                  />
                  <span>{val === "true" ? "是 (true)" : "否 (false)"}</span>
                </label>
              ) : sc.type === "date" ? (
                <Input
                  type="date"
                  className="h-9 text-xs"
                  value={val}
                  onChange={(e) => onChange(sc.key, e.target.value)}
                />
              ) : sc.type === "number" ? (
                <Input
                  type="number"
                  step="any"
                  className="h-9 text-xs font-mono-code"
                  value={val}
                  placeholder={sc.defaultValue || "輸入數值"}
                  onChange={(e) => onChange(sc.key, e.target.value)}
                />
              ) : (
                <Input
                  className="h-9 text-xs"
                  value={val}
                  placeholder={sc.defaultValue || `輸入 ${sc.label}`}
                  onChange={(e) => onChange(sc.key, e.target.value)}
                />
              )}
            </div>
          )
        })}
      </div>
    </div>
  )
}

export function CatalogPage() {
  const products = useDemoStore((s) => s.products)
  const clients = useDemoStore((s) => s.clients)
  const schemas = useDemoStore((s) => s.customFieldSchemas)
  const addProduct = useDemoStore((s) => s.addProduct)
  const updateProduct = useDemoStore((s) => s.updateProduct)
  const toggleProductActive = useDemoStore((s) => s.toggleProductActive)
  const addClient = useDemoStore((s) => s.addClient)
  const updateClient = useDemoStore((s) => s.updateClient)
  const toggleClientActive = useDemoStore((s) => s.toggleClientActive)
  const addCustomFieldSchema = useDemoStore((s) => s.addCustomFieldSchema)
  const updateCustomFieldSchema = useDemoStore((s) => s.updateCustomFieldSchema)
  const toggleCustomFieldSchemaActive = useDemoStore((s) => s.toggleCustomFieldSchemaActive)
  const deleteCustomFieldSchema = useDemoStore((s) => s.deleteCustomFieldSchema)

  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)

  // Product table filter & pagination
  const [prodSearch, setProdSearch] = useState("")
  const [prodStatus, setProdStatus] = useState("ALL")
  const [prodPage, setProdPage] = useState(1)
  const [prodPageSize, setProdPageSize] = useState(5)

  // Client table filter & pagination
  const [cliSearch, setCliSearch] = useState("")
  const [cliStatus, setCliStatus] = useState("ALL")
  const [cliPage, setCliPage] = useState(1)
  const [cliPageSize, setCliPageSize] = useState(5)

  // Schema table filter & pagination
  const [scSearch, setScSearch] = useState("")
  const [scEntityFilter, setScEntityFilter] = useState("ALL")
  const [scTypeFilter, setScTypeFilter] = useState("ALL")
  const [scPage, setScPage] = useState(1)
  const [scPageSize, setScPageSize] = useState(5)

  // Product modal CRUD
  const [prodModalOpen, setProdModalOpen] = useState(false)
  const [editingProd, setEditingProd] = useState<Product | null>(null)
  const [sku, setSku] = useState("")
  const [barcode, setBarcode] = useState("")
  const [name, setName] = useState("")
  const [unit, setUnit] = useState("件")
  const [price, setPrice] = useState("")
  const [prodCustomFields, setProdCustomFields] = useState<Record<string, string>>({})
  const [confirmProdToggle, setConfirmProdToggle] = useState<Product | null>(null)

  // Client modal CRUD
  const [cliModalOpen, setCliModalOpen] = useState(false)
  const [editingCli, setEditingCli] = useState<Client | null>(null)
  const [cliCode, setCliCode] = useState("")
  const [cliName, setCliName] = useState("")
  const [cliPhone, setCliPhone] = useState("")
  const [cliCustomFields, setCliCustomFields] = useState<Record<string, string>>({})
  const [confirmCliToggle, setConfirmCliToggle] = useState<Client | null>(null)

  // Schema modal CRUD (COMPLETE FIELDS)
  const [schemaModalOpen, setSchemaModalOpen] = useState(false)
  const [editingSchema, setEditingSchema] = useState<CustomFieldSchema | null>(null)
  const [scKey, setScKey] = useState("")
  const [scLabel, setScLabel] = useState("")
  const [scEntity, setScEntity] = useState<"product" | "client">("product")
  const [scType, setScType] = useState<CustomFieldSchema["type"]>("string")
  const [scEnumText, setScEnumText] = useState("")
  const [scRequired, setScRequired] = useState(false)
  const [scDefault, setScDefault] = useState("")
  const [scFilterable, setScFilterable] = useState(true)
  const [scShowInPos, setScShowInPos] = useState(false)
  const [scIndustryTag, setScIndustryTag] = useState("珠寶業")
  const [confirmDeleteSchema, setConfirmDeleteSchema] = useState<CustomFieldSchema | null>(null)

  const activeProductSchemas = schemas.filter((s) => s.active && s.entity === "product")
  const activeClientSchemas = schemas.filter((s) => s.active && s.entity === "client")

  const resolveFieldLabel = (entity: "product" | "client", key: string) => {
    const sc = schemas.find((s) => s.entity === entity && s.key === key)
    return sc?.label?.trim() ? sc.label : key
  }

  const resolveFieldValue = (entity: "product" | "client", key: string, val: string) => {
    const sc = schemas.find((s) => s.entity === entity && s.key === key)
    if (sc?.type === "boolean") return val === "true" ? "是" : "否"
    return val
  }

  const filteredProducts = products.filter((p) => {
    const q = prodSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      p.sku.toLowerCase().includes(q) ||
      p.barcode.includes(q) ||
      p.name.toLowerCase().includes(q) ||
      Object.values(p.customFields).some((v) => v.toLowerCase().includes(q))
    const matchStatus =
      prodStatus === "ALL" ||
      (prodStatus === "ACTIVE" && p.active) ||
      (prodStatus === "INACTIVE" && !p.active)
    return matchSearch && matchStatus
  })
  const prodRows = paginate(filteredProducts, prodPage, prodPageSize)

  const filteredClients = clients.filter((c) => {
    const q = cliSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      c.code.toLowerCase().includes(q) ||
      c.name.toLowerCase().includes(q) ||
      c.phone.toLowerCase().includes(q) ||
      Object.values(c.customFields).some((v) => v.toLowerCase().includes(q))
    const matchStatus =
      cliStatus === "ALL" ||
      (cliStatus === "ACTIVE" && c.active) ||
      (cliStatus === "INACTIVE" && !c.active)
    return matchSearch && matchStatus
  })
  const cliRows = paginate(filteredClients, cliPage, cliPageSize)

  const filteredSchemas = schemas.filter((sc) => {
    const q = scSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      sc.key.toLowerCase().includes(q) ||
      sc.label.toLowerCase().includes(q) ||
      sc.industryTag.toLowerCase().includes(q)
    const matchEntity = scEntityFilter === "ALL" || sc.entity === scEntityFilter
    const matchType = scTypeFilter === "ALL" || sc.type === scTypeFilter
    return matchSearch && matchEntity && matchType
  })
  const schemaRows = paginate(filteredSchemas, scPage, scPageSize)

  const openCreateProd = () => {
    setEditingProd(null)
    setSku("")
    setBarcode("")
    setName("")
    setUnit("件")
    setPrice("")
    const defaults: Record<string, string> = {}
    activeProductSchemas.forEach((sc) => {
      if (sc.defaultValue) defaults[sc.key] = sc.defaultValue
    })
    setProdCustomFields(defaults)
    setProdModalOpen(true)
  }

  const openEditProd = (p: Product) => {
    setEditingProd(p)
    setSku(p.sku)
    setBarcode(p.barcode)
    setName(p.name)
    setUnit(p.unit)
    setPrice(String(p.price))
    setProdCustomFields({ ...p.customFields })
    setProdModalOpen(true)
  }

  const handleProdSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const cleanFields: Record<string, string> = {}
    for (const [k, v] of Object.entries(prodCustomFields)) {
      if (v.trim() !== "") cleanFields[k] = v.trim()
    }
    const res = editingProd
      ? updateProduct(editingProd.id, {
          sku,
          barcode,
          name,
          unit,
          price: Number(price),
          customFields: cleanFields,
        })
      : addProduct({ sku, barcode, name, unit, price: Number(price), customFields: cleanFields })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setProdModalOpen(false)
  }

  const openCreateCli = () => {
    setEditingCli(null)
    setCliCode("")
    setCliName("")
    setCliPhone("")
    const defaults: Record<string, string> = {}
    activeClientSchemas.forEach((sc) => {
      if (sc.defaultValue) defaults[sc.key] = sc.defaultValue
    })
    setCliCustomFields(defaults)
    setCliModalOpen(true)
  }

  const openEditCli = (c: Client) => {
    setEditingCli(c)
    setCliCode(c.code)
    setCliName(c.name)
    setCliPhone(c.phone)
    setCliCustomFields({ ...c.customFields })
    setCliModalOpen(true)
  }

  const handleCliSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const cleanFields: Record<string, string> = {}
    for (const [k, v] of Object.entries(cliCustomFields)) {
      if (v.trim() !== "") cleanFields[k] = v.trim()
    }
    const res = editingCli
      ? updateClient(editingCli.id, { name: cliName, phone: cliPhone, customFields: cleanFields })
      : addClient({ code: cliCode, name: cliName, phone: cliPhone, customFields: cleanFields })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setCliModalOpen(false)
  }

  const openCreateSchema = () => {
    setEditingSchema(null)
    setScKey("")
    setScLabel("")
    setScEntity("product")
    setScType("string")
    setScEnumText("")
    setScRequired(false)
    setScDefault("")
    setScFilterable(true)
    setScShowInPos(true)
    setScIndustryTag("中醫診所")
    setSchemaModalOpen(true)
  }

  const openEditSchema = (sc: CustomFieldSchema) => {
    setEditingSchema(sc)
    setScKey(sc.key)
    setScLabel(sc.label)
    setScEntity(sc.entity)
    setScType(sc.type)
    setScEnumText(sc.enumOptions.join(", "))
    setScRequired(sc.required)
    setScDefault(sc.defaultValue)
    setScFilterable(sc.filterable)
    setScShowInPos(sc.showInPos)
    setScIndustryTag(sc.industryTag)
    setSchemaModalOpen(true)
  }

  const handleSchemaSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const enumOptions =
      scType === "enum"
        ? scEnumText
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean)
        : []
    const res = editingSchema
      ? updateCustomFieldSchema(editingSchema.key, {
          label: scLabel.trim(),
          entity: scEntity,
          type: scType,
          enumOptions,
          required: scRequired,
          defaultValue: scDefault.trim(),
          filterable: scFilterable,
          showInPos: scShowInPos,
          industryTag: scIndustryTag.trim() || "通用",
        })
      : addCustomFieldSchema({
          key: scKey,
          label: scLabel,
          entity: scEntity,
          type: scType,
          enumOptions,
          required: scRequired,
          defaultValue: scDefault.trim(),
          filterable: scFilterable,
          showInPos: scShowInPos,
          industryTag: scIndustryTag.trim() || "通用",
        })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setSchemaModalOpen(false)
  }

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-bold">商品目錄、客戶主檔與 Custom Fields（CRUD）</h1>
        <p className="text-sm text-[var(--color-text-secondary)]">
          M03-catalog · 完整新增／編輯／軟刪除停用管理；註冊新 Custom Field Schema 後，商品／客戶表單與 POS 顯示即時動態聯動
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

      <Tabs defaultValue="products">
        <TabsList>
          <TabsTrigger value="products">商品目錄 ({products.length})</TabsTrigger>
          <TabsTrigger value="clients">客戶主檔 ({clients.length})</TabsTrigger>
          <TabsTrigger value="schemas">Custom Fields Schema ({schemas.length})</TabsTrigger>
        </TabsList>

        <TabsContent value="products" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={prodSearch}
                onSearchChange={(v) => {
                  setProdSearch(v)
                  setProdPage(1)
                }}
                searchPlaceholder="搜尋 SKU、條碼、商品名稱或 Custom Fields..."
                hasActiveFilters={Boolean(prodSearch || prodStatus !== "ALL")}
                onResetFilters={() => {
                  setProdSearch("")
                  setProdStatus("ALL")
                  setProdPage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={prodStatus}
                    onChange={(e) => {
                      setProdStatus(e.target.value)
                      setProdPage(1)
                    }}
                  >
                    <option value="ALL">全部狀態</option>
                    <option value="ACTIVE">販售中（啟用）</option>
                    <option value="INACTIVE">已軟刪除停用</option>
                  </select>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateProd}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    新增商品
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>SKU / 條碼</TableHead>
                    <TableHead>商品名稱</TableHead>
                    <TableHead className="text-right">售價 (HKD)</TableHead>
                    <TableHead>Custom Fields</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {prodRows.map((p) => (
                    <TableRow key={p.id} className={p.active ? "" : "opacity-60"}>
                      <TableCell>
                        <div className="font-mono-code text-xs font-semibold">{p.sku}</div>
                        <div className="font-mono-code text-[11px] text-[var(--color-text-secondary)]">{p.barcode}</div>
                      </TableCell>
                      <TableCell className="font-medium text-sm">{p.name}</TableCell>
                      <TableCell className="text-right tabular-nums font-mono-code font-semibold">
                        HK${p.price.toFixed(2)}
                      </TableCell>
                      <TableCell>
                        <div className="flex flex-wrap gap-1">
                          {Object.entries(p.customFields)
                            .filter(([, v]) => v)
                            .map(([k, v]) => (
                              <Badge key={k} title={`Key: ${k}`} variant="secondary" className="text-[11px]">
                                {resolveFieldLabel("product", k)}: {resolveFieldValue("product", k, v)}
                              </Badge>
                            ))}
                          {Object.values(p.customFields).filter(Boolean).length === 0 && (
                            <span className="text-xs text-[var(--color-text-muted)]">—</span>
                          )}
                        </div>
                      </TableCell>
                      <TableCell>
                        <Badge variant={p.active ? "outline" : "destructive"} className="text-[11px]">
                          {p.active ? "啟用" : "已停用"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditProd(p)}>
                            <Pencil className="h-3 w-3" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className={`h-7 px-2 text-xs gap-1 ${p.active ? "text-red-600" : "text-emerald-700"}`}
                            onClick={() => setConfirmProdToggle(p)}
                          >
                            <Power className="h-3 w-3" />
                            {p.active ? "停用" : "恢復"}
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={prodPage}
                pageSize={prodPageSize}
                totalItems={filteredProducts.length}
                onPageChange={setProdPage}
                onPageSizeChange={setProdPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="clients" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={cliSearch}
                onSearchChange={(v) => {
                  setCliSearch(v)
                  setCliPage(1)
                }}
                searchPlaceholder="搜尋客戶編號、姓名、電話或 Custom Fields..."
                hasActiveFilters={Boolean(cliSearch || cliStatus !== "ALL")}
                onResetFilters={() => {
                  setCliSearch("")
                  setCliStatus("ALL")
                  setCliPage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={cliStatus}
                    onChange={(e) => {
                      setCliStatus(e.target.value)
                      setCliPage(1)
                    }}
                  >
                    <option value="ALL">全部狀態</option>
                    <option value="ACTIVE">啟用</option>
                    <option value="INACTIVE">已停用（軟刪除）</option>
                  </select>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateCli}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    新增客戶
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>客戶編號</TableHead>
                    <TableHead>姓名</TableHead>
                    <TableHead>聯絡電話</TableHead>
                    <TableHead>Custom Fields</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {cliRows.map((c) => (
                    <TableRow key={c.id} className={c.active ? "" : "opacity-60"}>
                      <TableCell className="font-mono-code text-xs font-semibold">{c.code}</TableCell>
                      <TableCell className="font-medium text-sm">{c.name}</TableCell>
                      <TableCell className="font-mono-code text-xs">{c.phone}</TableCell>
                      <TableCell className="text-xs">
                        <div className="flex flex-wrap gap-1">
                          {Object.entries(c.customFields)
                            .filter(([, v]) => v)
                            .map(([k, v]) => (
                              <Badge key={k} title={`Key: ${k}`} variant="secondary" className="text-[11px]">
                                {resolveFieldLabel("client", k)}: {resolveFieldValue("client", k, v)}
                              </Badge>
                            ))}
                          {Object.values(c.customFields).filter(Boolean).length === 0 && "—"}
                        </div>
                      </TableCell>
                      <TableCell>
                        <Badge variant={c.active ? "outline" : "destructive"} className="text-[11px]">
                          {c.active ? "啟用" : "軟刪除停用"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditCli(c)}>
                            <Pencil className="h-3 w-3" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className={`h-7 px-2 text-xs gap-1 ${c.active ? "text-red-600" : "text-emerald-700"}`}
                            onClick={() => setConfirmCliToggle(c)}
                          >
                            <Power className="h-3 w-3" />
                            {c.active ? "停用" : "恢復"}
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={cliPage}
                pageSize={cliPageSize}
                totalItems={filteredClients.length}
                onPageChange={setCliPage}
                onPageSizeChange={setCliPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="schemas" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={scSearch}
                onSearchChange={(v) => {
                  setScSearch(v)
                  setScPage(1)
                }}
                searchPlaceholder="搜尋欄位 Key、顯示名稱或行業標籤..."
                hasActiveFilters={Boolean(scSearch || scEntityFilter !== "ALL" || scTypeFilter !== "ALL")}
                onResetFilters={() => {
                  setScSearch("")
                  setScEntityFilter("ALL")
                  setScTypeFilter("ALL")
                  setScPage(1)
                }}
                filters={
                  <>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={scEntityFilter}
                      onChange={(e) => {
                        setScEntityFilter(e.target.value)
                        setScPage(1)
                      }}
                    >
                      <option value="ALL">全部掛載實體</option>
                      <option value="product">商品 (product)</option>
                      <option value="client">客戶 (client)</option>
                    </select>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={scTypeFilter}
                      onChange={(e) => {
                        setScTypeFilter(e.target.value)
                        setScPage(1)
                      }}
                    >
                      <option value="ALL">全部資料型別</option>
                      <option value="string">字串 (string)</option>
                      <option value="number">數值 (number)</option>
                      <option value="boolean">布林 (boolean)</option>
                      <option value="date">日期 (date)</option>
                      <option value="enum">枚舉 (enum)</option>
                    </select>
                  </>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateSchema}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    新增 Custom Field Schema
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Key / 顯示名稱</TableHead>
                    <TableHead>掛載實體</TableHead>
                    <TableHead>型別 / 選項 / 預設值</TableHead>
                    <TableHead>驗證與展示旗標</TableHead>
                    <TableHead>行業標籤</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {schemaRows.map((sc) => (
                    <TableRow key={sc.key} className={sc.active ? "" : "opacity-60"}>
                      <TableCell>
                        <div className="font-mono-code text-xs font-semibold">{sc.key}</div>
                        <div className="text-xs text-[var(--color-text-secondary)]">{sc.label}</div>
                      </TableCell>
                      <TableCell>
                        <Badge variant="outline" className="font-mono-code text-[11px]">
                          {sc.entity === "product" ? "商品 (product)" : "客戶 (client)"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-xs">
                        <Badge variant="secondary" className="font-mono-code text-[11px]">{sc.type}</Badge>
                        {sc.type === "enum" && sc.enumOptions.length > 0 && (
                          <div className="mt-1 font-mono-code text-[10px] text-[var(--color-text-secondary)]">
                            選項：{sc.enumOptions.join(" | ")}
                          </div>
                        )}
                        {sc.defaultValue && (
                          <div className="mt-0.5 text-[10px] text-[var(--color-text-muted)]">
                            預設：{sc.defaultValue}
                          </div>
                        )}
                      </TableCell>
                      <TableCell>
                        <div className="flex flex-wrap gap-1">
                          {sc.required && <Badge variant="destructive" className="text-[10px]">必填</Badge>}
                          {sc.filterable && <Badge variant="outline" className="text-[10px]">GIN 可篩選</Badge>}
                          {sc.showInPos && (
                            <Badge className="bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] text-[10px]">
                              POS 顯示
                            </Badge>
                          )}
                          {!sc.active && <Badge variant="secondary" className="text-[10px]">已停用</Badge>}
                        </div>
                      </TableCell>
                      <TableCell>
                        <Badge variant="secondary" className="text-[11px]">{sc.industryTag}</Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditSchema(sc)}>
                            <Pencil className="h-3 w-3" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className="h-8 px-2.5 text-xs font-medium gap-1.5"
                            onClick={() => setMsg({ ok: true, text: toggleCustomFieldSchemaActive(sc.key).message })}
                          >
                            <Power className="h-3 w-3" />
                            {sc.active ? "停用" : "啟用"}
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className="h-7 px-2 text-xs text-red-600"
                            onClick={() => setConfirmDeleteSchema(sc)}
                          >
                            <Trash2 className="h-3 w-3" />
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={scPage}
                pageSize={scPageSize}
                totalItems={filteredSchemas.length}
                onPageChange={setScPage}
                onPageSizeChange={setScPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>

      {/* Schema Create / Edit Dialog (FULL ERP SPEC) */}
      <Dialog open={schemaModalOpen} onOpenChange={setSchemaModalOpen}>
        <DialogContent className="sm:max-w-2xl max-h-[88vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>
              {editingSchema ? `編輯 Custom Field Schema — ${editingSchema.key}` : "註冊新行業 Custom Field Schema"}
            </DialogTitle>
            <DialogDescription>
              儲存後無須重啟或修改資料表，對應的商品／客戶表單與 POS Terminal 會即時動態生效。
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSchemaSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="text-xs font-medium">欄位 Key（英文小寫／底線）*</label>
                <Input
                  disabled={Boolean(editingSchema)}
                  className="font-mono-code text-xs"
                  value={scKey}
                  onChange={(e) => setScKey(e.target.value)}
                  placeholder="例：herb_dosage"
                />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">顯示名稱 *</label>
                <Input
                  value={scLabel}
                  onChange={(e) => setScLabel(e.target.value)}
                  placeholder="例：中藥煎服劑量"
                />
              </div>
            </div>

            <div className="grid grid-cols-3 gap-2.5">
              <div className="space-y-1">
                <label className="text-xs font-medium">掛載實體 *</label>
                <select
                  className="w-full h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
                  value={scEntity}
                  onChange={(e) => setScEntity(e.target.value as "product" | "client")}
                >
                  <option value="product">商品 (product)</option>
                  <option value="client">客戶 (client)</option>
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">資料型別 *</label>
                <select
                  className="w-full h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 text-xs"
                  value={scType}
                  onChange={(e) => setScType(e.target.value as CustomFieldSchema["type"])}
                >
                  <option value="string">字串 (string)</option>
                  <option value="number">數值 (number)</option>
                  <option value="boolean">布林 (boolean)</option>
                  <option value="date">日期 (date)</option>
                  <option value="enum">枚舉下拉 (enum)</option>
                </select>
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">行業標籤</label>
                <Input
                  value={scIndustryTag}
                  onChange={(e) => setScIndustryTag(e.target.value)}
                  placeholder="珠寶業 / 診所"
                />
              </div>
            </div>

            {scType === "enum" && (
              <div className="space-y-1">
                <label className="text-xs font-medium">枚舉選項（逗號分隔）*</label>
                <Input
                  value={scEnumText}
                  onChange={(e) => setScEnumText(e.target.value)}
                  placeholder="例：輕微, 中度, 嚴重"
                />
              </div>
            )}

            <div className="space-y-1">
              <label className="text-xs font-medium">預設值（選填）</label>
              <Input
                value={scDefault}
                onChange={(e) => setScDefault(e.target.value)}
                placeholder={scType === "boolean" ? "true 或 false" : "新增表單時自動預填"}
              />
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 pt-1 text-xs">
              <label className="flex items-center gap-2 rounded-[var(--radius-sm)] border p-2">
                <input type="checkbox" checked={scRequired} onChange={(e) => setScRequired(e.target.checked)} />
                <span>必填驗證 (422)</span>
              </label>
              <label className="flex items-center gap-2 rounded-[var(--radius-sm)] border p-2">
                <input type="checkbox" checked={scFilterable} onChange={(e) => setScFilterable(e.target.checked)} />
                <span>建立 GIN 篩選索引</span>
              </label>
              <label className="flex items-center gap-2 rounded-[var(--radius-sm)] border p-2">
                <input type="checkbox" checked={scShowInPos} onChange={(e) => setScShowInPos(e.target.checked)} />
                <span>顯示於 POS 畫面</span>
              </label>
            </div>

            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setSchemaModalOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingSchema ? "儲存 Schema" : "建立並立即生效"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Schema Delete Confirm */}
      <Dialog open={Boolean(confirmDeleteSchema)} onOpenChange={() => setConfirmDeleteSchema(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認移除 Custom Field Schema？</DialogTitle>
            <DialogDescription>
              移除定義「{confirmDeleteSchema?.label} ({confirmDeleteSchema?.key})」後，表單將不再渲染此欄位（建議若已有歷史資料可優先使用「停用」）。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmDeleteSchema(null)}>取消</Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (confirmDeleteSchema) {
                  setMsg({ ok: true, text: deleteCustomFieldSchema(confirmDeleteSchema.key).message })
                }
                setConfirmDeleteSchema(null)
              }}
            >
              確認移除
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Product Create / Edit Dialog (DYNAMIC CUSTOM FIELDS) */}
      <Dialog open={prodModalOpen} onOpenChange={setProdModalOpen}>
        <DialogContent className="sm:max-w-2xl max-h-[88vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{editingProd ? `編輯商品 — ${editingProd.sku}` : "新增商品"}</DialogTitle>
            <DialogDescription>下方自定義欄位完全依已啟用的 `product` Schema 動態生成並驗證。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleProdSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <label className="text-xs font-medium">SKU *</label>
                <Input value={sku} onChange={(e) => setSku(e.target.value)} placeholder="JWL-009" />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">條碼 *</label>
                <Input value={barcode} onChange={(e) => setBarcode(e.target.value)} placeholder="4890001000080" />
              </div>
            </div>
            <div className="space-y-1">
              <label className="text-xs font-medium">商品名稱 *</label>
              <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="商品名稱" />
            </div>
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <label className="text-xs font-medium">售價 (HKD) *</label>
                <Input type="number" step="0.01" value={price} onChange={(e) => setPrice(e.target.value)} />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">單位</label>
                <Input value={unit} onChange={(e) => setUnit(e.target.value)} />
              </div>
            </div>

            <DynamicCustomFieldInputs
              schemas={activeProductSchemas}
              values={prodCustomFields}
              onChange={(k, v) => setProdCustomFields((prev) => ({ ...prev, [k]: v }))}
            />

            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setProdModalOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingProd ? "儲存修改" : "建立商品"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Product Soft Delete Confirm */}
      <Dialog open={Boolean(confirmProdToggle)} onOpenChange={() => setConfirmProdToggle(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認{confirmProdToggle?.active ? "軟刪除停用" : "恢復啟用"}商品？</DialogTitle>
            <DialogDescription>
              {confirmProdToggle?.active
                ? `停用「${confirmProdToggle.name}」後將從 POS 收銀清單下架，但既有庫存流水與歷史銷售單完整保留。`
                : `恢復啟用「${confirmProdToggle?.name}」後將重新出現在 POS 收銀清單。`}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmProdToggle(null)}>取消</Button>
            <Button
              variant={confirmProdToggle?.active ? "destructive" : "default"}
              onClick={() => {
                if (confirmProdToggle) {
                  const res = toggleProductActive(confirmProdToggle.id)
                  setMsg({ ok: res.ok, text: res.message })
                }
                setConfirmProdToggle(null)
              }}
            >
              確認
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Client Create / Edit Dialog (DYNAMIC CUSTOM FIELDS) */}
      <Dialog open={cliModalOpen} onOpenChange={setCliModalOpen}>
        <DialogContent className="sm:max-w-2xl max-h-[88vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{editingCli ? `編輯客戶 — ${editingCli.code}` : "新增客戶"}</DialogTitle>
            <DialogDescription>下方自定義欄位完全依已啟用的 `client` Schema 動態生成並驗證。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleCliSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <label className="text-xs font-medium">客戶編號 *</label>
                <Input disabled={Boolean(editingCli)} value={cliCode} onChange={(e) => setCliCode(e.target.value)} placeholder="C-1006" />
              </div>
              <div className="space-y-1">
                <label className="text-xs font-medium">聯絡電話</label>
                <Input value={cliPhone} onChange={(e) => setCliPhone(e.target.value)} placeholder="9123-0000" />
              </div>
            </div>
            <div className="space-y-1">
              <label className="text-xs font-medium">姓名 *</label>
              <Input value={cliName} onChange={(e) => setCliName(e.target.value)} />
            </div>

            <DynamicCustomFieldInputs
              schemas={activeClientSchemas}
              values={cliCustomFields}
              onChange={(k, v) => setCliCustomFields((prev) => ({ ...prev, [k]: v }))}
            />

            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setCliModalOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingCli ? "儲存變更" : "建立客戶"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Client Soft Delete Confirm */}
      <Dialog open={Boolean(confirmCliToggle)} onOpenChange={() => setConfirmCliToggle(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認{confirmCliToggle?.active ? "軟刪除停用" : "恢復啟用"}客戶？</DialogTitle>
            <DialogDescription>
              客戶採用軟刪除保護，停用後歷史銷售訂單仍可完整追溯客戶名稱與聯絡資料。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmCliToggle(null)}>取消</Button>
            <Button
              variant={confirmCliToggle?.active ? "destructive" : "default"}
              onClick={() => {
                if (confirmCliToggle) {
                  const res = toggleClientActive(confirmCliToggle.id)
                  setMsg({ ok: res.ok, text: res.message })
                }
                setConfirmCliToggle(null)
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
