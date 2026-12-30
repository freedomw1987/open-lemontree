import { fixed, positive } from "./money";
import type { RefundRequest, SalesOrderLine, TerminalConfig } from "./types";

export function validatePayment(accountCode: string, clientId: string | null, config: TerminalConfig) {
  if (accountCode === "1101" && (!clientId || clientId.trim() === "")) {
    throw new Error("應收帳款（1101）必須選擇客戶，請先選客戶再結帳");
  }
  const accountId = accountCode === "1001"
    ? config.cashAccountId
    : accountCode === "1002"
      ? config.bankAccountId
      : accountCode === "1101"
        ? config.receivableAccountId
        : "";
  if (!accountId) throw new Error(`付款科目 ${accountCode} 未綁定，請完成終端機設定`);
  return { accountId, clientId: accountCode === "1101" ? clientId : clientId || null };
}

export function validateRefundQuantities(
  originalLines: SalesOrderLine[],
  requested: { originalLineId: string; quantity: string }[],
): RefundRequest["lines"] {
  if (requested.length === 0) throw new Error("請至少輸入一行退貨數量");
  return requested.map((request) => {
    const original = originalLines.find((line) => line.id === request.originalLineId);
    if (!original) throw new Error("找不到原訂單明細，請重新載入訂單");
    const quantity = positive(request.quantity, "退貨數量");
    const cumulative = quantity.plus(original.refunded_quantity);
    if (cumulative.greaterThan(original.quantity)) {
      throw new Error(`累計退貨量 ${fixed(cumulative)} 超過原訂單數量 ${original.quantity}，請減少退貨數量`);
    }
    return { original_line_id: request.originalLineId, quantity: fixed(quantity) };
  });
}
