import { useState } from "react"
import { CheckCircle2, FileSpreadsheet, AlertTriangle, Upload } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useDemoStore } from "@/mock/store"

export function ImportExportPage() {
  const importCsvOpeningBatch = useDemoStore((s) => s.importCsvOpeningBatch)
  const [dryRunChecked, setDryRunChecked] = useState(false)
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null)

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-bold">標準 CSV／JSON 匯入與匯出</h1>
        <p className="text-sm text-[var(--color-text-secondary)]">
          M03-catalog（M00-US-006 ＋ SPIKE-502）· 乾跑驗證（Dry-Run）＋ 期初庫存強制經 Stock Ledger 寫入
        </p>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <Card>
          <CardHeader>
            <CardTitle className="text-lg flex items-center gap-2">
              <Upload className="h-5 w-5 text-[var(--color-brand-primary)]" />
              步驟 1：CSV 乾跑驗證（Dry-Run Preview）
            </CardTitle>
            <CardDescription>
              先檢查必填欄位、SKU 唯一性與金額正數規則；驗證通過才寫入正式資料庫。
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3 font-mono-code text-xs space-y-1">
              <div>sku,barcode,name,price,opening_qty,gia_cert_no</div>
              <div className="text-[var(--color-semantic-success)]">
                JWL-EAR-18K,4890001000097,18K 玫瑰金珍珠耳環,2980.00,8,GIA-CSV-8801
              </div>
              <div className="text-[var(--color-semantic-danger)]">
                (模擬異常行 #2) ,4890001000099,缺 SKU 測試品,-100,2,
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <Button variant="outline" size="sm" onClick={() => setDryRunChecked(true)}>
                執行 Dry-Run 預覽檢查
              </Button>
              <Button
                size="sm"
                disabled={!dryRunChecked}
                className="bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
                onClick={() => {
                  const res = importCsvOpeningBatch()
                  setResult({ ok: res.ok, text: res.message })
                }}
              >
                確認匯入有效行（寫入商品 ＋ opening_balance 流水）
              </Button>
            </div>

            {dryRunChecked && (
              <div className="rounded-[var(--radius-sm)] border border-amber-200 bg-amber-50 p-3 text-xs space-y-1">
                <div className="font-semibold flex items-center gap-1.5 text-amber-800">
                  <AlertTriangle className="h-4 w-4" />
                  Dry-Run 報告：共 2 行 ｜ 1 行可匯入 ｜ 1 行錯誤（未寫入任何資料）
                </div>
                <div className="text-amber-900">
                  • 第 2 行：`sku` 不可為空；`price` 必須大於 0。
                </div>
              </div>
            )}

            {result && (
              <div
                className={`text-xs font-medium flex items-center gap-1.5 ${
                  result.ok ? "text-[var(--color-semantic-success)]" : "text-[var(--color-semantic-danger)]"
                }`}
              >
                <CheckCircle2 className="h-4 w-4" />
                {result.text}
              </div>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="text-lg flex items-center gap-2">
              <FileSpreadsheet className="h-5 w-5 text-[var(--color-semantic-info)]" />
              舊版 PHP `lemontree` MySQL 遷移評估（SPIKE-502）
            </CardTitle>
            <CardDescription>
              開源核心保持零舊表包袱；舊版 237 張 MySQL 表深度遷移歸屬企業付費專業服務。
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3 text-xs text-[var(--color-text-secondary)]">
            <div className="flex items-center justify-between border-b pb-2">
              <span className="font-mono-code">product / client</span>
              <Badge variant="outline">映射至 M03 ＋ Custom Fields</Badge>
            </div>
            <div className="flex items-center justify-between border-b pb-2">
              <span className="font-mono-code">warehouse_amount / stock_entry</span>
              <Badge variant="outline">清洗為 M04 opening_balance 流水</Badge>
            </div>
            <div className="flex items-center justify-between border-b pb-2">
              <span className="font-mono-code">account / general_ledger / account_log</span>
              <Badge variant="outline">轉換為 M05 Chart of Accounts ＋ 期初分錄</Badge>
            </div>
            <p className="pt-1">
              企業客戶可採購「舊系統遷移與並行切換服務」，直接將歷史主數據與期初帳本安全導入 Open LemonTree。
            </p>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
