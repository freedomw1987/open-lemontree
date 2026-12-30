import { useLocation, useNavigate } from "react-router-dom"
import { LayoutDashboard, Tablet, Terminal, Type } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { DemoPanel } from "@/demo/panel"
import { useDemoStore } from "@/mock/store"

const FONT_OPTIONS = [
  { id: "normal" as const, label: "標準", title: "標準舒適字體 (17.5px · 預設)" },
  { id: "large" as const, label: "大字", title: "大字閱讀模式 (19.5px)" },
  { id: "xlarge" as const, label: "特大", title: "高齡友善特大字 (21.5px)" },
]

export function SurfaceSwitcher() {
  const navigate = useNavigate()
  const location = useLocation()
  const enterpriseMode = useDemoStore((s) => s.enterprise.mode)
  const currentRole = useDemoStore((s) => s.currentRole)
  const setCurrentRole = useDemoStore((s) => s.setCurrentRole)
  const fontScale = useDemoStore((s) => s.uiPrefs?.fontScale ?? "normal")
  const setFontScale = useDemoStore((s) => s.setFontScale)

  const activeSurface = location.pathname.startsWith("/p/")
    ? "pos"
    : location.pathname.startsWith("/c/")
      ? "cli"
      : "web"

  return (
    <div className="flex flex-wrap items-center gap-2">
      {/* Surface Switcher */}
      <div
        role="group"
        aria-label="切換操作介面"
        className="inline-flex rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-subtle)] p-1 gap-1"
      >
        <button
          type="button"
          onClick={() => navigate("/w/inventory")}
          className={`flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs font-semibold transition ${
            activeSurface === "web"
              ? "bg-[var(--color-bg-surface)] text-[var(--color-brand-primary)] shadow-sm"
              : "text-[var(--color-text-secondary)] hover:text-[var(--color-text-primary)]"
          }`}
        >
          <LayoutDashboard className="h-4 w-4" aria-hidden="true" />
          Web Admin
        </button>
        <button
          type="button"
          onClick={() => navigate("/p/register")}
          className={`flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs font-semibold transition ${
            activeSurface === "pos"
              ? "bg-[var(--color-bg-surface)] text-[var(--color-brand-primary)] shadow-sm"
              : "text-[var(--color-text-secondary)] hover:text-[var(--color-text-primary)]"
          }`}
        >
          <Tablet className="h-4 w-4" aria-hidden="true" />
          POS
        </button>
        <button
          type="button"
          onClick={() => navigate("/c/deploy")}
          className={`flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs font-semibold transition ${
            activeSurface === "cli"
              ? "bg-[var(--color-bg-surface)] text-[var(--color-brand-primary)] shadow-sm"
              : "text-[var(--color-text-secondary)] hover:text-[var(--color-text-primary)]"
          }`}
        >
          <Terminal className="h-4 w-4" aria-hidden="true" />
          CLI
        </button>
      </div>

      {/* Senior-Friendly Adjustable Font Size Control */}
      <div
        role="group"
        aria-label="調整字體大小"
        className="inline-flex items-center rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-1 gap-0.5"
      >
        <span className="px-1.5 text-[var(--color-text-secondary)]" title="調整全站字體大小">
          <Type className="h-3.5 w-3.5" aria-hidden="true" />
        </span>
        {FONT_OPTIONS.map((opt) => (
          <button
            key={opt.id}
            type="button"
            title={opt.title}
            aria-pressed={fontScale === opt.id}
            onClick={() => setFontScale(opt.id)}
            className={`rounded-[5px] px-2 py-1 text-xs font-semibold transition ${
              fontScale === opt.id
                ? "bg-[var(--color-brand-primary)] text-white shadow-xs"
                : "text-[var(--color-text-secondary)] hover:bg-[var(--color-bg-subtle)] hover:text-[var(--color-text-primary)]"
            }`}
          >
            {opt.label}
          </button>
        ))}
      </div>

      {/* Role Switcher */}
      <button
        type="button"
        title="點擊切換角色測試 RBAC 權限"
        onClick={() =>
          setCurrentRole(currentRole === "Super Admin" ? "POS Cashier" : "Super Admin")
        }
        className="min-h-[34px] text-xs rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3 py-1.5 text-[var(--color-text-secondary)] hover:bg-[var(--color-bg-subtle)] transition"
      >
        角色：<strong className="text-[var(--color-text-primary)]">{currentRole}</strong>
      </button>

      {/* Open Core Edition Badge */}
      <Badge
        className={
          enterpriseMode === "EE"
            ? "bg-[var(--color-accent-ee-soft)] text-[var(--color-accent-ee)] border border-amber-300 font-semibold py-1 px-2.5"
            : enterpriseMode === "EXPIRED"
              ? "bg-red-50 text-[var(--color-semantic-danger)] border border-red-200 font-semibold py-1 px-2.5"
              : "bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] border border-emerald-300 font-semibold py-1 px-2.5"
        }
      >
        {enterpriseMode === "EE"
          ? "EE Licensed"
          : enterpriseMode === "EXPIRED"
            ? "EE Expired (CE Active)"
            : "CE Open Source"}
      </Badge>

      <DemoPanel />
    </div>
  )
}
