import type { ReactNode } from "react"
import { NavLink } from "react-router-dom"
import { Cloud, Plug, Terminal } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { SurfaceSwitcher } from "./SurfaceSwitcher"

export function OpsCliShell({ children }: { children: ReactNode }) {
  return (
    <div className="min-h-screen bg-[var(--color-bg-canvas)] flex flex-col">
      <header className="min-h-14 border-b border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-4 lg:px-6 py-2 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="h-8 w-8 rounded-[var(--radius-sm)] bg-[var(--color-bg-terminal)] text-emerald-400 flex items-center justify-center">
            <Terminal className="h-4 w-4" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="font-bold text-sm">Open LemonTree Ops CLI</span>
              <Badge variant="outline" className="font-mono-code text-[11px]">
                cli-terminal · M01 / M07 / M08
              </Badge>
            </div>
            <div className="text-xs text-[var(--color-text-secondary)]">
              自託管 Docker、AWS CDK 企業部署與外部示範插件 Webhook 終端監控
            </div>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <NavLink
            to="/c/deploy"
            className={({ isActive }) =>
              `inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3 py-1.5 text-xs font-semibold transition ${
                isActive
                  ? "bg-[var(--color-bg-terminal)] text-emerald-400"
                  : "bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)]"
              }`
            }
          >
            <Cloud className="h-3.5 w-3.5" />
            Docker & AWS CDK 部署
          </NavLink>
          <NavLink
            to="/c/plugin-runner"
            className={({ isActive }) =>
              `inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3 py-1.5 text-xs font-semibold transition ${
                isActive
                  ? "bg-[var(--color-bg-terminal)] text-sky-400"
                  : "bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)]"
              }`
            }
          >
            <Plug className="h-3.5 w-3.5" />
            示範行業插件終端
          </NavLink>
        </div>

        <SurfaceSwitcher />
      </header>

      <main className="flex-1 p-4 lg:p-6 max-w-[1280px] w-full mx-auto">{children}</main>
    </div>
  )
}
