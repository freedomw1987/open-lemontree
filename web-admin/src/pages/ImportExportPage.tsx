import { useState } from "react";

import { ApiError, dataExchangeApi, downloadDataExchange } from "../api";
import { Badge, Button, Card, Field, inputClass } from "../components";
import {
  dryRunSummary,
  exchangePath,
  rowErrorText,
  type Dataset,
  type DryRunReport,
  type ExchangeFormat,
} from "../importExport";

const MAX_IMPORT_BYTES = 10 * 1024 * 1024;

function errorMessage(reason: unknown): string {
  if (reason instanceof ApiError) {
    const details = reason.details.map((detail) => `${detail.field}：${detail.message}`).join("；");
    return details ? `${reason.message}（${details}）` : reason.message;
  }
  return reason instanceof Error ? reason.message : String(reason);
}

function saveBlob(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  URL.revokeObjectURL(url);
}

/** DESIGN.md `/w/import-export`：上傳、Dry-Run 逐行錯誤、原子匯入、範本與分頁匯出。 */
export function ImportExportPage({ onUnauthorized }: { onUnauthorized: () => void }) {
  const [dataset, setDataset] = useState<Dataset>("products");
  const [format, setFormat] = useState<ExchangeFormat>("csv");
  const [file, setFile] = useState<File | null>(null);
  const [report, setReport] = useState<DryRunReport | null>(null);
  const [page, setPage] = useState("1");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await action();
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  };

  const dryRun = () => run(async () => {
    if (!file) throw new Error("請先選擇 CSV／JSON 檔案");
    if (file.size > MAX_IMPORT_BYTES) throw new Error("檔案超過 10 MiB，請分批；未送出 API");
    const next = await dataExchangeApi.dryRun(dataset, format, await file.text());
    setReport(next);
    setNotice(dryRunSummary(next));
  });

  const commit = () => run(async () => {
    if (!file || !report || report.errors.length !== 0) throw new Error("請先完成零錯誤 Dry-Run");
    const result = await dataExchangeApi.commit(dataset, format, await file.text());
    setNotice(`已整批匯入 ${result.imported_rows} 筆；期初庫存只經 M04 Stock Ledger。`);
    setReport(null);
    setFile(null);
  });

  const template = () => run(async () => {
    const blob = await downloadDataExchange(exchangePath(dataset, "template", { format }));
    saveBlob(blob, `${dataset}-template.${format}`);
    setNotice("官方範本已下載；內容可由本頁直接 Dry-Run。");
  });

  const exportFile = () => run(async () => {
    const pageNumber = Number(page);
    if (!Number.isInteger(pageNumber) || pageNumber < 1 || pageNumber > 1_000_000) {
      throw new Error("匯出頁碼必須是 1 至 1,000,000 的整數");
    }
    const blob = await downloadDataExchange(exchangePath(dataset, "export", { format, page: pageNumber, pageSize: 500 }));
    saveBlob(blob, `${dataset}-page-${pageNumber}.${format}`);
    setNotice(`第 ${pageNumber} 頁匯出完成（每頁最多 500 筆；含自訂欄位、UTF-8 無 BOM）。`);
  });

  return <div className="space-y-5">
    <div>
      <h1 className="text-2xl font-bold">標準 CSV／JSON 匯入匯出</h1>
      <p className="text-sm text-[var(--color-text-secondary)]">M03-catalog · Dry-Run 零寫入 · 整批原子 · 期初庫存經 M04 不可變 Stock Ledger · 上限 10 MiB／50,000 行</p>
    </div>
    <Card className="space-y-5">
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="資料類型"><select className={inputClass} value={dataset} onChange={(event) => { setDataset(event.target.value as Dataset); setReport(null); }}><option value="products">商品</option><option value="clients">客戶</option><option value="opening_balances">期初庫存</option></select></Field>
        <Field label="格式"><select className={inputClass} value={format} onChange={(event) => { setFormat(event.target.value as ExchangeFormat); setReport(null); }}><option value="csv">CSV（UTF-8，可含 BOM）</option><option value="json">JSON（資料列陣列）</option></select></Field>
      </div>
      <Field label="匯入檔案" hint="CSV header 是實體第 1 行，首筆資料是第 2 行；JSON 以陣列位置 1 起計。">
        <input aria-label="匯入檔案" type="file" accept={format === "csv" ? ".csv,text/csv" : ".json,application/json"} className={inputClass} onChange={(event) => { setFile(event.target.files?.[0] ?? null); setReport(null); setNotice(""); }} />
      </Field>
      {file && <p className="text-sm text-[var(--color-text-secondary)]">已選：{file.name}（{file.size} bytes）</p>}
      <div className="flex flex-wrap gap-2">
        <Button disabled={busy || !file} onClick={() => void dryRun()}>執行 Dry-Run</Button>
        <Button disabled={busy || !file || !report || report.errors.length !== 0} onClick={() => void commit()}>確認整批匯入</Button>
        <Button variant="secondary" disabled={busy} onClick={() => void template()}>下載官方範本</Button>
      </div>
      {notice && <p className="rounded-[var(--radius-sm)] bg-[var(--color-brand-soft)] p-3 text-sm text-[var(--color-semantic-success)]">{notice}</p>}
      {error && <p className="rounded-[var(--radius-sm)] bg-red-50 p-3 text-sm text-[var(--color-semantic-danger)]">{error}</p>}
      {report && <div className="space-y-3">
        <div className="flex flex-wrap items-center gap-2"><Badge tone={report.errors.length === 0 ? "success" : "danger"}>{report.errors.length === 0 ? "可匯入" : "請修正錯誤"}</Badge><span className="text-sm font-semibold">{dryRunSummary(report)}</span></div>
        {report.errors.length > 0 && <div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><th className="px-3 py-2">行號</th><th className="px-3 py-2">欄位</th><th className="px-3 py-2">錯誤碼</th><th className="px-3 py-2">原因與修正</th></tr></thead><tbody>{report.errors.map((item) => <tr key={rowErrorText(item)} className="border-b border-[var(--color-border-default)] last:border-0"><td className="px-3 py-2 tabular">{item.row_number}</td><td className="px-3 py-2"><code>{item.field}</code></td><td className="px-3 py-2">{item.code}</td><td className="px-3 py-2">{item.message}<span className="sr-only">{rowErrorText(item)}</span></td></tr>)}</tbody></table></div>}
      </div>}
    </Card>
    <Card className="space-y-4">
      <div><h2 className="text-lg font-bold">分頁標準匯出</h2><p className="text-sm text-[var(--color-text-secondary)]">含已啟用自訂欄位；每次下載都是可重新匯入的完整檔。X-Total-Count 由 API 提供總數。</p></div>
      <Field label="頁碼（每頁 500 筆）"><input aria-label="匯出頁碼" type="number" min="1" max="1000000" step="1" className={`${inputClass} max-w-xs`} value={page} onChange={(event) => setPage(event.target.value)} /></Field>
      <div><Button disabled={busy} onClick={() => void exportFile()}>匯出目前類型與格式</Button></div>
    </Card>
  </div>;
}
