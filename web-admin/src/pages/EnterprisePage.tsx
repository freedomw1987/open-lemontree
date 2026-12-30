import { useCallback, useEffect, useState } from "react";

import { ApiError, enterpriseApi, loadToken } from "../api";
import { auditLogPath, renewalMessage, type AuditPage, type BackupGuide, type DiagnosticReport, type EnterpriseFeatures, type EnterpriseStatus } from "../enterprise";
import { Badge, Button, Card, Field, inputClass, StatusRow } from "../components";

/** M08 `/w/enterprise`：CE/EE 邊界透明、License 即時匯入、Audit 唯讀與去敏運維。 */
export function EnterprisePage({ onUnauthorized }: { onUnauthorized: () => void }) {
  const [status, setStatus] = useState<EnterpriseStatus | null>(null);
  const [features, setFeatures] = useState<EnterpriseFeatures | null>(null);
  const [licenseInput, setLicenseInput] = useState("");
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [audit, setAudit] = useState<AuditPage | null>(null);
  const [diagnostics, setDiagnostics] = useState<DiagnosticReport | null>(null);
  const [backup, setBackup] = useState<BackupGuide | null>(null);
  const [actorId, setActorId] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [page, setPage] = useState(1);

  const handleError = useCallback((cause: unknown) => {
    if (cause instanceof ApiError && cause.status === 401) onUnauthorized();
    setError(cause instanceof Error ? cause.message : String(cause));
  }, [onUnauthorized]);

  const loadAudit = useCallback(async (targetPage = page) => {
    try {
      const result = await enterpriseApi.auditLogs(auditLogPath({ actorId, from, to, page: targetPage, pageSize: 10 }));
      setAudit(result);
      setPage(targetPage);
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 402) setAudit(null);
      else handleError(cause);
    }
  }, [actorId, from, to, page, handleError]);

  const load = useCallback(async () => {
    setError("");
    try {
      const [currentStatus, currentFeatures] = await Promise.all([enterpriseApi.status(), enterpriseApi.features()]);
      setStatus(currentStatus);
      setFeatures(currentFeatures);
      if (currentFeatures.features.some((item) => item.feature === "audit_log" && item.enabled)) {
        const [auditResult, diagnosticResult, backupResult] = await Promise.all([
          enterpriseApi.auditLogs(auditLogPath({ page: 1, pageSize: 10 })),
          enterpriseApi.diagnostics(),
          enterpriseApi.backupGuide(),
        ]);
        setAudit(auditResult);
        setDiagnostics(diagnosticResult);
        setBackup(backupResult);
        setPage(1);
      } else {
        setAudit(null);
        setDiagnostics(null);
        setBackup(null);
      }
    } catch (cause) {
      handleError(cause);
    }
  }, [handleError]);

  useEffect(() => {
    // oxlint-disable-next-line react/set-state-in-effect
    void load();
  }, [load]);

  const importLicense = async () => {
    if (!licenseInput.trim()) {
      setError("請貼上 base64 License 或選擇 License 檔案");
      return;
    }
    setBusy(true);
    setError("");
    try {
      const result = await enterpriseApi.importLicense(licenseInput.trim());
      setNotice(`License 驗證完成：${result.status.state}，EE 旗標已即時更新，無需重啟。`);
      setLicenseInput("");
      await load();
    } catch (cause) {
      handleError(cause);
    } finally {
      setBusy(false);
    }
  };

  const upload = async (file: File | undefined) => {
    if (!file) return;
    setLicenseInput(await file.text());
  };

  const exportAudit = async () => {
    setError("");
    try {
      const response = await fetch(auditLogPath({ actorId, from, to, page: 1, pageSize: 100, format: "csv" }), {
        headers: { authorization: `Bearer ${loadToken() ?? ""}` },
      });
      if (!response.ok) throw new Error(`Audit 匯出失敗（HTTP ${response.status}）`);
      const blob = await response.blob();
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "audit-logs.csv";
      anchor.click();
      URL.revokeObjectURL(url);
      setNotice("Audit Log 已按目前篩選條件匯出；內容來自 append-only 資料表。");
    } catch (cause) {
      handleError(cause);
    }
  };

  const reminder = status ? renewalMessage(status) : null;
  const eeEnabled = features?.features.some((item) => item.feature === "audit_log" && item.enabled) ?? false;

  return (
    <div className="space-y-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-2xl font-bold">Open Core 企業授權與運維</h1>
            <Badge tone={status?.tier === "EE" ? "warning" : "success"}>{status?.tier ?? "CE"}</Badge>
          </div>
          <p className="text-sm text-[var(--color-text-secondary)]">CE 核心永遠可用；EE 只控制企業稽核、診斷與授權擴展。</p>
        </div>
        <Button variant="secondary" onClick={() => void load()}>重新整理</Button>
      </header>

      {reminder && <div role="alert" className="rounded-[var(--radius-md)] border border-amber-300 bg-amber-50 p-4 text-sm text-[var(--color-semantic-warning)]">{reminder}</div>}
      {notice && <div className="rounded-[var(--radius-md)] bg-[var(--color-brand-soft)] p-4 text-sm text-[var(--color-semantic-success)]">{notice}</div>}
      {error && <div role="alert" className="rounded-[var(--radius-md)] bg-red-50 p-4 text-sm text-[var(--color-semantic-danger)]">{error}</div>}

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <h2 className="mb-3 text-lg font-bold">授權狀態</h2>
          <StatusRow label="目前模式" value={`${status?.tier ?? "CE"} · ${status?.state ?? "unlicensed"}`} />
          <StatusRow label="組織" value={status?.organization ?? "未載入"} />
          <StatusRow label="License ID" value={status?.license_id ?? "未載入"} />
          <StatusRow label="到期時間" value={status?.expires_at ?? "—"} />
          <StatusRow label="寬限截止" value={status?.grace_period_ends_at ?? "—"} />
        </Card>
        <Card>
          <h2 className="mb-3 text-lg font-bold">匯入離線 License</h2>
          <Field label="base64 License" hint="Ed25519 私網驗證；無效或篡改只會維持 CE，不會中止服務。">
            <textarea className={`${inputClass} min-h-28 font-mono text-xs`} value={licenseInput} onChange={(event) => setLicenseInput(event.target.value)} />
          </Field>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <input aria-label="上載 License 檔案" type="file" onChange={(event) => void upload(event.target.files?.[0])} className="text-xs" />
            <Button disabled={busy} onClick={() => void importLicense()}>{busy ? "驗證中…" : "驗證並即時啟用"}</Button>
          </div>
        </Card>
      </div>

      <Card>
        <h2 className="mb-3 text-lg font-bold">CE／EE 功能旗標</h2>
        <div className="grid gap-3 md:grid-cols-2">
          {features?.features.map((feature) => (
            <div key={feature.feature} className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] p-3">
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono text-sm">{feature.feature}</span>
                <Badge tone={feature.enabled ? "warning" : feature.available ? "success" : "info"}>
                  {feature.available && feature.enabled ? "EE 已啟用" : feature.available ? "需有效授權" : "尚未提供"}
                </Badge>
              </div>
              <p className="mt-2 text-xs text-[var(--color-text-secondary)]">{feature.note}</p>
            </div>
          ))}
        </div>
      </Card>

      <Card>
        <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-lg font-bold">Audit Log <Badge tone="warning">EE</Badge></h2>
            <p className="text-xs text-[var(--color-text-secondary)]">Append-only；只可查詢與匯出，API 及資料庫均禁止修改或刪除。插件註冊事件待 M07 接入。</p>
          </div>
          <Button disabled={!eeEnabled} variant="secondary" onClick={() => void exportAudit()}>匯出 CSV</Button>
        </div>
        <div className="mb-4 grid gap-3 md:grid-cols-4">
          <Field label="操作人 UUID"><input className={inputClass} value={actorId} onChange={(event) => setActorId(event.target.value)} /></Field>
          <Field label="開始時間"><input className={inputClass} type="datetime-local" value={from} onChange={(event) => setFrom(event.target.value)} /></Field>
          <Field label="結束時間"><input className={inputClass} type="datetime-local" value={to} onChange={(event) => setTo(event.target.value)} /></Field>
          <div className="flex items-end gap-2"><Button disabled={!eeEnabled} onClick={() => void loadAudit(1)}>篩選</Button><Button variant="secondary" disabled={!eeEnabled} onClick={() => { setActorId(""); setFrom(""); setTo(""); setPage(1); }}>清除</Button></div>
        </div>
        {!eeEnabled ? <p className="text-sm text-[var(--color-text-secondary)]">需有效企業授權（HTTP 402）；CE 核心功能不受影響。</p> : (
          <>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead><tr className="border-b border-[var(--color-border-default)]"><th className="p-2">時間</th><th className="p-2">操作人／來源 IP</th><th className="p-2">動作</th><th className="p-2">實體</th><th className="p-2">快照</th></tr></thead>
                <tbody>{audit?.items.map((entry) => (
                  <tr key={entry.id} className="border-b border-[var(--color-border-default)] align-top">
                    <td className="p-2 tabular">{entry.occurred_at}</td>
                    <td className="p-2">{entry.actor_email ?? entry.actor_id ?? "系統"}<br /><span className="font-mono">{entry.source_ip}</span></td>
                    <td className="p-2 font-mono">{entry.action}</td>
                    <td className="p-2">{entry.entity_type}<br /><span className="font-mono">{entry.entity_id}</span></td>
                    <td className="p-2"><details><summary>before／after</summary><pre className="max-w-md overflow-auto text-[10px]">{JSON.stringify({ before: entry.before_snapshot, after: entry.after_snapshot }, null, 2)}</pre></details></td>
                  </tr>
                ))}</tbody>
              </table>
            </div>
            <div className="mt-4 flex items-center justify-between text-sm">
              <span>第 {audit?.page ?? 1} 頁，共 {audit?.total ?? 0} 筆</span>
              <div className="flex gap-2"><Button variant="secondary" disabled={page <= 1} onClick={() => void loadAudit(page - 1)}>上一頁</Button><Button variant="secondary" disabled={!audit || page >= audit.total_pages} onClick={() => void loadAudit(page + 1)}>下一頁</Button></div>
            </div>
          </>
        )}
      </Card>

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <h2 className="mb-3 text-lg font-bold">去敏運維診斷 <Badge tone="warning">EE</Badge></h2>
          {diagnostics ? <>
            <StatusRow label="系統版本" value={diagnostics.system_version} />
            <StatusRow label="DB 健康" value={`${diagnostics.database.status} · ${diagnostics.database.connections} connections`} />
            <StatusRow label="Outbox pending" value={String(diagnostics.outbox.pending)} />
            <StatusRow label="Outbox failed" value={diagnostics.outbox.failed === null ? "Outbox 未追蹤；查 Webhook 嘗試" : String(diagnostics.outbox.failed)} />
            <StatusRow label="Webhook 失敗率" value={diagnostics.webhook.failure_rate ?? diagnostics.webhook.status} />
            <p className="mt-3 text-xs text-[var(--color-text-secondary)]">{diagnostics.sensitive_fields}</p>
            <pre className="mt-3 overflow-auto rounded bg-[var(--color-bg-subtle)] p-3 text-xs">{JSON.stringify(diagnostics.database.migration_versions, null, 2)}</pre>
          </> : <p className="text-sm text-[var(--color-text-secondary)]">需有效企業授權；不會以假數字填補未接入指標。</p>}
        </Card>
        <Card>
          <h2 className="mb-3 text-lg font-bold">安全備份與完整性驗證</h2>
          {backup ? backup.steps.map((step) => <div key={step.step} className="mb-3"><p className="text-sm font-semibold">{step.step}</p><pre className="my-2 overflow-auto rounded bg-[var(--color-bg-terminal)] p-3 text-xs text-[var(--color-text-terminal)]">{step.command}</pre><p className="text-xs text-[var(--color-text-secondary)]">{step.verification}</p></div>) : <p className="text-sm text-[var(--color-text-secondary)]">需有效企業授權；API 絕不執行破壞性備份指令。</p>}
        </Card>
      </div>
    </div>
  );
}
