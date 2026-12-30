import type { ReactNode } from "react"
import { NavLink } from "react-router-dom"
import { BarChart3, ReceiptText, RotateCcw, Sprout, Store } from "lucide-react"
import { SurfaceSwitcher } from "./SurfaceSwitcher"
import { computeDailyPosSummary, useDemoStore } from "@/mock/store"

export function PosTerminalShell({ children }: { children: ReactNode }) {
  const setup = useDemoStore((s) => s.setup)
  const orders = useDemoStore((s) => s.orders)
  const summary = computeDailyPosSummary(orders)

  return (
    <div className="min-h-screen bg-gradient-to-b from-slate-200/80 to-emerald-50/40 p-2 sm:p-4 flex flex-col items-center">
      <div className="w-full max-w-[1220px] rounded-[var(--radius-lg)] border border-slate-300/90 bg-[var(--color-bg-canvas)] shadow-[var(--shadow-popover)] overflow-hidden flex flex-col min-h-[calc(100vh-2rem)]">
        <header className="border-b border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-4 sm:px-5 py-3 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <div className="h-10 w-10 rounded-[var(--radius-sm)] bg-gradient-to-br from-emerald-600 to-teal-700 text-white flex items-center justify-center shadow-sm">
                <Sprout className="h-5 w-5" aria-hidden="true" />
              </div>
              <div>
                <div className="font-bold text-base tracking-tight">Open LemonTree POS</div>
                <div className="flex items-center gap-1.5 text-xs text-[var(--color-text-secondary)]">
                  <Store className="h-3.5 w-3.5 text-[var(--color-brand-primary)]" aria-hidden="true" />
                  {setup.storeName} · {setup.warehouseName}
                </div>
              </div>
            </div>

            <SurfaceSwitcher />
          </div>

          {/* Dedicated High-Contrast Touch Navigation Bar for POS */}
          <nav className="flex flex-wrap items-center gap-2 pt-1 border-t border-[var(--color-border-default)]/70" aria-label="POS 功能切換">
            <NavLink
              to="/p/register"
              className={({ isActive }) =>
                `inline-flex items-center gap-2 rounded-[var(--radius-sm)] px-4 py-2.5 min-h-[44px] text-sm font-bold transition ${
                  isActive
                    ? "bg-[var(--color-brand-primary)] text-white shadow-sm"
                    : "bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)] hover:text-[var(--color-text-primary)]"
                }`
              }
            >
              <ReceiptText className="h-4 w-4" aria-hidden="true" />
              收銀結帳
            </NavLink>
            <NavLink
              to="/p/returns"
              className={({ isActive }) =>
                `inline-flex items-center gap-2 rounded-[var(--radius-sm)] px-4 py-2.5 min-h-[44px] text-sm font-bold transition ${
                  isActive
                    ? "bg-[var(--color-brand-primary)] text-white shadow-sm"
                    : "bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)] hover:text-[var(--color-text-primary)]"
                }`
              }
            >
              <RotateCcw className="h-4 w-4" aria-hidden="true" />
              訂單與退貨 ({orders.length})
            </NavLink>
            <NavLink
              to="/p/summary"
              className={({ isActive }) =>
                `inline-flex items-center gap-2 rounded-[var(--radius-sm)] px-4 py-2.5 min-h-[44px] text-sm font-bold transition ${
                  isActive
                    ? "bg-[var(--color-brand-primary)] text-white shadow-sm"
                    : "bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)] hover:text-[var(--color-text-primary)]"
                }`
              }
            >
              <BarChart3 className="h-4 w-4" aria-hidden="true" />
              當日結帳總結
              <span className="font-mono-code tabular-nums rounded px-1.5 py-0.5 bg-black/10 text-xs">
                HK${summary.netRevenue.toFixed(0)}
              </span>
            </NavLink>
          </nav>
        </header>

        <main className="flex-1 p-4 sm:p-5">{children}</main>
      </div>
    </div>
  )
}
