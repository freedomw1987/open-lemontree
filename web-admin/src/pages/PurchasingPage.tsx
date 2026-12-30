import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";

import {
  ApiError,
  catalogApi,
  identityApi,
  purchasingApi,
  type Page,
  type Product,
  type PurchaseOrder,
  type Supplier,
  type Warehouse,
} from "../api";
import { Badge, Button, Card, ConfirmDialog, Field, inputClass } from "../components";
import { canConfirmReceipt, canConfirmReturn, purchaseTotal, remainingReturnQuantity } from "../purchasing";

const emptyPage = <T,>(): Page<T> => ({ items: [], total: 0, page: 1, page_size: 10, total_pages: 0 });
const newKey = (prefix: string) => `${prefix}-${crypto.randomUUID()}`;
const blankSupplier = { code: "", name: "", contact_name: "", phone: "", payment_terms: "NET30" };
type SupplierForm = typeof blankSupplier;
type DraftLine = { id: string; product_id: string; quantity: string; unit_cost: string };
const updatePayload = (supplier: Supplier, is_active: boolean) => ({
  name: supplier.name,
  contact_name: supplier.contact_name,
  phone: supplier.phone,
  payment_terms: supplier.payment_terms,
  is_active,
});

function errorMessage(reason: unknown): string {
  if (reason instanceof ApiError) {
    const details = reason.details.map((item) => `${item.field}：${item.message}`).join("；");
    return details ? `${reason.message}（${details}）` : reason.message;
  }
  return reason instanceof Error ? reason.message : String(reason);
}

function Th({ children }: { children: ReactNode }) {
  return <th className="px-3 py-3 text-left font-semibold text-[var(--color-text-secondary)]">{children}</th>;
}
function Td({ children, numeric = false }: { children: ReactNode; numeric?: boolean }) {
  return <td className={`px-3 py-3 align-top ${numeric ? "tabular-nums text-right" : ""} [&_a]:text-[var(--color-semantic-info)] [&_a]:underline [&_small]:mt-1 [&_small]:block [&_small]:text-xs [&_small]:text-[var(--color-text-muted)]`}>{children}</td>;
}
function Pagination({ page, onPage }: { page: Page<unknown>; onPage: (page: number) => void }) {
  return <div className="mt-4 flex flex-wrap items-center justify-end gap-2 text-sm"><span>共 {page.total} 筆 · 第 {page.page}／{Math.max(page.total_pages, 1)} 頁</span><Button variant="secondary" disabled={page.page <= 1} onClick={() => onPage(page.page - 1)}>上一頁</Button><Button variant="secondary" disabled={page.page >= page.total_pages} onClick={() => onPage(page.page + 1)}>下一頁</Button></div>;
}
function FormDialog({ title, children, onClose }: { title: string; children: ReactNode; onClose: () => void }) {
  return <div className="fixed inset-0 z-40 flex items-center justify-center overflow-y-auto bg-slate-900/40 p-4"><section role="dialog" aria-modal="true" aria-label={title} className="my-auto w-full max-w-3xl rounded-[var(--radius-lg)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-6 shadow-[var(--shadow-popover)]"><div className="mb-5 flex items-center justify-between"><h2 className="text-lg font-bold">{title}</h2><Button variant="secondary" onClick={onClose}>關閉</Button></div>{children}</section></div>;
}

/** DESIGN.md `/w/purchasing`：供應商 CRUD、多商品收貨、原層退貨與雙帳本追溯。 */
export function PurchasingPage({ onUnauthorized }: { onUnauthorized: () => void }) {
  const [tab, setTab] = useState<"suppliers" | "orders">("suppliers");
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [supplierPage, setSupplierPage] = useState<Page<Supplier>>(emptyPage<Supplier>);
  const [orderPage, setOrderPage] = useState<Page<PurchaseOrder>>(emptyPage<PurchaseOrder>);
  const [supplierOptions, setSupplierOptions] = useState<Supplier[]>([]);
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("all");
  const [supplierFilter, setSupplierFilter] = useState("");
  const [page, setPage] = useState(1);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [supplierForm, setSupplierForm] = useState<SupplierForm | null>(null);
  const [editing, setEditing] = useState<Supplier | null>(null);
  const [disableTarget, setDisableTarget] = useState<Supplier | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Supplier | null>(null);
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [receiptConfirm, setReceiptConfirm] = useState(false);
  const [receiptSupplier, setReceiptSupplier] = useState("");
  const [receiptWarehouse, setReceiptWarehouse] = useState("");
  const [paidMethod, setPaidMethod] = useState<"payable" | "bank">("payable");
  const [lines, setLines] = useState<DraftLine[]>([{ id: crypto.randomUUID(), product_id: "", quantity: "1", unit_cost: "1.0000" }]);
  const [returnOrder, setReturnOrder] = useState<PurchaseOrder | null>(null);
  const [returnQuantities, setReturnQuantities] = useState<Record<string, string>>({});
  const [returnConfirm, setReturnConfirm] = useState(false);

  useEffect(() => {
    void Promise.all([
      identityApi.warehouses({ status: "active", page: 1, page_size: 100 }),
      catalogApi.products({ status: "active", page: 1, page_size: 100 }),
      purchasingApi.suppliers({ status: "active", page: 1, page_size: 100 }),
    ]).then(([warehouseResult, productResult, supplierResult]) => {
      setWarehouses(warehouseResult.items);
      setProducts(productResult.items);
      setSupplierOptions(supplierResult.items);
      if (warehouseResult.items[0]) setReceiptWarehouse(warehouseResult.items[0].id);
      if (supplierResult.items[0]) setReceiptSupplier(supplierResult.items[0].id);
      if (productResult.items[0]) setLines([{ id: crypto.randomUUID(), product_id: productResult.items[0].id, quantity: "1", unit_cost: "1.0000" }]);
    }).catch((reason: unknown) => {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(errorMessage(reason));
    });
  }, [onUnauthorized]);

  const load = useCallback(async () => {
    try {
      if (tab === "suppliers") {
        setSupplierPage(await purchasingApi.suppliers({ q: q || undefined, status, page, page_size: 10 }));
      } else {
        setOrderPage(await purchasingApi.orders({ q: q || undefined, status, supplier_id: supplierFilter || undefined, page, page_size: 10 }));
      }
      setError("");
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(errorMessage(reason));
    }
  }, [tab, q, status, supplierFilter, page, onUnauthorized]);

  useEffect(() => {
    // 向 Rust API 同步篩選後資料；setState 只在 await 後發生。
    // oxlint-disable-next-line react/set-state-in-effect
    void load();
  }, [load]);

  const run = async (action: () => Promise<void>) => {
    setBusy(true); setError(""); setNotice("");
    try {
      await action();
      const refreshed = await purchasingApi.suppliers({ status: "active", page: 1, page_size: 100 });
      setSupplierOptions(refreshed.items);
      await load();
    } catch (reason) { setError(errorMessage(reason)); } finally { setBusy(false); }
  };

  const saveSupplier = (event: FormEvent) => {
    event.preventDefault();
    if (!supplierForm) return;
    void run(async () => {
      if (editing) {
        await purchasingApi.updateSupplier(editing.id, { ...supplierForm, is_active: editing.is_active });
        setNotice(`供應商 ${supplierForm.code} 已更新。`);
      } else {
        await purchasingApi.createSupplier(supplierForm);
        setNotice(`供應商 ${supplierForm.code} 已建立。`);
      }
      setSupplierForm(null); setEditing(null);
    });
  };

  const total = (() => { try { return purchaseTotal(lines); } catch { return "0.0000"; } })();
  const receiptValid = Boolean(receiptSupplier && receiptWarehouse && lines.length > 0 && lines.every((line) => line.product_id && canConfirmReturn(line.quantity, "999999999999999.9999", "0") && canConfirmReturn(line.unit_cost, "999999999999999.9999", "0")));

  const submitReceipt = (event: FormEvent) => {
    event.preventDefault();
    if (!receiptValid) { setError("請選啟用供應商、倉庫，並為每行輸入大於零的數量與四位內單位成本。"); return; }
    setReceiptConfirm(true);
  };

  const openReturn = (order: PurchaseOrder) => {
    setReturnOrder(order);
    setReturnQuantities(Object.fromEntries(order.lines.map((line) => [line.id, "0"])));
    setReturnConfirm(false);
  };
  const selectedReturns = returnOrder?.lines.filter((line) => {
    return canConfirmReturn(returnQuantities[line.id] ?? "0", "999999999999999.9999", "0");
  }) ?? [];
  const returnsValid = selectedReturns.length > 0 && selectedReturns.every((line) => canConfirmReturn(returnQuantities[line.id] ?? "0", line.quantity, line.returned_quantity));

  return <div className="space-y-5">
    <div className="flex flex-wrap items-end justify-between gap-3"><div><h1 className="text-2xl font-bold">供應商與採購入貨</h1><p className="text-sm text-[var(--color-text-secondary)]">M09-purchasing · 多商品 FIFO 原層成本 · Double-Entry AP／銀行 · 原子雙帳本</p></div><div className="flex gap-2"><Button variant="secondary" onClick={() => { setSupplierForm(blankSupplier); setEditing(null); }}>新增供應商</Button><Button onClick={() => setReceiptOpen(true)}>新增多商品入貨單</Button></div></div>
    <div className="flex gap-2"><Button variant={tab === "suppliers" ? "primary" : "secondary"} onClick={() => { setTab("suppliers"); setStatus("all"); setPage(1); }}>供應商</Button><Button variant={tab === "orders" ? "primary" : "secondary"} onClick={() => { setTab("orders"); setStatus("all"); setPage(1); }}>入貨單與退貨</Button></div>
    {error && <p className="rounded-[var(--radius-sm)] bg-red-50 p-3 text-sm text-[var(--color-semantic-danger)]">{error}</p>}
    {notice && <p className="rounded-[var(--radius-sm)] bg-emerald-50 p-3 text-sm text-emerald-700">{notice}</p>}
    <Card><div className="grid gap-3 md:grid-cols-4"><Field label="關鍵字"><input aria-label="採購關鍵字篩選" className={inputClass} value={q} onChange={(event) => { setQ(event.target.value); setPage(1); }} placeholder="代碼／名稱／PO 編號" /></Field><Field label="狀態"><select aria-label="採購狀態篩選" className={inputClass} value={status} onChange={(event) => { setStatus(event.target.value); setPage(1); }}><option value="all">全部狀態</option>{tab === "suppliers" ? <><option value="active">啟用</option><option value="inactive">停用</option></> : <><option value="received">received</option><option value="partially_returned">partially_returned</option><option value="returned">returned</option></>}</select></Field>{tab === "orders" && <Field label="供應商"><select aria-label="入貨單供應商篩選" className={inputClass} value={supplierFilter} onChange={(event) => { setSupplierFilter(event.target.value); setPage(1); }}><option value="">全部供應商</option>{supplierOptions.map((supplier) => <option key={supplier.id} value={supplier.id}>{supplier.code} · {supplier.name}</option>)}</select></Field>}<div className="flex items-end"><Button variant="secondary" onClick={() => { setQ(""); setStatus("all"); setSupplierFilter(""); setPage(1); }}>清除篩選</Button></div></div></Card>

    {tab === "suppliers" ? <Card><h2 className="mb-4 text-lg font-bold">供應商主數據</h2><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>代碼／名稱</Th><Th>聯絡</Th><Th>付款條件</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>{supplierPage.items.map((supplier) => <tr key={supplier.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{supplier.code}</b><small>{supplier.name}</small></Td><Td>{supplier.contact_name}<small>{supplier.phone}</small></Td><Td>{supplier.payment_terms}</Td><Td><Badge tone={supplier.is_active ? "success" : "warning"}>{supplier.is_active ? "啟用" : "停用"}</Badge></Td><Td><div className="flex flex-wrap gap-2"><Button variant="secondary" onClick={() => { setEditing(supplier); setSupplierForm({ code: supplier.code, name: supplier.name, contact_name: supplier.contact_name, phone: supplier.phone, payment_terms: supplier.payment_terms }); }}>編輯</Button>{supplier.is_active ? <Button variant="danger" onClick={() => setDisableTarget(supplier)}>停用</Button> : <Button variant="secondary" onClick={() => void run(async () => { await purchasingApi.updateSupplier(supplier.id, updatePayload(supplier, true)); setNotice("供應商已重新啟用。"); })}>啟用</Button>}<Button variant="secondary" onClick={() => setDeleteTarget(supplier)}>刪除未使用</Button></div></Td></tr>)}</tbody></table></div>{supplierPage.items.length === 0 && <p className="py-6 text-center text-sm text-[var(--color-text-muted)]">尚無供應商，請按「新增供應商」建立第一筆。</p>}<Pagination page={supplierPage} onPage={setPage} /></Card> :
    <Card><h2 className="mb-4 text-lg font-bold">入貨單與雙帳本追溯</h2><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>入貨單／供應商</Th><Th>狀態</Th><Th>總入貨成本</Th><Th>Stock Ledger／Journal</Th><Th>操作</Th></tr></thead><tbody>{orderPage.items.map((order) => <tr key={order.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{order.po_no}</b><small>{order.supplier_code} · {order.supplier_name}</small></Td><Td><Badge tone={order.status === "received" ? "success" : order.status === "returned" ? "warning" : "info"}>{order.status}</Badge></Td><Td numeric>{order.total_cost} {order.currency}</Td><Td><div className="space-y-1 text-xs">{order.ledger_ids.map((id) => <a key={id} href="#/w/inventory" title={`追溯 Stock Ledger ${id}`}>Ledger {id.slice(0, 8)}…</a>)}{order.journal_entry_id && <a href="#/w/accounting" title={`追溯 Journal ${order.journal_entry_id}`}>Journal {order.journal_entry_id.slice(0, 8)}…</a>}</div></Td><Td><Button variant="danger" disabled={order.status === "returned" || order.status === "cancelled"} onClick={() => openReturn(order)}>入貨退貨</Button></Td></tr>)}</tbody></table></div>{orderPage.items.length === 0 && <p className="py-6 text-center text-sm text-[var(--color-text-muted)]">尚無入貨單，請按「新增多商品入貨單」。</p>}<Pagination page={orderPage} onPage={setPage} /></Card>}

    {supplierForm && <FormDialog title={editing ? `編輯供應商 ${editing.code}` : "新增供應商"} onClose={() => { setSupplierForm(null); setEditing(null); }}><form className="grid gap-4 md:grid-cols-2" onSubmit={saveSupplier}><Field label="供應商代碼"><input required maxLength={64} readOnly={Boolean(editing)} className={inputClass} value={supplierForm.code} onChange={(event) => setSupplierForm({ ...supplierForm, code: event.target.value })} /></Field><Field label="名稱"><input required maxLength={200} className={inputClass} value={supplierForm.name} onChange={(event) => setSupplierForm({ ...supplierForm, name: event.target.value })} /></Field><Field label="聯絡人"><input maxLength={200} className={inputClass} value={supplierForm.contact_name} onChange={(event) => setSupplierForm({ ...supplierForm, contact_name: event.target.value })} /></Field><Field label="電話"><input maxLength={50} className={inputClass} value={supplierForm.phone} onChange={(event) => setSupplierForm({ ...supplierForm, phone: event.target.value })} /></Field><Field label="付款條件"><input maxLength={200} className={inputClass} value={supplierForm.payment_terms} onChange={(event) => setSupplierForm({ ...supplierForm, payment_terms: event.target.value })} /></Field><div className="flex items-end justify-end"><Button type="submit" disabled={busy}>儲存供應商</Button></div></form></FormDialog>}

    {receiptOpen && <FormDialog title="新增多商品入貨單（確認收貨）" onClose={() => { setReceiptOpen(false); setReceiptConfirm(false); }}><form className="space-y-4" onSubmit={submitReceipt}><div className="grid gap-4 md:grid-cols-3"><Field label="啟用供應商"><select required className={inputClass} value={receiptSupplier} onChange={(event) => setReceiptSupplier(event.target.value)}><option value="">請選擇</option>{supplierOptions.map((supplier) => <option key={supplier.id} value={supplier.id}>{supplier.code} · {supplier.name}</option>)}</select></Field><Field label="目標倉庫"><select required className={inputClass} value={receiptWarehouse} onChange={(event) => setReceiptWarehouse(event.target.value)}>{warehouses.map((warehouse) => <option key={warehouse.id} value={warehouse.id}>{warehouse.code} · {warehouse.name}</option>)}</select></Field><Field label="付款方式"><select className={inputClass} value={paidMethod} onChange={(event) => setPaidMethod(event.target.value as "payable" | "bank")}><option value="payable">應付帳款 2001（保留供應商往來）</option><option value="bank">銀行 1002</option></select></Field></div><div className="space-y-3">{lines.map((line, index) => <div key={line.id} className="grid items-end gap-3 rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3 md:grid-cols-[2fr_1fr_1fr_auto]"><Field label={`商品 ${index + 1}`}><select required className={inputClass} value={line.product_id} onChange={(event) => setLines(lines.map((item, at) => at === index ? { ...item, product_id: event.target.value } : item))}>{products.map((product) => <option key={product.id} value={product.id}>{product.sku} · {product.name}</option>)}</select></Field><Field label="數量"><input required min="0.0001" step="any" type="number" className={`${inputClass} tabular-nums`} value={line.quantity} onChange={(event) => setLines(lines.map((item, at) => at === index ? { ...item, quantity: event.target.value } : item))} /></Field><Field label="單位入貨成本"><input required min="0.0001" step="any" type="number" className={`${inputClass} tabular-nums`} value={line.unit_cost} onChange={(event) => setLines(lines.map((item, at) => at === index ? { ...item, unit_cost: event.target.value } : item))} /></Field><Button variant="secondary" disabled={lines.length === 1} onClick={() => setLines(lines.filter((_, at) => at !== index))}>移除</Button></div>)}</div><div className="flex flex-wrap items-center justify-between gap-3"><Button variant="secondary" onClick={() => setLines([...lines, { id: crypto.randomUUID(), product_id: products[0]?.id ?? "", quantity: "1", unit_cost: "1.0000" }])}>新增商品行</Button><p className="text-lg font-bold tabular-nums">總入貨成本：{total} HKD</p></div><div className="flex justify-end"><Button type="submit" disabled={busy}>確認收貨前檢查</Button></div></form></FormDialog>}

    {returnOrder && <FormDialog title={`入貨退貨 ${returnOrder.po_no}`} onClose={() => { setReturnOrder(null); setReturnConfirm(false); }}><div className="space-y-3"><p className="text-sm text-[var(--color-text-secondary)]">只可退原入貨單剩餘數量；系統會扣原 PO FIFO 層並保留原供應商 AP 往來。</p>{returnOrder.lines.map((line) => <div key={line.id} className="grid items-end gap-3 md:grid-cols-3"><Field label={`商品 ${line.product_id.slice(0, 8)}…`}><input readOnly className={inputClass} value={`原量 ${line.quantity} · 已退 ${line.returned_quantity}`} /></Field><Field label={`本次退貨（上限 ${remainingReturnQuantity(line.quantity, line.returned_quantity)}）`}><input min="0" max={remainingReturnQuantity(line.quantity, line.returned_quantity)} step="any" type="number" className={`${inputClass} tabular-nums`} value={returnQuantities[line.id] ?? "0"} onChange={(event) => setReturnQuantities({ ...returnQuantities, [line.id]: event.target.value })} /></Field><div className="text-sm tabular-nums">原單位成本 {line.unit_cost}</div></div>)}<div className="flex justify-end"><Button variant="danger" disabled={!returnsValid} onClick={() => { if (!returnsValid) { setError("退貨數量必須大於零且不可超退。"); return; } setReturnConfirm(true); }}>檢查退貨內容</Button></div></div></FormDialog>}

    {disableTarget && <ConfirmDialog title={`停用供應商 ${disableTarget.code}？`} description="停用是軟刪除：新入貨單不可再用，但歷史採購、Stock Ledger 與應付帳款仍完整保留。" confirmLabel="確認停用" busy={busy} onCancel={() => setDisableTarget(null)} onConfirm={() => void run(async () => { await purchasingApi.updateSupplier(disableTarget.id, updatePayload(disableTarget, false)); setDisableTarget(null); setNotice("供應商已軟刪除停用，歷史帳目仍可追溯。"); })} />}
    {deleteTarget && <ConfirmDialog title={`物理刪除供應商 ${deleteTarget.code}？`} description="只允許從未有入貨單的供應商；如已有入貨單，API 與 DB 都會拒絕，請改用停用。" confirmLabel="確認物理刪除" busy={busy} onCancel={() => setDeleteTarget(null)} onConfirm={() => void run(async () => { await purchasingApi.deleteSupplier(deleteTarget.id); setDeleteTarget(null); setNotice("未使用供應商已刪除。"); })} />}
    {receiptConfirm && <ConfirmDialog title="確認收貨並過帳？" description={`總成本 ${total} HKD，${lines.length} 項商品。\n此操作會在同一交易建立 +qty Stock Ledger、FIFO 成本層與 Debit 1201／Credit ${paidMethod === "payable" ? "2001" : "1002"} 分錄，不可直接修改。`} confirmLabel="確認收貨並過帳" busy={busy} onCancel={() => setReceiptConfirm(false)} onConfirm={() => { if (!canConfirmReceipt(true, receiptValid, total)) return; void run(async () => { const order = await purchasingApi.receive({ supplier_id: receiptSupplier, warehouse_id: receiptWarehouse, currency: "HKD", paid_method: paidMethod, lines: lines.map(({ product_id, quantity, unit_cost }) => ({ product_id, quantity, unit_cost })) }, newKey("purchase-receipt")); setReceiptConfirm(false); setReceiptOpen(false); setNotice(`${order.po_no} 收貨完成，Journal ${order.journal_entry_id ?? ""} 可追溯。`); }); }} />}
    {returnConfirm && returnOrder && <ConfirmDialog title={`確認退貨 ${returnOrder.po_no}？`} description={`本次 ${selectedReturns.length} 項商品。此操作會扣原 PO FIFO 層、寫 -qty 流水與沖回分錄，不可重複退貨。`} confirmLabel="確認入貨退貨" busy={busy} onCancel={() => setReturnConfirm(false)} onConfirm={() => void run(async () => { const returned = await purchasingApi.return(returnOrder.id, selectedReturns.map((line) => ({ original_line_id: line.id, quantity: returnQuantities[line.id] })), newKey("purchase-return")); setReturnConfirm(false); setReturnOrder(null); setNotice(`${returned.return_no} 退貨完成，Journal ${returned.journal_entry_id ?? ""} 可追溯。`); })} />}
  </div>;
}
