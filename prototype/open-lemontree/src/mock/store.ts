import { create } from "zustand"
import { persist } from "zustand/middleware"
import {
  createSeedState,
  type Account,
  type CustomFieldSchema,
  type FifoCostLayer,
  type IdentityUser,
  type JournalLine,
  type PluginConfig,
  type PosOrder,
  type PosOrderItem,
  type PurchaseOrderItem,
  type RoleDefinition,
  type SeedState,
  type StoreLocation,
  type Supplier,
} from "./db"

function nowTimestamp(): string {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, "0")
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
}

function nowTimeOnly(): string {
  return nowTimestamp().slice(11)
}

function makeId(prefix: string): string {
  return `${prefix}-${Math.floor(1000 + Math.random() * 9000)}`
}

export function computeStockBalance(
  stockLedger: SeedState["stockLedger"],
  warehouseId: string,
  productId: string,
): number {
  return stockLedger.reduce((sum, entry) => {
    if (entry.warehouseId !== warehouseId || entry.productId !== productId) return sum
    return sum + (entry.direction === "in" ? entry.quantity : -entry.quantity)
  }, 0)
}

export function computeInventoryValuation(
  fifoLayers: FifoCostLayer[],
  warehouseId?: string,
  productId?: string,
) {
  let qty = 0
  let value = 0
  for (const layer of fifoLayers) {
    if (layer.remainingQty <= 0) continue
    if (warehouseId && layer.warehouseId !== warehouseId) continue
    if (productId && layer.productId !== productId) continue
    qty += layer.remainingQty
    value += layer.remainingQty * layer.unitCost
  }
  const totalValue = Number(value.toFixed(2))
  const avgUnitCost = qty > 0 ? Number((totalValue / qty).toFixed(2)) : 0
  return { qty, totalValue, avgUnitCost }
}

/**
 * Pure FIFO consumption helper: consumes oldest remaining layers first.
 * Returns updated layers, exact consumed totalCost, and detailed consumed chunks (for transfer / COGS trace).
 */
function consumeFifoLayers(
  layers: FifoCostLayer[],
  warehouseId: string,
  productId: string,
  qtyNeeded: number,
  fallbackUnitCost = 0,
): {
  nextLayers: FifoCostLayer[]
  totalCost: number
  consumedChunks: { layerId: string; qty: number; unitCost: number }[]
} {
  const cloned = layers.map((l) => ({ ...l }))
  const matching = cloned
    .filter((l) => l.warehouseId === warehouseId && l.productId === productId && l.remainingQty > 0)
    .sort((a, b) => a.receivedAt.localeCompare(b.receivedAt) || a.id.localeCompare(b.id))

  let remainingToTake = qtyNeeded
  let totalCost = 0
  const consumedChunks: { layerId: string; qty: number; unitCost: number }[] = []

  for (const layer of matching) {
    if (remainingToTake <= 0) break
    const take = Math.min(layer.remainingQty, remainingToTake)
    layer.remainingQty -= take
    remainingToTake -= take
    totalCost += take * layer.unitCost
    consumedChunks.push({ layerId: layer.id, qty: take, unitCost: layer.unitCost })
  }

  // If warehouse allows negative stock and layers ran out, value overflow at fallbackUnitCost
  if (remainingToTake > 0 && fallbackUnitCost > 0) {
    totalCost += remainingToTake * fallbackUnitCost
    consumedChunks.push({ layerId: "NEG-OVERFLOW", qty: remainingToTake, unitCost: fallbackUnitCost })
  }

  return {
    nextLayers: cloned,
    totalCost: Number(totalCost.toFixed(2)),
    consumedChunks,
  }
}

export interface TrialBalanceRow {
  rowKey: string
  code: string
  name: string
  type: Account["type"]
  active: boolean
  partyType?: "client" | "supplier"
  partyId?: string
  partyName?: string
  debit: number
  credit: number
  net: number
}

export function computeTrialBalance(
  accounts: SeedState["accounts"],
  journalEntries: SeedState["journalEntries"],
) {
  const rows: TrialBalanceRow[] = []

  for (const acc of accounts) {
    if (acc.requiresParty) {
      // Split AR (1101) per Client and AP (2001) per Supplier!
      const partyBuckets = new Map<
        string,
        { partyType: "client" | "supplier"; partyId: string; partyName: string; debit: number; credit: number }
      >()

      for (const je of journalEntries) {
        for (const line of je.lines) {
          if (line.accountCode !== acc.code) continue
          const pid = line.partyId ?? "UNASSIGNED"
          const ptype = line.partyType ?? acc.requiresParty
          const pname = line.partyName ?? (ptype === "client" ? "未指定客戶" : "未指定供應商")
          const bucket = partyBuckets.get(pid) ?? {
            partyType: ptype,
            partyId: pid,
            partyName: pname,
            debit: 0,
            credit: 0,
          }
          if (line.side === "debit") bucket.debit += line.amount
          else bucket.credit += line.amount
          partyBuckets.set(pid, bucket)
        }
      }

      if (partyBuckets.size === 0) {
        rows.push({
          rowKey: acc.code,
          code: acc.code,
          name: acc.name,
          type: acc.type,
          active: acc.active,
          partyType: acc.requiresParty,
          partyName: acc.requiresParty === "client" ? "（暫無客戶往來餘額）" : "（暫無供應商往來餘額）",
          debit: 0,
          credit: 0,
          net: 0,
        })
      } else {
        for (const [pid, b] of partyBuckets.entries()) {
          const debit = Number(b.debit.toFixed(2))
          const credit = Number(b.credit.toFixed(2))
          rows.push({
            rowKey: `${acc.code}:${pid}`,
            code: acc.code,
            name: acc.name,
            type: acc.type,
            active: acc.active,
            partyType: b.partyType,
            partyId: b.partyId,
            partyName: b.partyName,
            debit,
            credit,
            net: Number((debit - credit).toFixed(2)),
          })
        }
      }
    } else {
      let debit = 0
      let credit = 0
      for (const je of journalEntries) {
        for (const line of je.lines) {
          if (line.accountCode === acc.code) {
            if (line.side === "debit") debit += line.amount
            else credit += line.amount
          }
        }
      }
      const d = Number(debit.toFixed(2))
      const c = Number(credit.toFixed(2))
      rows.push({
        rowKey: acc.code,
        code: acc.code,
        name: acc.name,
        type: acc.type,
        active: acc.active,
        debit: d,
        credit: c,
        net: Number((d - c).toFixed(2)),
      })
    }
  }

  const totalDebit = Number(rows.reduce((s, r) => s + r.debit, 0).toFixed(2))
  const totalCredit = Number(rows.reduce((s, r) => s + r.credit, 0).toFixed(2))
  return { rows, totalDebit, totalCredit, balanced: totalDebit === totalCredit }
}

export function computeDailyPosSummary(orders: PosOrder[]) {
  let grossSales = 0
  let totalDiscount = 0
  let refundTotal = 0
  let refundedCount = 0
  let totalCogs = 0
  let refundedCogs = 0

  const byPayment = {
    cash: { label: "現金", accountCode: "1001", gross: 0, refund: 0, net: 0, count: 0 },
    card: { label: "銀行／電子支付", accountCode: "1002", gross: 0, refund: 0, net: 0, count: 0 },
    ar: { label: "應收帳款", accountCode: "1101", gross: 0, refund: 0, net: 0, count: 0 },
  }

  for (const o of orders) {
    grossSales += o.total
    totalDiscount += o.discount
    totalCogs += o.totalCogs ?? 0
    const bucket = byPayment[o.paymentMethod]
    bucket.gross += o.total
    bucket.count += 1
    if (o.status === "refunded") {
      refundTotal += o.total
      refundedCogs += o.totalCogs ?? 0
      refundedCount += 1
      bucket.refund += o.total
    }
  }

  for (const key of ["cash", "card", "ar"] as const) {
    byPayment[key].gross = Number(byPayment[key].gross.toFixed(2))
    byPayment[key].refund = Number(byPayment[key].refund.toFixed(2))
    byPayment[key].net = Number((byPayment[key].gross - byPayment[key].refund).toFixed(2))
  }

  const roundedGross = Number(grossSales.toFixed(2))
  const roundedRefund = Number(refundTotal.toFixed(2))
  const netRevenue = Number((roundedGross - roundedRefund).toFixed(2))
  const netCogs = Number((totalCogs - refundedCogs).toFixed(2))
  const grossProfit = Number((netRevenue - netCogs).toFixed(2))

  return {
    orderCount: orders.length,
    refundedCount,
    grossSales: roundedGross,
    totalDiscount: Number(totalDiscount.toFixed(2)),
    refundTotal: roundedRefund,
    netRevenue,
    netCogs,
    grossProfit,
    byPayment: [byPayment.cash, byPayment.card, byPayment.ar],
  }
}

interface ActionResult {
  ok: boolean
  message: string
  order?: PosOrder
}

interface DemoStore extends SeedState {
  setFontScale: (scale: "normal" | "large" | "xlarge") => void
  setCurrentRole: (role: "Super Admin" | "POS Cashier") => void
  updateCompanyInfo: (companyName: string, storeName: string) => ActionResult
  addUser: (input: Omit<IdentityUser, "id" | "active">) => ActionResult
  updateUser: (id: string, patch: Partial<Omit<IdentityUser, "id">>) => ActionResult
  toggleUserActive: (id: string) => ActionResult
  addRole: (input: Omit<RoleDefinition, "id">) => ActionResult
  updateRole: (id: string, patch: Partial<Omit<RoleDefinition, "id">>) => ActionResult
  deleteRole: (id: string) => ActionResult
  addStore: (input: Omit<StoreLocation, "id" | "active">) => ActionResult
  updateStore: (id: string, patch: Partial<Omit<StoreLocation, "id">>) => ActionResult
  toggleStoreActive: (id: string) => ActionResult
  addCustomFieldSchema: (schema: Omit<CustomFieldSchema, "active">) => ActionResult
  updateCustomFieldSchema: (key: string, patch: Partial<Omit<CustomFieldSchema, "key">>) => ActionResult
  toggleCustomFieldSchemaActive: (key: string) => ActionResult
  deleteCustomFieldSchema: (key: string) => ActionResult
  addProduct: (input: {
    sku: string
    barcode: string
    name: string
    unit: string
    price: number
    customFields: Record<string, string>
  }) => ActionResult
  updateProduct: (
    id: string,
    patch: { sku: string; barcode: string; name: string; unit: string; price: number; customFields: Record<string, string> },
  ) => ActionResult
  toggleProductActive: (id: string) => ActionResult
  addClient: (input: { code: string; name: string; phone: string; customFields: Record<string, string> }) => ActionResult
  updateClient: (id: string, patch: { name: string; phone: string; customFields: Record<string, string> }) => ActionResult
  toggleClientActive: (id: string) => ActionResult
  addSupplier: (input: Omit<Supplier, "id" | "active">) => ActionResult
  updateSupplier: (id: string, patch: Partial<Omit<Supplier, "id">>) => ActionResult
  toggleSupplierActive: (id: string) => ActionResult
  createPurchaseOrder: (input: {
    supplierId: string
    warehouseId: string
    paymentMethod: "ap" | "bank" | "cash"
    items: PurchaseOrderItem[]
    note: string
  }) => ActionResult
  returnPurchaseOrder: (poId: string) => ActionResult
  importCsvOpeningBatch: () => ActionResult
  addWarehouse: (input: { code: string; name: string; allowNegative: boolean }) => ActionResult
  updateWarehouse: (id: string, patch: { name: string; allowNegative: boolean }) => ActionResult
  toggleWarehouseActive: (id: string) => ActionResult
  toggleWarehouseNegative: (id: string) => ActionResult
  postStockMovement: (input: {
    warehouseId: string
    productId: string
    direction: "in" | "out"
    quantity: number
    unitCost?: number
    note: string
  }) => ActionResult
  transferStock: (input: {
    fromWarehouseId: string
    toWarehouseId: string
    productId: string
    quantity: number
    note?: string
  }) => ActionResult
  addAccount: (input: Omit<Account, "active">) => ActionResult
  updateAccount: (code: string, name: string) => ActionResult
  toggleAccountActive: (code: string) => ActionResult
  postManualJournal: (input: {
    memo: string
    lines: JournalLine[]
  }) => ActionResult
  reverseJournalEntry: (entryId: string) => ActionResult
  posCheckout: (input: {
    clientId: string
    warehouseId: string
    items: PosOrderItem[]
    discount: number
    paymentMethod: "cash" | "card" | "ar"
    idempotencyKey: string
  }) => ActionResult
  posReturn: (orderId: string) => ActionResult
  addPlugin: (input: Omit<PluginConfig, "id" | "hmacSecret" | "active">) => ActionResult
  updatePlugin: (id: string, patch: { name: string; endpointUrl: string; active: boolean }) => ActionResult
  deletePlugin: (id: string) => ActionResult
  retryWebhook: (deliveryId: string) => ActionResult
  setEnterpriseMode: (mode: "EE" | "CE" | "EXPIRED") => void
  runCliCommand: (channel: "deploy" | "plugin", preset: string) => void
  reset: () => void
}

export const useDemoStore = create<DemoStore>()(
  persist(
    (set, get) => ({
      ...createSeedState(),

      setFontScale: (scale) =>
        set((s) => ({ uiPrefs: { ...s.uiPrefs, fontScale: scale } })),

      setCurrentRole: (role) => set({ currentRole: role }),

      updateCompanyInfo: (companyName, storeName) => {
        if (!companyName.trim() || !storeName.trim()) {
          return { ok: false, message: "公司名稱與門店名稱不可為空" }
        }
        const ts = nowTimestamp()
        set((s) => ({
          setup: { ...s.setup, companyName: companyName.trim(), storeName: storeName.trim() },
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "ORG_UPDATED",
                    entityType: "organization",
                    entityId: "ORG-001",
                    summary: `更新組織設定：${companyName.trim()} / ${storeName.trim()}`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        }))
        return { ok: true, message: "組織設定已更新並持久化" }
      },

      addUser: (input) => {
        const s = get()
        if (!input.name.trim() || !input.email.trim()) {
          return { ok: false, message: "請填寫員工姓名與 Email" }
        }
        if (s.users.some((u) => u.email.toLowerCase() === input.email.trim().toLowerCase())) {
          return { ok: false, message: "HTTP 409：此 Email 帳號已存在" }
        }
        const id = makeId("USR")
        const ts = nowTimestamp()
        set({
          users: [{ ...input, id, name: input.name.trim(), email: input.email.trim(), active: true }, ...s.users],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "USER_CREATED",
                    entityType: "user",
                    entityId: id,
                    summary: `新增員工 ${input.name.trim()}（${input.role}）`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `已新增員工帳號 ${input.name.trim()} (${id})` }
      },

      updateUser: (id, patch) => {
        const s = get()
        const ts = nowTimestamp()
        set({
          users: s.users.map((u) => (u.id === id ? { ...u, ...patch } : u)),
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "USER_UPDATED",
                    entityType: "user",
                    entityId: id,
                    summary: `更新員工 ${id} 角色／門店倉庫授權範圍`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `員工 ${id} 權限與資料已更新` }
      },

      toggleUserActive: (id) => {
        const s = get()
        const target = s.users.find((u) => u.id === id)
        if (!target) return { ok: false, message: "找不到該員工" }
        const nextActive = !target.active
        set({ users: s.users.map((u) => (u.id === id ? { ...u, active: nextActive } : u)) })
        return { ok: true, message: `已${nextActive ? "啟用" : "停用"}員工帳號 ${target.name}` }
      },

      addRole: ({ name, description, permissions }) => {
        const s = get()
        if (!name.trim()) return { ok: false, message: "角色名稱為必填" }
        if (s.roles.some((r) => r.name.toLowerCase() === name.trim().toLowerCase())) {
          return { ok: false, message: "HTTP 409：此角色名稱已存在" }
        }
        if (permissions.length === 0) return { ok: false, message: "HTTP 422：請至少勾選 1 項 RBAC 權限碼" }
        const id = makeId("ROLE")
        const ts = nowTimestamp()
        set({
          roles: [{ id, name: name.trim(), description: description.trim(), permissions }, ...s.roles],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "ROLE_CREATED",
                    entityType: "role",
                    entityId: id,
                    summary: `建立 RBAC 角色「${name.trim()}」（${permissions.length} 項權限）`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `已建立 RBAC 角色「${name.trim()}」(${id})` }
      },

      updateRole: (id, patch) => {
        const s = get()
        const target = s.roles.find((r) => r.id === id)
        if (!target) return { ok: false, message: "找不到目標角色" }
        if (patch.permissions && patch.permissions.length === 0) {
          return { ok: false, message: "HTTP 422：角色至少需保留 1 項權限碼" }
        }
        const nextName = patch.name?.trim() || target.name
        const nextPerms = patch.permissions ?? target.permissions
        const ts = nowTimestamp()
        set({
          roles: s.roles.map((r) =>
            r.id === id ? { ...r, ...patch, name: nextName, permissions: nextPerms } : r,
          ),
          // Sync updated role name & permissions to assigned users!
          users: s.users.map((u) =>
            u.role === target.name ? { ...u, role: nextName, permissions: nextPerms } : u,
          ),
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "ROLE_UPDATED",
                    entityType: "role",
                    entityId: id,
                    summary: `更新角色「${nextName}」權限碼並即時同步所屬員工`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `已更新角色「${nextName}」權限並即時套用至所屬員工` }
      },

      deleteRole: (id) => {
        const s = get()
        const target = s.roles.find((r) => r.id === id)
        if (!target) return { ok: false, message: "找不到角色" }
        if (target.isSystem) return { ok: false, message: "HTTP 403：系統內建 Super Admin 角色不可刪除" }
        if (s.users.some((u) => u.role === target.name)) {
          return { ok: false, message: `HTTP 409：仍有員工指派至角色「${target.name}」，請先調整員工角色再刪除` }
        }
        set({ roles: s.roles.filter((r) => r.id !== id) })
        return { ok: true, message: `已刪除角色「${target.name}」` }
      },

      addStore: ({ code, name, address, defaultWarehouseId }) => {
        const s = get()
        if (!code.trim() || !name.trim()) return { ok: false, message: "門店代碼與名稱為必填" }
        const cleanCode = code.trim().toUpperCase()
        if (s.stores.some((st) => st.code === cleanCode)) {
          return { ok: false, message: "HTTP 409：門店代碼已存在" }
        }
        const id = makeId("STR")
        set({
          stores: [
            {
              id,
              code: cleanCode,
              name: name.trim(),
              address: address.trim() || "—",
              defaultWarehouseId: defaultWarehouseId || s.warehouses[0]?.id || "WH-CENTRAL",
              active: true,
            },
            ...s.stores,
          ],
        })
        return { ok: true, message: `已新增門店「${cleanCode} ${name.trim()}」` }
      },

      updateStore: (id, patch) => {
        set((s) => ({
          stores: s.stores.map((st) => (st.id === id ? { ...st, ...patch } : st)),
        }))
        return { ok: true, message: `已更新門店 ${id} 設定` }
      },

      toggleStoreActive: (id) => {
        const s = get()
        const target = s.stores.find((st) => st.id === id)
        if (!target) return { ok: false, message: "找不到門店" }
        const next = !target.active
        set({ stores: s.stores.map((st) => (st.id === id ? { ...st, active: next } : st)) })
        return { ok: true, message: `已${next ? "啟用" : "停用"}門店「${target.name}」` }
      },

      addCustomFieldSchema: (schema) => {
        const s = get()
        const cleanKey = schema.key.trim().toLowerCase().replace(/[^a-z0-9_]/g, "_")
        if (!cleanKey || !schema.label.trim()) {
          return { ok: false, message: "HTTP 422：欄位 Key（英文／底線）與顯示名稱為必填" }
        }
        if (schema.type === "enum" && schema.enumOptions.length === 0) {
          return { ok: false, message: "HTTP 422：選擇 enum 枚舉型別時，必須提供至少 1 個選項" }
        }
        if (s.customFieldSchemas.some((c) => c.key === cleanKey)) {
          return { ok: false, message: `HTTP 409：欄位 Key "${cleanKey}" 已存在` }
        }
        set({
          customFieldSchemas: [
            { ...schema, key: cleanKey, label: schema.label.trim(), active: true },
            ...s.customFieldSchemas,
          ],
        })
        return {
          ok: true,
          message: `已註冊自定義欄位「${schema.label.trim()}」(${cleanKey} · ${schema.entity} · ${schema.type})，商品／客戶表單已即時生效`,
        }
      },

      updateCustomFieldSchema: (key, patch) => {
        if (patch.type === "enum" && patch.enumOptions && patch.enumOptions.length === 0) {
          return { ok: false, message: "HTTP 422：enum 型別至少需 1 個選項" }
        }
        set((s) => ({
          customFieldSchemas: s.customFieldSchemas.map((c) => (c.key === key ? { ...c, ...patch } : c)),
        }))
        return { ok: true, message: `已更新 Custom Field Schema (${key})` }
      },

      toggleCustomFieldSchemaActive: (key) => {
        const s = get()
        const target = s.customFieldSchemas.find((c) => c.key === key)
        if (!target) return { ok: false, message: "找不到該 Schema" }
        const next = !target.active
        set({
          customFieldSchemas: s.customFieldSchemas.map((c) => (c.key === key ? { ...c, active: next } : c)),
        })
        return { ok: true, message: `已${next ? "啟用" : "停用"}自定義欄位 ${target.label} (${key})` }
      },

      deleteCustomFieldSchema: (key) => {
        set((s) => ({ customFieldSchemas: s.customFieldSchemas.filter((c) => c.key !== key) }))
        return { ok: true, message: `已移除自定義欄位定義 ${key}` }
      },

      addProduct: (input) => {
        const s = get()
        if (!input.sku.trim() || !input.barcode.trim() || !input.name.trim() || input.price <= 0) {
          return { ok: false, message: "請填寫完整 SKU、條碼、商品名稱及有效正數售價" }
        }
        for (const sc of s.customFieldSchemas.filter((c) => c.active && c.entity === "product")) {
          const val = (input.customFields[sc.key] ?? "").trim()
          if (sc.required && !val) {
            return { ok: false, message: `HTTP 422：自定義欄位「${sc.label} (${sc.key})」為必填項目` }
          }
          if (val && sc.type === "number" && Number.isNaN(Number(val))) {
            return { ok: false, message: `HTTP 422：自定義欄位「${sc.label}」必須為有效數值` }
          }
          if (val && sc.type === "enum" && sc.enumOptions.length > 0 && !sc.enumOptions.includes(val)) {
            return { ok: false, message: `HTTP 422：自定義欄位「${sc.label}」必須為合法枚舉值之一` }
          }
        }
        if (s.products.some((p) => p.sku === input.sku.trim() || p.barcode === input.barcode.trim())) {
          return { ok: false, message: "HTTP 409：SKU 或條碼已存在（資料庫唯一索引保護）" }
        }
        const id = makeId("PRD")
        const ts = nowTimestamp()
        set({
          products: [
            {
              id,
              sku: input.sku.trim(),
              barcode: input.barcode.trim(),
              name: input.name.trim(),
              unit: input.unit.trim() || "件",
              price: Number(input.price.toFixed(2)),
              active: true,
              customFields: input.customFields,
            },
            ...s.products,
          ],
          webhookDeliveries: [
            {
              id: makeId("WHK"),
              timestamp: ts,
              pluginId: "PLG-GIA",
              eventType: "product.updated",
              eventId: makeId("evt"),
              status: "200 OK",
              signature: "sha256=6a91ef20...c88",
              payloadSummary: `SKU ${input.sku.trim()} (${JSON.stringify(input.customFields)})`,
              attempts: 1,
            },
            ...s.webhookDeliveries,
          ],
        })
        return { ok: true, message: `商品 ${input.name.trim()} 已建立並發布 product.updated 事件` }
      },

      updateProduct: (id, patch) => {
        const s = get()
        if (!patch.sku.trim() || !patch.barcode.trim() || !patch.name.trim() || patch.price <= 0) {
          return { ok: false, message: "請填寫完整 SKU、條碼、商品名稱與有效正數售價" }
        }
        for (const sc of s.customFieldSchemas.filter((c) => c.active && c.entity === "product")) {
          const val = (patch.customFields[sc.key] ?? "").trim()
          if (sc.required && !val) {
            return { ok: false, message: `HTTP 422：自定義欄位「${sc.label} (${sc.key})」為必填項目` }
          }
          if (val && sc.type === "number" && Number.isNaN(Number(val))) {
            return { ok: false, message: `HTTP 422：自定義欄位「${sc.label}」必須為有效數值` }
          }
        }
        const ts = nowTimestamp()
        set({
          products: s.products.map((p) =>
            p.id === id
              ? {
                  ...p,
                  sku: patch.sku.trim(),
                  barcode: patch.barcode.trim(),
                  name: patch.name.trim(),
                  unit: patch.unit.trim() || "件",
                  price: Number(patch.price.toFixed(2)),
                  customFields: patch.customFields,
                }
              : p,
          ),
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "PRODUCT_UPDATED",
                    entityType: "product",
                    entityId: id,
                    summary: `更新商品 ${patch.sku.trim()} 售價至 HK$${patch.price.toFixed(2)}`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `已更新商品 ${patch.name.trim()}` }
      },

      toggleProductActive: (id) => {
        const s = get()
        const target = s.products.find((p) => p.id === id)
        if (!target) return { ok: false, message: "找不到該商品" }
        const next = !target.active
        set({ products: s.products.map((p) => (p.id === id ? { ...p, active: next } : p)) })
        return {
          ok: true,
          message: next
            ? `已恢復啟用商品 ${target.name}`
            : `已軟刪除停用商品 ${target.name}（歷史訂單與庫存流水完整保留）`,
        }
      },

      addClient: ({ code, name, phone, customFields }) => {
        const s = get()
        if (!code.trim() || !name.trim()) return { ok: false, message: "客戶編號與姓名為必填" }
        for (const sc of s.customFieldSchemas.filter((c) => c.active && c.entity === "client")) {
          const val = (customFields[sc.key] ?? "").trim()
          if (sc.required && !val) {
            return { ok: false, message: `HTTP 422：客戶自定義欄位「${sc.label} (${sc.key})」為必填` }
          }
        }
        if (s.clients.some((c) => c.code === code.trim())) {
          return { ok: false, message: "HTTP 409：客戶編號已存在" }
        }
        const id = makeId("CLI")
        set({
          clients: [
            { id, code: code.trim(), name: name.trim(), phone: phone.trim() || "—", active: true, customFields },
            ...s.clients,
          ],
        })
        return { ok: true, message: `已新增客戶 ${name.trim()} (${code.trim()})` }
      },

      updateClient: (id, { name, phone, customFields }) => {
        const s = get()
        if (!name.trim()) return { ok: false, message: "客戶姓名不可為空" }
        for (const sc of s.customFieldSchemas.filter((c) => c.active && c.entity === "client")) {
          const val = (customFields[sc.key] ?? "").trim()
          if (sc.required && !val) {
            return { ok: false, message: `HTTP 422：客戶自定義欄位「${sc.label} (${sc.key})」為必填` }
          }
        }
        set({
          clients: s.clients.map((c) =>
            c.id === id ? { ...c, name: name.trim(), phone: phone.trim() || "—", customFields } : c,
          ),
        })
        return { ok: true, message: `已更新客戶 ${name.trim()} 資料` }
      },

      toggleClientActive: (id) => {
        const s = get()
        const target = s.clients.find((c) => c.id === id)
        if (!target) return { ok: false, message: "找不到該客戶" }
        const next = !target.active
        set({ clients: s.clients.map((c) => (c.id === id ? { ...c, active: next } : c)) })
        return {
          ok: true,
          message: next
            ? `已恢復啟用客戶 ${target.name}`
            : `已軟刪除停用客戶 ${target.name}（歷史銷售單仍完整保留）`,
        }
      },

      addSupplier: ({ code, name, contactName, phone, paymentTerms }) => {
        const s = get()
        if (!code.trim() || !name.trim()) return { ok: false, message: "供應商編號與名稱為必填" }
        if (s.suppliers.some((sp) => sp.code.toUpperCase() === code.trim().toUpperCase())) {
          return { ok: false, message: "HTTP 409：供應商編號已存在" }
        }
        const id = makeId("SUP")
        set({
          suppliers: [
            {
              id,
              code: code.trim().toUpperCase(),
              name: name.trim(),
              contactName: contactName.trim() || "—",
              phone: phone.trim() || "—",
              paymentTerms: paymentTerms.trim() || "Net 30",
              active: true,
            },
            ...s.suppliers,
          ],
        })
        return { ok: true, message: `已新增供應商「${name.trim()}」(${code.trim().toUpperCase()})` }
      },

      updateSupplier: (id, patch) => {
        set((s) => ({
          suppliers: s.suppliers.map((sp) => (sp.id === id ? { ...sp, ...patch } : sp)),
        }))
        return { ok: true, message: `已更新供應商 ${id} 資料` }
      },

      toggleSupplierActive: (id) => {
        const s = get()
        const target = s.suppliers.find((sp) => sp.id === id)
        if (!target) return { ok: false, message: "找不到該供應商" }
        const next = !target.active
        set({ suppliers: s.suppliers.map((sp) => (sp.id === id ? { ...sp, active: next } : sp)) })
        return {
          ok: true,
          message: next
            ? `已恢復啟用供應商 ${target.name}`
            : `已軟刪除停用供應商 ${target.name}（歷史入貨單與應付帳款完整保留）`,
        }
      },

      createPurchaseOrder: ({ supplierId, warehouseId, paymentMethod, items, note }) => {
        const s = get()
        if (!supplierId || !warehouseId || items.length === 0) {
          return { ok: false, message: "請選擇供應商、目標倉庫並加入至少 1 項入貨商品" }
        }
        if (items.some((i) => i.qty <= 0 || i.unitCost <= 0)) {
          return { ok: false, message: "HTTP 422：入貨數量與單位成本必須大於 0" }
        }
        const supplier = s.suppliers.find((sp) => sp.id === supplierId)
        const totalCost = Number(items.reduce((sum, i) => sum + i.qty * i.unitCost, 0).toFixed(2))
        const ts = nowTimestamp()
        const poId = makeId("PO")
        const jeId = makeId("JE-PO")
        const creditAcc = paymentMethod === "ap" ? "2001" : paymentMethod === "bank" ? "1002" : "1001"

        const newLedgers = items.map((item) => ({
          id: makeId("SL"),
          timestamp: ts,
          warehouseId,
          productId: item.productId,
          direction: "in" as const,
          quantity: item.qty,
          unitCost: item.unitCost,
          totalCost: Number((item.qty * item.unitCost).toFixed(2)),
          sourceType: "purchase_receipt" as const,
          sourceId: poId,
          actor: s.currentRole,
          note: `入貨單 ${poId} 收貨 (${supplier?.name ?? supplierId}) @ HK$${item.unitCost.toFixed(2)}`,
        }))

        const newLayers: FifoCostLayer[] = items.map((item) => ({
          id: makeId("LOT"),
          warehouseId,
          productId: item.productId,
          receivedAt: ts,
          unitCost: item.unitCost,
          initialQty: item.qty,
          remainingQty: item.qty,
          sourceType: "purchase_receipt",
          sourceId: poId,
        }))

        const supplierLabel = supplier ? `${supplier.name} (${supplier.code})` : supplierId
        const creditLine: JournalLine =
          creditAcc === "2001"
            ? {
                accountCode: "2001",
                side: "credit",
                amount: totalCost,
                partyType: "supplier",
                partyId: supplierId,
                partyName: supplierLabel,
              }
            : { accountCode: creditAcc, side: "credit", amount: totalCost }

        const newJournal = {
          id: jeId,
          timestamp: ts,
          memo: `入貨單 ${poId} 收貨入帳（${supplierLabel}）`,
          sourceType: "purchase_receipt" as const,
          sourceId: poId,
          idempotencyKey: `po-${poId}`,
          baseCurrency: s.setup.baseCurrency,
          lines: [
            { accountCode: "1201", side: "debit" as const, amount: totalCost },
            creditLine,
          ],
        }

        set({
          purchaseOrders: [
            {
              id: poId,
              timestamp: ts,
              supplierId,
              warehouseId,
              paymentMethod,
              status: "received",
              items,
              totalCost,
              idempotencyKey: `po-${poId}`,
              stockLedgerIds: newLedgers.map((l) => l.id),
              journalEntryId: jeId,
              note: note.trim() || "一般入貨",
            },
            ...s.purchaseOrders,
          ],
          stockLedger: [...newLedgers, ...s.stockLedger],
          fifoLayers: [...s.fifoLayers, ...newLayers],
          journalEntries: [newJournal, ...s.journalEntries],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "PURCHASE_RECEIVED",
                    entityType: "purchase_order",
                    entityId: poId,
                    summary: `入貨收貨 HK$${totalCost.toFixed(2)}（新增 FIFO 層 ${newLayers.length} 筆 ＋ Journal ${jeId}）`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })

        return {
          ok: true,
          message: `入貨單 ${poId} 收貨完成！已建立 FIFO 成本層並自動過帳 Debit 1201 / Credit ${creditAcc}（HK$${totalCost.toFixed(2)}）`,
        }
      },

      returnPurchaseOrder: (poId) => {
        const s = get()
        const po = s.purchaseOrders.find((p) => p.id === poId)
        if (!po) return { ok: false, message: "找不到入貨單" }
        if (po.status === "returned") return { ok: false, message: `入貨單 ${poId} 已完成入貨退貨，禁止重複退貨` }

        // Check sufficient warehouse balance
        for (const item of po.items) {
          const bal = computeStockBalance(s.stockLedger, po.warehouseId, item.productId)
          if (bal < item.qty) {
            return {
              ok: false,
              message: `HTTP 409：倉庫 ${po.warehouseId} 的「${item.name}」僅剩 ${bal} 件（不足以退回原單 ${item.qty} 件，可能已售出）`,
            }
          }
        }

        const ts = nowTimestamp()
        const retJeId = makeId("JE-PRET")
        const debitAcc = po.paymentMethod === "ap" ? "2001" : po.paymentMethod === "bank" ? "1002" : "1001"

        let currentLayers = s.fifoLayers
        const returnLedgers = []
        let totalCostReversed = 0

        for (const item of po.items) {
          // Prefer deducting from this PO's specific FIFO layer first, then fallback to oldest FIFO
          const cloned = currentLayers.map((l) => ({ ...l }))
          let need = item.qty
          let itemCost = 0
          const ownLayers = cloned.filter(
            (l) => l.sourceId === po.id && l.warehouseId === po.warehouseId && l.productId === item.productId && l.remainingQty > 0,
          )
          for (const l of ownLayers) {
            if (need <= 0) break
            const take = Math.min(l.remainingQty, need)
            l.remainingQty -= take
            need -= take
            itemCost += take * l.unitCost
          }
          if (need > 0) {
            const consumed = consumeFifoLayers(cloned, po.warehouseId, item.productId, need, item.unitCost)
            currentLayers = consumed.nextLayers
            itemCost += consumed.totalCost
          } else {
            currentLayers = cloned
          }
          itemCost = Number(itemCost.toFixed(2))
          totalCostReversed += itemCost
          returnLedgers.push({
            id: makeId("SL"),
            timestamp: ts,
            warehouseId: po.warehouseId,
            productId: item.productId,
            direction: "out" as const,
            quantity: item.qty,
            unitCost: Number((itemCost / item.qty).toFixed(2)),
            totalCost: itemCost,
            sourceType: "purchase_return" as const,
            sourceId: po.id,
            actor: s.currentRole,
            note: `入貨退貨出庫（沖回 ${po.id}）`,
          })
        }

        totalCostReversed = Number(totalCostReversed.toFixed(2))

        const poSupplier = s.suppliers.find((sp) => sp.id === po.supplierId)
        const poSupplierLabel = poSupplier ? `${poSupplier.name} (${poSupplier.code})` : po.supplierId
        const debitLine: JournalLine =
          debitAcc === "2001"
            ? {
                accountCode: "2001",
                side: "debit",
                amount: totalCostReversed,
                partyType: "supplier",
                partyId: po.supplierId,
                partyName: poSupplierLabel,
              }
            : { accountCode: debitAcc, side: "debit", amount: totalCostReversed }

        const retJournal = {
          id: retJeId,
          timestamp: ts,
          memo: `入貨退貨沖回分錄（退回原入貨單 ${po.id} · ${poSupplierLabel}）`,
          sourceType: "purchase_return" as const,
          sourceId: po.id,
          idempotencyKey: `pret-${po.id}`,
          baseCurrency: s.setup.baseCurrency,
          lines: [
            debitLine,
            { accountCode: "1201", side: "credit" as const, amount: totalCostReversed },
          ],
        }

        set({
          purchaseOrders: s.purchaseOrders.map((p) =>
            p.id === poId ? { ...p, status: "returned", returnJournalEntryId: retJeId } : p,
          ),
          stockLedger: [...returnLedgers, ...s.stockLedger],
          fifoLayers: currentLayers,
          journalEntries: [retJournal, ...s.journalEntries],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "PURCHASE_RETURNED",
                    entityType: "purchase_order",
                    entityId: po.id,
                    summary: `入貨退貨 HK$${totalCostReversed.toFixed(2)}（FIFO 扣減 ＋ Journal ${retJeId}）`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })

        return {
          ok: true,
          message: `入貨退貨完成！已扣減 FIFO 存貨層並自動過帳 Debit ${debitAcc} / Credit 1201（HK$${totalCostReversed.toFixed(2)}）`,
        }
      },

      importCsvOpeningBatch: () => {
        const s = get()
        const sku = "JWL-EAR-18K"
        if (s.products.some((p) => p.sku === sku)) {
          return { ok: false, message: "此示範 CSV 批次已經匯入過（SKU 唯一保護）" }
        }
        const ts = nowTimestamp()
        const id = makeId("PRD")
        const unitCost = 1500
        const totalCost = 8 * unitCost
        set({
          products: [
            {
              id,
              sku,
              barcode: "4890001000097",
              name: "18K 玫瑰金珍珠耳環（CSV 匯入）",
              unit: "對",
              price: 2980,
              active: true,
              customFields: { gia_cert_no: "GIA-CSV-8801", metal_purity: "Au750" },
            },
            ...s.products,
          ],
          stockLedger: [
            {
              id: makeId("SL"),
              timestamp: ts,
              warehouseId: "WH-CENTRAL",
              productId: id,
              direction: "in",
              quantity: 8,
              unitCost,
              totalCost,
              sourceType: "opening_balance",
              sourceId: "CSV-BATCH-01",
              actor: s.currentRole,
              note: "CSV 標準批次匯入期初庫存（成本 HK$1,500/對）",
            },
            ...s.stockLedger,
          ],
          fifoLayers: [
            ...s.fifoLayers,
            {
              id: makeId("LOT"),
              warehouseId: "WH-CENTRAL",
              productId: id,
              receivedAt: ts,
              unitCost,
              initialQty: 8,
              remainingQty: 8,
              sourceType: "opening_balance",
              sourceId: "CSV-BATCH-01",
            },
          ],
          journalEntries: [
            {
              id: makeId("JE-CSV"),
              timestamp: ts,
              memo: "CSV 期初存貨批次匯入入帳",
              sourceType: "opening",
              sourceId: "CSV-BATCH-01",
              idempotencyKey: "csv-batch-01",
              baseCurrency: s.setup.baseCurrency,
              lines: [
                { accountCode: "1201", side: "debit", amount: totalCost },
                { accountCode: "3001", side: "credit", amount: totalCost },
              ],
            },
            ...s.journalEntries,
          ],
        })
        return { ok: true, message: "已匯入 1 筆商品、建立 FIFO 期初層（8 對 @ HK$1,500）並過帳存貨資產 HK$12,000" }
      },

      addWarehouse: ({ code, name, allowNegative }) => {
        const s = get()
        if (!code.trim() || !name.trim()) return { ok: false, message: "倉庫代碼與名稱為必填" }
        if (s.warehouses.some((w) => w.code === code.trim().toUpperCase())) {
          return { ok: false, message: "HTTP 409：倉庫代碼已存在" }
        }
        const cleanCode = code.trim().toUpperCase()
        set({
          warehouses: [
            ...s.warehouses,
            { id: cleanCode, code: cleanCode, name: name.trim(), allowNegative, active: true },
          ],
        })
        return { ok: true, message: `已新增倉庫 ${name.trim()} (${cleanCode})` }
      },

      updateWarehouse: (id, { name, allowNegative }) => {
        if (!name.trim()) return { ok: false, message: "倉庫名稱不可為空" }
        set((s) => ({
          warehouses: s.warehouses.map((w) =>
            w.id === id ? { ...w, name: name.trim(), allowNegative } : w,
          ),
        }))
        return { ok: true, message: `已更新倉庫 ${id} 設定` }
      },

      toggleWarehouseActive: (id) => {
        const s = get()
        const wh = s.warehouses.find((w) => w.id === id)
        if (!wh) return { ok: false, message: "找不到倉庫" }
        const next = !wh.active
        set({ warehouses: s.warehouses.map((w) => (w.id === id ? { ...w, active: next } : w)) })
        return {
          ok: true,
          message: `已${next ? "啟用" : "停用"}倉庫「${wh.name}」（歷史 Stock Ledger 完整保留）`,
        }
      },

      toggleWarehouseNegative: (id) => {
        const s = get()
        const wh = s.warehouses.find((w) => w.id === id)
        if (!wh) return { ok: false, message: "找不到倉庫" }
        const next = !wh.allowNegative
        set({ warehouses: s.warehouses.map((w) => (w.id === id ? { ...w, allowNegative: next } : w)) })
        return { ok: true, message: `${wh.name}已切換為「${next ? "允許負庫存並告警" : "嚴格禁止負庫存"}」` }
      },

      postStockMovement: ({ warehouseId, productId, direction, quantity, unitCost = 0, note }) => {
        const s = get()
        if (quantity <= 0) return { ok: false, message: "數量必須大於 0" }
        const wh = s.warehouses.find((w) => w.id === warehouseId)
        if (!wh) return { ok: false, message: "找不到指定倉庫" }
        const current = computeStockBalance(s.stockLedger, warehouseId, productId)
        if (direction === "out" && !wh.allowNegative && current < quantity) {
          return {
            ok: false,
            message: `HTTP 409 INV_INSUFFICIENT_STOCK：${wh.name}禁止負庫存（現有 ${current}，嘗試出庫 ${quantity}）`,
          }
        }
        const ts = nowTimestamp()
        const slId = makeId("SL")
        const isNegativeAfter = direction === "out" && current - quantity < 0

        let nextLayers = s.fifoLayers
        let resolvedTotalCost = 0
        let resolvedUnitCost = unitCost

        if (direction === "in") {
          const val = computeInventoryValuation(s.fifoLayers, undefined, productId)
          resolvedUnitCost = unitCost > 0 ? unitCost : val.avgUnitCost
          resolvedTotalCost = Number((resolvedUnitCost * quantity).toFixed(2))
          nextLayers = [
            ...s.fifoLayers,
            {
              id: makeId("LOT"),
              warehouseId,
              productId,
              receivedAt: ts,
              unitCost: resolvedUnitCost,
              initialQty: quantity,
              remainingQty: quantity,
              sourceType: "stock_in",
              sourceId: slId,
            },
          ]
        } else {
          const val = computeInventoryValuation(s.fifoLayers, warehouseId, productId)
          const consumed = consumeFifoLayers(s.fifoLayers, warehouseId, productId, quantity, val.avgUnitCost)
          nextLayers = consumed.nextLayers
          resolvedTotalCost = consumed.totalCost
          resolvedUnitCost = Number((resolvedTotalCost / quantity).toFixed(2))
        }

        set({
          stockLedger: [
            {
              id: slId,
              timestamp: ts,
              warehouseId,
              productId,
              direction,
              quantity,
              unitCost: resolvedUnitCost,
              totalCost: resolvedTotalCost,
              sourceType: direction === "in" ? "stock_in" : "stock_out",
              sourceId: makeId(direction === "in" ? "IN" : "OUT"),
              actor: s.currentRole,
              note: note.trim() || (direction === "in" ? "手動入庫" : "手動出庫"),
            },
            ...s.stockLedger,
          ],
          fifoLayers: nextLayers,
          webhookDeliveries: isNegativeAfter
            ? [
                {
                  id: makeId("WHK"),
                  timestamp: ts,
                  pluginId: "PLG-NOTIFY",
                  eventType: "stock.negative_alert",
                  eventId: makeId("evt"),
                  status: "200 OK",
                  signature: "sha256=99ef12ab...772",
                  payloadSummary: `${wh.code} 觸發負庫存告警（結餘 ${current - quantity}）`,
                  attempts: 1,
                },
                ...s.webhookDeliveries,
              ]
            : s.webhookDeliveries,
        })
        return {
          ok: true,
          message: isNegativeAfter
            ? `流水 ${slId} 已寫入（${wh.name}允許負庫存並已發出負庫存告警事件）`
            : `不可變流水 ${slId} 已寫入 Stock Ledger（FIFO 成本 HK$${resolvedTotalCost.toFixed(2)}）`,
        }
      },

      transferStock: ({ fromWarehouseId, toWarehouseId, productId, quantity, note }) => {
        const s = get()
        if (fromWarehouseId === toWarehouseId) {
          return { ok: false, message: "來源倉與目標倉不可相同" }
        }
        if (quantity <= 0) return { ok: false, message: "調撥數量必須大於 0" }
        const fromWh = s.warehouses.find((w) => w.id === fromWarehouseId)
        const current = computeStockBalance(s.stockLedger, fromWarehouseId, productId)
        if (fromWh && !fromWh.allowNegative && current < quantity) {
          return { ok: false, message: `HTTP 409：來源倉 ${fromWh.name} 庫存不足（現有 ${current}）` }
        }
        const ts = nowTimestamp()
        const trfId = makeId("TRF")
        const val = computeInventoryValuation(s.fifoLayers, fromWarehouseId, productId)
        const consumed = consumeFifoLayers(s.fifoLayers, fromWarehouseId, productId, quantity, val.avgUnitCost)

        // Move exact FIFO cost chunks to destination warehouse so total valuation is 100% conserved
        const transferredLayers: FifoCostLayer[] = consumed.consumedChunks.map((chunk) => ({
          id: makeId("LOT"),
          warehouseId: toWarehouseId,
          productId,
          receivedAt: ts,
          unitCost: chunk.unitCost,
          initialQty: chunk.qty,
          remainingQty: chunk.qty,
          sourceType: "transfer",
          sourceId: trfId,
        }))

        const avgMoved = Number((consumed.totalCost / quantity).toFixed(2))

        set({
          stockLedger: [
            {
              id: makeId("SL"),
              timestamp: ts,
              warehouseId: toWarehouseId,
              productId,
              direction: "in",
              quantity,
              unitCost: avgMoved,
              totalCost: consumed.totalCost,
              sourceType: "transfer",
              sourceId: trfId,
              actor: s.currentRole,
              note: note?.trim() ? `調貨入庫（${note.trim()}）` : `調貨入庫（由 ${fromWarehouseId}）`,
            },
            {
              id: makeId("SL"),
              timestamp: ts,
              warehouseId: fromWarehouseId,
              productId,
              direction: "out",
              quantity,
              unitCost: avgMoved,
              totalCost: consumed.totalCost,
              sourceType: "transfer",
              sourceId: trfId,
              actor: s.currentRole,
              note: note?.trim() ? `調貨出庫（${note.trim()}）` : `調貨出庫（至 ${toWarehouseId}）`,
            },
            ...s.stockLedger,
          ],
          fifoLayers: [...consumed.nextLayers, ...transferredLayers],
          stockTransfers: [
            {
              id: trfId,
              timestamp: ts,
              fromWarehouseId,
              toWarehouseId,
              productId,
              quantity,
              totalCostMoved: consumed.totalCost,
              actor: s.currentRole,
              note: note?.trim() || "跨倉補貨調撥",
            },
            ...s.stockTransfers,
          ],
        })
        return {
          ok: true,
          message: `調貨單 ${trfId} 完成！依 FIFO 平移成本 HK$${consumed.totalCost.toFixed(2)}，總庫存與存貨估值 100% 守恆`,
        }
      },

      addAccount: ({ code, name, type }) => {
        const s = get()
        if (!code.trim() || !name.trim()) return { ok: false, message: "科目代碼與名稱為必填" }
        if (s.accounts.some((a) => a.code === code.trim())) {
          return { ok: false, message: `HTTP 409：科目代碼 ${code.trim()} 已存在` }
        }
        set({
          accounts: [...s.accounts, { code: code.trim(), name: name.trim(), type, active: true }].sort((a, b) =>
            a.code.localeCompare(b.code),
          ),
        })
        return { ok: true, message: `已新增會計科目 ${code.trim()} ${name.trim()}` }
      },

      updateAccount: (code, name) => {
        if (!name.trim()) return { ok: false, message: "科目名稱不可為空" }
        set((s) => ({
          accounts: s.accounts.map((a) => (a.code === code ? { ...a, name: name.trim() } : a)),
        }))
        return { ok: true, message: `已更新會計科目 ${code} 名稱為 ${name.trim()}` }
      },

      toggleAccountActive: (code) => {
        const s = get()
        const acc = s.accounts.find((a) => a.code === code)
        if (!acc) return { ok: false, message: "找不到科目" }
        const next = !acc.active
        set({ accounts: s.accounts.map((a) => (a.code === code ? { ...a, active: next } : a)) })
        return {
          ok: true,
          message: next
            ? `已啟用科目 ${code} ${acc.name}`
            : `已停用科目 ${code} ${acc.name}（既有分錄受不可變保護）`,
        }
      },

      postManualJournal: ({ memo, lines }) => {
        const s = get()
        if (!memo.trim()) return { ok: false, message: "請填寫分錄摘要（Memo）" }
        if (lines.length < 2) return { ok: false, message: "HTTP 422：複式分錄至少需 2 條明細行" }
        const validLines = lines.every((l) => l.amount > 0 && l.accountCode)
        if (!validLines) return { ok: false, message: "HTTP 422：每條明細金額須為正數且選定科目" }
        for (const line of lines) {
          const acc = s.accounts.find((a) => a.code === line.accountCode)
          if (acc?.requiresParty && (!line.partyId || !line.partyName)) {
            return {
              ok: false,
              message: `HTTP 422：科目「${acc.code} ${acc.name}」必須標注對應${acc.requiresParty === "client" ? "客戶" : "供應商"}`,
            }
          }
        }
        const debitSum = Number(
          lines.filter((l) => l.side === "debit").reduce((a, b) => a + b.amount, 0).toFixed(2),
        )
        const creditSum = Number(
          lines.filter((l) => l.side === "credit").reduce((a, b) => a + b.amount, 0).toFixed(2),
        )
        if (debitSum !== creditSum) {
          return {
            ok: false,
            message: `HTTP 422 ACC_UNBALANCED_JOURNAL：借貸不平（借方 ${debitSum.toFixed(2)} ≠ 貸方 ${creditSum.toFixed(2)}），已拒絕寫入`,
          }
        }
        const ts = nowTimestamp()
        const jeId = makeId("JE")
        set({
          journalEntries: [
            {
              id: jeId,
              timestamp: ts,
              memo: memo.trim(),
              sourceType: "manual",
              sourceId: jeId,
              idempotencyKey: makeId("idem-je"),
              baseCurrency: s.setup.baseCurrency,
              lines,
            },
            ...s.journalEntries,
          ],
        })
        return { ok: true, message: `不可變複式分錄 ${jeId} 已過帳（借貸平衡 ${debitSum.toFixed(2)}）` }
      },

      reverseJournalEntry: (entryId) => {
        const s = get()
        const target = s.journalEntries.find((j) => j.id === entryId)
        if (!target) return { ok: false, message: "找不到目標分錄" }
        if (target.reversedById) return { ok: false, message: `分錄 ${entryId} 已被 ${target.reversedById} 紅沖，禁止重複沖銷` }
        const ts = nowTimestamp()
        const revId = makeId("JE-REV")
        const reversedLines: JournalLine[] = target.lines.map((l) => ({
          accountCode: l.accountCode,
          side: l.side === "debit" ? "credit" : "debit",
          amount: l.amount,
          partyType: l.partyType,
          partyId: l.partyId,
          partyName: l.partyName,
        }))
        set({
          journalEntries: [
            {
              id: revId,
              timestamp: ts,
              memo: `紅沖反分錄（沖銷 ${target.id}：${target.memo}）`,
              sourceType: "reversal",
              sourceId: target.id,
              idempotencyKey: `rev-${target.id}`,
              baseCurrency: target.baseCurrency,
              reversesId: target.id,
              lines: reversedLines,
            },
            ...s.journalEntries.map((j) => (j.id === entryId ? { ...j, reversedById: revId } : j)),
          ],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "JOURNAL_REVERSED",
                    entityType: "journal_entry",
                    entityId: revId,
                    summary: `對已過帳分錄 ${entryId} 發起紅沖反分錄 ${revId}`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `已產生紅沖反分錄 ${revId}，原分錄 ${entryId} 完整保留可追溯` }
      },

      posCheckout: ({ clientId, warehouseId, items, discount, paymentMethod, idempotencyKey }) => {
        const s = get()
        if (items.length === 0) return { ok: false, message: "購物車不可為空" }
        const existing = s.orders.find((o) => o.idempotencyKey === idempotencyKey)
        if (existing) {
          return {
            ok: true,
            order: existing,
            message: `冪等命中（Idempotency-Key: ${idempotencyKey}）：直接回傳原單 ${existing.id}，未重複扣庫存或入帳`,
          }
        }
        const wh = s.warehouses.find((w) => w.id === warehouseId)
        if (!wh) return { ok: false, message: "找不到對應倉庫" }

        for (const item of items) {
          const bal = computeStockBalance(s.stockLedger, warehouseId, item.productId)
          if (!wh.allowNegative && bal < item.qty) {
            return {
              ok: false,
              message: `HTTP 409 INV_INSUFFICIENT_STOCK：「${item.name}」在${wh.name}僅剩 ${bal} 件（交易已原子回滾）`,
            }
          }
        }

        const subtotal = Number(items.reduce((sum, i) => sum + i.unitPrice * i.qty, 0).toFixed(2))
        const safeDiscount = Math.max(0, Math.min(subtotal, Number(discount.toFixed(2))))
        const total = Number((subtotal - safeDiscount).toFixed(2))
        const ts = nowTimestamp()
        const orderId = makeId("SO")
        const jeId = makeId("JE")

        // Consume FIFO layers sequentially for exact COGS!
        let workingLayers = s.fifoLayers
        let totalCogs = 0
        const fifoBreakdown: string[] = []
        const newLedgers = []

        for (const item of items) {
          const val = computeInventoryValuation(workingLayers, warehouseId, item.productId)
          const consumed = consumeFifoLayers(workingLayers, warehouseId, item.productId, item.qty, val.avgUnitCost)
          workingLayers = consumed.nextLayers
          totalCogs += consumed.totalCost
          for (const ch of consumed.consumedChunks) {
            fifoBreakdown.push(`${item.sku}: ${ch.qty}×HK$${ch.unitCost.toFixed(0)} (${ch.layerId})`)
          }
          newLedgers.push({
            id: makeId("SL"),
            timestamp: ts,
            warehouseId,
            productId: item.productId,
            direction: "out" as const,
            quantity: item.qty,
            unitCost: Number((consumed.totalCost / item.qty).toFixed(2)),
            totalCost: consumed.totalCost,
            sourceType: "pos_sale" as const,
            sourceId: orderId,
            actor: s.currentRole,
            note: `POS 銷售結帳 FIFO 出庫 (${orderId})`,
          })
        }
        totalCogs = Number(totalCogs.toFixed(2))

        const debitAccount =
          paymentMethod === "cash" ? "1001" : paymentMethod === "card" ? "1002" : "1101"
        const cliObj = s.clients.find((c) => c.id === clientId)
        const cliLabel = cliObj ? `${cliObj.name} (${cliObj.code})` : clientId

        // Single atomic balanced Journal Entry covering BOTH Revenue AND FIFO COGS (with Client Sub-ledger tag on AR!)
        const journalLines: JournalLine[] = [
          debitAccount === "1101"
            ? {
                accountCode: "1101",
                side: "debit",
                amount: total,
                partyType: "client",
                partyId: clientId,
                partyName: cliLabel,
              }
            : { accountCode: debitAccount, side: "debit", amount: total },
          { accountCode: "4001", side: "credit", amount: total },
        ]
        if (totalCogs > 0) {
          journalLines.push(
            { accountCode: "5101", side: "debit", amount: totalCogs },
            { accountCode: "1201", side: "credit", amount: totalCogs },
          )
        }

        const newJournal = {
          id: jeId,
          timestamp: ts,
          memo: `POS 銷售結帳自動過帳：收入＋FIFO 銷貨成本 (${orderId})`,
          sourceType: "pos_sale" as const,
          sourceId: orderId,
          idempotencyKey,
          baseCurrency: s.setup.baseCurrency,
          lines: journalLines,
        }

        const newOrder: PosOrder = {
          id: orderId,
          timestamp: ts,
          storeName: s.setup.storeName,
          warehouseId,
          clientId,
          items,
          subtotal,
          discount: safeDiscount,
          total,
          totalCogs,
          fifoBreakdown,
          paymentMethod,
          status: "completed",
          idempotencyKey,
          stockLedgerIds: newLedgers.map((l) => l.id),
          journalEntryId: jeId,
          returnedQty: {},
        }

        const giaSummary = items
          .map((i) => {
            const p = s.products.find((pr) => pr.id === i.productId)
            return p?.customFields.gia_cert_no ? `${i.sku}[${p.customFields.gia_cert_no}]` : i.sku
          })
          .join(", ")

        set({
          orders: [newOrder, ...s.orders],
          stockLedger: [...newLedgers, ...s.stockLedger],
          fifoLayers: workingLayers,
          journalEntries: [newJournal, ...s.journalEntries],
          webhookDeliveries: [
            {
              id: makeId("WHK"),
              timestamp: ts,
              pluginId: "PLG-GIA",
              eventType: "order.completed",
              eventId: makeId("evt"),
              status: "200 OK",
              signature: `sha256=${orderId.toLowerCase()}f92c...e11`,
              payloadSummary: `${orderId} | 收入 HK$${total.toFixed(2)} | FIFO COGS HK$${totalCogs.toFixed(2)} | ${giaSummary}`,
              attempts: 1,
            },
            ...s.webhookDeliveries,
          ],
          cliLogs: [
            ...s.cliLogs,
            {
              id: makeId("CLI"),
              channel: "plugin",
              timestamp: nowTimeOnly(),
              level: "event",
              text: `[plugin-jewelry-gia] POST /webhooks/open-lemontree | event=order.completed | X-LT-Signature VALID | order=${orderId} (${giaSummary}) | COGS=HK$${totalCogs.toFixed(2)} -> 核銷完成 (HTTP 200)`,
            },
          ],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "POS_ORDER_COMPLETED",
                    entityType: "sale_order",
                    entityId: orderId,
                    summary: `原子結帳收入 HK$${total.toFixed(2)} / FIFO COGS HK$${totalCogs.toFixed(2)}（Journal ${jeId}）`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })

        return {
          ok: true,
          order: newOrder,
          message: `結帳成功！單號 ${orderId} 已扣減 FIFO 存貨並過帳收入與 COGS（HK$${totalCogs.toFixed(2)}）`,
        }
      },

      posReturn: (orderId) => {
        const s = get()
        if (s.currentRole === "POS Cashier") {
          return { ok: false, message: "HTTP 403 AUTH_SCOPE_DENIED：POS Cashier 角色無 pos:return 退貨權限，請切換管理員角色" }
        }
        const order = s.orders.find((o) => o.id === orderId)
        if (!order) return { ok: false, message: "找不到訂單" }
        if (order.status === "refunded") return { ok: false, message: "此訂單已全額退貨，禁止重複退貨" }

        const ts = nowTimestamp()
        const retId = makeId("RET")
        const jeId = makeId("JE-RET")

        // Restore exact FIFO cost basis from the original sale's stock ledger entries
        const restoredLayers: FifoCostLayer[] = []
        const returnLedgers = order.items.map((item) => {
          const origLedger = s.stockLedger.find(
            (l) => l.sourceId === order.id && l.productId === item.productId && l.direction === "out",
          )
          const unitCost = origLedger?.unitCost ?? 0
          const totalCost = Number((unitCost * item.qty).toFixed(2))
          restoredLayers.push({
            id: makeId("LOT"),
            warehouseId: order.warehouseId,
            productId: item.productId,
            receivedAt: ts,
            unitCost,
            initialQty: item.qty,
            remainingQty: item.qty,
            sourceType: "pos_return",
            sourceId: retId,
          })
          return {
            id: makeId("SL"),
            timestamp: ts,
            warehouseId: order.warehouseId,
            productId: item.productId,
            direction: "in" as const,
            quantity: item.qty,
            unitCost,
            totalCost,
            sourceType: "pos_return" as const,
            sourceId: retId,
            actor: s.currentRole,
            note: `POS 銷售退貨 FIFO 回沖入庫 (原單 ${order.id})`,
          }
        })

        const creditAccount =
          order.paymentMethod === "cash" ? "1001" : order.paymentMethod === "card" ? "1002" : "1101"
        const retCliObj = s.clients.find((c) => c.id === order.clientId)
        const retCliLabel = retCliObj ? `${retCliObj.name} (${retCliObj.code})` : order.clientId

        const retLines: JournalLine[] = [
          { accountCode: "4002", side: "debit", amount: order.total },
          creditAccount === "1101"
            ? {
                accountCode: "1101",
                side: "credit",
                amount: order.total,
                partyType: "client",
                partyId: order.clientId,
                partyName: retCliLabel,
              }
            : { accountCode: creditAccount, side: "credit", amount: order.total },
        ]
        if (order.totalCogs > 0) {
          retLines.push(
            { accountCode: "1201", side: "debit", amount: order.totalCogs },
            { accountCode: "5101", side: "credit", amount: order.totalCogs },
          )
        }

        const returnJournal = {
          id: jeId,
          timestamp: ts,
          memo: `POS 銷售退貨自動過帳：收入與 FIFO COGS 回沖 (${retId} / 原單 ${order.id})`,
          sourceType: "pos_return" as const,
          sourceId: retId,
          idempotencyKey: `ret-${order.id}`,
          baseCurrency: s.setup.baseCurrency,
          lines: retLines,
        }

        const returnedQty: Record<string, number> = {}
        order.items.forEach((i) => {
          returnedQty[i.productId] = i.qty
        })

        set({
          orders: s.orders.map((o) =>
            o.id === orderId ? { ...o, status: "refunded", returnedQty } : o,
          ),
          stockLedger: [...returnLedgers, ...s.stockLedger],
          fifoLayers: [...s.fifoLayers, ...restoredLayers],
          journalEntries: [returnJournal, ...s.journalEntries],
          webhookDeliveries: [
            {
              id: makeId("WHK"),
              timestamp: ts,
              pluginId: "PLG-GIA",
              eventType: "order.refunded",
              eventId: makeId("evt"),
              status: "200 OK",
              signature: `sha256=${retId.toLowerCase()}b31a...902`,
              payloadSummary: `${retId} 退貨回沖收入 HK$${order.total.toFixed(2)} / COGS HK$${order.totalCogs.toFixed(2)}`,
              attempts: 1,
            },
            ...s.webhookDeliveries,
          ],
          cliLogs: [
            ...s.cliLogs,
            {
              id: makeId("CLI"),
              channel: "plugin",
              timestamp: nowTimeOnly(),
              level: "warn",
              text: `[plugin-jewelry-gia] event=order.refunded | order=${order.id} -> 證書恢復在庫待售狀態 (HTTP 200)`,
            },
          ],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "POS_ORDER_REFUNDED",
                    entityType: "sale_order",
                    entityId: order.id,
                    summary: `執行全額退貨 ${retId}（FIFO 回沖 ＋ Journal ${jeId}）`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })

        return { ok: true, message: `退貨單 ${retId} 完成！已還原 FIFO 存貨層並沖回收入與 COGS（Journal ${jeId}）` }
      },

      addPlugin: ({ name, endpointUrl, events, scopes }) => {
        const s = get()
        if (!name.trim() || !endpointUrl.trim()) return { ok: false, message: "插件名稱與 Webhook URL 為必填" }
        const id = makeId("PLG")
        const ts = nowTimestamp()
        set({
          plugins: [
            {
              id,
              name: name.trim(),
              endpointUrl: endpointUrl.trim(),
              events: events.length ? events : ["order.completed"],
              scopes: scopes.length ? scopes : ["catalog:custom_fields:read"],
              hmacSecret: `whsec_lt_${Math.random().toString(36).slice(2, 14)}`,
              active: true,
            },
            ...s.plugins,
          ],
          auditLogs:
            s.enterprise.mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "PLUGIN_REGISTERED",
                    entityType: "plugin",
                    entityId: id,
                    summary: `註冊外部插件「${name.trim()}」`,
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        })
        return { ok: true, message: `已註冊外部插件「${name.trim()}」並簽發 HMAC Secret (${id})` }
      },

      updatePlugin: (id, { name, endpointUrl, active }) => {
        if (!name.trim() || !endpointUrl.trim()) return { ok: false, message: "名稱與 URL 不可為空" }
        set((s) => ({
          plugins: s.plugins.map((p) =>
            p.id === id ? { ...p, name: name.trim(), endpointUrl: endpointUrl.trim(), active } : p,
          ),
        }))
        return { ok: true, message: `已更新插件 ${id} 設定` }
      },

      deletePlugin: (id) => {
        const s = get()
        const target = s.plugins.find((p) => p.id === id)
        set({ plugins: s.plugins.filter((p) => p.id !== id) })
        return { ok: true, message: `已撤銷 Token 並移除插件「${target?.name ?? id}」` }
      },

      retryWebhook: (deliveryId) => {
        const s = get()
        set({
          webhookDeliveries: s.webhookDeliveries.map((d) =>
            d.id === deliveryId
              ? {
                  ...d,
                  status: "200 OK",
                  attempts: d.attempts + 1,
                  payloadSummary: `${d.payloadSummary.split("—")[0].trim()} — 手動重送成功 (HTTP 200)`,
                }
              : d,
          ),
        })
        return { ok: true, message: `死信紀錄 ${deliveryId} 已重新派送成功 (HTTP 200)` }
      },

      setEnterpriseMode: (mode) => {
        const ts = nowTimestamp()
        set((s) => ({
          enterprise: { ...s.enterprise, mode },
          auditLogs:
            mode === "EE"
              ? [
                  {
                    id: makeId("AUD"),
                    timestamp: ts,
                    actor: s.currentRole,
                    action: "LICENSE_VERIFIED",
                    entityType: "license",
                    entityId: "ED25519-KEY",
                    summary: "離線驗證 Ed25519 企業授權成功，啟用 EE 功能旗標",
                  },
                  ...s.auditLogs,
                ]
              : s.auditLogs,
        }))
      },

      runCliCommand: (channel, preset) => {
        const t = nowTimeOnly()
        const entries: { level: "info" | "success" | "warn" | "event"; text: string }[] =
          preset === "docker-up"
            ? [
                { level: "info", text: "$ docker compose up -d" },
                { level: "success", text: "[postgres] Healthy (volume open_lemontree_pgdata persisted)" },
                { level: "success", text: "[api] Rust Axum Core ready on :8080 | GET /health -> 200 OK (elapsed: 34s)" },
              ]
            : preset === "cdk-synth"
              ? [
                  { level: "info", text: "$ cd infra/aws-cdk && npx cdk synth -c stage=prod" },
                  { level: "info", text: "Validating CDK Security Assertions: PrivateRDS=PASS, KMS-Encryption=PASS, DeletionProtection=PASS, NoPublicDBPort=PASS" },
                  { level: "success", text: "Successfully synthesized CloudFormation stack: OpenLemonTreeProdStack (42 resources)" },
                ]
              : preset === "cdk-deploy"
                ? [
                    { level: "info", text: "$ npx cdk deploy OpenLemonTreeProdStack -c stage=prod" },
                    { level: "info", text: "Deploying VPC (2 AZs) + ECS Fargate (Rust API/Web) + RDS PostgreSQL (Private) + SecretsManager (EE License) + S3 Backup..." },
                    { level: "success", text: "Outputs: OpenLemonTreeProdStack.ServiceUrl = https://erp.client-prod.example.com | /health -> 200 OK" },
                  ]
                : preset === "cdk-destroy"
                  ? [
                      { level: "warn", text: "$ npx cdk destroy OpenLemonTreeDevStack -c stage=dev --force" },
                      { level: "success", text: "OpenLemonTreeDevStack destroyed cleanly (0 residual resources, prod stack untouched)" },
                    ]
                  : [
                      { level: "event", text: "[plugin-jewelry-gia] Re-verifying latest HMAC-SHA256 signature with secret whsec_lt_gia_***" },
                      { level: "success", text: "[plugin-jewelry-gia] Signature MATCHED & Timestamp within 300s replay window (OK)" },
                    ]

        set((s) => ({
          cliLogs: [
            ...s.cliLogs,
            ...entries.map((e) => ({
              id: makeId("CLI"),
              channel,
              timestamp: t,
              level: e.level,
              text: e.text,
            })),
          ],
        }))
      },

      reset: () => set(createSeedState()),
    }),
    {
      name: "open-lemontree-demo-v7",
    },
  ),
)
