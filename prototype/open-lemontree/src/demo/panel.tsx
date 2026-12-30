import { useState } from "react"
import { useLocation, useNavigate } from "react-router-dom"
import { Compass, RotateCcw, ChevronLeft, ChevronRight, ArrowUpRight } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Badge } from "@/components/ui/badge"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet"
import { DEMO_ROUTES } from "./routes"
import { useDemoStore } from "@/mock/store"

export function DemoPanel() {
  const [open, setOpen] = useState(false)
  const [activeIndex, setActiveIndex] = useState(0)
  const navigate = useNavigate()
  const location = useLocation()
  const reset = useDemoStore((s) => s.reset)
  const [resetMsg, setResetMsg] = useState<string | null>(null)

  const currentStep = DEMO_ROUTES[activeIndex] ?? DEMO_ROUTES[0]

  const goToStep = (idx: number) => {
    const bounded = Math.max(0, Math.min(DEMO_ROUTES.length - 1, idx))
    setActiveIndex(bounded)
    navigate(DEMO_ROUTES[bounded].route)
  }

  const handleReset = () => {
    reset()
    setActiveIndex(0)
    navigate(DEMO_ROUTES[0].route)
    setResetMsg("已重設全部 Demo 資料至初始狀態")
    setTimeout(() => setResetMsg(null), 2500)
  }

  return (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetTrigger asChild>
        <Button
          size="sm"
          className="gap-1.5 bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
        >
          <Compass className="h-4 w-4" />
          Demo 路線 ({activeIndex + 1}/{DEMO_ROUTES.length})
        </Button>
      </SheetTrigger>
      <SheetContent className="w-[92vw] sm:w-[440px] gap-0 bg-[var(--color-bg-surface)]">
        <SheetHeader className="px-4 pt-4 pb-3 border-b border-[var(--color-border-default)]">
          <SheetTitle className="flex items-center gap-2 pr-8 text-[var(--color-text-primary)]">
            <Compass className="h-5 w-5 text-[var(--color-brand-primary)]" />
            Open LemonTree 跨 Surface Demo 路線
          </SheetTitle>
          <SheetDescription>
            一條路線串連 Ops CLI、Web Admin 與平板 POS Terminal，體驗「貨流＋金流」雙帳本即時同步。
          </SheetDescription>
        </SheetHeader>

        <div className="flex-1 overflow-y-auto px-4 pt-3 pb-6">
        <div className="rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-brand-soft)] p-3.5">
          <div className="flex items-center justify-between gap-2">
            <Badge className="bg-[var(--color-brand-primary)] text-white">
              Step {currentStep.stepNumber} · {currentStep.surfaceLabel}
            </Badge>
            <span className="font-mono-code text-xs text-[var(--color-text-secondary)]">
              {currentStep.route}
            </span>
          </div>
          <p className="mt-2 font-semibold text-sm text-[var(--color-text-primary)]">
            {currentStep.title}
          </p>
          <p className="mt-1 text-xs leading-relaxed text-[var(--color-text-secondary)]">
            {currentStep.talkTrack}
          </p>
          <div className="mt-3 flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              disabled={activeIndex === 0}
              onClick={() => goToStep(activeIndex - 1)}
            >
              <ChevronLeft className="h-4 w-4 mr-1" />
              上一步
            </Button>
            <Button
              size="sm"
              className="bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
              onClick={() => {
                navigate(currentStep.route)
                setOpen(false)
              }}
            >
              跳到呢步
              <ArrowUpRight className="h-4 w-4 ml-1" />
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={activeIndex === DEMO_ROUTES.length - 1}
              onClick={() => goToStep(activeIndex + 1)}
            >
              下一步
              <ChevronRight className="h-4 w-4 ml-1" />
            </Button>
          </div>
        </div>

        <div className="mt-4 space-y-2">
          {DEMO_ROUTES.map((step, idx) => {
            const isCurrentRoute = location.pathname === step.route
            return (
              <button
                key={step.id}
                type="button"
                onClick={() => {
                  goToStep(idx)
                  setOpen(false)
                }}
                className={`w-full text-left rounded-[var(--radius-sm)] border p-2.5 transition ${
                  idx === activeIndex
                    ? "border-[var(--color-brand-primary)] bg-[var(--color-brand-soft)]"
                    : "border-[var(--color-border-default)] hover:bg-[var(--color-bg-subtle)]"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-semibold text-[var(--color-text-primary)]">
                    {step.stepNumber}. {step.title}
                  </span>
                  <div className="flex items-center gap-1">
                    {isCurrentRoute && (
                      <Badge variant="outline" className="text-[10px] border-[var(--color-brand-primary)] text-[var(--color-brand-primary)]">
                        目前頁
                      </Badge>
                    )}
                    <Badge variant="secondary" className="text-[10px]">
                      {step.surfaceLabel}
                    </Badge>
                  </div>
                </div>
                <p className="mt-1 text-xs text-[var(--color-text-secondary)] line-clamp-2">
                  {step.talkTrack}
                </p>
              </button>
            )
          })}
        </div>

        <div className="mt-5 border-t border-[var(--color-border-default)] pt-4 flex items-center justify-between gap-2">
          <span className="text-xs text-[var(--color-text-secondary)]">
            {resetMsg ?? "所有操作皆存於瀏覽器 localStorage"}
          </span>
          <Button variant="outline" size="sm" onClick={handleReset} className="gap-1.5">
            <RotateCcw className="h-3.5 w-3.5" />
            重設資料
          </Button>
        </div>
        </div>
      </SheetContent>
    </Sheet>
  )
}
