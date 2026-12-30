import { useState } from "react"
import { CheckCircle2, Database, Lock, Server } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { useDemoStore } from "@/mock/store"

export function SetupPage() {
  const setup = useDemoStore((s) => s.setup)
  const updateCompanyInfo = useDemoStore((s) => s.updateCompanyInfo)
  const [companyName, setCompanyName] = useState(setup.companyName)
  const [storeName, setStoreName] = useState(setup.storeName)
  const [feedback, setFeedback] = useState<{ ok: boolean; text: string } | null>(null)

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault()
    const res = updateCompanyInfo(companyName, storeName)
    setFeedback({ ok: res.ok, text: res.message })
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold">系統初始化與健康總覽</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M01-foundation · 單組織多門店自託管基座（Docker Compose ≤ 5 分鐘起機）
          </p>
        </div>
        <Badge className="bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] border border-[var(--color-brand-primary)]/30">
          <Lock className="h-3.5 w-3.5 mr-1" />
          /api/v1/setup 已鎖定（HTTP 403 防重入）
        </Badge>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <Card>
          <CardHeader className="pb-2">
            <CardDescription className="flex items-center gap-1.5">
              <Server className="h-4 w-4 text-[var(--color-brand-primary)]" />
              Rust API Health
            </CardDescription>
            <CardTitle className="text-xl text-[var(--color-semantic-success)] flex items-center gap-1.5">
              <CheckCircle2 className="h-5 w-5" />
              {setup.apiHealth}
            </CardTitle>
          </CardHeader>
          <CardContent className="text-xs text-[var(--color-text-secondary)]">
            Axum + Tokio · 啟動耗時 <span className="tabular-nums font-semibold">{setup.bootSeconds}s</span>（目標 ≤ 300s）
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-2">
            <CardDescription className="flex items-center gap-1.5">
              <Database className="h-4 w-4 text-[var(--color-semantic-info)]" />
              主資料庫狀態
            </CardDescription>
            <CardTitle className="text-base">{setup.dbStatus}</CardTitle>
          </CardHeader>
          <CardContent className="text-xs text-[var(--color-text-secondary)]">
            Migration 12/12 已同步 · Volume 持久化啟用
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-2">
            <CardDescription>架構模式與基準幣種</CardDescription>
            <CardTitle className="text-base">單組織多門店自託管</CardTitle>
          </CardHeader>
          <CardContent className="text-xs text-[var(--color-text-secondary)]">
            預設倉庫：{setup.warehouseName} · 基準幣種 {setup.baseCurrency}
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader>
          <CardTitle className="text-lg">組織與主門店基本資訊</CardTitle>
          <CardDescription>
            首次啟動已由初始化精靈鎖定管理員建立端點；管理員仍可於此調整組織顯示名稱（修改將同步反映至 POS Terminal）。
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleSave} className="grid grid-cols-1 md:grid-cols-2 gap-4 max-w-2xl">
            <div className="space-y-1.5">
              <label className="text-xs font-medium text-[var(--color-text-secondary)]">公司名稱 *</label>
              <Input value={companyName} onChange={(e) => setCompanyName(e.target.value)} />
            </div>
            <div className="space-y-1.5">
              <label className="text-xs font-medium text-[var(--color-text-secondary)]">預設門店名稱 *</label>
              <Input value={storeName} onChange={(e) => setStoreName(e.target.value)} />
            </div>
            <div className="md:col-span-2 flex items-center gap-3">
              <Button
                type="submit"
                className="bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
              >
                儲存設定
              </Button>
              {feedback && (
                <span
                  className={`text-xs font-medium ${
                    feedback.ok ? "text-[var(--color-semantic-success)]" : "text-[var(--color-semantic-danger)]"
                  }`}
                >
                  {feedback.text}
                </span>
              )}
            </div>
          </form>
        </CardContent>
      </Card>
    </div>
  )
}
