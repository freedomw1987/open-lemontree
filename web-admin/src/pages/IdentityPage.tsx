import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";

import {
  ApiError,
  identityApi,
  type Employee,
  type EmployeeInput,
  type ListParams,
  type Page,
  type PermissionGroup,
  type Role,
  type RoleInput,
  type Store,
  type StoreInput,
  type Warehouse,
  type WarehouseInput,
} from "../api";
import { Badge, Button, Card, Field, inputClass } from "../components";

type Tab = "employees" | "roles" | "stores" | "warehouses";
type Notify = () => void;

function usePaged<T>(fetcher: (params: ListParams) => Promise<Page<T>>, onUnauthorized: Notify) {
  const [params, setParams] = useState<ListParams>({ q: "", status: "all", page: 1, page_size: 10 });
  const [data, setData] = useState<Page<T>>({ items: [], total: 0, page: 1, page_size: 10, total_pages: 0 });
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const load = useCallback(async () => {
    try {
      setData(await fetcher(params));
      setError("");
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }, [fetcher, onUnauthorized, params]);
  useEffect(() => {
    // 向 Rust API 同步分頁資料；所有 setState 都在 await 之後。
    // oxlint-disable-next-line react/set-state-in-effect
    void load();
  }, [load]);
  return { data, params, setParams, busy, error, setError, reload: load };
}

function Filters({ params, setParams, placeholder, onAdd, addLabel }: {
  params: ListParams;
  setParams: (params: ListParams) => void;
  placeholder: string;
  onAdd: () => void;
  addLabel: string;
}) {
  return (
    <div className="mb-4 flex flex-wrap items-center gap-2">
      <input
        aria-label="關鍵字篩選"
        className={`${inputClass} max-w-xs`}
        placeholder={placeholder}
        value={params.q ?? ""}
        onChange={(event) => setParams({ ...params, q: event.target.value, page: 1 })}
      />
      <select
        aria-label="狀態篩選"
        className={inputClass}
        value={params.status}
        onChange={(event) => setParams({ ...params, status: event.target.value, page: 1 })}
      >
        <option value="all">全部狀態</option>
        <option value="active">啟用中</option>
        <option value="inactive">已停用</option>
      </select>
      <Button variant="secondary" onClick={() => setParams({ q: "", status: "all", page: 1, page_size: params.page_size })}>清除篩選</Button>
      <span className="grow" />
      <Button onClick={onAdd}>{addLabel}</Button>
    </div>
  );
}

function Pagination<T>({ data, params, setParams }: { data: Page<T>; params: ListParams; setParams: (params: ListParams) => void }) {
  const page = data.page;
  return (
    <div className="mt-4 flex flex-wrap items-center justify-between gap-3 text-sm text-[var(--color-text-secondary)]">
      <span className="tabular">第 {page}／{Math.max(data.total_pages, 1)} 頁 · 共 {data.total} 筆</span>
      <div className="flex items-center gap-2">
        <select
          aria-label="每頁筆數"
          className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2 py-1"
          value={params.page_size}
          onChange={(event) => setParams({ ...params, page_size: Number(event.target.value), page: 1 })}
        >
          {[5, 10, 20].map((size) => <option key={size} value={size}>每頁 {size} 筆</option>)}
        </select>
        <Button variant="secondary" disabled={page <= 1} onClick={() => setParams({ ...params, page: page - 1 })}>上一頁</Button>
        <Button variant="secondary" disabled={page >= data.total_pages} onClick={() => setParams({ ...params, page: page + 1 })}>下一頁</Button>
      </div>
    </div>
  );
}

function Modal({ title, children, onClose }: { title: string; children: ReactNode; onClose: () => void }) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/40 p-4" role="dialog" aria-modal="true" aria-label={title}>
      <Card className="max-h-[90vh] w-full max-w-2xl overflow-y-auto">
        <div className="mb-5 flex items-center justify-between">
          <h2 className="text-lg font-bold">{title}</h2>
          <Button variant="secondary" onClick={onClose}>關閉</Button>
        </div>
        {children}
      </Card>
    </div>
  );
}

function Confirm({ label, onCancel, onConfirm }: { label: string; onCancel: () => void; onConfirm: () => void }) {
  return (
    <Modal title="確認操作" onClose={onCancel}>
      <p className="text-sm">確定要{label}？此操作會即時影響登入、權限或下游門店／倉庫資料。</p>
      <div className="mt-6 flex justify-end gap-2">
        <Button variant="secondary" onClick={onCancel}>取消</Button>
        <Button variant="danger" onClick={onConfirm}>確認</Button>
      </div>
    </Modal>
  );
}

function ErrorBanner({ message }: { message: string }) {
  return message ? <p className="mb-4 rounded-[var(--radius-sm)] bg-red-50 p-3 text-sm text-[var(--color-semantic-danger)]">{message}</p> : null;
}

function Status({ active }: { active: boolean }) {
  return <Badge tone={active ? "success" : "danger"}>{active ? "啟用中" : "已停用"}</Badge>;
}

function EmployeeTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<Employee>(identityApi.employees, onUnauthorized);
  const [roles, setRoles] = useState<Role[]>([]);
  const [stores, setStores] = useState<Store[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [editing, setEditing] = useState<Employee | "new" | null>(null);
  const [deleting, setDeleting] = useState<Employee | null>(null);
  const empty: EmployeeInput = { name: "", email: "", password: "", role_id: "", store_ids: [], warehouse_ids: [] };
  const [form, setForm] = useState<EmployeeInput>(empty);
  const [formError, setFormError] = useState("");

  useEffect(() => {
    void Promise.all([
      identityApi.roles({ page: 1, page_size: 100 }),
      identityApi.stores({ page: 1, page_size: 100 }),
      identityApi.warehouses({ page: 1, page_size: 100 }),
    ]).then(([rolePage, storePage, warehousePage]) => {
      setRoles(rolePage.items);
      setStores(storePage.items);
      setWarehouses(warehousePage.items);
    }).catch((reason: unknown) => {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
    });
  }, [onUnauthorized]);

  const open = (employee: Employee | "new") => {
    setEditing(employee);
    setFormError("");
    setForm(employee === "new" ? { ...empty, role_id: roles.find((role) => !role.is_system)?.id ?? "" } : {
      name: employee.name, email: employee.email, role_id: employee.role_id,
      store_ids: employee.store_ids, warehouse_ids: employee.warehouse_ids, is_active: employee.is_active,
    });
  };
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    try {
      if (editing === "new") await identityApi.createEmployee(form);
      else if (editing) await identityApi.updateEmployee(editing.id, form);
      setEditing(null);
      await resource.reload();
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
      else setFormError(reason instanceof Error ? reason.message : String(reason));
    }
  };
  const toggleScope = (key: "store_ids" | "warehouse_ids", id: string) => {
    const current = form[key];
    setForm({ ...form, [key]: current.includes(id) ? current.filter((value) => value !== id) : [...current, id] });
  };

  return (
    <Card>
      <Filters {...resource} placeholder="搜尋員工姓名或 Email" onAdd={() => open("new")} addLabel="新增員工" />
      <ErrorBanner message={resource.error} />
      <div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>員工</Th><Th>角色</Th><Th>門店／倉庫 Scope</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>
        {resource.data.items.map((employee) => <tr key={employee.id} className="border-b border-[var(--color-border-default)] last:border-0">
          <Td><b>{employee.name}</b><small>{employee.email}</small></Td><Td>{employee.role}</Td>
          <Td>{employee.store_ids.length} 門店／{employee.warehouse_ids.length} 倉庫</Td><Td><Status active={employee.is_active} /></Td>
          <Td><RowActions onEdit={() => open(employee)} onDelete={() => setDeleting(employee)} deleteLabel="停用" /></Td>
        </tr>)}
      </tbody></table></div>
      {!resource.busy && resource.data.items.length === 0 && <Empty>尚無符合條件的員工，請新增員工。</Empty>}
      <Pagination {...resource} />
      {editing && <Modal title={editing === "new" ? "新增員工" : "編輯員工與 Scope"} onClose={() => setEditing(null)}>
        <form className="grid gap-4 sm:grid-cols-2" onSubmit={submit}>
          <Field label="員工姓名 *"><input required className={inputClass} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></Field>
          <Field label="登入 Email *"><input required type="email" className={inputClass} value={form.email} onChange={(e) => setForm({ ...form, email: e.target.value })} /></Field>
          <Field label={editing === "new" ? "密碼（至少 12 字元）*" : "重設密碼（留空則不變）"}><input type="password" minLength={12} required={editing === "new"} className={inputClass} value={form.password ?? ""} onChange={(e) => setForm({ ...form, password: e.target.value })} /></Field>
          <Field label="指派角色 *"><select required className={inputClass} value={form.role_id} onChange={(e) => setForm({ ...form, role_id: e.target.value })}><option value="">請選擇角色</option>{roles.map((role) => <option key={role.id} value={role.id}>{role.name}</option>)}</select></Field>
          <ScopeChecks title="授權門店 Scope" items={stores.map((store) => ({ id: store.id, label: `${store.code} ${store.name}` }))} selected={form.store_ids} onToggle={(id) => toggleScope("store_ids", id)} />
          <ScopeChecks title="授權倉庫 Scope" items={warehouses.map((warehouse) => ({ id: warehouse.id, label: `${warehouse.code} ${warehouse.name}` }))} selected={form.warehouse_ids} onToggle={(id) => toggleScope("warehouse_ids", id)} />
          {editing !== "new" && <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(e) => setForm({ ...form, is_active: e.target.checked })} />啟用帳號</label>}
          <ErrorBanner message={formError} /><div className="flex justify-end sm:col-span-2"><Button type="submit">儲存員工</Button></div>
        </form>
      </Modal>}
      {deleting && <Confirm label={`停用員工「${deleting.name}」`} onCancel={() => setDeleting(null)} onConfirm={() => { void identityApi.deleteEmployee(deleting.id).then(() => { setDeleting(null); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(reason instanceof Error ? reason.message : String(reason)); }); }} />}
    </Card>
  );
}

function RoleTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<Role>(identityApi.roles, onUnauthorized);
  const [groups, setGroups] = useState<PermissionGroup[]>([]);
  const [editing, setEditing] = useState<Role | "new" | null>(null);
  const [deleting, setDeleting] = useState<Role | null>(null);
  const [form, setForm] = useState<RoleInput>({ name: "", description: "", permissions: [] });
  const [formError, setFormError] = useState("");
  useEffect(() => { void identityApi.permissions().then(setGroups).catch((reason: unknown) => { if (reason instanceof ApiError && reason.status === 401) onUnauthorized(); }); }, [onUnauthorized]);
  const open = (role: Role | "new") => {
    setEditing(role); setFormError("");
    setForm(role === "new" ? { name: "", description: "", permissions: [], is_active: true } : { name: role.name, description: role.description, permissions: role.permissions, is_active: role.is_active });
  };
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    try {
      if (editing === "new") await identityApi.createRole(form); else if (editing) await identityApi.updateRole(editing.id, form);
      setEditing(null); await resource.reload();
    } catch (reason) { setFormError(reason instanceof Error ? reason.message : String(reason)); }
  };
  return <Card>
    <Filters {...resource} placeholder="搜尋角色名稱或說明" onAdd={() => open("new")} addLabel="新增角色" /><ErrorBanner message={resource.error} />
    <div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>角色</Th><Th>權限碼</Th><Th>使用中員工</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>
      {resource.data.items.map((role) => <tr key={role.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{role.name}</b>{role.is_system && <Badge tone="info">系統內建</Badge>}<small>{role.description}</small></Td><Td><code>{role.is_system ? "全部權限" : role.permissions.join("、") || "未授權"}</code></Td><Td>{role.employee_count} 人</Td><Td><Status active={role.is_active} /></Td><Td><RowActions disabled={role.is_system} onEdit={() => open(role)} onDelete={() => setDeleting(role)} deleteLabel="刪除" /></Td></tr>)}
    </tbody></table></div><Pagination {...resource} />
    {editing && <Modal title={editing === "new" ? "新增 RBAC 角色" : "編輯角色權限矩陣"} onClose={() => setEditing(null)}><form className="space-y-4" onSubmit={submit}>
      <Field label="角色名稱 *"><input required className={inputClass} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></Field>
      <Field label="角色說明"><input className={inputClass} value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} /></Field>
      <div className="grid gap-3 sm:grid-cols-2">{groups.map((group) => <fieldset key={group.module} className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] p-3"><legend className="px-1 text-sm font-semibold">{group.label}（{group.module}）</legend>{group.permissions.map((permission) => <label key={permission.code} className="flex items-center gap-2 py-1 text-sm"><input type="checkbox" checked={form.permissions.includes(permission.code)} onChange={() => setForm({ ...form, permissions: form.permissions.includes(permission.code) ? form.permissions.filter((code) => code !== permission.code) : [...form.permissions, permission.code] })} /><span>{permission.label}</span><code className="text-xs">{permission.code}</code></label>)}</fieldset>)}</div>
      {editing !== "new" && <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(e) => setForm({ ...form, is_active: e.target.checked })} />啟用角色</label>}
      <ErrorBanner message={formError} /><div className="flex justify-end"><Button type="submit">儲存並即時生效</Button></div>
    </form></Modal>}
    {deleting && <Confirm label={`刪除角色「${deleting.name}」（使用中角色會被系統拒絕）`} onCancel={() => setDeleting(null)} onConfirm={() => { void identityApi.deleteRole(deleting.id).then(() => { setDeleting(null); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(reason instanceof Error ? reason.message : String(reason)); }); }} />}
  </Card>;
}

function StoreTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<Store>(identityApi.stores, onUnauthorized);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [editing, setEditing] = useState<Store | "new" | null>(null);
  const [deleting, setDeleting] = useState<Store | null>(null);
  const [form, setForm] = useState<StoreInput>({ code: "", name: "", is_active: true });
  const [formError, setFormError] = useState("");
  const loadWarehouses = useCallback(() => { void identityApi.warehouses({ page: 1, page_size: 100 }).then((page) => setWarehouses(page.items)).catch((reason: unknown) => { if (reason instanceof ApiError && reason.status === 401) onUnauthorized(); }); }, [onUnauthorized]);
  useEffect(loadWarehouses, [loadWarehouses]);
  const open = (store: Store | "new") => { setEditing(store); setFormError(""); setForm(store === "new" ? { code: "", name: "", is_active: true } : { code: store.code, name: store.name, default_pos_warehouse_id: store.default_pos_warehouse_id, is_active: store.is_active }); };
  const submit = async (event: FormEvent) => { event.preventDefault(); try { if (editing === "new") await identityApi.createStore(form); else if (editing) await identityApi.updateStore(editing.id, form); setEditing(null); await resource.reload(); } catch (reason) { setFormError(reason instanceof Error ? reason.message : String(reason)); } };
  return <Card><Filters {...resource} placeholder="搜尋門店代碼或名稱" onAdd={() => open("new")} addLabel="新增門店" /><ErrorBanner message={resource.error} /><div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>代碼／門店</Th><Th>POS 預設出貨倉庫</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>{resource.data.items.map((store) => <tr key={store.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{store.code} · {store.name}</b></Td><Td>{warehouses.find((warehouse) => warehouse.id === store.default_pos_warehouse_id)?.name ?? "未綁定"}</Td><Td><Status active={store.is_active} /></Td><Td><RowActions onEdit={() => open(store)} onDelete={() => setDeleting(store)} deleteLabel="停用" /></Td></tr>)}</tbody></table></div><Pagination {...resource} />
    {editing && <Modal title={editing === "new" ? "新增門店" : "編輯門店"} onClose={() => setEditing(null)}><form className="space-y-4" onSubmit={submit}><Field label="門店代碼 *"><input required className={inputClass} value={form.code} onChange={(e) => setForm({ ...form, code: e.target.value.toUpperCase() })} /></Field><Field label="門店名稱 *"><input required className={inputClass} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></Field>{editing !== "new" && <Field label="POS 預設出貨倉庫"><select className={inputClass} value={form.default_pos_warehouse_id ?? ""} onChange={(e) => setForm({ ...form, default_pos_warehouse_id: e.target.value || null })}><option value="">未綁定</option>{warehouses.filter((warehouse) => warehouse.store_id === editing.id).map((warehouse) => <option key={warehouse.id} value={warehouse.id}>{warehouse.code} {warehouse.name}</option>)}</select></Field>}<label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(e) => setForm({ ...form, is_active: e.target.checked })} />啟用門店</label><ErrorBanner message={formError} /><div className="flex justify-end"><Button type="submit">儲存門店</Button></div></form></Modal>}
    {deleting && <Confirm label={`停用門店「${deleting.name}」`} onCancel={() => setDeleting(null)} onConfirm={() => { void identityApi.deleteStore(deleting.id).then(() => { setDeleting(null); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(reason instanceof Error ? reason.message : String(reason)); }); }} />}
  </Card>;
}

function WarehouseTab({ onUnauthorized }: { onUnauthorized: Notify }) {
  const resource = usePaged<Warehouse>(identityApi.warehouses, onUnauthorized);
  const [stores, setStores] = useState<Store[]>([]);
  const [editing, setEditing] = useState<Warehouse | "new" | null>(null);
  const [deleting, setDeleting] = useState<Warehouse | null>(null);
  const [form, setForm] = useState<WarehouseInput>({ store_id: "", code: "", name: "", allow_negative_stock: false, is_active: true });
  const [formError, setFormError] = useState("");
  useEffect(() => { void identityApi.stores({ page: 1, page_size: 100 }).then((page) => setStores(page.items)).catch((reason: unknown) => { if (reason instanceof ApiError && reason.status === 401) onUnauthorized(); }); }, [onUnauthorized]);
  const open = (warehouse: Warehouse | "new") => { setEditing(warehouse); setFormError(""); setForm(warehouse === "new" ? { store_id: stores[0]?.id ?? "", code: "", name: "", allow_negative_stock: false, is_active: true } : { store_id: warehouse.store_id, code: warehouse.code, name: warehouse.name, is_default: warehouse.is_default, allow_negative_stock: warehouse.allow_negative_stock, is_active: warehouse.is_active }); };
  const submit = async (event: FormEvent) => { event.preventDefault(); try { if (editing === "new") await identityApi.createWarehouse(form); else if (editing) await identityApi.updateWarehouse(editing.id, form); setEditing(null); await resource.reload(); } catch (reason) { setFormError(reason instanceof Error ? reason.message : String(reason)); } };
  return <Card><Filters {...resource} placeholder="搜尋倉庫代碼或名稱" onAdd={() => open("new")} addLabel="新增倉庫" /><ErrorBanner message={resource.error} /><div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>倉庫</Th><Th>所屬門店</Th><Th>負庫存政策</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>{resource.data.items.map((warehouse) => <tr key={warehouse.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{warehouse.code} · {warehouse.name}</b></Td><Td>{stores.find((store) => store.id === warehouse.store_id)?.name ?? warehouse.store_id}</Td><Td>{warehouse.allow_negative_stock ? "允許負庫存並告警" : "嚴格禁止負庫存"}</Td><Td><Status active={warehouse.is_active} /></Td><Td><RowActions onEdit={() => open(warehouse)} onDelete={() => setDeleting(warehouse)} deleteLabel="停用" /></Td></tr>)}</tbody></table></div><Pagination {...resource} />
    {editing && <Modal title={editing === "new" ? "新增倉庫" : "編輯倉庫"} onClose={() => setEditing(null)}><form className="space-y-4" onSubmit={submit}><Field label="所屬門店 *"><select required className={inputClass} value={form.store_id} onChange={(e) => setForm({ ...form, store_id: e.target.value })}>{stores.map((store) => <option key={store.id} value={store.id}>{store.code} {store.name}</option>)}</select></Field><Field label="倉庫代碼 *"><input required className={inputClass} value={form.code} onChange={(e) => setForm({ ...form, code: e.target.value.toUpperCase() })} /></Field><Field label="倉庫名稱 *"><input required className={inputClass} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></Field><label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.allow_negative_stock} onChange={(e) => setForm({ ...form, allow_negative_stock: e.target.checked })} />允許此倉負庫存（並發出告警）</label><label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(e) => setForm({ ...form, is_active: e.target.checked })} />啟用倉庫</label><ErrorBanner message={formError} /><div className="flex justify-end"><Button type="submit">儲存倉庫</Button></div></form></Modal>}
    {deleting && <Confirm label={`停用倉庫「${deleting.name}」`} onCancel={() => setDeleting(null)} onConfirm={() => { void identityApi.deleteWarehouse(deleting.id).then(() => { setDeleting(null); void resource.reload(); }).catch((reason: unknown) => { setDeleting(null); resource.setError(reason instanceof Error ? reason.message : String(reason)); }); }} />}
  </Card>;
}

function Th({ children }: { children: ReactNode }) { return <th className="px-3 py-3 font-semibold text-[var(--color-text-secondary)]">{children}</th>; }
function Td({ children }: { children: ReactNode }) { return <td className="px-3 py-3 align-top [&_small]:mt-1 [&_small]:block [&_small]:text-xs [&_small]:text-[var(--color-text-muted)]">{children}</td>; }
function Empty({ children }: { children: ReactNode }) { return <p className="py-8 text-center text-sm text-[var(--color-text-muted)]">{children}</p>; }
function RowActions({ onEdit, onDelete, deleteLabel, disabled = false }: { onEdit: () => void; onDelete: () => void; deleteLabel: string; disabled?: boolean }) { return <div className="flex gap-2"><Button variant="secondary" disabled={disabled} onClick={onEdit}>編輯</Button><Button variant="secondary" disabled={disabled} onClick={onDelete}>{deleteLabel}</Button></div>; }
function ScopeChecks({ title, items, selected, onToggle }: { title: string; items: { id: string; label: string }[]; selected: string[]; onToggle: (id: string) => void }) { return <fieldset className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] p-3"><legend className="px-1 text-sm font-semibold">{title}</legend>{items.map((item) => <label key={item.id} className="flex items-center gap-2 py-1 text-sm"><input type="checkbox" checked={selected.includes(item.id)} onChange={() => onToggle(item.id)} />{item.label}</label>)}</fieldset>; }

/** M02 `/w/identity`：員工、角色、門店、倉庫四大 CRUD 分頁。 */
export function IdentityPage({ onUnauthorized }: { onUnauthorized: Notify }) {
  const [tab, setTab] = useState<Tab>("employees");
  const tabs: { id: Tab; label: string }[] = [{ id: "employees", label: "員工帳號" }, { id: "roles", label: "角色 RBAC 權限" }, { id: "stores", label: "門店管理" }, { id: "warehouses", label: "倉庫管理" }];
  return <div className="space-y-5"><div><h1 className="text-2xl font-bold">用戶、角色 RBAC 與門店／倉庫管理</h1><p className="text-sm text-[var(--color-text-secondary)]">M02-identity · 權限變更即時生效 · 門店／倉庫資料即時供 POS、倉存與採購共用</p></div>
    <div className="flex flex-wrap gap-2" role="tablist">{tabs.map((item) => <Button key={item.id} variant={tab === item.id ? "primary" : "secondary"} onClick={() => setTab(item.id)}>{item.label}</Button>)}</div>
    {tab === "employees" && <EmployeeTab onUnauthorized={onUnauthorized} />}{tab === "roles" && <RoleTab onUnauthorized={onUnauthorized} />}{tab === "stores" && <StoreTab onUnauthorized={onUnauthorized} />}{tab === "warehouses" && <WarehouseTab onUnauthorized={onUnauthorized} />}
  </div>;
}
