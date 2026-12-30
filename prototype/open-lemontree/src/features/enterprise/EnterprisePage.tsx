import { useState } from "react"
import { useNavigate } from "react-router-dom"
import { Activity, Cloud, Lock, ShieldCheck, ShieldAlert } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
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
import { computeTrialBalance, useDemoStore } from "@/mock/store"

export function EnterprisePage() {
  const navigate = useNavigate()
  const enterprise = useDemoStore((s) => s.enterprise)
  const setEnterpriseMode = useDemoStore((s) => s.setEnterpriseMode)
  const auditLogs = useDemoStore((s) => s.auditLogs)
  const webhookDeliveries = useDemoStore((s) => s.webhookDeliveries)
  const accounts = useDemoStore((s) => s.accounts)
  const journalEntries = useDemoStore((s) => s.journalEntries)

  const [search, setSearch] = useState("")
  const [entityFilter, setEntityFilter] = useState("ALL")
  const [page, setPage] = useState(1)
  const [pageSize, setPageSize] = useState(5)

  const tb = computeTrialBalance(accounts, journalEntries)
  const failedHooks = webhookDeliveries.filter((w) => w.status === "DLQ_FAILED").length

  const filteredLogs = auditLogs.filter((log) => {
    const q = search.trim().toLowerCase()
    const matchSearch =
      !q ||
      log.actor.toLowerCase().includes(q) ||
      log.action.toLowerCase().includes(q) ||
      log.summary.toLowerCase().includes(q) ||
      log.entityId.toLowerCase().includes(q)
    const matchEntity = entityFilter === "ALL" || log.entityType === entityFilter
    return matchSearch && matchEntity
  })
  const pageLogs = paginate(filteredLogs, page, pageSize)

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold">Open Core（CE／EE）企業邊界、Audit Log 與運維診斷</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M08-enterprise · Ed25519 離線授權驗證、過期優雅降級不鎖核心、不可篡改審計日誌與企業 SLA 診斷
          </p>
        </div>
        <Button variant="outline" size="sm" onClick={() => navigate("/c/deploy")} className="gap-1.5">
          <Cloud className="h-4 w-4" />
          前往 Ops CLI 示範 AWS CDK 部署
        </Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle className="text-lg flex items-center gap-2">
            {enterprise.mode === "EE" ? (
              <ShieldCheck className="h-5 w-5 text-[var(--color-accent-ee)]" />
            ) : (
              <ShieldAlert className="h-5 w-5 text-[var(--color-semantic-warning)]" />
            )}
            離線 Ed25519 企業授權狀態模擬（支援無外網私網部署）
          </CardTitle>
          <CardDescription>
            切換不同授權狀態，驗證「授權過期僅停用 EE 進階功能、CE 門店 POS／Stock Ledger／Double-Entry Journal 100% 正常運行」。
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex flex-wrap gap-2">
            <Button size="sm" variant={enterprise.mode === "EE" ? "default" : "outline"} onClick={() => setEnterpriseMode("EE")}>
              EE 企業授權有效
            </Button>
            <Button size="sm" variant={enterprise.mode === "CE" ? "default" : "outline"} onClick={() => setEnterpriseMode("CE")}>
              CE 純開源模式（無授權）
            </Button>
            <Button size="sm" variant={enterprise.mode === "EXPIRED" ? "destructive" : "outline"} onClick={() => setEnterpriseMode("EXPIRED")}>
              模擬 EE 授權過期（優雅降級）
            </Button>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-3 gap-3 text-xs">
            <div className="rounded-[var(--radius-sm)] border p-3">
              <div className="text-[var(--color-text-secondary)]">授權金鑰（離線簽名）</div>
              <div className="mt-1 font-mono-code font-semibold">{enterprise.licenseKeyPreview}</div>
              <div className="mt-1 text-[var(--color-text-secondary)]">到期日：{enterprise.expiresAt}</div>
            </div>
            <div className="rounded-[var(--radius-sm)] border p-3">
              <div className="text-[var(--color-text-secondary)]">CE 開源核心能力</div>
              <div className="mt-1 font-semibold text-[var(--color-semantic-success)]">
                100% 運作中（POS / Stock Ledger / Journal / 插件）
              </div>
              <div className="mt-1 text-[var(--color-text-secondary)]">任何授權狀態皆不鎖死核心業務</div>
            </div>
            <div className="rounded-[var(--radius-sm)] border p-3">
              <div className="text-[var(--color-text-secondary)]">EE 企業功能旗標</div>
              <div className="mt-1 font-semibold">
                {enterprise.mode === "EE" ? (
                  <span className="text-[var(--color-accent-ee)]">Audit Log / SSO Hook / 企業備份 已啟用</span>
                ) : (
                  <span className="text-[var(--color-semantic-danger)]">已優雅停用（HTTP 402 續約提醒）</span>
                )}
              </div>
            </div>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="text-base flex items-center gap-2">
            <Activity className="h-4 w-4 text-[var(--color-semantic-info)]" />
            去敏化運維診斷摘要（`ops:read` 專供企業 SLA 支援團隊）
          </CardTitle>
          <CardDescription>嚴格過濾 DB 密碼、JWT Secret、HMAC Secret 與 API Key。</CardDescription>
        </CardHeader>
        <CardContent className="grid grid-cols-2 md:grid-cols-4 gap-3 text-xs">
          <div className="rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3">
            <div className="text-[var(--color-text-secondary)]">雙帳本對帳狀態</div>
            <div className="mt-1 font-bold text-[var(--color-semantic-success)]">
              {tb.balanced ? "PASS (Trial Balance = 0)" : "FAIL"}
            </div>
          </div>
          <div className="rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3">
            <div className="text-[var(--color-text-secondary)]">Webhook 死信數</div>
            <div className="mt-1 font-mono-code font-bold">{failedHooks} 筆</div>
          </div>
          <div className="rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3">
            <div className="text-[var(--color-text-secondary)]">敏感憑證外洩檢查</div>
            <div className="mt-1 font-bold text-[var(--color-semantic-success)]">REDACTED (0 洩漏)</div>
          </div>
          <div className="rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3">
            <div className="text-[var(--color-text-secondary)]">最近 AWS RDS 快照</div>
            <div className="mt-1 font-mono-code font-bold">2026-12-27 04:00 UTC</div>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="pb-3">
          <CardTitle className="text-lg flex items-center gap-2">
            不可篡改審計日誌（Audit Log · Append-Only）
            <Badge className="bg-[var(--color-accent-ee-soft)] text-[var(--color-accent-ee)] border border-[var(--color-accent-ee)]/30">
              EE
            </Badge>
          </CardTitle>
          <CardDescription>禁止透過 API 修改或刪除；支援按實體類型／關鍵字篩選與分頁查詢。</CardDescription>
        </CardHeader>
        <CardContent>
          {enterprise.mode !== "EE" ? (
            <div className="rounded-[var(--radius-sm)] border border-amber-200 bg-amber-50 p-6 text-center space-y-2">
              <Lock className="h-6 w-6 mx-auto text-[var(--color-accent-ee)]" />
              <div className="font-semibold text-sm text-amber-900">
                HTTP 402 EE_LICENSE_REQUIRED：目前為 {enterprise.mode} 模式，Audit Log 進階查詢與匯出需有效 EE 企業授權
              </div>
              <p className="text-xs text-amber-800">
                既有核心業務（POS、Stock Ledger、Double-Entry Journal）完全不受影響。
              </p>
            </div>
          ) : (
            <>
              <DataTableToolbar
                search={search}
                onSearchChange={(v) => {
                  setSearch(v)
                  setPage(1)
                }}
                searchPlaceholder="搜尋操作人、動作碼、實體 ID 或摘要..."
                hasActiveFilters={Boolean(search || entityFilter !== "ALL")}
                onResetFilters={() => {
                  setSearch("")
                  setEntityFilter("ALL")
                  setPage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={entityFilter}
                    onChange={(e) => {
                      setEntityFilter(e.target.value)
                      setPage(1)
                    }}
                  >
                    <option value="ALL">全部實體類型</option>
                    <option value="sale_order">POS 訂單 (sale_order)</option>
                    <option value="journal_entry">會計分錄 (journal_entry)</option>
                    <option value="user">員工帳號 (user)</option>
                    <option value="product">商品 (product)</option>
                    <option value="plugin">插件 (plugin)</option>
                    <option value="organization">組織 (organization)</option>
                    <option value="license">授權 (license)</option>
                  </select>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID / 時間</TableHead>
                    <TableHead>操作人</TableHead>
                    <TableHead>動作</TableHead>
                    <TableHead>實體</TableHead>
                    <TableHead>變更摘要</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {pageLogs.map((log) => (
                    <TableRow key={log.id}>
                      <TableCell>
                        <div className="font-mono-code text-xs font-semibold">{log.id}</div>
                        <div className="text-[11px] text-[var(--color-text-secondary)]">{log.timestamp}</div>
                      </TableCell>
                      <TableCell className="text-xs">{log.actor}</TableCell>
                      <TableCell>
                        <Badge variant="outline" className="font-mono-code text-[11px]">{log.action}</Badge>
                      </TableCell>
                      <TableCell className="font-mono-code text-xs">
                        {log.entityType}:{log.entityId}
                      </TableCell>
                      <TableCell className="text-xs">{log.summary}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={page}
                pageSize={pageSize}
                totalItems={filteredLogs.length}
                onPageChange={setPage}
                onPageSizeChange={setPageSize}
              />
            </>
          )}
        </CardContent>
      </Card>
    </div>
  )
}
