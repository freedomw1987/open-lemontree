import type { PaperSize, TerminalConfig } from "./types";

const CONFIG_KEY = "open-lemontree.pos.terminal";
const env = import.meta.env;

export function isPaperSize(value: unknown): value is PaperSize {
  return value === "58mm" || value === "80mm" || value === "A4";
}

export function paperPageRule(paperSize: PaperSize): string {
  if (paperSize === "A4") return "@page { size: A4; margin: 12mm; }";
  // 保留紙卷半自動長度契約；Chromium 不接受 `<寬> auto`，所以第二條以 320mm 長紙卷作可測 PDF fallback。
  return `@page { size: ${paperSize} auto; margin: 3mm; }\n@page { size: ${paperSize} 320mm; margin: 3mm; }`;
}

export function defaultTerminalConfig(): TerminalConfig {
  return {
    storeId: env.VITE_POS_STORE_ID ?? "",
    storeName: env.VITE_POS_STORE_NAME ?? "未綁定門店",
    warehouseId: env.VITE_POS_WAREHOUSE_ID ?? "",
    warehouseName: env.VITE_POS_WAREHOUSE_NAME ?? "未綁定倉庫",
    cashAccountId: env.VITE_POS_CASH_ACCOUNT_ID ?? "",
    bankAccountId: env.VITE_POS_BANK_ACCOUNT_ID ?? "",
    receivableAccountId: env.VITE_POS_RECEIVABLE_ACCOUNT_ID ?? "",
    webAdminUrl: env.VITE_WEB_ADMIN_URL ?? "/",
    // 80mm 係常見 POS 熱感機紙寬，預設比 58mm 少斷行風險，同時仍適合櫃檯機。
    paperSize: "80mm",
  };
}

export function loadTerminalConfig(): TerminalConfig {
  try {
    const raw = window.localStorage.getItem(CONFIG_KEY);
    if (!raw) return defaultTerminalConfig();
    const stored = { ...defaultTerminalConfig(), ...JSON.parse(raw) as Partial<TerminalConfig> };
    return { ...stored, paperSize: isPaperSize(stored.paperSize) ? stored.paperSize : "80mm" };
  } catch {
    return defaultTerminalConfig();
  }
}

export function saveTerminalConfig(config: TerminalConfig): void {
  const paperSize = isPaperSize(config.paperSize) ? config.paperSize : "80mm";
  window.localStorage.setItem(CONFIG_KEY, JSON.stringify({ ...config, paperSize }));
}

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
const ID_FIELDS: (keyof TerminalConfig)[] = ["storeId", "warehouseId", "cashAccountId", "bankAccountId", "receivableAccountId"];

export function isUuid(value: string): boolean {
  return UUID_PATTERN.test(value);
}

export function validateTerminalConfig(config: TerminalConfig): string | null {
  if (!config.storeName.trim() || !config.warehouseName.trim()) return "請填寫門店及倉庫顯示名稱";
  const invalid = ID_FIELDS.find((field) => !isUuid(config[field]));
  return invalid ? `${invalid} 必須是有效 UUID（例如 xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx）` : null;
}

export function terminalReady(config: TerminalConfig): boolean {
  return validateTerminalConfig(config) === null;
}
