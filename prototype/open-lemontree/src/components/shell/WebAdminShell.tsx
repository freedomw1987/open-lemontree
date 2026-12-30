import { useState, type ReactNode } from "react"
import { NavLink } from "react-router-dom"
import {
  Boxes,
  BookOpenCheck,
  FileSpreadsheet,
  KeyRound,
  Menu,
  Package,
  Plug,
  ServerCog,
  ShieldCheck,
  Sprout,
  Truck,
} from "lucide-react"
import { Avatar, AvatarFallback } from "@/components/ui/avatar"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet"
import { SurfaceSwitcher } from "./SurfaceSwitcher"
import { useDemoStore } from "@/mock/store"

const NAV_GROUPS = [
  {
    title: "基礎與權限",
    items: [
      { to: "/w/setup", label: "系統初始化與健康", icon: ServerCog, mod: "M01" },
      { to: "/w/identity", label: "用戶與 RBAC 權限", icon: KeyRound, mod: "M02" },
    ],
  },
  {
    title: "主數據、採購與倉存",
    items: [
      { to: "/w/catalog", label: "商品與 Custom Fields", icon: Package, mod: "M03" },
      { to: "/w/import-export", label: "CSV/JSON 匯入匯出", icon: FileSpreadsheet, mod: "M03" },
      { to: "/w/purchasing", label: "供應商與入貨單", icon: Truck, mod: "M09" },
      { to: "/w/inventory", label: "Stock Ledger 與調貨", icon: Boxes, mod: "M04" },
    ],
  },
  {
    title: "會計帳本",
    items: [
      { to: "/w/accounting", label: "複式分錄與試算表", icon: BookOpenCheck, mod: "M05" },
    ],
  },
  {
    title: "插件與企業運維",
    items: [
      { to: "/w/plugins", label: "插件與 Webhook", icon: Plug, mod: "M07" },
      { to: "/w/enterprise", label: "Open Core / Audit Log", icon: ShieldCheck, mod: "M08" },
    ],
  },
]

function SidebarNavContent({ onNavigate }: { onNavigate?: () => void }) {
  return (
    <nav className="flex-1 overflow-y-auto px-3 py-4 space-y-5" aria-label="後台功能導覽">
      {NAV_GROUPS.map((group) => (
        <div key={group.title}>
          <div className="px-3 mb-2 text-xs font-bold uppercase tracking-wider text-[var(--color-text-muted)]">
            {group.title}
          </div>
          <div className="space-y-1">
            {group.items.map((item) => {
              const Icon = item.icon
              return (
                <NavLink
                  key={item.to}
                  to={item.to}
                  onClick={onNavigate}
                  className={({ isActive }) =>
                    `relative flex items-center justify-between rounded-[var(--radius-sm)] px-3 py-2.5 text-sm transition ${
                      isActive
                        ? "bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] font-bold shadow-2xs before:absolute before:left-0 before:top-2 before:bottom-2 before:w-1 before:rounded-r before:bg-[var(--color-brand-primary)]"
                        : "text-[var(--color-text-secondary)] font-medium hover:bg-[var(--color-bg-subtle)] hover:text-[var(--color-text-primary)]"
                    }`
                  }
                >
                  <span className="flex items-center gap-2.5 truncate">
                    <Icon className="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
                    <span className="truncate">{item.label}</span>
                  </span>
                  <span className="font-mono-code text-[11px] opacity-65 shrink-0 ml-2">{item.mod}</span>
                </NavLink>
              )
            })}
          </div>
        </div>
      ))}
    </nav>
  )
}

export function WebAdminShell({ children }: { children: ReactNode }) {
  const setup = useDemoStore((s) => s.setup)
  const currentRole = useDemoStore((s) => s.currentRole)
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false)

  return (
    <div className="min-h-screen flex bg-[var(--color-bg-canvas)] text-[var(--color-text-primary)]">
      {/* Desktop Sidebar */}
      <aside className="hidden lg:flex w-[264px] shrink-0 flex-col border-r border-[var(--color-border-default)] bg-[var(--color-bg-surface)]">
        <div className="h-16 flex items-center gap-3 px-4 border-b border-[var(--color-border-default)] bg-gradient-to-r from-emerald-50/70 to-white">
          <div className="h-9 w-9 rounded-[var(--radius-sm)] bg-gradient-to-br from-emerald-600 to-teal-700 text-white flex items-center justify-center shadow-sm">
            <Sprout className="h-5 w-5" aria-hidden="true" />
          </div>
          <div className="min-w-0">
            <div className="text-base font-bold tracking-tight truncate">Open LemonTree</div>
            <div className="text-xs text-[var(--color-text-secondary)] truncate">
              Rust Open-Core ERP
            </div>
          </div>
        </div>

        <SidebarNavContent />

        <div className="border-t border-[var(--color-border-default)] p-3.5 bg-[var(--color-bg-subtle)]/50 flex items-center gap-3">
          <Avatar className="h-9 w-9 border border-emerald-200">
            <AvatarFallback className="bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] text-xs font-bold">
              {currentRole === "Super Admin" ? "AC" : "KL"}
            </AvatarFallback>
          </Avatar>
          <div className="min-w-0 flex-1">
            <div className="text-xs font-bold truncate">{setup.companyName}</div>
            <div className="text-xs text-[var(--color-text-secondary)] truncate">
              {setup.storeName}
            </div>
          </div>
        </div>
      </aside>

      <div className="flex-1 flex flex-col min-w-0">
        <header className="min-h-16 sticky top-0 z-20 flex flex-wrap items-center justify-between gap-3 border-b border-[var(--color-border-default)] bg-white/95 backdrop-blur-sm px-4 lg:px-6 py-2.5">
          <div className="flex items-center gap-2.5 min-w-0">
            {/* Mobile & Tablet Drawer Trigger */}
            <Sheet open={mobileMenuOpen} onOpenChange={setMobileMenuOpen}>
              <SheetTrigger asChild>
                <Button
                  variant="outline"
                  size="sm"
                  className="lg:hidden h-9 px-3 gap-1.5 font-semibold"
                  aria-label="開啟功能選單"
                >
                  <Menu className="h-4 w-4" aria-hidden="true" />
                  選單
                </Button>
              </SheetTrigger>
              <SheetContent side="left" className="w-[290px] p-0 gap-0 bg-[var(--color-bg-surface)]">
                <SheetHeader className="px-4 py-4 border-b border-[var(--color-border-default)] bg-gradient-to-r from-emerald-50/70 to-white">
                  <SheetTitle className="flex items-center gap-2.5 text-base font-bold">
                    <span className="h-8 w-8 rounded-[var(--radius-sm)] bg-gradient-to-br from-emerald-600 to-teal-700 text-white flex items-center justify-center">
                      <Sprout className="h-4 w-4" aria-hidden="true" />
                    </span>
                    Open LemonTree
                  </SheetTitle>
                  <SheetDescription className="text-xs">
                    {setup.companyName} · {setup.storeName}
                  </SheetDescription>
                </SheetHeader>
                <SidebarNavContent onNavigate={() => setMobileMenuOpen(false)} />
              </SheetContent>
            </Sheet>

            <div className="hidden xl:flex flex-col">
              <span className="text-xs font-semibold text-[var(--color-text-primary)]">
                {setup.warehouseName}
              </span>
              <span className="text-[11px] text-[var(--color-text-secondary)]">
                基準幣種 {setup.baseCurrency} · 單組織多門店自託管
              </span>
            </div>
          </div>
          <SurfaceSwitcher />
        </header>

        <main className="flex-1 p-4 sm:p-6 lg:p-7 max-w-[1320px] w-full mx-auto">{children}</main>
      </div>
    </div>
  )
}
