export interface CustomFieldSchema {
  key: string
  label: string
  entity: "product" | "client"
  type: "string" | "number" | "boolean" | "date" | "enum"
  enumOptions: string[]
  required: boolean
  defaultValue: string
  filterable: boolean
  showInPos: boolean
  industryTag: string
  active: boolean
}

export interface Product {
  id: string
  sku: string
  barcode: string
  name: string
  unit: string
  price: number
  active: boolean
  customFields: Record<string, string>
}

export interface Client {
  id: string
  code: string
  name: string
  phone: string
  active: boolean
  customFields: Record<string, string>
}

export interface Warehouse {
  id: string
  code: string
  name: string
  allowNegative: boolean
  active: boolean
}

export interface StoreLocation {
  id: string
  code: string
  name: string
  address: string
  defaultWarehouseId: string
  active: boolean
}

export interface RoleDefinition {
  id: string
  name: string
  description: string
  permissions: string[]
  isSystem?: boolean
}

export interface StockLedgerEntry {
  id: string
  timestamp: string
  warehouseId: string
  productId: string
  direction: "in" | "out"
  quantity: number
  unitCost: number
  totalCost: number
  sourceType:
    | "opening_balance"
    | "purchase_receipt"
    | "purchase_return"
    | "stock_in"
    | "stock_out"
    | "transfer"
    | "stocktake"
    | "pos_sale"
    | "pos_return"
  sourceId: string
  actor: string
  note: string
}

export interface Supplier {
  id: string
  code: string
  name: string
  contactName: string
  phone: string
  paymentTerms: string
  active: boolean
}

export interface FifoCostLayer {
  id: string
  warehouseId: string
  productId: string
  receivedAt: string
  unitCost: number
  initialQty: number
  remainingQty: number
  sourceType: "opening_balance" | "purchase_receipt" | "transfer" | "pos_return" | "stock_in"
  sourceId: string
}

export interface PurchaseOrderItem {
  productId: string
  sku: string
  name: string
  qty: number
  unitCost: number
}

export interface PurchaseOrder {
  id: string
  timestamp: string
  supplierId: string
  warehouseId: string
  paymentMethod: "ap" | "bank" | "cash"
  status: "received" | "returned"
  items: PurchaseOrderItem[]
  totalCost: number
  idempotencyKey: string
  stockLedgerIds: string[]
  journalEntryId: string
  returnJournalEntryId?: string
  note: string
}

export interface StockTransferRecord {
  id: string
  timestamp: string
  fromWarehouseId: string
  toWarehouseId: string
  productId: string
  quantity: number
  totalCostMoved: number
  actor: string
  note: string
}

export interface Account {
  code: string
  name: string
  type: "asset" | "liability" | "equity" | "income" | "expense"
  requiresParty?: "client" | "supplier"
  active: boolean
}

export interface JournalLine {
  accountCode: string
  side: "debit" | "credit"
  amount: number
  partyType?: "client" | "supplier"
  partyId?: string
  partyName?: string
}

export interface JournalEntry {
  id: string
  timestamp: string
  memo: string
  sourceType:
    | "opening"
    | "purchase_receipt"
    | "purchase_return"
    | "pos_sale"
    | "pos_return"
    | "manual"
    | "reversal"
    | "plugin"
  sourceId: string
  idempotencyKey: string
  baseCurrency: string
  reversesId?: string
  reversedById?: string
  lines: JournalLine[]
}

export interface PosOrderItem {
  productId: string
  sku: string
  name: string
  qty: number
  unitPrice: number
}

export interface PosOrder {
  id: string
  timestamp: string
  storeName: string
  warehouseId: string
  clientId: string
  items: PosOrderItem[]
  subtotal: number
  discount: number
  total: number
  totalCogs: number
  fifoBreakdown: string[]
  paymentMethod: "cash" | "card" | "ar"
  status: "completed" | "partially_refunded" | "refunded"
  idempotencyKey: string
  stockLedgerIds: string[]
  journalEntryId: string
  returnedQty: Record<string, number>
}

export interface PluginConfig {
  id: string
  name: string
  endpointUrl: string
  events: string[]
  scopes: string[]
  hmacSecret: string
  active: boolean
}

export interface WebhookDelivery {
  id: string
  timestamp: string
  pluginId: string
  eventType: string
  eventId: string
  status: "200 OK" | "DLQ_FAILED"
  signature: string
  payloadSummary: string
  attempts: number
}

export interface AuditLogEntry {
  id: string
  timestamp: string
  actor: string
  action: string
  entityType: string
  entityId: string
  summary: string
}

export interface CliLogEntry {
  id: string
  channel: "deploy" | "plugin"
  timestamp: string
  level: "info" | "success" | "warn" | "event"
  text: string
}

export interface IdentityUser {
  id: string
  name: string
  email: string
  role: string
  permissions: string[]
  storeScope: string[]
  warehouseScope: string[]
  active: boolean
}

export interface SeedState {
  uiPrefs: {
    fontScale: "normal" | "large" | "xlarge"
  }
  setup: {
    initialized: boolean
    companyName: string
    storeName: string
    warehouseName: string
    baseCurrency: string
    apiHealth: string
    dbStatus: string
    bootSeconds: number
  }
  currentRole: "Super Admin" | "POS Cashier"
  roles: RoleDefinition[]
  stores: StoreLocation[]
  users: IdentityUser[]
  customFieldSchemas: CustomFieldSchema[]
  products: Product[]
  clients: Client[]
  suppliers: Supplier[]
  warehouses: Warehouse[]
  stockLedger: StockLedgerEntry[]
  fifoLayers: FifoCostLayer[]
  purchaseOrders: PurchaseOrder[]
  stockTransfers: StockTransferRecord[]
  accounts: Account[]
  journalEntries: JournalEntry[]
  orders: PosOrder[]
  plugins: PluginConfig[]
  webhookDeliveries: WebhookDelivery[]
  enterprise: {
    mode: "EE" | "CE" | "EXPIRED"
    licenseOrg: string
    expiresAt: string
    licenseKeyPreview: string
  }
  auditLogs: AuditLogEntry[]
  cliLogs: CliLogEntry[]
}

export function createSeedState(): SeedState {
  return {
    uiPrefs: {
      fontScale: "normal",
    },
    setup: {
      initialized: true,
      companyName: "Open LemonTree Retail Ltd.",
      storeName: "中環旗艦店 (S01)",
      warehouseName: "中環主倉 (WH-CENTRAL)",
      baseCurrency: "HKD",
      apiHealth: "200 OK",
      dbStatus: "PostgreSQL 16 Connected (1.4ms)",
      bootSeconds: 38,
    },
    currentRole: "Super Admin",
    roles: [
      {
        id: "ROLE-ADMIN",
        name: "Super Admin",
        description: "系統超級管理員，擁有全模組完整權限",
        permissions: ["*"],
        isSystem: true,
      },
      {
        id: "ROLE-MGR",
        name: "Store Manager",
        description: "門店店長，可管理商品、倉存盤點調貨、採購收貨與 POS 銷售退貨",
        permissions: [
          "product:read",
          "product:write",
          "stock:read",
          "stock:adjust",
          "stock:transfer",
          "purchasing:manage",
          "pos:create",
          "pos:return",
          "pos:summary",
        ],
      },
      {
        id: "ROLE-POS",
        name: "POS Cashier",
        description: "前線收銀員，僅可讀取商品與執行 POS 結帳開單（無退貨與改價權限）",
        permissions: ["product:read", "pos:create", "pos:summary"],
      },
      {
        id: "ROLE-ACC",
        name: "Accountant",
        description: "財務會計人員，負責複式分錄過帳、紅沖與試算表核對",
        permissions: ["accounting:read", "accounting:post", "accounting:manage", "stock:read", "pos:summary"],
      },
    ],
    stores: [
      {
        id: "STR-01",
        code: "S01",
        name: "中環旗艦店",
        address: "香港中環皇后大道中 88 號地下",
        defaultWarehouseId: "WH-CENTRAL",
        active: true,
      },
      {
        id: "STR-02",
        code: "S02",
        name: "九龍尖沙咀分店",
        address: "九龍尖沙咀彌敦道 132 號 2 樓",
        defaultWarehouseId: "WH-KOWLOON",
        active: true,
      },
    ],
    users: [
      {
        id: "USR-001",
        name: "Alex Chan",
        email: "alex@lemontree.open",
        role: "Super Admin",
        permissions: ["*"],
        storeScope: ["S01 中環旗艦店", "S02 九龍分店"],
        warehouseScope: ["WH-CENTRAL", "WH-KOWLOON"],
        active: true,
      },
      {
        id: "USR-002",
        name: "Mandy Wong",
        email: "mandy@lemontree.open",
        role: "Store Manager",
        permissions: ["product:write", "stock:read", "stock:adjust", "pos:create", "pos:return"],
        storeScope: ["S01 中環旗艦店"],
        warehouseScope: ["WH-CENTRAL"],
        active: true,
      },
      {
        id: "USR-003",
        name: "Ken Lam",
        email: "ken@lemontree.open",
        role: "POS Cashier",
        permissions: ["product:read", "pos:create"],
        storeScope: ["S01 中環旗艦店"],
        warehouseScope: ["WH-CENTRAL"],
        active: true,
      },
      {
        id: "USR-004",
        name: "Grace Ho",
        email: "grace@lemontree.open",
        role: "Store Manager",
        permissions: ["product:read", "stock:read", "stock:adjust", "pos:create", "pos:return"],
        storeScope: ["S02 九龍分店"],
        warehouseScope: ["WH-KOWLOON"],
        active: true,
      },
      {
        id: "USR-005",
        name: "Jason Ng",
        email: "jason@lemontree.open",
        role: "POS Cashier",
        permissions: ["product:read", "pos:create"],
        storeScope: ["S02 九龍分店"],
        warehouseScope: ["WH-KOWLOON"],
        active: true,
      },
      {
        id: "USR-006",
        name: "Ivy Cheung",
        email: "ivy@lemontree.open",
        role: "POS Cashier",
        permissions: ["product:read", "pos:create"],
        storeScope: ["S01 中環旗艦店"],
        warehouseScope: ["WH-CENTRAL"],
        active: false,
      },
    ],
    customFieldSchemas: [
      {
        key: "gia_cert_no",
        label: "GIA 證書編號",
        entity: "product",
        type: "string",
        enumOptions: [],
        required: false,
        defaultValue: "",
        filterable: true,
        showInPos: true,
        industryTag: "珠寶業",
        active: true,
      },
      {
        key: "metal_purity",
        label: "貴金屬成色",
        entity: "product",
        type: "enum",
        enumOptions: ["Au750", "999.9", "Pt950", "S925"],
        required: false,
        defaultValue: "Au750",
        filterable: true,
        showInPos: true,
        industryTag: "珠寶業",
        active: true,
      },
      {
        key: "carat_weight",
        label: "主石克拉數 (ct)",
        entity: "product",
        type: "number",
        enumOptions: [],
        required: false,
        defaultValue: "",
        filterable: false,
        showInPos: false,
        industryTag: "珠寶業",
        active: true,
      },
      {
        key: "expiry_date",
        label: "有效期限",
        entity: "product",
        type: "date",
        enumOptions: [],
        required: false,
        defaultValue: "",
        filterable: true,
        showInPos: false,
        industryTag: "養生／診所",
        active: true,
      },
      {
        key: "allergy_notes",
        label: "過敏備註",
        entity: "client",
        type: "string",
        enumOptions: [],
        required: false,
        defaultValue: "",
        filterable: true,
        showInPos: true,
        industryTag: "中醫診所",
        active: true,
      },
      {
        key: "vip_member",
        label: "是否 VIP 會員",
        entity: "client",
        type: "boolean",
        enumOptions: [],
        required: false,
        defaultValue: "false",
        filterable: true,
        showInPos: true,
        industryTag: "通用零售",
        active: true,
      },
    ],
    products: [
      {
        id: "PRD-001",
        sku: "JWL-DIA-050",
        barcode: "4890001000011",
        name: "18K 白金 0.5ct 鑽石戒指",
        unit: "件",
        price: 12800,
        active: true,
        customFields: { gia_cert_no: "GIA-24891022", metal_purity: "Au750" },
      },
      {
        id: "PRD-002",
        sku: "JWL-GLD-999",
        barcode: "4890001000028",
        name: "999.9 足金吊墜（平安扣）",
        unit: "件",
        price: 3680,
        active: true,
        customFields: { gia_cert_no: "N/A", metal_purity: "999.9" },
      },
      {
        id: "PRD-003",
        sku: "HLT-GIN-030",
        barcode: "4890001000035",
        name: "特選花旗參養生禮盒（30包）",
        unit: "盒",
        price: 680,
        active: true,
        customFields: { gia_cert_no: "", metal_purity: "" },
      },
      {
        id: "PRD-004",
        sku: "ACC-BOX-LUX",
        barcode: "4890001000042",
        name: "絲絨珠寶收藏盒",
        unit: "個",
        price: 240,
        active: true,
        customFields: { gia_cert_no: "", metal_purity: "" },
      },
      {
        id: "PRD-005",
        sku: "JWL-NEC-18K",
        barcode: "4890001000059",
        name: "18K 玫瑰金鑽石項鍊（0.3ct）",
        unit: "條",
        price: 8900,
        active: true,
        customFields: { gia_cert_no: "GIA-24891088", metal_purity: "Au750" },
      },
      {
        id: "PRD-006",
        sku: "CLN-HRB-001",
        barcode: "4890001000066",
        name: "寧神安睡中藥顆粒沖劑（14日）",
        unit: "盒",
        price: 420,
        active: true,
        customFields: { gia_cert_no: "", metal_purity: "" },
      },
      {
        id: "PRD-007",
        sku: "ACC-CLN-KIT",
        barcode: "4890001000073",
        name: "專業珠寶清潔保養套裝",
        unit: "套",
        price: 180,
        active: false,
        customFields: { gia_cert_no: "", metal_purity: "" },
      },
    ],
    clients: [
      {
        id: "CLI-001",
        code: "C-1001",
        name: "陳婉儀小姐",
        phone: "9123-4567",
        active: true,
        customFields: { allergy_notes: "無已知過敏" },
      },
      {
        id: "CLI-002",
        code: "C-1002",
        name: "李志強先生",
        phone: "9876-5432",
        active: true,
        customFields: { allergy_notes: "對青黴素過敏" },
      },
      {
        id: "CLI-003",
        code: "WALK-IN",
        name: "門市散客",
        phone: "—",
        active: true,
        customFields: {},
      },
      {
        id: "CLI-004",
        code: "C-1003",
        name: "周家豪先生",
        phone: "9334-1122",
        active: true,
        customFields: { allergy_notes: "VIP 珠寶會員" },
      },
      {
        id: "CLI-005",
        code: "C-1004",
        name: "張美玲女士",
        phone: "6122-8890",
        active: true,
        customFields: { allergy_notes: "對花粉輕微敏感" },
      },
      {
        id: "CLI-006",
        code: "C-1005",
        name: "林建國先生（已停用）",
        phone: "9001-2233",
        active: false,
        customFields: {},
      },
    ],
    warehouses: [
      { id: "WH-CENTRAL", code: "WH-CENTRAL", name: "中環主倉", allowNegative: false, active: true },
      { id: "WH-KOWLOON", code: "WH-KOWLOON", name: "九龍分倉", allowNegative: true, active: true },
    ],
    suppliers: [
      {
        id: "SUP-001",
        code: "V-DIAMOND",
        name: "恆生鑽石批發有限公司",
        contactName: "鄭先生",
        phone: "2521-8800",
        paymentTerms: "Net 30（月結 30 日）",
        active: true,
      },
      {
        id: "SUP-002",
        code: "V-GOLD999",
        name: "金豐足金工藝廠",
        contactName: "何小姐",
        phone: "2388-6120",
        paymentTerms: "貨到銀行轉帳",
        active: true,
      },
      {
        id: "SUP-003",
        code: "V-HERBAL",
        name: "百草堂參茸中藥貿易",
        contactName: "黃醫師",
        phone: "2545-9011",
        paymentTerms: "Net 15（半月結）",
        active: true,
      },
      {
        id: "SUP-004",
        code: "V-PACKING",
        name: "星級精品包裝供應",
        contactName: "劉經理",
        phone: "2411-3309",
        paymentTerms: "現金結算",
        active: true,
      },
    ],
    stockLedger: [
      {
        id: "SL-1001",
        timestamp: "2026-12-20 10:00:00",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-001",
        direction: "in",
        quantity: 2,
        unitCost: 7000,
        totalCost: 14000,
        sourceType: "purchase_receipt",
        sourceId: "PO-1001",
        actor: "Alex Chan",
        note: "入貨單 PO-1001 收貨（第一批 @ HK$7,000）",
      },
      {
        id: "SL-1002",
        timestamp: "2026-12-26 14:30:00",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-001",
        direction: "in",
        quantity: 4,
        unitCost: 7600,
        totalCost: 30400,
        sourceType: "purchase_receipt",
        sourceId: "PO-1002",
        actor: "Alex Chan",
        note: "入貨單 PO-1002 收貨（第二批 @ HK$7,600）",
      },
      {
        id: "SL-1003",
        timestamp: "2026-12-27 09:00:05",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-002",
        direction: "in",
        quantity: 12,
        unitCost: 2400,
        totalCost: 28800,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
        actor: "Alex Chan",
        note: "期初盤點入庫",
      },
      {
        id: "SL-1004",
        timestamp: "2026-12-27 09:00:10",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-003",
        direction: "in",
        quantity: 25,
        unitCost: 320,
        totalCost: 8000,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
        actor: "Alex Chan",
        note: "期初盤點入庫",
      },
      {
        id: "SL-1005",
        timestamp: "2026-12-27 09:00:15",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-004",
        direction: "in",
        quantity: 40,
        unitCost: 80,
        totalCost: 3200,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
        actor: "Alex Chan",
        note: "期初盤點入庫",
      },
      {
        id: "SL-1006",
        timestamp: "2026-12-27 09:15:00",
        warehouseId: "WH-KOWLOON",
        productId: "PRD-003",
        direction: "in",
        quantity: 10,
        unitCost: 320,
        totalCost: 3200,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
        actor: "Alex Chan",
        note: "九龍分倉期初",
      },
      {
        id: "SL-1007",
        timestamp: "2026-12-27 09:20:00",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-005",
        direction: "in",
        quantity: 9,
        unitCost: 5000,
        totalCost: 45000,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
        actor: "Alex Chan",
        note: "期初盤點入庫",
      },
      {
        id: "SL-1008",
        timestamp: "2026-12-27 09:25:00",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-006",
        direction: "in",
        quantity: 30,
        unitCost: 160,
        totalCost: 4800,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
        actor: "Alex Chan",
        note: "診所養生品期初",
      },
    ],
    fifoLayers: [
      {
        id: "LOT-1001",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-001",
        receivedAt: "2026-12-20 10:00:00",
        unitCost: 7000,
        initialQty: 2,
        remainingQty: 2,
        sourceType: "purchase_receipt",
        sourceId: "PO-1001",
      },
      {
        id: "LOT-1002",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-001",
        receivedAt: "2026-12-26 14:30:00",
        unitCost: 7600,
        initialQty: 4,
        remainingQty: 4,
        sourceType: "purchase_receipt",
        sourceId: "PO-1002",
      },
      {
        id: "LOT-1003",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-002",
        receivedAt: "2026-12-27 09:00:05",
        unitCost: 2400,
        initialQty: 12,
        remainingQty: 12,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
      },
      {
        id: "LOT-1004",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-003",
        receivedAt: "2026-12-27 09:00:10",
        unitCost: 320,
        initialQty: 25,
        remainingQty: 25,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
      },
      {
        id: "LOT-1005",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-004",
        receivedAt: "2026-12-27 09:00:15",
        unitCost: 80,
        initialQty: 40,
        remainingQty: 40,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
      },
      {
        id: "LOT-1006",
        warehouseId: "WH-KOWLOON",
        productId: "PRD-003",
        receivedAt: "2026-12-27 09:15:00",
        unitCost: 320,
        initialQty: 10,
        remainingQty: 10,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
      },
      {
        id: "LOT-1007",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-005",
        receivedAt: "2026-12-27 09:20:00",
        unitCost: 5000,
        initialQty: 9,
        remainingQty: 9,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
      },
      {
        id: "LOT-1008",
        warehouseId: "WH-CENTRAL",
        productId: "PRD-006",
        receivedAt: "2026-12-27 09:25:00",
        unitCost: 160,
        initialQty: 30,
        remainingQty: 30,
        sourceType: "opening_balance",
        sourceId: "INIT-2026",
      },
    ],
    purchaseOrders: [
      {
        id: "PO-1002",
        timestamp: "2026-12-26 14:30:00",
        supplierId: "SUP-001",
        warehouseId: "WH-CENTRAL",
        paymentMethod: "bank",
        status: "received",
        items: [
          {
            productId: "PRD-001",
            sku: "JWL-DIA-050",
            name: "18K 白金 0.5ct 鑽石戒指",
            qty: 4,
            unitCost: 7600,
          },
        ],
        totalCost: 30400,
        idempotencyKey: "po-init-1002",
        stockLedgerIds: ["SL-1002"],
        journalEntryId: "JE-1003",
        note: "第二批加價入貨（示範 FIFO 批次差異：HK$7,600/件）",
      },
      {
        id: "PO-1001",
        timestamp: "2026-12-20 10:00:00",
        supplierId: "SUP-001",
        warehouseId: "WH-CENTRAL",
        paymentMethod: "ap",
        status: "received",
        items: [
          {
            productId: "PRD-001",
            sku: "JWL-DIA-050",
            name: "18K 白金 0.5ct 鑽石戒指",
            qty: 2,
            unitCost: 7000,
          },
        ],
        totalCost: 14000,
        idempotencyKey: "po-init-1001",
        stockLedgerIds: ["SL-1001"],
        journalEntryId: "JE-1002",
        note: "第一批鑽戒入貨（FIFO 優先消耗：HK$7,000/件）",
      },
    ],
    stockTransfers: [],
    accounts: [
      { code: "1001", name: "現金", type: "asset", active: true },
      { code: "1002", name: "銀行／電子支付", type: "asset", active: true },
      { code: "1101", name: "應收帳款", type: "asset", requiresParty: "client", active: true },
      { code: "1201", name: "存貨資產", type: "asset", active: true },
      { code: "2001", name: "應付帳款", type: "liability", requiresParty: "supplier", active: true },
      { code: "3001", name: "業主權益", type: "equity", active: true },
      { code: "4001", name: "銷售收入", type: "income", active: true },
      { code: "4002", name: "銷售退貨與折讓", type: "income", active: true },
      { code: "5001", name: "營運費用", type: "expense", active: true },
      { code: "5101", name: "銷貨成本 (COGS)", type: "expense", active: true },
    ],
    journalEntries: [
      {
        id: "JE-1003",
        timestamp: "2026-12-26 14:30:00",
        memo: "入貨單 PO-1002 收貨入帳（銀行轉帳）",
        sourceType: "purchase_receipt",
        sourceId: "PO-1002",
        idempotencyKey: "po-init-1002",
        baseCurrency: "HKD",
        lines: [
          { accountCode: "1201", side: "debit", amount: 30400 },
          { accountCode: "1002", side: "credit", amount: 30400 },
        ],
      },
      {
        id: "JE-1002",
        timestamp: "2026-12-20 10:00:00",
        memo: "入貨單 PO-1001 收貨入帳（掛應付帳款 — 恆生鑽石批發有限公司）",
        sourceType: "purchase_receipt",
        sourceId: "PO-1001",
        idempotencyKey: "po-init-1001",
        baseCurrency: "HKD",
        lines: [
          { accountCode: "1201", side: "debit", amount: 14000 },
          {
            accountCode: "2001",
            side: "credit",
            amount: 14000,
            partyType: "supplier",
            partyId: "SUP-001",
            partyName: "恆生鑽石批發有限公司 (V-DIAMOND)",
          },
        ],
      },
      {
        id: "JE-1001",
        timestamp: "2026-12-27 09:00:00",
        memo: "公司開帳期初備用金與期初存貨入帳",
        sourceType: "opening",
        sourceId: "INIT-2026",
        idempotencyKey: "init-opening-001",
        baseCurrency: "HKD",
        lines: [
          { accountCode: "1001", side: "debit", amount: 50000 },
          { accountCode: "1002", side: "debit", amount: 150000 },
          { accountCode: "1201", side: "debit", amount: 93000 },
          { accountCode: "3001", side: "credit", amount: 293000 },
        ],
      },
    ],
    orders: [],
    plugins: [
      {
        id: "PLG-GIA",
        name: "珠寶 GIA 證書檢核插件（官方示範）",
        endpointUrl: "http://plugin-jewelry-gia:4100/webhooks/open-lemontree",
        events: ["order.completed", "order.refunded", "product.updated"],
        scopes: ["catalog:custom_fields:read", "catalog:custom_fields:write", "accounting:post"],
        hmacSecret: "whsec_lt_gia_9f8a7c6b5e4d",
        active: true,
      },
      {
        id: "PLG-NOTIFY",
        name: "WhatsApp 門店告警插件",
        endpointUrl: "http://plugin-wa-notify:4200/hooks",
        events: ["stock.negative_alert"],
        scopes: ["inventory:read"],
        hmacSecret: "whsec_lt_wa_3c2b1a098765",
        active: true,
      },
    ],
    webhookDeliveries: [
      {
        id: "WHK-9001",
        timestamp: "2026-12-27 09:05:12",
        pluginId: "PLG-GIA",
        eventType: "product.updated",
        eventId: "evt_01J9A01",
        status: "200 OK",
        signature: "sha256=8f4c12e9b7...a01",
        payloadSummary: "SKU JWL-DIA-050 (gia_cert_no=GIA-24891022)",
        attempts: 1,
      },
      {
        id: "WHK-9002",
        timestamp: "2026-12-27 09:12:44",
        pluginId: "PLG-NOTIFY",
        eventType: "stock.negative_alert",
        eventId: "evt_01J9A02",
        status: "DLQ_FAILED",
        signature: "sha256=3e19ab74c2...d44",
        payloadSummary: "Endpoint timeout (HTTP 503 after 3 retries) — 可於後台手動重送",
        attempts: 3,
      },
    ],
    enterprise: {
      mode: "EE",
      licenseOrg: "Open LemonTree Retail Ltd.",
      expiresAt: "2027-12-31",
      licenseKeyPreview: "LT-EE-ED25519-9F2A...7C81",
    },
    auditLogs: [
      {
        id: "AUD-5001",
        timestamp: "2026-12-27 09:00:00",
        actor: "Alex Chan",
        action: "SYSTEM_INITIALIZED",
        entityType: "organization",
        entityId: "ORG-001",
        summary: "完成首次初始化並鎖定 /api/v1/setup 端點",
      },
      {
        id: "AUD-5002",
        timestamp: "2026-12-27 09:05:00",
        actor: "Alex Chan",
        action: "PLUGIN_REGISTERED",
        entityType: "plugin",
        entityId: "PLG-GIA",
        summary: "註冊外部插件「珠寶 GIA 證書檢核插件」並簽發 Scoped Token",
      },
    ],
    cliLogs: [
      {
        id: "CLI-01",
        channel: "deploy",
        timestamp: "09:00:01",
        level: "info",
        text: "$ docker compose up -d",
      },
      {
        id: "CLI-02",
        channel: "deploy",
        timestamp: "09:00:18",
        level: "success",
        text: "[postgres] Container open-lemontree-db Healthy (PostgreSQL 16.4)",
      },
      {
        id: "CLI-03",
        channel: "deploy",
        timestamp: "09:00:29",
        level: "success",
        text: "[api] Migrations applied (12/12) -> Axum Rust API listening on :8080 | /health 200 OK (38s)",
      },
      {
        id: "CLI-04",
        channel: "plugin",
        timestamp: "09:05:12",
        level: "event",
        text: "[plugin-jewelry-gia] Verified X-LT-Signature (HMAC-SHA256) | event=product.updated | GIA-24891022 OK",
      },
    ],
  }
}
