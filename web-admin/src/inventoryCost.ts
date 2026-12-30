/** 盤點成本留白代表使用 server 最近 FIFO 成本；絕不以入庫欄位的 0.00 偷渡成盤盈成本。 */
export function optionalStockTakeCost(value: string): string | undefined {
  const trimmed = value.trim();
  return trimmed === "" ? undefined : trimmed;
}
