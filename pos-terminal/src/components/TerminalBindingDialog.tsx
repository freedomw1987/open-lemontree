import { useState } from "react";
import { saveTerminalConfig, validateTerminalConfig } from "../terminalConfig";
import { BodyPortal } from "./BodyPortal";
import type { TerminalConfig } from "../types";

const FIELDS: { key: keyof TerminalConfig; label: string }[] = [
  { key: "storeName", label: "門店顯示名稱" },
  { key: "storeId", label: "門店 UUID" },
  { key: "warehouseName", label: "倉庫顯示名稱" },
  { key: "warehouseId", label: "倉庫 UUID" },
  { key: "cashAccountId", label: "現金 1001 科目 UUID" },
  { key: "bankAccountId", label: "銀行 1002 科目 UUID" },
  { key: "receivableAccountId", label: "應收 1101 科目 UUID" },
  { key: "webAdminUrl", label: "Web Admin URL" },
];

export function TerminalBindingDialog({ initial, onSave, onClose }: {
  initial: TerminalConfig;
  onSave: (config: TerminalConfig) => void;
  onClose: () => void;
}) {
  const [config, setConfig] = useState(initial);
  const [error, setError] = useState("");
  const save = () => {
    const validationError = validateTerminalConfig(config);
    if (validationError) {
      setError(validationError);
      return;
    }
    saveTerminalConfig(config);
    onSave(config);
  };
  return <BodyPortal><div role="dialog" aria-modal="true" aria-label="終端機綁定" className="no-print surface-overlay fixed inset-0 z-50 overflow-y-auto p-4">
    <div className="mx-auto max-w-2xl rounded-[var(--radius-lg)] bg-[var(--color-bg-surface)] p-6">
      <h2 className="text-xl font-bold">終端機綁定</h2>
      <p className="mt-1 text-sm text-[var(--color-text-secondary)]">UUID 可由 Web Admin 主檔取得；這裡只保存非敏感綁定設定。店員工作階段由 POS 原生登入獨立管理，不依賴 Web Admin localStorage。</p>
      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        {FIELDS.map((field) => <label key={field.key} className="text-sm font-medium">{field.label}
          <input value={config[field.key]} onChange={(event) => setConfig({ ...config, [field.key]: event.target.value })}
            className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3 font-mono" />
        </label>)}
        <label className="text-sm font-medium">列印紙張
          <select aria-label="列印紙張" value={config.paperSize} onChange={(event) => setConfig({ ...config, paperSize: event.target.value as TerminalConfig["paperSize"] })}
            className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3">
            <option value="80mm">80mm 熱感紙（預設）</option>
            <option value="58mm">58mm 熱感紙</option>
            <option value="A4">A4</option>
          </select>
        </label>
      </div>
      {error && <p role="alert" className="mt-3 text-sm text-[var(--color-semantic-danger)]">{error}</p>}
      <div className="mt-5 flex justify-end gap-2">
        <button type="button" onClick={onClose} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-4">取消</button>
        <button type="button" onClick={save} className="min-h-[44px] rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] px-4 font-bold text-[var(--color-bg-surface)]">儲存綁定</button>
      </div>
    </div>
  </div></BodyPortal>;
}
