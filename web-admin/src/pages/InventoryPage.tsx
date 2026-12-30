import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";

import {
  ApiError,
  catalogApi,
  identityApi,
  inventoryApi,
  type FifoCostLayer,
  type Page,
  type Product,
  type StockBalance,
  type StockLedger,
  type StockTake,
  type StockTransfer,
  type Warehouse,
} from "../api";
import { Badge, Button, Card, Field, inputClass } from "../components";
import { optionalStockTakeCost } from "../inventoryCost";

const emptyPage = <T,>(): Page<T> => ({ items: [], total: 0, page: 1, page_size: 10, total_pages: 0 });
const newKey = (prefix: string) => `${prefix}-${crypto.randomUUID()}`;

function errorMessage(reason: unknown): string {
  if (reason instanceof ApiError) {
    const details = reason.details.map((item) => `${item.field}：${item.message}`).join("；");
    return details ? `${reason.message}（${details}）` : reason.message;
  }
  return reason instanceof Error ? reason.message : String(reason);
}

function MovementLabels({ type }: { type: string }) {
  const labels: Record<string, string> = {
    receipt: "入庫", issue: "出庫", transfer_out: "調貨出庫", transfer_in: "調貨入庫",
    count_adjustment: "盤點調整", opening_balance: "期初餘額", purchase_receipt: "採購收貨", purchase_return: "採購退貨",
  };
  return <Badge tone={type === "receipt" || type === "transfer_in" ? "success" : "info"}>{labels[type] ?? type}</Badge>;
}

function Th({ children }: { children: ReactNode }) {
  return <th className="px-3 py-3 text-left font-semibold text-[var(--color-text-secondary)]">{children}</th>;
}

function Td({ children, numeric = false }: { children: ReactNode; numeric?: boolean }) {
  return <td className={`px-3 py-3 align-top ${numeric ? "tabular-nums text-right" : ""} [&_small]:mt-1 [&_small]:block [&_small]:text-xs [&_small]:text-[var(--color-text-muted)]`}>{children}</td>;
}

function Pagination({ page, onPage }: { page: { page: number; total_pages: number; total: number }; onPage: (page: number) => void }) {
  return <div className="mt-4 flex items-center justify-end gap-2 text-sm"><span className="mr-2 text-[var(--color-text-secondary)]">共 {page.total} 筆 · 第 {page.page}／{Math.max(page.total_pages, 1)} 頁</span><Button variant="secondary" disabled={page.page <= 1} onClick={() => onPage(page.page - 1)}>上一頁</Button><Button variant="secondary" disabled={page.page >= page.total_pages} onClick={() => onPage(page.page + 1)}>下一頁</Button></div>;
}

/** DESIGN.md `/w/inventory`：多倉總覽、不可變流水、FIFO 層、調貨與盤點。 */
export function InventoryPage({ onUnauthorized }: { onUnauthorized: () => void }) {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [productId, setProductId] = useState("");
  const [page, setPage] = useState(1);
  const [ledgerPage, setLedgerPage] = useState(1);
  const [stock, setStock] = useState<Page<StockBalance>>(emptyPage<StockBalance>);
  const [ledger, setLedger] = useState<Page<StockLedger>>(emptyPage<StockLedger>);
  const [layers, setLayers] = useState<FifoCostLayer[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [quantity, setQuantity] = useState("1");
  const [unitCost, setUnitCost] = useState("0.00");
  const [destinationId, setDestinationId] = useState("");
  const [actualQuantity, setActualQuantity] = useState("0");
  const [stockTakeCost, setStockTakeCost] = useState("");
  const [transfer, setTransfer] = useState<StockTransfer | null>(null);
  const [stockTake, setStockTake] = useState<StockTake | null>(null);

  useEffect(() => {
    void Promise.all([
      identityApi.warehouses({ status: "active", page: 1, page_size: 100 }),
      catalogApi.products({ status: "active", page: 1, page_size: 100 }),
    ]).then(([warehousePage, productPage]) => {
      setWarehouses(warehousePage.items);
      setProducts(productPage.items);
    }).catch((reason: unknown) => {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(errorMessage(reason));
    });
  }, [onUnauthorized]);

  const load = useCallback(async () => {
    try {
      const stockPage = await inventoryApi.stock({ warehouse_id: warehouseId || undefined, product_id: productId || undefined, page, page_size: 10 });
      setStock(stockPage);
      if (productId) {
        const [ledgerResult, layerResult] = await Promise.all([
          inventoryApi.ledger(productId, { warehouse_id: warehouseId || undefined, page: ledgerPage, page_size: 5 }),
          inventoryApi.layers(productId, { warehouse_id: warehouseId || undefined, page: 1, page_size: 100 }),
        ]);
        setLedger(ledgerResult);
        setLayers(layerResult.items);
      } else {
        setLedger(emptyPage<StockLedger>());
        setLayers([]);
      }
      setError("");
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(errorMessage(reason));
    }
  }, [warehouseId, productId, page, ledgerPage, onUnauthorized]);

  useEffect(() => {
    // 向 Rust API 同步外部資料；setState 只在 await 後發生。
    // oxlint-disable-next-line react/set-state-in-effect
    void load();
  }, [load]);

  const run = async (action: () => Promise<void>) => {
    setBusy(true); setError(""); setNotice("");
    try { await action(); await load(); } catch (reason) { setError(errorMessage(reason)); } finally { setBusy(false); }
  };

  const receipt = (event: FormEvent) => {
    event.preventDefault();
    if (!warehouseId || !productId) { setError("請先選擇倉庫與商品。"); return; }
    void run(async () => {
      await inventoryApi.receipt({ warehouse_id: warehouseId, product_id: productId, quantity, unit_cost: unitCost });
      setNotice("入庫已確認：不可變流水與 FIFO 批次已建立。");
    });
  };

  const issue = () => {
    if (!warehouseId || !productId) { setError("請先選擇倉庫與商品。"); return; }
    void run(async () => {
      const result = await inventoryApi.issue({ warehouse_id: warehouseId, product_id: productId, quantity });
      setNotice(`出庫已確認，FIFO 結轉成本 HK$${result.total_cost}。`);
    });
  };

  const createTransfer = (event: FormEvent) => {
    event.preventDefault();
    if (!warehouseId || !destinationId || !productId) { setError("調貨必須選擇來源倉、目標倉與商品。"); return; }
    void run(async () => {
      const created = await inventoryApi.createTransfer({ source_warehouse_id: warehouseId, destination_warehouse_id: destinationId, idempotency_key: newKey("transfer"), lines: [{ product_id: productId, quantity }] });
      setTransfer(created);
      setNotice("調貨單草稿已建立；確認完成才會雙邊記帳。");
    });
  };

  const createStockTake = (event: FormEvent) => {
    event.preventDefault();
    if (!warehouseId || !productId) { setError("盤點必須選擇倉庫與商品。"); return; }
    void run(async () => {
      const created = await inventoryApi.createStockTake({ warehouse_id: warehouseId, idempotency_key: newKey("stock-take"), lines: [{ product_id: productId, actual_quantity: actualQuantity, unit_cost: optionalStockTakeCost(stockTakeCost) }] });
      setStockTake(created);
      setNotice("盤點單草稿已建立，請依序提交及核准。");
    });
  };

  return <div className="space-y-5">
    <div><h1 className="text-2xl font-bold">多倉庫存、FIFO 成本與調貨盤點</h1><p className="text-sm text-[var(--color-text-secondary)]">M04-inventory · Stock Ledger append-only · 結餘由流水驅動 · 數量與金額精確十進位</p></div>
    {error && <p className="rounded-[var(--radius-sm)] bg-red-50 p-3 text-sm text-[var(--color-semantic-danger)]">{error}</p>}
    {notice && <p className="rounded-[var(--radius-sm)] bg-emerald-50 p-3 text-sm text-emerald-700">{notice}</p>}

    <Card>
      <div className="grid gap-4 md:grid-cols-4">
        <Field label="倉庫"><select className={inputClass} value={warehouseId} onChange={(event) => { setWarehouseId(event.target.value); setPage(1); setLedgerPage(1); setTransfer(null); setStockTake(null); }}><option value="">全部授權倉庫</option>{warehouses.map((warehouse) => <option key={warehouse.id} value={warehouse.id}>{warehouse.code} · {warehouse.name}</option>)}</select></Field>
        <Field label="商品（顯示流水與成本層）"><select className={inputClass} value={productId} onChange={(event) => { setProductId(event.target.value); setPage(1); setLedgerPage(1); }}><option value="">全部商品</option>{products.map((product) => <option key={product.id} value={product.id}>{product.sku} · {product.name}</option>)}</select></Field>
        <Field label="操作數量"><input required min="0.0001" step="any" type="number" className={`${inputClass} tabular-nums`} value={quantity} onChange={(event) => setQuantity(event.target.value)} /></Field>
        <Field label="入庫單位成本 HK$"><input required min="0" step="any" type="number" className={`${inputClass} tabular-nums`} value={unitCost} onChange={(event) => setUnitCost(event.target.value)} /></Field>
      </div>
      <form className="mt-4 flex flex-wrap gap-2" onSubmit={receipt}><Button type="submit" disabled={busy}>確認入庫</Button><Button variant="secondary" disabled={busy} onClick={issue}>確認出庫</Button><Button variant="secondary" disabled={busy} onClick={() => void load()}>重新整理</Button></form>
    </Card>

    <Card>
      <h2 className="mb-4 text-lg font-bold">多倉庫存總覽</h2>
      <div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>倉庫</Th><Th>商品</Th><Th>結餘</Th><Th>FIFO 估值 HK$</Th></tr></thead><tbody>{stock.items.map((item) => <tr key={`${item.warehouse_id}-${item.product_id}`} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{item.warehouse_code}</b><small>{item.warehouse_name}</small></Td><Td><b>{item.sku}</b><small>{item.product_name}</small></Td><Td numeric>{item.quantity}</Td><Td numeric>{item.valuation}</Td></tr>)}</tbody></table></div>
      {stock.items.length === 0 && <p className="py-6 text-center text-sm text-[var(--color-text-muted)]">所選範圍尚無庫存結餘。</p>}<Pagination page={stock} onPage={setPage} />
    </Card>

    {productId && <div className="grid items-start gap-5 xl:grid-cols-2">
      <Card><h2 className="mb-4 text-lg font-bold">不可變 Stock Ledger</h2><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>序號／類型</Th><Th>數量</Th><Th>單位成本</Th><Th>結轉成本</Th></tr></thead><tbody>{ledger.items.map((item) => <tr key={item.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>#{item.sequence}</b><small><MovementLabels type={item.movement_type} /></small></Td><Td numeric>{item.quantity}</Td><Td numeric>{item.unit_cost}</Td><Td numeric>{item.total_cost}</Td></tr>)}</tbody></table></div><Pagination page={ledger} onPage={setLedgerPage} /></Card>
      <Card><h2 className="mb-4 text-lg font-bold">FIFO 批次成本層</h2><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>批次序號</Th><Th>原始數量</Th><Th>剩餘數量</Th><Th>單位成本 HK$</Th></tr></thead><tbody>{layers.map((layer) => <tr key={layer.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td>#{layer.sequence}<small>{new Date(layer.received_at).toLocaleString()}</small></Td><Td numeric>{layer.original_qty}</Td><Td numeric>{layer.remaining_qty}</Td><Td numeric>{layer.unit_cost}</Td></tr>)}</tbody></table></div>{layers.length === 0 && <p className="py-6 text-center text-sm text-[var(--color-text-muted)]">此商品尚無成本層。</p>}</Card>
    </div>}

    <div className="grid items-start gap-5 lg:grid-cols-2">
      <Card><h2 className="mb-4 text-lg font-bold">跨倉調貨單</h2><form className="space-y-4" onSubmit={createTransfer}><Field label="目標倉庫"><select required className={inputClass} value={destinationId} onChange={(event) => setDestinationId(event.target.value)}><option value="">請選擇</option>{warehouses.filter((warehouse) => warehouse.id !== warehouseId).map((warehouse) => <option key={warehouse.id} value={warehouse.id}>{warehouse.code} · {warehouse.name}</option>)}</select></Field><Button type="submit" disabled={busy}>建立調貨草稿</Button></form>{transfer && <div className="mt-4 space-y-3 rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-4 text-sm"><p><b>狀態：</b><Badge tone={transfer.status === "completed" ? "success" : "info"}>{transfer.status}</Badge></p><p className="break-all text-xs">{transfer.id}</p>{transfer.status === "draft" && <div className="flex gap-2"><Button disabled={busy} onClick={() => void run(async () => { setTransfer(await inventoryApi.completeTransfer(transfer.id)); setNotice("調貨已完成：雙邊流水關聯、批次成本平移、總庫存守恆。"); })}>確認完成調貨</Button><Button variant="secondary" disabled={busy} onClick={() => void run(async () => setTransfer(await inventoryApi.cancelTransfer(transfer.id)))}>取消</Button></div>}</div>}</Card>
      <Card><h2 className="mb-4 text-lg font-bold">庫存盤點單</h2><form className="space-y-4" onSubmit={createStockTake}><Field label="實盤數量"><input required min="0" step="any" type="number" className={`${inputClass} tabular-nums`} value={actualQuantity} onChange={(event) => setActualQuantity(event.target.value)} /></Field><Field label="盤盈單位成本 HK$（選填）" hint="留白時由 server 採用最近 FIFO 成本；與入庫成本獨立，不會預設寫成 0。"><input min="0" step="any" type="number" className={`${inputClass} tabular-nums`} value={stockTakeCost} onChange={(event) => setStockTakeCost(event.target.value)} /></Field><Button type="submit" disabled={busy}>建立盤點草稿</Button></form>{stockTake && <div className="mt-4 space-y-3 rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-4 text-sm"><p><b>狀態：</b><Badge tone={stockTake.status === "approved" ? "success" : "info"}>{stockTake.status}</Badge></p><p className="break-all text-xs">{stockTake.id}</p><div className="flex flex-wrap gap-2">{stockTake.status === "draft" && <Button disabled={busy} onClick={() => void run(async () => setStockTake(await inventoryApi.submitStockTake(stockTake.id)))}>提交盤點</Button>}{stockTake.status === "submitted" && <Button disabled={busy} onClick={() => void run(async () => { setStockTake(await inventoryApi.approveStockTake(stockTake.id)); setNotice("盤點已核准：差異以新流水調整，歷史帳面保持不變。"); })}>核准並記帳</Button>}{["draft", "submitted"].includes(stockTake.status) && <Button variant="secondary" disabled={busy} onClick={() => void run(async () => setStockTake(await inventoryApi.cancelStockTake(stockTake.id)))}>取消</Button>}</div></div>}</Card>
    </div>
  </div>;
}
