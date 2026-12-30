export interface DemoStep {
  id: string
  stepNumber: number
  title: string
  surface: "ops-cli" | "web-admin" | "pos-terminal"
  surfaceLabel: string
  route: string
  talkTrack: string
  highlightModules: string[]
}

export const DEMO_ROUTES: DemoStep[] = [
  {
    id: "step-1",
    stepNumber: 1,
    title: "5 分鐘 Docker 自託管啟動",
    surface: "ops-cli",
    surfaceLabel: "Ops CLI",
    route: "/c/deploy",
    talkTrack: "在 Ops CLI 一鍵執行 docker compose up -d，38 秒完成 Rust API + Postgres + Web 前端啟動且 /health 200。",
    highlightModules: ["M01-foundation"],
  },
  {
    id: "step-2",
    stepNumber: 2,
    title: "系統初始化與門店 RBAC 權限",
    surface: "web-admin",
    surfaceLabel: "Web Admin",
    route: "/w/identity",
    talkTrack: "檢視單組織多門店 RBAC 權限與倉庫範圍隔離，並可切換角色（Super Admin / POS Cashier）與檢視 EE SSO 掛載點。",
    highlightModules: ["M01-foundation", "M02-identity"],
  },
  {
    id: "step-3",
    stepNumber: 3,
    title: "商品目錄、Custom Fields 與 CSV 匯入",
    surface: "web-admin",
    surfaceLabel: "Web Admin",
    route: "/w/catalog",
    talkTrack: "透過動態 Custom Fields（如珠寶 gia_cert_no）承載行業專屬屬性，不改核心表結構即可快速複製不同行業客戶。",
    highlightModules: ["M03-catalog"],
  },
  {
    id: "step-4",
    stepNumber: 4,
    title: "不可變 Stock Ledger 倉存帳本",
    surface: "web-admin",
    surfaceLabel: "Web Admin",
    route: "/w/inventory",
    talkTrack: "所有庫存變動由不可變 Stock Ledger 驅動；中環主倉預設禁止負庫存，九龍分倉可開啟允許超賣並觸發告警。",
    highlightModules: ["M04-inventory"],
  },
  {
    id: "step-5",
    stepNumber: 5,
    title: "【跨 Surface 寫入】平板 POS 掃碼結帳",
    surface: "pos-terminal",
    surfaceLabel: "POS Terminal",
    route: "/p/register",
    talkTrack: "切換到平板 POS 收銀終端，將 18K 鑽石戒指加入購物車並點擊結帳：單一原子交易同步開單、扣庫存、記複式分錄並發 Webhook！",
    highlightModules: ["M06-pos"],
  },
  {
    id: "step-6",
    stepNumber: 6,
    title: "【跨 Surface 驗證】複式分錄與試算表平衡",
    surface: "web-admin",
    surfaceLabel: "Web Admin",
    route: "/w/accounting",
    talkTrack: "切回桌面後台會計模組：即時見到剛才 POS 結帳自動產生的 Debit/Credit 不可變分錄，Trial Balance 總借貸 100% 平衡！",
    highlightModules: ["M05-accounting", "M04-inventory"],
  },
  {
    id: "step-7",
    stepNumber: 7,
    title: "【跨 Surface 事件】示範行業插件接收 Webhook",
    surface: "ops-cli",
    surfaceLabel: "Ops CLI",
    route: "/c/plugin-runner",
    talkTrack: "檢視外部「珠寶 GIA 證書檢核」示範插件終端：零修改 Rust 核心即收到帶 HMAC-SHA256 簽名的 order.completed 事件完成核銷。",
    highlightModules: ["M07-plugins"],
  },
  {
    id: "step-8",
    stepNumber: 8,
    title: "Open Core（CE/EE）邊界與 AWS CDK 企業交付",
    surface: "web-admin",
    surfaceLabel: "Web Admin",
    route: "/w/enterprise",
    talkTrack: "切換 EE / CE / 過期模式體驗優雅降級，檢視不可篡改 Audit Log 與去敏運維診斷，並可跳回 Ops CLI 演示 AWS CDK 生產部署。",
    highlightModules: ["M08-enterprise"],
  },
]
