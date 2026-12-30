import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";

import {
  ApiError,
  catalogApi,
  type CatalogListParams,
  type Client,
  type ClientInput,
  type CustomFieldDefinition,
  type CustomFieldInput,
  type CustomFieldType,
  type Page,
  type Product,
  type ProductInput,
} from "../api";
import { Badge, Button, Card, Field, inputClass } from "../components";

type Tab = "products" | "clients" | "fields";
type Notify = () => void;

const emptyPage = <T,>(): Page<T> => ({ items: [], total: 0, page: 1, page_size: 10, total_pages: 0 });

function message(reason: unknown): string {
  if (reason instanceof ApiError) {
    const details = reason.details.map((item) => `${item.field}：${item.message}`).join("；");
    return details ? `${reason.message}（${details}）` : reason.message;
  }
  return reason instanceof Error ? reason.message : String(reason);
}

function usePaged<T>(fetcher: (params: CatalogListParams) => Promise<Page<T>>, onUnauthorized: Notify) {
  const [params, setParams] = useState<CatalogListParams>({ q: "", status: "active", page: 1, page_size: 10 });
  const [data, setData] = useState<Page<T>>(emptyPage<T>);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const load = useCallback(async () => {
    try {
      setData(await fetcher(params));
      setError("");
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(message(reason));
    } finally {
      setBusy(false);
    }
  }, [fetcher, onUnauthorized, params]);
  useEffect(() => {
    // 向 Rust API 同步分頁資料；setState 只在 await 後發生。
    // oxlint-disable-next-line react/set-state-in-effect
    void load();
  }, [load]);
  return { data, params, setParams, busy, error, setError, reload: load };
}

function useDefinitions(entity: "product" | "client", onUnauthorized: Notify) {
  const [definitions, setDefinitions] = useState<CustomFieldDefinition[]>([]);
  useEffect(() => {
    void catalogApi.customFields({ entity, status: "active", page: 1, page_size: 100 })
      .then((page) => setDefinitions(page.items))
      .catch((reason: unknown) => {
        if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      });
  }, [entity, onUnauthorized]);
  return definitions;
}

function defaults(definitions: CustomFieldDefinition[]): Record<string, unknown> {
  return Object.fromEntries(
    definitions.filter((field) => field.default_value !== null && field.default_value !== undefined)
      .map((field) => [field.key, field.default_value]),
  );
}

function DynamicFields({ definitions, values, onChange }: {
  definitions: CustomFieldDefinition[];
  values: Record<string, unknown>;
  onChange: (values: Record<string, unknown>) => void;
}) {
  if (definitions.length === 0) return <p className="text-sm text-[var(--color-text-muted)] sm:col-span-2">此行業尚未註冊自定義欄位。</p>;
  return definitions.map((definition) => {
    const value = values[definition.key];
    const update = (next: unknown) => onChange({ ...values, [definition.key]: next });
    const label = `${definition.label}${definition.required ? " *" : ""}`;
    const key = definition.key;
    if (definition.field_type === "boolean") {
      return <label key={key} className="flex items-center gap-2 py-2 text-sm"><input type="checkbox" checked={value === true} onChange={(event) => update(event.target.checked)} />{label}<span className="text-xs text-[var(--color-text-muted)]">{definition.showInPos ? "POS 顯示" : "POS 隱藏"}</span></label>;
    }
    if (definition.field_type === "enum") {
      return <Field key={key} label={label} hint={definition.showInPos ? "同步顯示於 POS" : undefined}><select required={definition.required} className={inputClass} value={typeof value === "string" ? value : ""} onChange={(event) => update(event.target.value)}><option value="">請選擇</option>{definition.enum_options.map((option) => <option key={option} value={option}>{option}</option>)}</select></Field>;
    }
    const type = definition.field_type === "number" ? "number" : definition.field_type === "date" ? "date" : "text";
    return <Field key={key} label={label} hint={definition.showInPos ? "同步顯示於 POS" : undefined}><input required={definition.required} type={type} step={type === "number" ? "any" : undefined} className={inputClass} value={typeof value === "string" || typeof value === "number" ? String(value) : ""} onChange={(event) => update(type === "number" && event.target.value !== "" ? Number(event.target.value) : event.target.value)} /></Field>;
  });
}

function Filters({ params, setParams, definitions, barcode, onAdd, addLabel }: {
  params: CatalogListParams;
  setParams: (params: CatalogListParams) => void;
  definitions?: CustomFieldDefinition[];
  barcode?: boolean;
  onAdd: () => void;
  addLabel: string;
}) {
  const filterable = definitions?.filter((field) => field.filterable) ?? [];
  return <div className="mb-4 flex flex-wrap items-center gap-2">
    <input aria-label="關鍵字篩選" className={`${inputClass} max-w-xs`} placeholder="搜尋名稱／編號" value={params.q ?? ""} onChange={(event) => setParams({ ...params, q: event.target.value, page: 1 })} />
    {barcode && <input aria-label="條碼搜尋" className={`${inputClass} max-w-xs`} placeholder="輸入完整條碼" value={params.barcode ?? ""} onChange={(event) => setParams({ ...params, barcode: event.target.value, page: 1 })} />}
    <select aria-label="狀態篩選" className={`${inputClass} max-w-32`} value={params.status} onChange={(event) => setParams({ ...params, status: event.target.value, page: 1 })}><option value="active">啟用中</option><option value="inactive">已停用</option><option value="all">全部狀態</option></select>
    {filterable.length > 0 && <><select aria-label="自定義篩選欄位" className={`${inputClass} max-w-44`} value={params.filter_key ?? ""} onChange={(event) => setParams({ ...params, filter_key: event.target.value, filter_value: "", page: 1 })}><option value="">自定義欄位篩選</option>{filterable.map((field) => <option key={field.key} value={field.key}>{field.label}</option>)}</select>{params.filter_key && <input aria-label="自定義篩選值" className={`${inputClass} max-w-44`} placeholder="篩選值" value={params.filter_value ?? ""} onChange={(event) => setParams({ ...params, filter_value: event.target.value, page: 1 })} />}</>}
    <Button variant="secondary" onClick={() => setParams({ q: "", status: "active", page: 1, page_size: params.page_size })}>清除篩選</Button><span className="grow" /><Button onClick={onAdd}>{addLabel}</Button>
  </div>;
}

function Pagination<T>({ data, params, setParams }: { data: Page<T>; params: CatalogListParams; setParams: (params: CatalogListParams) => void }) {
  return <div className="mt-4 flex flex-wrap items-center justify-between gap-3 text-sm text-[var(--color-text-secondary)]"><span>顯示第 {data.total === 0 ? 0 : (data.page - 1) * data.page_size + 1}–{Math.min(data.page * data.page_size, data.total)} 筆 · 共 {data.total} 筆</span><div className="flex items-center gap-2"><select aria-label="每頁筆數" className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 py-1" value={params.page_size} onChange={(event) => setParams({ ...params, page_size: Number(event.target.value), page: 1 })}>{[5, 10, 20].map((size) => <option key={size} value={size}>每頁 {size} 筆</option>)}</select><Button variant="secondary" disabled={data.page <= 1} onClick={() => setParams({ ...params, page: data.page - 1 })}>上一頁</Button><span>{data.page}／{Math.max(data.total_pages, 1)}</span><Button variant="secondary" disabled={data.page >= data.total_pages} onClick={() => setParams({ ...params, page: data.page + 1 })}>下一頁</Button></div></div>;
}

function Modal({ title, children, onClose }: { title: string; children: ReactNode; onClose: () => void }) {
  return <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/40 p-4" role="dialog" aria-modal="true" aria-label={title}><Card className="max-h-[90vh] w-full max-w-2xl overflow-y-auto"><div className="mb-5 flex items-center justify-between"><h2 className="text-lg font-bold">{title}</h2><Button variant="secondary" onClick={onClose}>關閉</Button></div>{children}</Card></div>;
}

function Confirm({ label, onCancel, onConfirm }: { label: string; onCancel: () => void; onConfirm: () => void }) {
  return <Modal title="確認停用" onClose={onCancel}><p className="text-sm">確定要停用「{label}」？系統只會寫入軟刪除標記，歷史關聯與交易資料會完整保留。</p><div className="mt-6 flex justify-end gap-2"><Button variant="secondary" onClick={onCancel}>取消</Button><Button variant="danger" onClick={onConfirm}>確認停用</Button></div></Modal>;
}

function ErrorBanner({ children }: { children: string }) {
  return children ? <p className="mb-4 rounded-[var(--radius-sm)] bg-red-50 p-3 text-sm text-[var(--color-semantic-danger)] sm:col-span-2">{children}</p> : null;
}

function CustomValues({ item }: { item: Product | Client }) {
  return <div className="space-y-1">{item.custom_field_displays.map((display) => <p key={display.key}>{display.text}</p>)}{item.pos_custom_field_displays.length > 0 && <small>POS 同步：{item.pos_custom_field_displays.map((display) => display.text).join("；")}</small>}</div>;
}

function ProductTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<Product>(catalogApi.products, onUnauthorized);
  const definitions = useDefinitions("product", onUnauthorized);
  const [editing, setEditing] = useState<Product | "new" | null>(null);
  const [deleting, setDeleting] = useState<Product | null>(null);
  const [form, setForm] = useState<ProductInput>({ sku: "", barcode: "", name: "", price: "0.00", currency: "HKD", unit: "件", custom_fields: {} });
  const [formError, setFormError] = useState("");
  const [notice, setNotice] = useState("");
  const open = (product: Product | "new") => {
    setEditing(product); setFormError("");
    setForm(product === "new" ? { sku: "", barcode: "", name: "", price: "0.00", currency: "HKD", unit: "件", custom_fields: defaults(definitions), is_active: true } : { sku: product.sku, barcode: product.barcode, name: product.name, price: product.price, currency: product.currency, unit: product.unit, custom_fields: product.custom_fields, is_active: product.is_active });
  };
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    try {
      if (editing === "new") await catalogApi.createProduct(form); else if (editing) await catalogApi.updateProduct(editing.id, form);
      setEditing(null); setNotice("商品已儲存，領域事件已寫入 Outbox。"); await resource.reload();
    } catch (reason) { setFormError(message(reason)); }
  };
  return <Card>
    <Filters {...resource} definitions={definitions} barcode onAdd={() => open("new")} addLabel="新增商品" /><ErrorBanner>{resource.error}</ErrorBanner>{notice && <p className="mb-4 rounded bg-emerald-50 p-3 text-sm text-emerald-700">{notice}</p>}
    <div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>SKU／商品</Th><Th>條碼</Th><Th>售價／單位</Th><Th>行業自定義欄位（label: value）</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>{resource.data.items.map((product) => <tr key={product.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{product.sku}</b><small>{product.name}</small></Td><Td><code>{product.barcode}</code></Td><Td>{product.currency} {product.price}／{product.unit}</Td><Td><CustomValues item={product} /></Td><Td><Badge tone={product.is_active ? "success" : "danger"}>{product.is_active ? "啟用中" : "已停用"}</Badge></Td><Td><RowActions onEdit={() => open(product)} onDelete={() => setDeleting(product)} /></Td></tr>)}</tbody></table></div>
    {!resource.busy && resource.data.items.length === 0 && <Empty>尚無商品，立即建立或調整篩選條件。</Empty>}<Pagination {...resource} />
    {editing && <Modal title={editing === "new" ? "新增商品" : "編輯商品"} onClose={() => setEditing(null)}><form className="grid gap-4 sm:grid-cols-2" onSubmit={submit}><Field label="SKU *"><input required className={inputClass} value={form.sku} onChange={(event) => setForm({ ...form, sku: event.target.value })} /></Field><Field label="唯一條碼 *"><input required className={inputClass} value={form.barcode} onChange={(event) => setForm({ ...form, barcode: event.target.value })} /></Field><Field label="商品名稱 *"><input required className={inputClass} value={form.name} onChange={(event) => setForm({ ...form, name: event.target.value })} /></Field><Field label="售價 *"><input required type="number" min="0" step="0.0001" className={inputClass} value={form.price} onChange={(event) => setForm({ ...form, price: event.target.value })} /></Field><Field label="貨幣 *"><input required maxLength={3} className={inputClass} value={form.currency} onChange={(event) => setForm({ ...form, currency: event.target.value.toUpperCase() })} /></Field><Field label="單位 *"><input required className={inputClass} value={form.unit} onChange={(event) => setForm({ ...form, unit: event.target.value })} /></Field><h3 className="border-t pt-3 text-sm font-semibold sm:col-span-2">動態行業欄位</h3><DynamicFields definitions={definitions} values={form.custom_fields} onChange={(custom_fields) => setForm({ ...form, custom_fields })} />{editing !== "new" && <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(event) => setForm({ ...form, is_active: event.target.checked })} />啟用商品</label>}<ErrorBanner>{formError}</ErrorBanner><div className="flex justify-end sm:col-span-2"><Button type="submit">儲存商品</Button></div></form></Modal>}
    {deleting && <Confirm label={deleting.name} onCancel={() => setDeleting(null)} onConfirm={() => { void catalogApi.deleteProduct(deleting.id).then(() => { setDeleting(null); setNotice("商品已軟刪除，歷史資料保留。"); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(message(reason)); }); }} />}
  </Card>;
}

function ClientTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<Client>(catalogApi.clients, onUnauthorized);
  const definitions = useDefinitions("client", onUnauthorized);
  const [editing, setEditing] = useState<Client | "new" | null>(null);
  const [deleting, setDeleting] = useState<Client | null>(null);
  const [form, setForm] = useState<ClientInput>({ code: "", name: "", contact_name: "", phone: "", email: "", address: "", custom_fields: {} });
  const [formError, setFormError] = useState("");
  const [notice, setNotice] = useState("");
  const open = (client: Client | "new") => {
    setEditing(client); setFormError("");
    setForm(client === "new" ? { code: "", name: "", contact_name: "", phone: "", email: "", address: "", custom_fields: defaults(definitions), is_active: true } : { code: client.code, name: client.name, contact_name: client.contact_name, phone: client.phone, email: client.email, address: client.address, custom_fields: client.custom_fields, is_active: client.is_active });
  };
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    try { if (editing === "new") await catalogApi.createClient(form); else if (editing) await catalogApi.updateClient(editing.id, form); setEditing(null); setNotice("客戶已儲存，領域事件已寫入 Outbox。"); await resource.reload(); } catch (reason) { setFormError(message(reason)); }
  };
  return <Card><Filters {...resource} definitions={definitions} onAdd={() => open("new")} addLabel="新增客戶" /><ErrorBanner>{resource.error}</ErrorBanner>{notice && <p className="mb-4 rounded bg-emerald-50 p-3 text-sm text-emerald-700">{notice}</p>}<div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>客戶</Th><Th>聯絡資料</Th><Th>行業自定義欄位（label: value）</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>{resource.data.items.map((client) => <tr key={client.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{client.code} · {client.name}</b><small>{client.address}</small></Td><Td>{client.contact_name}<small>{client.phone} {client.email}</small></Td><Td><CustomValues item={client} /></Td><Td><Badge tone={client.is_active ? "success" : "danger"}>{client.is_active ? "啟用中" : "已停用"}</Badge></Td><Td><RowActions onEdit={() => open(client)} onDelete={() => setDeleting(client)} /></Td></tr>)}</tbody></table></div>{!resource.busy && resource.data.items.length === 0 && <Empty>尚無客戶，請新增客戶主數據。</Empty>}<Pagination {...resource} />
    {editing && <Modal title={editing === "new" ? "新增客戶" : "編輯客戶"} onClose={() => setEditing(null)}><form className="grid gap-4 sm:grid-cols-2" onSubmit={submit}><Field label="客戶編號 *"><input required className={inputClass} value={form.code} onChange={(event) => setForm({ ...form, code: event.target.value })} /></Field><Field label="客戶名稱 *"><input required className={inputClass} value={form.name} onChange={(event) => setForm({ ...form, name: event.target.value })} /></Field><Field label="聯絡人"><input className={inputClass} value={form.contact_name} onChange={(event) => setForm({ ...form, contact_name: event.target.value })} /></Field><Field label="電話"><input className={inputClass} value={form.phone} onChange={(event) => setForm({ ...form, phone: event.target.value })} /></Field><Field label="Email"><input type="email" className={inputClass} value={form.email} onChange={(event) => setForm({ ...form, email: event.target.value })} /></Field><Field label="地址"><input className={inputClass} value={form.address} onChange={(event) => setForm({ ...form, address: event.target.value })} /></Field><h3 className="border-t pt-3 text-sm font-semibold sm:col-span-2">動態行業欄位</h3><DynamicFields definitions={definitions} values={form.custom_fields} onChange={(custom_fields) => setForm({ ...form, custom_fields })} />{editing !== "new" && <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(event) => setForm({ ...form, is_active: event.target.checked })} />啟用客戶</label>}<ErrorBanner>{formError}</ErrorBanner><div className="flex justify-end sm:col-span-2"><Button type="submit">儲存客戶</Button></div></form></Modal>}
    {deleting && <Confirm label={deleting.name} onCancel={() => setDeleting(null)} onConfirm={() => { void catalogApi.deleteClient(deleting.id).then(() => { setDeleting(null); setNotice("客戶已軟刪除，歷史訂單仍可追溯。"); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(message(reason)); }); }} />}
  </Card>;
}

const fieldTypes: { value: CustomFieldType; label: string }[] = [{ value: "string", label: "字串" }, { value: "number", label: "數值" }, { value: "boolean", label: "布林" }, { value: "date", label: "日期" }, { value: "enum", label: "枚舉" }];

function FieldTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<CustomFieldDefinition>(catalogApi.customFields, onUnauthorized);
  const [editing, setEditing] = useState<CustomFieldDefinition | "new" | null>(null);
  const [deleting, setDeleting] = useState<CustomFieldDefinition | null>(null);
  const [form, setForm] = useState<CustomFieldInput>({ entity: "product", key: "", label: "", field_type: "string", enum_options: [], required: false, filterable: false, showInPos: false, enabled: true, sort_order: 0 });
  const [enumText, setEnumText] = useState("");
  const [defaultText, setDefaultText] = useState("");
  const [formError, setFormError] = useState("");
  const open = (field: CustomFieldDefinition | "new") => {
    setEditing(field); setFormError("");
    const next = field === "new" ? { entity: "product" as const, key: "", label: "", field_type: "string" as const, enum_options: [], required: false, filterable: false, showInPos: false, enabled: true, sort_order: 0 } : { entity: field.entity, key: field.key, label: field.label, field_type: field.field_type, enum_options: field.enum_options, required: field.required, default_value: field.default_value, filterable: field.filterable, showInPos: field.showInPos, enabled: field.enabled, sort_order: field.sort_order };
    setForm(next); setEnumText(next.enum_options.join("，")); setDefaultText(next.default_value === null || next.default_value === undefined ? "" : String(next.default_value));
  };
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const default_value = defaultText === "" ? undefined : form.field_type === "number" ? Number(defaultText) : form.field_type === "boolean" ? defaultText === "true" : defaultText;
    const input = { ...form, default_value, enum_options: form.field_type === "enum" ? enumText.split(/[,，]/).map((item) => item.trim()).filter(Boolean) : [] };
    try { if (editing === "new") await catalogApi.createCustomField(input); else if (editing) await catalogApi.updateCustomField(editing.id, input); setEditing(null); await resource.reload(); } catch (reason) { setFormError(message(reason)); }
  };
  return <Card><div className="mb-4 flex flex-wrap gap-2"><input aria-label="Schema 關鍵字" className={`${inputClass} max-w-xs`} placeholder="搜尋 key 或中文名稱" value={resource.params.q ?? ""} onChange={(event) => resource.setParams({ ...resource.params, q: event.target.value, page: 1 })} /><select aria-label="掛載實體篩選" className={`${inputClass} max-w-40`} value={resource.params.entity ?? ""} onChange={(event) => resource.setParams({ ...resource.params, entity: event.target.value, page: 1 })}><option value="">全部實體</option><option value="product">商品</option><option value="client">客戶</option></select><Button variant="secondary" onClick={() => resource.setParams({ q: "", status: "active", page: 1, page_size: resource.params.page_size })}>清除篩選</Button><span className="grow" /><Button onClick={() => open("new")}>新增自定義欄位</Button></div><ErrorBanner>{resource.error}</ErrorBanner><div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>實體／欄位</Th><Th>型別／枚舉</Th><Th>規則</Th><Th>顯示與排序</Th><Th>操作</Th></tr></thead><tbody>{resource.data.items.map((field) => <tr key={field.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{field.entity === "product" ? "商品" : "客戶"} · {field.label}</b><small><code>{field.key}</code></small></Td><Td>{fieldTypes.find((type) => type.value === field.field_type)?.label}<small>{field.enum_options.join("、")}</small></Td><Td>{field.required ? "必填" : "選填"}{field.default_value !== null && field.default_value !== undefined && <small>預設：{String(field.default_value)}</small>}</Td><Td>{field.filterable && <Badge tone="info">可篩選</Badge>} {field.showInPos && <Badge tone="success">POS 顯示</Badge>}<small>排序 {field.sort_order}</small></Td><Td><RowActions onEdit={() => open(field)} onDelete={() => setDeleting(field)} /></Td></tr>)}</tbody></table></div>{!resource.busy && resource.data.items.length === 0 && <Empty>尚未註冊行業欄位，請先建立完整 Schema。</Empty>}<Pagination {...resource} />
    {editing && <Modal title={editing === "new" ? "新增 Custom Field Schema" : "編輯 Custom Field Schema"} onClose={() => setEditing(null)}><form className="grid gap-4 sm:grid-cols-2" onSubmit={submit}><Field label="掛載實體 *"><select className={inputClass} value={form.entity} onChange={(event) => setForm({ ...form, entity: event.target.value as "product" | "client" })}><option value="product">商品</option><option value="client">客戶</option></select></Field><Field label="欄位 key *" hint="小寫英文開頭，只允許小寫字母、數字、底線"><input required pattern="[a-z][a-z0-9_]*" className={inputClass} value={form.key} onChange={(event) => setForm({ ...form, key: event.target.value })} /></Field><Field label="中文欄位名稱 label *"><input required className={inputClass} value={form.label} onChange={(event) => setForm({ ...form, label: event.target.value })} /></Field><Field label="欄位型別 *"><select className={inputClass} value={form.field_type} onChange={(event) => setForm({ ...form, field_type: event.target.value as CustomFieldType })}>{fieldTypes.map((type) => <option key={type.value} value={type.value}>{type.label}</option>)}</select></Field>{form.field_type === "enum" && <Field label="枚舉選項 *" hint="以逗號分隔，例如 18K，PT950"><input required className={inputClass} value={enumText} onChange={(event) => setEnumText(event.target.value)} /></Field>}<Field label="預設值" hint={form.field_type === "boolean" ? "填 true 或 false" : "留空代表無預設值"}><input className={inputClass} value={defaultText} onChange={(event) => setDefaultText(event.target.value)} /></Field><Field label="排序"><input type="number" className={inputClass} value={form.sort_order} onChange={(event) => setForm({ ...form, sort_order: Number(event.target.value) })} /></Field><div className="grid gap-2 text-sm"><label className="flex items-center gap-2"><input type="checkbox" checked={form.required} onChange={(event) => setForm({ ...form, required: event.target.checked })} />必填</label><label className="flex items-center gap-2"><input type="checkbox" checked={form.filterable} onChange={(event) => setForm({ ...form, filterable: event.target.checked })} />允許列表篩選（filterable）</label><label className="flex items-center gap-2"><input type="checkbox" checked={form.showInPos} onChange={(event) => setForm({ ...form, showInPos: event.target.checked })} />同步 POS 顯示（showInPos）</label><label className="flex items-center gap-2"><input type="checkbox" checked={form.enabled} onChange={(event) => setForm({ ...form, enabled: event.target.checked })} />啟用 Schema</label></div><ErrorBanner>{formError}</ErrorBanner><div className="flex justify-end sm:col-span-2"><Button type="submit">儲存 Schema</Button></div></form></Modal>}
    {deleting && <Confirm label={deleting.label} onCancel={() => setDeleting(null)} onConfirm={() => { void catalogApi.deleteCustomField(deleting.id).then(() => { setDeleting(null); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(message(reason)); }); }} />}
  </Card>;
}

function Th({ children }: { children: ReactNode }) { return <th className="px-3 py-3 font-semibold text-[var(--color-text-secondary)]">{children}</th>; }
function Td({ children }: { children: ReactNode }) { return <td className="px-3 py-3 align-top [&_small]:mt-1 [&_small]:block [&_small]:text-xs [&_small]:text-[var(--color-text-muted)]">{children}</td>; }
function Empty({ children }: { children: ReactNode }) { return <p className="py-8 text-center text-sm text-[var(--color-text-muted)]">{children}</p>; }
function RowActions({ onEdit, onDelete }: { onEdit: () => void; onDelete: () => void }) { return <div className="flex gap-2"><Button variant="secondary" onClick={onEdit}>編輯</Button><Button variant="secondary" onClick={onDelete}>停用</Button></div>; }

/** DESIGN.md `/w/catalog`：商品、客戶、Custom Field Schema 三分頁。 */
export function CatalogPage({ onUnauthorized }: { onUnauthorized: Notify }) {
  const [tab, setTab] = useState<Tab>("products");
  const tabs: { id: Tab; label: string }[] = [{ id: "products", label: "商品與條碼" }, { id: "clients", label: "客戶主數據" }, { id: "fields", label: "動態 Custom Fields" }];
  return <div className="space-y-5"><div><h1 className="text-2xl font-bold">商品目錄、條碼、客戶與行業欄位</h1><p className="text-sm text-[var(--color-text-secondary)]">M03-catalog · JSONB Schema 驗證 · 列表與 POS 統一「中文名稱: 值」 · 軟刪除保留歷史關聯</p></div><div className="flex flex-wrap gap-2" role="tablist">{tabs.map((item) => <Button key={item.id} variant={tab === item.id ? "primary" : "secondary"} onClick={() => setTab(item.id)}>{item.label}</Button>)}</div>{tab === "products" && <ProductTab onUnauthorized={onUnauthorized} />}{tab === "clients" && <ClientTab onUnauthorized={onUnauthorized} />}{tab === "fields" && <FieldTab onUnauthorized={onUnauthorized} />}</div>;
}
