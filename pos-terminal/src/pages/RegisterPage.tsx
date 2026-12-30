import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { catalogApi, posApi } from "../api";
import {
  addToCart, calculateCart, cartFingerprint, changeCartQuantity, totalCartQuantity,
  type CartLine, type Discount,
} from "../cart";
import { BarcodeInput } from "../components/BarcodeInput";
import { BodyPortal } from "../components/BodyPortal";
import { ErrorMessage } from "../components/ErrorMessage";
import { InfiniteSentinel } from "../components/InfiniteSentinel";
import { MobileCartLauncher, ProductCard } from "../components/ProductFeedback";
import { ReceiptDialog } from "../components/ReceiptDialog";
import { useInfinitePage } from "../hooks/useInfinitePage";
import { IdempotencyIntent, runWithIdempotency } from "../idempotency";
import { ZERO } from "../money";
import { notifyPosChanged } from "../events";
import { terminalReady } from "../terminalConfig";
import type { CheckoutRequest, Client, CustomFieldDefinition, SalesOrder, TerminalConfig } from "../types";
import { validatePayment } from "../validation";

function fieldText(value: unknown): string {
  return value === true ? "是" : value === false ? "否" : String(value);
}

export function RegisterPage({ config }: { config: TerminalConfig }) {
  const [cart, setCart] = useState<CartLine[]>([]);
  const [searchInput, setSearchInput] = useState("");
  const [query, setQuery] = useState("");
  const [clients, setClients] = useState<Client[]>([]);
  const [definitions, setDefinitions] = useState<CustomFieldDefinition[]>([]);
  const [clientId, setClientId] = useState("");
  const [discountKind, setDiscountKind] = useState<Discount["kind"]>("fixed");
  const [discountValue, setDiscountValue] = useState("0");
  const [taxRate, setTaxRate] = useState("0");
  const [shipping, setShipping] = useState("0");
  const [accountCode, setAccountCode] = useState("1001");
  const [checkoutError, setCheckoutError] = useState<Error | null>(null);
  const [scanError, setScanError] = useState<Error | null>(null);
  const [auxiliaryError, setAuxiliaryError] = useState<Error | null>(null);
  const [notice, setNotice] = useState<ReactNode>("");
  const [pending, setPending] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [justAddedId, setJustAddedId] = useState<string | null>(null);
  const [bumpTick, setBumpTick] = useState(0);
  const [receipt, setReceipt] = useState<{ order: SalesOrder; productNames: Record<string, string> } | null>(null);
  const [intent] = useState(() => new IdempotencyIntent());

  const fetchProducts = useCallback((page: number) => posApi.products(query, page, 20), [query]);
  const productList = useInfinitePage(fetchProducts);

  useEffect(() => {
    void catalogApi.clients().then((result) => setClients(result.items)).catch((cause: unknown) => {
      setAuxiliaryError(cause instanceof Error ? cause : new Error(String(cause)));
    });
    void catalogApi.customFields().then((result) => setDefinitions(result.items)).catch((cause: unknown) => {
      setAuxiliaryError(cause instanceof Error ? cause : new Error(String(cause)));
    });
  }, []);

  const discount = useMemo<Discount | null>(() => discountValue.trim() === "" || discountValue === "0"
    ? null
    : { kind: discountKind, value: discountValue }, [discountKind, discountValue]);
  const calculation = useMemo(() => {
    if (cart.length === 0) return { result: null, error: null };
    try {
      return { result: calculateCart(cart, discount, taxRate, shipping), error: null };
    } catch (cause) {
      return { result: null, error: cause instanceof Error ? cause : new Error(String(cause)) };
    }
  }, [cart, discount, taxRate, shipping]);
  const itemCount = totalCartQuantity(cart);
  const total = calculation.result?.total ?? ZERO;

  const add = useCallback((product: CartLine["product"]) => {
    setCart((current) => addToCart(current, product));
    setJustAddedId(product.id);
    setBumpTick((tick) => tick + 1);
    setNotice(`已加入「${product.name}」`);
    setScanError(null);
    window.setTimeout(() => setJustAddedId((current) => current === product.id ? null : current), 650);
  }, []);

  const scan = async (barcode: string) => {
    setScanError(null);
    try {
      const result = await posApi.products(barcode, 1, 100);
      const exact = result.items.find((product) => product.barcode === barcode);
      if (exact) {
        add(exact);
      } else if (result.items.length === 1 && result.items[0]) {
        add(result.items[0]);
      } else {
        setSearchInput(barcode);
        setQuery(barcode);
        setNotice(result.items.length === 0 ? `找不到條碼 ${barcode}，已帶入手動搜尋` : `條碼 ${barcode} 有多個近似結果，請點選商品`);
      }
    } catch (cause) {
      setScanError(cause instanceof Error ? cause : new Error(String(cause)));
    }
  };

  const checkout = async () => {
    if (!calculation.result) return;
    setCheckoutError(null);
    if (!terminalReady(config)) {
      setCheckoutError(new Error("請先完成門店、倉庫及付款科目綁定（UUID 格式）"));
      return;
    }
    try {
      const payment = validatePayment(accountCode, clientId || null, config);
      const fingerprint = cartFingerprint(cart, discount, taxRate, shipping, accountCode, clientId || null, config.storeId, config.warehouseId);
      const payload: CheckoutRequest = {
        store_id: config.storeId,
        warehouse_id: config.warehouseId,
        currency: cart[0]?.product.currency ?? "HKD",
        client_id: clientId || null,
        lines: calculation.result.lines.map((line) => ({
          product_id: line.productId,
          quantity: line.quantity,
          unit_price: line.unitPrice,
          discount_amount: line.discountAmount,
        })),
        discount,
        tax_rate: taxRate,
        shipping_total: calculation.result.shippingTotal,
        payment: {
          method: accountCode === "1001" ? "cash" : accountCode === "1002" ? "bank" : "receivable",
          account_id: payment.accountId,
          client_id: payment.clientId,
        },
      };
      setPending(true);
      const order = await runWithIdempotency(intent, fingerprint, (key) => posApi.checkout(payload, key));
      const productNames = Object.fromEntries(cart.map((line) => [line.product.id, line.product.name]));
      setReceipt({ order, productNames });
      setCart([]);
      setDiscountValue("0");
      setTaxRate("0");
      setShipping("0");
      setDrawerOpen(false);
      setNotice(<>結帳成功：<strong className="receipt-order-number">{order.order_no}</strong></>);
      notifyPosChanged();
    } catch (cause) {
      setCheckoutError(cause instanceof Error ? cause : new Error(String(cause)));
    } finally {
      setPending(false);
    }
  };

  const selectedClient = clients.find((client) => client.id === clientId);
  const productFields = definitions.filter((field) => field.enabled && field.showInPos && field.entity === "product");
  const clientFields = definitions.filter((field) => field.enabled && field.showInPos && field.entity === "client");

  const cartContent = <div className="space-y-3">
    <label className="block text-sm font-semibold">客戶（應收 1101 必選）
      <select aria-label="結帳客戶" value={clientId} onChange={(event) => setClientId(event.target.value)}
        className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3">
        <option value="">門市散客</option>
        {clients.map((client) => <option key={client.id} value={client.id}>{client.name}（{client.code}）</option>)}
      </select>
    </label>
    {selectedClient && clientFields.length > 0 && <div className="rounded-[var(--radius-sm)] bg-[var(--color-accent-ee-soft)] p-2 text-xs">
      {clientFields.map((field) => {
        const value = selectedClient.custom_fields[field.key];
        return value === undefined || value === null || value === "" ? null : <span key={field.id} className="mr-2">{field.label}: {fieldText(value)}</span>;
      })}
    </div>}
    <div className="max-h-[32vh] space-y-2 overflow-y-auto">
      {cart.length === 0 && <p className="rounded-[var(--radius-md)] border border-dashed border-[var(--color-border-default)] p-6 text-center text-sm text-[var(--color-text-secondary)]">掃碼或點擊商品加入購物車</p>}
      {cart.map((line) => <div key={line.product.id} className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-3">
        <div className="flex items-center justify-between gap-2"><strong>{line.product.name}</strong><span className="font-mono text-sm">{line.product.price}</span></div>
        <div className="mt-2 flex items-center gap-2">
          <button type="button" aria-label={`減少 ${line.product.name}`} onClick={() => setCart((current) => changeCartQuantity(current, line.product.id, "-1"))} className="min-h-[44px] min-w-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)]">−</button>
          <span className="min-w-16 text-center font-mono font-bold">{line.quantity}</span>
          <button type="button" aria-label={`增加 ${line.product.name}`} onClick={() => setCart((current) => changeCartQuantity(current, line.product.id, "1"))} className="min-h-[44px] min-w-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)]">＋</button>
          <button type="button" onClick={() => setCart((current) => current.filter((item) => item.product.id !== line.product.id))} className="min-h-[44px] px-3 text-sm text-[var(--color-semantic-danger)]">移除</button>
        </div>
        <label className="mt-2 block text-xs">行折扣
          <input aria-label={`${line.product.name} 行折扣`} inputMode="decimal" value={line.lineDiscount}
            onChange={(event) => setCart((current) => current.map((item) => item.product.id === line.product.id ? { ...item, lineDiscount: event.target.value } : item))}
            className="ml-2 min-h-[44px] w-28 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-2 text-right font-mono" />
        </label>
      </div>)}
    </div>
    <div className="grid grid-cols-2 gap-2 border-t border-[var(--color-border-default)] pt-3 text-sm">
      <label>折扣類型<select aria-label="折扣類型" value={discountKind} onChange={(event) => setDiscountKind(event.target.value as Discount["kind"])} className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-2"><option value="fixed">定額</option><option value="percent">百分比</option></select></label>
      <label>折扣值<input aria-label="折扣值" inputMode="decimal" value={discountValue} onChange={(event) => setDiscountValue(event.target.value)} className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-2 text-right font-mono" /></label>
      <label>稅率 %<input aria-label="稅率" inputMode="decimal" value={taxRate} onChange={(event) => setTaxRate(event.target.value)} className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-2 text-right font-mono" /></label>
      <label>運費<input aria-label="運費" inputMode="decimal" value={shipping} onChange={(event) => setShipping(event.target.value)} className="mt-1 min-h-[44px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-2 text-right font-mono" /></label>
    </div>
    <div role="group" aria-label="付款方式" className="grid grid-cols-3 gap-2">
      {[["1001", "現金"], ["1002", "銀行／刷卡"], ["1101", "應收"]].map(([code, label]) => <button key={code} type="button" aria-pressed={accountCode === code} onClick={() => setAccountCode(code!)}
        className={`min-h-[46px] rounded-[var(--radius-sm)] border-2 px-2 text-sm font-bold ${accountCode === code ? "border-[var(--color-brand-primary)] bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)]" : "border-[var(--color-border-default)] bg-[var(--color-bg-surface)]"}`}>{label}<span className="block text-xs">{code}</span></button>)}
    </div>
    <dl className="space-y-1 border-t border-[var(--color-border-default)] pt-3 text-sm">
      <div className="flex justify-between"><dt>小計</dt><dd className="font-mono">{calculation.result?.subtotal ?? ZERO}</dd></div>
      <div className="flex justify-between"><dt>折扣</dt><dd className="font-mono">{calculation.result?.discountTotal ?? ZERO}</dd></div>
      <div className="flex justify-between"><dt>稅項</dt><dd className="font-mono">{calculation.result?.taxTotal ?? ZERO}</dd></div>
      <div className="flex justify-between"><dt>運費</dt><dd className="font-mono">{calculation.result?.shippingTotal ?? ZERO}</dd></div>
      <div className="flex justify-between text-xl font-bold"><dt>應付（{itemCount} 件）</dt><dd className="font-mono text-[var(--color-brand-primary)]">{total}</dd></div>
    </dl>
    {calculation.error && <ErrorMessage error={calculation.error} />}
    {checkoutError && <ErrorMessage error={checkoutError} />}
    <button type="button" disabled={cart.length === 0 || pending || Boolean(calculation.error)} onClick={() => void checkout()}
      className="min-h-[52px] w-full rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] text-base font-bold text-[var(--color-bg-surface)] disabled:opacity-50">
      {pending ? "結帳處理中…" : checkoutError ? "重試結帳（沿用同一 Key）" : "收款結帳"}
    </button>
  </div>;

  return <div className="relative pb-24 lg:pb-0">
    {notice && <p role="status" className="mb-3 rounded-[var(--radius-sm)] bg-[var(--color-brand-soft)] px-3 py-2 text-sm text-[var(--color-brand-primary)]">{notice}</p>}
    {auxiliaryError && <div className="mb-3"><ErrorMessage error={auxiliaryError} /></div>}
    {scanError && <div className="mb-3"><ErrorMessage error={scanError} /></div>}
    <div className="grid gap-4 lg:grid-cols-12">
      <section className="space-y-3 lg:col-span-7">
        <h1 className="text-2xl font-bold">掃碼開單</h1>
        <BarcodeInput onScan={scan} />
        <div className="flex flex-wrap gap-2">
          <input aria-label="手動商品搜尋" value={searchInput} onChange={(event) => setSearchInput(event.target.value)} placeholder="SKU／條碼／商品名稱"
            className="min-h-[44px] min-w-52 flex-1 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-3" />
          <button type="button" onClick={() => setQuery(searchInput.trim())} className="min-h-[44px] rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] px-4 font-bold text-[var(--color-bg-surface)]">搜尋</button>
          <button type="button" onClick={() => { setSearchInput(""); setQuery(""); }} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-4">清除篩選</button>
        </div>
        {productList.error && <ErrorMessage error={productList.error} onRetry={productList.reload} />}
        <div className="grid gap-3 sm:grid-cols-2">
          {productList.items.map((product) => {
            const inCart = cart.find((line) => line.product.id === product.id)?.quantity ?? ZERO;
            return <div key={product.id}>
              <ProductCard product={product} justAdded={justAddedId === product.id} inCartQuantity={inCart} onAdd={() => add(product)} />
              <div className="mt-1 flex flex-wrap gap-1 text-xs">
                {productFields.map((field) => {
                  const value = product.custom_fields[field.key];
                  return value === undefined || value === null || value === "" ? null : <span key={field.id} className="rounded bg-[var(--color-brand-soft)] px-2 py-1">{field.label}: {fieldText(value)}</span>;
                })}
              </div>
            </div>;
          })}
        </div>
        <InfiniteSentinel loaded={productList.loaded} itemCount={productList.items.length} hasNext={productList.nextPage !== null}
          loading={productList.loading} onLoadMore={() => void productList.loadMore()} emptyText="暫無商品，請調整搜尋或到 Web Admin 建立商品" />
      </section>
      <aside key={`desktop-${bumpTick}`} className={`hidden rounded-[var(--radius-md)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-4 shadow-[var(--shadow-card)] lg:col-span-5 lg:block ${bumpTick > 0 ? "animate-cart-bump" : ""}`}>
        <h2 className="mb-3 text-lg font-bold">結帳購物車</h2>{cartContent}
      </aside>
    </div>
    <div className="no-print fixed bottom-3 left-3 right-3 z-40 lg:hidden">
      <MobileCartLauncher key={bumpTick} itemCount={itemCount} total={total} bumpTick={bumpTick} onClick={() => setDrawerOpen(true)} />
    </div>
    {drawerOpen && <BodyPortal><div className="no-print surface-overlay fixed inset-0 z-50 lg:hidden" onClick={() => setDrawerOpen(false)}>
      <section role="dialog" aria-modal="true" aria-label="行動購物車" onClick={(event) => event.stopPropagation()}
        className="animate-drawer-up absolute bottom-0 left-0 right-0 max-h-[88vh] overflow-y-auto rounded-t-[var(--radius-lg)] bg-[var(--color-bg-surface)] px-4 pt-3 pb-6">
        <div className="mb-3 flex items-center justify-between"><h2 className="text-lg font-bold">結帳購物車（{itemCount} 件）</h2>
          <button type="button" aria-label="收起購物車" onClick={() => setDrawerOpen(false)} className="min-h-[44px] min-w-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)]">↓</button></div>
        {cartContent}
      </section>
    </div></BodyPortal>}
    {receipt && <ReceiptDialog order={receipt.order} productNames={receipt.productNames} onClose={() => setReceipt(null)} />}
  </div>;
}
