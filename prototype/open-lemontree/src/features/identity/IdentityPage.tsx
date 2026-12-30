import { useState } from "react"
import {
  KeyRound,
  Pencil,
  Plus,
  Power,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Store,
  Trash2,
  Warehouse as WarehouseIcon,
} from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import {
  DataTablePagination,
  DataTableToolbar,
  paginate,
} from "@/components/ui/data-table-controls"
import type { IdentityUser, RoleDefinition, StoreLocation, Warehouse } from "@/mock/db"
import { useDemoStore } from "@/mock/store"

const PERMISSION_CATALOG = [
  { group: "商品與客戶 (M03)", perms: ["product:read", "product:write"] },
  { group: "倉存與調貨 (M04)", perms: ["stock:read", "stock:adjust", "stock:transfer"] },
  { group: "供應商與採購 (M09)", perms: ["purchasing:manage"] },
  { group: "會計複式帳本 (M05)", perms: ["accounting:read", "accounting:post", "accounting:manage"] },
  { group: "門店 POS (M06)", perms: ["pos:create", "pos:return", "pos:summary"] },
  { group: "系統、插件與運維 (M02/M07/M08)", perms: ["identity:manage", "plugin:manage", "ops:read"] },
]

export function IdentityPage() {
  const users = useDemoStore((s) => s.users)
  const roles = useDemoStore((s) => s.roles)
  const stores = useDemoStore((s) => s.stores)
  const warehouses = useDemoStore((s) => s.warehouses)
  const currentRole = useDemoStore((s) => s.currentRole)
  const setCurrentRole = useDemoStore((s) => s.setCurrentRole)
  const enterpriseMode = useDemoStore((s) => s.enterprise.mode)

  const addUser = useDemoStore((s) => s.addUser)
  const updateUser = useDemoStore((s) => s.updateUser)
  const toggleUserActive = useDemoStore((s) => s.toggleUserActive)
  const addRole = useDemoStore((s) => s.addRole)
  const updateRole = useDemoStore((s) => s.updateRole)
  const deleteRole = useDemoStore((s) => s.deleteRole)
  const addStore = useDemoStore((s) => s.addStore)
  const updateStore = useDemoStore((s) => s.updateStore)
  const toggleStoreActive = useDemoStore((s) => s.toggleStoreActive)
  const addWarehouse = useDemoStore((s) => s.addWarehouse)
  const updateWarehouse = useDemoStore((s) => s.updateWarehouse)
  const toggleWarehouseActive = useDemoStore((s) => s.toggleWarehouseActive)

  const [feedback, setFeedback] = useState<{ ok: boolean; text: string } | null>(null)

  // --- Tab 1: Users ---
  const [userSearch, setUserSearch] = useState("")
  const [roleFilter, setRoleFilter] = useState("ALL")
  const [userStatusFilter, setUserStatusFilter] = useState("ALL")
  const [userPage, setUserPage] = useState(1)
  const [userPageSize, setUserPageSize] = useState(5)

  const [userFormOpen, setUserFormOpen] = useState(false)
  const [editingUser, setEditingUser] = useState<IdentityUser | null>(null)
  const [uName, setUName] = useState("")
  const [uEmail, setUEmail] = useState("")
  const [uRole, setURole] = useState(roles[2]?.name ?? "POS Cashier")
  const [uStoreScopes, setUStoreScopes] = useState<string[]>([])
  const [uWhScopes, setUWhScopes] = useState<string[]>([])
  const [confirmUserToggle, setConfirmUserToggle] = useState<IdentityUser | null>(null)

  // --- Tab 2: Roles RBAC ---
  const [roleSearch, setRoleSearch] = useState("")
  const [rolePage, setRolePage] = useState(1)
  const [rolePageSize, setRolePageSize] = useState(5)
  const [roleFormOpen, setRoleFormOpen] = useState(false)
  const [editingRole, setEditingRole] = useState<RoleDefinition | null>(null)
  const [rName, setRName] = useState("")
  const [rDesc, setRDesc] = useState("")
  const [rPerms, setRPerms] = useState<string[]>([])
  const [confirmRoleDelete, setConfirmRoleDelete] = useState<RoleDefinition | null>(null)

  // --- Tab 3: Stores ---
  const [storeSearch, setStoreSearch] = useState("")
  const [storeStatus, setStoreStatus] = useState("ALL")
  const [storePage, setStorePage] = useState(1)
  const [storePageSize, setStorePageSize] = useState(5)
  const [storeFormOpen, setStoreFormOpen] = useState(false)
  const [editingStore, setEditingStore] = useState<StoreLocation | null>(null)
  const [stCode, setStCode] = useState("")
  const [stName, setStName] = useState("")
  const [stAddress, setStAddress] = useState("")
  const [stWhId, setStWhId] = useState(warehouses[0]?.id ?? "WH-CENTRAL")
  const [confirmStoreToggle, setConfirmStoreToggle] = useState<StoreLocation | null>(null)

  // --- Tab 4: Warehouses ---
  const [whSearch, setWhSearch] = useState("")
  const [whPolicyFilter, setWhPolicyFilter] = useState("ALL")
  const [whPage, setWhPage] = useState(1)
  const [whPageSize, setWhPageSize] = useState(5)
  const [whFormOpen, setWhFormOpen] = useState(false)
  const [editingWh, setEditingWh] = useState<Warehouse | null>(null)
  const [whCode, setWhCode] = useState("")
  const [whName, setWhName] = useState("")
  const [whAllowNeg, setWhAllowNeg] = useState(false)
  const [confirmWhToggle, setConfirmWhToggle] = useState<Warehouse | null>(null)

  // Filtered datasets
  const filteredUsers = users.filter((u) => {
    const q = userSearch.trim().toLowerCase()
    const matchQ = !q || u.name.toLowerCase().includes(q) || u.email.toLowerCase().includes(q) || u.id.toLowerCase().includes(q)
    const matchR = roleFilter === "ALL" || u.role === roleFilter
    const matchS = userStatusFilter === "ALL" || (userStatusFilter === "ACTIVE" ? u.active : !u.active)
    return matchQ && matchR && matchS
  })
  const userRows = paginate(filteredUsers, userPage, userPageSize)

  const filteredRoles = roles.filter((r) => {
    const q = roleSearch.trim().toLowerCase()
    return !q || r.name.toLowerCase().includes(q) || r.description.toLowerCase().includes(q) || r.permissions.some((p) => p.includes(q))
  })
  const roleRows = paginate(filteredRoles, rolePage, rolePageSize)

  const filteredStores = stores.filter((st) => {
    const q = storeSearch.trim().toLowerCase()
    const matchQ = !q || st.code.toLowerCase().includes(q) || st.name.toLowerCase().includes(q) || st.address.toLowerCase().includes(q)
    const matchS = storeStatus === "ALL" || (storeStatus === "ACTIVE" ? st.active : !st.active)
    return matchQ && matchS
  })
  const storeRows = paginate(filteredStores, storePage, storePageSize)

  const filteredWarehouses = warehouses.filter((w) => {
    const q = whSearch.trim().toLowerCase()
    const matchQ = !q || w.code.toLowerCase().includes(q) || w.name.toLowerCase().includes(q)
    const matchP =
      whPolicyFilter === "ALL" ||
      (whPolicyFilter === "ALLOW_NEG" && w.allowNegative) ||
      (whPolicyFilter === "NO_NEG" && !w.allowNegative)
    return matchQ && matchP
  })
  const whRows = paginate(filteredWarehouses, whPage, whPageSize)

  // User handlers
  const openCreateUser = () => {
    setEditingUser(null)
    setUName("")
    setUEmail("")
    setURole(roles[2]?.name ?? roles[0]?.name ?? "POS Cashier")
    setUStoreScopes(stores[0] ? [`${stores[0].code} ${stores[0].name}`] : [])
    setUWhScopes(warehouses[0] ? [warehouses[0].code] : [])
    setUserFormOpen(true)
  }

  const openEditUser = (u: IdentityUser) => {
    setEditingUser(u)
    setUName(u.name)
    setUEmail(u.email)
    setURole(u.role)
    setUStoreScopes(u.storeScope)
    setUWhScopes(u.warehouseScope)
    setUserFormOpen(true)
  }

  const handleUserSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const roleObj = roles.find((r) => r.name === uRole)
    const perms = roleObj?.permissions ?? ["product:read"]
    const res = editingUser
      ? updateUser(editingUser.id, {
          name: uName.trim(),
          email: uEmail.trim(),
          role: uRole,
          permissions: perms,
          storeScope: uStoreScopes,
          warehouseScope: uWhScopes,
        })
      : addUser({
          name: uName,
          email: uEmail,
          role: uRole,
          permissions: perms,
          storeScope: uStoreScopes,
          warehouseScope: uWhScopes,
        })
    setFeedback({ ok: res.ok, text: res.message })
    if (res.ok) setUserFormOpen(false)
  }

  // Role handlers
  const openCreateRole = () => {
    setEditingRole(null)
    setRName("")
    setRDesc("")
    setRPerms(["product:read", "stock:read"])
    setRoleFormOpen(true)
  }

  const openEditRole = (r: RoleDefinition) => {
    setEditingRole(r)
    setRName(r.name)
    setRDesc(r.description)
    setRPerms(r.permissions)
    setRoleFormOpen(true)
  }

  const togglePerm = (perm: string) => {
    setRPerms((prev) =>
      prev.includes(perm) ? prev.filter((p) => p !== perm) : [...prev.filter((p) => p !== "*"), perm],
    )
  }

  const handleRoleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = editingRole
      ? updateRole(editingRole.id, { name: rName, description: rDesc, permissions: rPerms })
      : addRole({ name: rName, description: rDesc, permissions: rPerms })
    setFeedback({ ok: res.ok, text: res.message })
    if (res.ok) setRoleFormOpen(false)
  }

  // Store handlers
  const openCreateStore = () => {
    setEditingStore(null)
    setStCode("")
    setStName("")
    setStAddress("")
    setStWhId(warehouses[0]?.id ?? "WH-CENTRAL")
    setStoreFormOpen(true)
  }

  const openEditStore = (st: StoreLocation) => {
    setEditingStore(st)
    setStCode(st.code)
    setStName(st.name)
    setStAddress(st.address)
    setStWhId(st.defaultWarehouseId)
    setStoreFormOpen(true)
  }

  const handleStoreSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = editingStore
      ? updateStore(editingStore.id, { name: stName.trim(), address: stAddress.trim(), defaultWarehouseId: stWhId })
      : addStore({ code: stCode, name: stName, address: stAddress, defaultWarehouseId: stWhId })
    setFeedback({ ok: res.ok, text: res.message })
    if (res.ok) setStoreFormOpen(false)
  }

  // Warehouse handlers
  const openCreateWh = () => {
    setEditingWh(null)
    setWhCode("")
    setWhName("")
    setWhAllowNeg(false)
    setWhFormOpen(true)
  }

  const openEditWh = (w: Warehouse) => {
    setEditingWh(w)
    setWhCode(w.code)
    setWhName(w.name)
    setWhAllowNeg(w.allowNegative)
    setWhFormOpen(true)
  }

  const handleWhSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = editingWh
      ? updateWarehouse(editingWh.id, { name: whName, allowNegative: whAllowNeg })
      : addWarehouse({ code: whCode, name: whName, allowNegative: whAllowNeg })
    setFeedback({ ok: res.ok, text: res.message })
    if (res.ok) setWhFormOpen(false)
  }

  const toggleListValue = (list: string[], val: string, setter: (next: string[]) => void) => {
    setter(list.includes(val) ? list.filter((x) => x !== val) : [...list, val])
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold">用戶、角色 RBAC 與門店／倉庫管理（CRUD）</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M02-identity · 員工帳號、RBAC 權限矩陣、門店主檔與倉庫主檔全套 CRUD（修改即時聯動 POS 與倉存模組）
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            className="h-9"
            variant={currentRole === "Super Admin" ? "default" : "outline"}
            onClick={() => setCurrentRole("Super Admin")}
          >
            目前視角：Super Admin
          </Button>
          <Button
            size="sm"
            className="h-9"
            variant={currentRole === "POS Cashier" ? "default" : "outline"}
            onClick={() => setCurrentRole("POS Cashier")}
          >
            切換 POS Cashier（測 403）
          </Button>
        </div>
      </div>

      {feedback && (
        <div
          className={`rounded-[var(--radius-sm)] border px-3.5 py-2.5 text-sm font-medium ${
            feedback.ok
              ? "bg-[var(--color-brand-soft)] border-emerald-200 text-[var(--color-brand-primary)]"
              : "bg-red-50 border-red-200 text-[var(--color-semantic-danger)]"
          }`}
        >
          {feedback.text}
        </div>
      )}

      <Tabs defaultValue="users">
        <TabsList className="flex-wrap">
          <TabsTrigger value="users" className="gap-1.5">
            <KeyRound className="h-4 w-4" />
            員工帳號 ({users.length})
          </TabsTrigger>
          <TabsTrigger value="roles" className="gap-1.5">
            <Shield className="h-4 w-4" />
            角色 RBAC 權限 ({roles.length})
          </TabsTrigger>
          <TabsTrigger value="stores" className="gap-1.5">
            <Store className="h-4 w-4" />
            門店管理 ({stores.length})
          </TabsTrigger>
          <TabsTrigger value="warehouses" className="gap-1.5">
            <WarehouseIcon className="h-4 w-4" />
            倉庫管理 ({warehouses.length})
          </TabsTrigger>
        </TabsList>

        {/* Tab 1: Users CRUD */}
        <TabsContent value="users" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={userSearch}
                onSearchChange={(v) => {
                  setUserSearch(v)
                  setUserPage(1)
                }}
                searchPlaceholder="搜尋姓名、Email 或員工 ID..."
                hasActiveFilters={Boolean(userSearch || roleFilter !== "ALL" || userStatusFilter !== "ALL")}
                onResetFilters={() => {
                  setUserSearch("")
                  setRoleFilter("ALL")
                  setUserStatusFilter("ALL")
                  setUserPage(1)
                }}
                filters={
                  <>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={roleFilter}
                      onChange={(e) => {
                        setRoleFilter(e.target.value)
                        setUserPage(1)
                      }}
                    >
                      <option value="ALL">全部角色</option>
                      {roles.map((r) => (
                        <option key={r.id} value={r.name}>{r.name}</option>
                      ))}
                    </select>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={userStatusFilter}
                      onChange={(e) => {
                        setUserStatusFilter(e.target.value)
                        setUserPage(1)
                      }}
                    >
                      <option value="ALL">全部狀態</option>
                      <option value="ACTIVE">啟用中</option>
                      <option value="INACTIVE">已停用</option>
                    </select>
                  </>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateUser}
                  >
                    <Plus className="h-4 w-4" />
                    新增員工
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>員工</TableHead>
                    <TableHead>指派角色與權限</TableHead>
                    <TableHead>門店 / 倉庫 Scope</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {userRows.map((u) => (
                    <TableRow key={u.id} className={u.active ? "" : "opacity-60"}>
                      <TableCell>
                        <div className="font-semibold">{u.name}</div>
                        <div className="text-xs font-mono-code text-[var(--color-text-secondary)]">
                          {u.id} · {u.email}
                        </div>
                      </TableCell>
                      <TableCell>
                        <Badge variant={u.role === "Super Admin" ? "default" : "secondary"}>{u.role}</Badge>
                        <div className="mt-1 text-xs font-mono-code text-[var(--color-text-secondary)]">
                          {u.permissions.includes("*") ? "全部權限 (*)" : `${u.permissions.length} 項權限碼`}
                        </div>
                      </TableCell>
                      <TableCell className="text-xs">
                        <div>{u.storeScope.join("、") || "—"}</div>
                        <div className="font-mono-code text-[var(--color-text-secondary)]">
                          {u.warehouseScope.join(", ") || "—"}
                        </div>
                      </TableCell>
                      <TableCell>
                        <Badge variant={u.active ? "outline" : "destructive"} className="text-xs">
                          {u.active ? "啟用中" : "已停用"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditUser(u)}>
                            <Pencil className="h-3.5 w-3.5" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className={`h-8 px-2.5 text-xs font-medium gap-1.5 ${u.active ? "text-red-600" : "text-emerald-700"}`}
                            onClick={() => setConfirmUserToggle(u)}
                          >
                            <Power className="h-3.5 w-3.5" />
                            {u.active ? "停用" : "啟用"}
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={userPage}
                pageSize={userPageSize}
                totalItems={filteredUsers.length}
                onPageChange={setUserPage}
                onPageSizeChange={setUserPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        {/* Tab 2: Roles & RBAC Matrix CRUD */}
        <TabsContent value="roles" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={roleSearch}
                onSearchChange={(v) => {
                  setRoleSearch(v)
                  setRolePage(1)
                }}
                searchPlaceholder="搜尋角色名稱、說明或權限碼（如 pos:return）..."
                hasActiveFilters={Boolean(roleSearch)}
                onResetFilters={() => {
                  setRoleSearch("")
                  setRolePage(1)
                }}
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateRole}
                  >
                    <Plus className="h-4 w-4" />
                    新增 RBAC 角色
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>角色名稱 / 說明</TableHead>
                    <TableHead>已授權權限碼（RBAC Matrix）</TableHead>
                    <TableHead className="text-right">關聯員工數</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {roleRows.map((r) => {
                    const memberCount = users.filter((u) => u.role === r.name).length
                    return (
                      <TableRow key={r.id}>
                        <TableCell>
                          <div className="font-bold flex items-center gap-2">
                            {r.name}
                            {r.isSystem && <Badge variant="secondary" className="text-[11px]">系統內建</Badge>}
                          </div>
                          <div className="text-xs text-[var(--color-text-secondary)] mt-0.5">{r.description}</div>
                        </TableCell>
                        <TableCell>
                          <div className="flex flex-wrap gap-1.5">
                            {r.permissions.map((p) => (
                              <Badge key={p} variant="outline" className="font-mono-code text-xs">
                                {p}
                              </Badge>
                            ))}
                          </div>
                        </TableCell>
                        <TableCell className="text-right tabular-nums font-mono-code font-bold">
                          {memberCount} 人
                        </TableCell>
                        <TableCell className="text-right">
                          <div className="inline-flex items-center gap-2">
                            <Button
                              variant="outline"
                              size="sm"
                              disabled={Boolean(r.isSystem)}
                              className="h-8 px-2.5 text-xs font-medium gap-1.5"
                              onClick={() => openEditRole(r)}
                            >
                              <Pencil className="h-3.5 w-3.5" />
                              編輯權限
                            </Button>
                            <Button
                              variant="outline"
                              size="sm"
                              disabled={Boolean(r.isSystem)}
                              className="h-8 px-2.5 text-xs font-medium text-red-600 gap-1"
                              onClick={() => setConfirmRoleDelete(r)}
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                              刪除
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>

              <DataTablePagination
                page={rolePage}
                pageSize={rolePageSize}
                totalItems={filteredRoles.length}
                onPageChange={setRolePage}
                onPageSizeChange={setRolePageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        {/* Tab 3: Stores CRUD */}
        <TabsContent value="stores" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={storeSearch}
                onSearchChange={(v) => {
                  setStoreSearch(v)
                  setStorePage(1)
                }}
                searchPlaceholder="搜尋門店代碼、名稱或地址..."
                hasActiveFilters={Boolean(storeSearch || storeStatus !== "ALL")}
                onResetFilters={() => {
                  setStoreSearch("")
                  setStoreStatus("ALL")
                  setStorePage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={storeStatus}
                    onChange={(e) => {
                      setStoreStatus(e.target.value)
                      setStorePage(1)
                    }}
                  >
                    <option value="ALL">全部狀態</option>
                    <option value="ACTIVE">營業中（啟用）</option>
                    <option value="INACTIVE">已停用</option>
                  </select>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateStore}
                  >
                    <Plus className="h-4 w-4" />
                    新增門店
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>門店代碼 / 名稱</TableHead>
                    <TableHead>地址</TableHead>
                    <TableHead>POS 預設扣庫倉庫</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {storeRows.map((st) => {
                    const wh = warehouses.find((w) => w.id === st.defaultWarehouseId)
                    return (
                      <TableRow key={st.id} className={st.active ? "" : "opacity-60"}>
                        <TableCell>
                          <div className="font-bold">
                            <span className="font-mono-code mr-2 text-[var(--color-brand-primary)]">{st.code}</span>
                            {st.name}
                          </div>
                        </TableCell>
                        <TableCell className="text-xs text-[var(--color-text-secondary)]">{st.address}</TableCell>
                        <TableCell>
                          <Badge variant="outline" className="font-mono-code text-xs">
                            {wh ? `${wh.name} (${wh.code})` : st.defaultWarehouseId}
                          </Badge>
                        </TableCell>
                        <TableCell>
                          <Badge variant={st.active ? "outline" : "destructive"} className="text-xs">
                            {st.active ? "營業中" : "已停用"}
                          </Badge>
                        </TableCell>
                        <TableCell className="text-right">
                          <div className="inline-flex items-center gap-2">
                            <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditStore(st)}>
                              <Pencil className="h-3.5 w-3.5" />
                              編輯
                            </Button>
                            <Button
                              variant="outline"
                              size="sm"
                              className={`h-8 px-2.5 text-xs font-medium gap-1.5 ${st.active ? "text-red-600" : "text-emerald-700"}`}
                              onClick={() => setConfirmStoreToggle(st)}
                            >
                              <Power className="h-3.5 w-3.5" />
                              {st.active ? "停用" : "啟用"}
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>

              <DataTablePagination
                page={storePage}
                pageSize={storePageSize}
                totalItems={filteredStores.length}
                onPageChange={setStorePage}
                onPageSizeChange={setStorePageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        {/* Tab 4: Warehouses CRUD */}
        <TabsContent value="warehouses" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={whSearch}
                onSearchChange={(v) => {
                  setWhSearch(v)
                  setWhPage(1)
                }}
                searchPlaceholder="搜尋倉庫代碼或名稱..."
                hasActiveFilters={Boolean(whSearch || whPolicyFilter !== "ALL")}
                onResetFilters={() => {
                  setWhSearch("")
                  setWhPolicyFilter("ALL")
                  setWhPage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={whPolicyFilter}
                    onChange={(e) => {
                      setWhPolicyFilter(e.target.value)
                      setWhPage(1)
                    }}
                  >
                    <option value="ALL">全部庫存政策</option>
                    <option value="NO_NEG">嚴格禁止負庫存</option>
                    <option value="ALLOW_NEG">允許負庫存並告警</option>
                  </select>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateWh}
                  >
                    <Plus className="h-4 w-4" />
                    新增倉庫
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>倉庫代碼</TableHead>
                    <TableHead>倉庫名稱</TableHead>
                    <TableHead>負庫存政策</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {whRows.map((w) => (
                    <TableRow key={w.id} className={w.active ? "" : "opacity-60"}>
                      <TableCell className="font-mono-code font-bold">{w.code}</TableCell>
                      <TableCell className="font-semibold">{w.name}</TableCell>
                      <TableCell>
                        <Badge variant={w.allowNegative ? "secondary" : "default"}>
                          {w.allowNegative ? "允許負庫存（超賣告警）" : "嚴格禁止負庫存（預設）"}
                        </Badge>
                      </TableCell>
                      <TableCell>
                        <Badge variant={w.active ? "outline" : "destructive"} className="text-xs">
                          {w.active ? "啟用" : "已停用"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditWh(w)}>
                            <Pencil className="h-3.5 w-3.5" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className={`h-8 px-2.5 text-xs font-medium gap-1.5 ${w.active ? "text-red-600" : "text-emerald-700"}`}
                            onClick={() => setConfirmWhToggle(w)}
                          >
                            <Power className="h-3.5 w-3.5" />
                            {w.active ? "停用" : "啟用"}
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={whPage}
                pageSize={whPageSize}
                totalItems={filteredWarehouses.length}
                onPageChange={setWhPage}
                onPageSizeChange={setWhPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>

      {/* EE SSO Hook Card */}
      <Card>
        <CardHeader>
          <CardTitle className="text-lg flex items-center gap-2">
            {enterpriseMode === "EE" ? (
              <ShieldCheck className="h-5 w-5 text-[var(--color-accent-ee)]" />
            ) : (
              <ShieldAlert className="h-5 w-5 text-[var(--color-text-muted)]" />
            )}
            EE SSO 外部身分提供者掛載介面（OIDC / LDAP）
            <Badge className="bg-[var(--color-accent-ee-soft)] text-[var(--color-accent-ee)] border border-amber-300">
              EE Hook
            </Badge>
          </CardTitle>
          <CardDescription>
            核心認證層以 AuthProvider Trait 抽象；無須修改核心路由與 RBAC 檢查即可接駁 Azure AD / Google Workspace / LDAP。
          </CardDescription>
        </CardHeader>
        <CardContent className="text-sm flex flex-wrap items-center justify-between gap-3">
          <span className={enterpriseMode === "EE" ? "text-[var(--color-semantic-success)] font-semibold" : "text-[var(--color-text-secondary)]"}>
            {enterpriseMode === "EE"
              ? "已就緒（EE 授權有效）：可設定 OIDC Issuer URL 與本機 RBAC 角色自動映射規則。"
              : `目前為 ${enterpriseMode} 模式：本機 Argon2id 認證與 RBAC 正常運作；SSO 需有效 EE 企業授權（HTTP 402）。`}
          </span>
          <Badge variant="outline" className="font-mono-code">
            Provider: {enterpriseMode === "EE" ? "Local + OIDC/LDAP Ready" : "Local Argon2id (CE)"}
          </Badge>
        </CardContent>
      </Card>

      {/* User Create/Edit Dialog (with real Store & Warehouse checkboxes + live Roles!) */}
      <Dialog open={userFormOpen} onOpenChange={setUserFormOpen}>
        <DialogContent className="sm:max-w-2xl max-h-[88vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{editingUser ? `編輯員工 — ${editingUser.id}` : "新增員工帳號"}</DialogTitle>
            <DialogDescription>指派 RBAC 角色並勾選授權存取的門店與倉庫 Scope。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleUserSubmit} className="space-y-4">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">員工姓名 *</label>
                <Input className="h-10" value={uName} onChange={(e) => setUName(e.target.value)} placeholder="例：David Leung" />
              </div>
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">登入 Email *</label>
                <Input className="h-10" type="email" value={uEmail} onChange={(e) => setUEmail(e.target.value)} placeholder="david@lemontree.open" />
              </div>
            </div>
            <div className="space-y-1.5">
              <label className="text-sm font-semibold">指派 RBAC 角色 *</label>
              <select
                className="w-full h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm"
                value={uRole}
                onChange={(e) => setURole(e.target.value)}
              >
                {roles.map((r) => (
                  <option key={r.id} value={r.name}>
                    {r.name} — {r.description}
                  </option>
                ))}
              </select>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] p-3 space-y-2">
                <div className="text-xs font-bold text-[var(--color-text-secondary)]">授權門店 Scope</div>
                {stores.map((st) => {
                  const label = `${st.code} ${st.name}`
                  return (
                    <label key={st.id} className="flex items-center gap-2 text-sm">
                      <input
                        type="checkbox"
                        checked={uStoreScopes.includes(label)}
                        onChange={() => toggleListValue(uStoreScopes, label, setUStoreScopes)}
                      />
                      <span>{label}</span>
                    </label>
                  )
                })}
              </div>
              <div className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] p-3 space-y-2">
                <div className="text-xs font-bold text-[var(--color-text-secondary)]">授權倉庫 Scope</div>
                {warehouses.map((w) => (
                  <label key={w.id} className="flex items-center gap-2 text-sm">
                    <input
                      type="checkbox"
                      checked={uWhScopes.includes(w.code)}
                      onChange={() => toggleListValue(uWhScopes, w.code, setUWhScopes)}
                    />
                    <span>{w.name} ({w.code})</span>
                  </label>
                ))}
              </div>
            </div>
            <DialogFooter className="gap-2">
              <Button type="button" variant="outline" onClick={() => setUserFormOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingUser ? "儲存變更" : "建立員工"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Role RBAC Create/Edit Dialog */}
      <Dialog open={roleFormOpen} onOpenChange={setRoleFormOpen}>
        <DialogContent className="sm:max-w-2xl max-h-[88vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{editingRole ? `編輯角色權限 — ${editingRole.name}` : "新增 RBAC 角色"}</DialogTitle>
            <DialogDescription>勾選此角色於各模組的操作權限碼，儲存後立即同步至所屬員工。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleRoleSubmit} className="space-y-4">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">角色名稱 *</label>
                <Input className="h-10" value={rName} onChange={(e) => setRName(e.target.value)} placeholder="例：倉務主管" />
              </div>
              <div className="space-y-1.5">
                <label className="text-sm font-semibold">角色說明</label>
                <Input className="h-10" value={rDesc} onChange={(e) => setRDesc(e.target.value)} placeholder="負責多倉調撥、盤點與採購收貨" />
              </div>
            </div>

            <div className="space-y-2.5 border-t border-[var(--color-border-default)] pt-3">
              <div className="text-sm font-bold">權限矩陣（已選 {rPerms.length} 項）</div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                {PERMISSION_CATALOG.map((grp) => (
                  <div key={grp.group} className="rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-subtle)]/50 p-3 space-y-2">
                    <div className="text-xs font-bold text-[var(--color-brand-primary)]">{grp.group}</div>
                    {grp.perms.map((perm) => (
                      <label key={perm} className="flex items-center gap-2 text-xs font-mono-code">
                        <input
                          type="checkbox"
                          checked={rPerms.includes(perm)}
                          onChange={() => togglePerm(perm)}
                        />
                        <span>{perm}</span>
                      </label>
                    ))}
                  </div>
                ))}
              </div>
            </div>

            <DialogFooter className="gap-2">
              <Button type="button" variant="outline" onClick={() => setRoleFormOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingRole ? "儲存角色權限" : "建立角色"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Store Create/Edit Dialog */}
      <Dialog open={storeFormOpen} onOpenChange={setStoreFormOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{editingStore ? `編輯門店 — ${editingStore.code}` : "新增門店"}</DialogTitle>
            <DialogDescription>設定門店基本資訊及 POS 結帳時預設扣減庫存的對應倉庫。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleStoreSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="text-sm font-semibold">門店代碼 *</label>
                <Input className="h-10 font-mono-code" disabled={Boolean(editingStore)} value={stCode} onChange={(e) => setStCode(e.target.value)} placeholder="S03" />
              </div>
              <div className="space-y-1">
                <label className="text-sm font-semibold">門店名稱 *</label>
                <Input className="h-10" value={stName} onChange={(e) => setStName(e.target.value)} placeholder="銅鑼灣時代分店" />
              </div>
            </div>
            <div className="space-y-1">
              <label className="text-sm font-semibold">門店地址</label>
              <Input className="h-10" value={stAddress} onChange={(e) => setStAddress(e.target.value)} placeholder="香港銅鑼灣勿地臣街 1 號" />
            </div>
            <div className="space-y-1">
              <label className="text-sm font-semibold">POS 預設綁定倉庫 *</label>
              <select
                className="w-full h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm"
                value={stWhId}
                onChange={(e) => setStWhId(e.target.value)}
              >
                {warehouses.map((w) => (
                  <option key={w.id} value={w.id}>{w.name} ({w.code})</option>
                ))}
              </select>
            </div>
            <DialogFooter className="gap-2">
              <Button type="button" variant="outline" onClick={() => setStoreFormOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingStore ? "儲存門店" : "建立門店"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Warehouse Create/Edit Dialog */}
      <Dialog open={whFormOpen} onOpenChange={setWhFormOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{editingWh ? `編輯倉庫 — ${editingWh.code}` : "新增倉庫"}</DialogTitle>
            <DialogDescription>設定倉庫名稱及負庫存政策（變更同步生效於倉存與採購模組）。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleWhSubmit} className="space-y-3">
            <div className="space-y-1">
              <label className="text-sm font-semibold">倉庫代碼 *</label>
              <Input className="h-10 font-mono-code" disabled={Boolean(editingWh)} value={whCode} onChange={(e) => setWhCode(e.target.value)} placeholder="WH-CWB" />
            </div>
            <div className="space-y-1">
              <label className="text-sm font-semibold">倉庫名稱 *</label>
              <Input className="h-10" value={whName} onChange={(e) => setWhName(e.target.value)} placeholder="銅鑼灣分倉" />
            </div>
            <label className="flex items-center gap-2 text-sm pt-1">
              <input type="checkbox" checked={whAllowNeg} onChange={(e) => setWhAllowNeg(e.target.checked)} />
              允許負庫存並於超賣時觸發 `stock.negative_alert` 告警
            </label>
            <DialogFooter className="gap-2">
              <Button type="button" variant="outline" onClick={() => setWhFormOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingWh ? "儲存倉庫" : "建立倉庫"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Confirm Dialogs */}
      <Dialog open={Boolean(confirmUserToggle)} onOpenChange={() => setConfirmUserToggle(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認{confirmUserToggle?.active ? "停用" : "啟用"}員工帳號？</DialogTitle>
            <DialogDescription>
              停用後帳號立即無法登入（HTTP 401），所有歷史操作與審計紀錄完整保留。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => setConfirmUserToggle(null)}>取消</Button>
            <Button
              variant={confirmUserToggle?.active ? "destructive" : "default"}
              onClick={() => {
                if (confirmUserToggle) {
                  const res = toggleUserActive(confirmUserToggle.id)
                  setFeedback({ ok: res.ok, text: res.message })
                }
                setConfirmUserToggle(null)
              }}
            >
              確認
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={Boolean(confirmRoleDelete)} onOpenChange={() => setConfirmRoleDelete(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認刪除 RBAC 角色「{confirmRoleDelete?.name}」？</DialogTitle>
            <DialogDescription>
              若仍有員工指派至此角色系統將自動攔截（HTTP 409），確保權限安全無懸空。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => setConfirmRoleDelete(null)}>取消</Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (confirmRoleDelete) {
                  const res = deleteRole(confirmRoleDelete.id)
                  setFeedback({ ok: res.ok, text: res.message })
                }
                setConfirmRoleDelete(null)
              }}
            >
              確認刪除
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={Boolean(confirmStoreToggle)} onOpenChange={() => setConfirmStoreToggle(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認{confirmStoreToggle?.active ? "停用" : "重新啟用"}門店「{confirmStoreToggle?.name}」？</DialogTitle>
            <DialogDescription>門店採軟刪除停用保護，既有銷售單與財務分錄完整留存。</DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => setConfirmStoreToggle(null)}>取消</Button>
            <Button
              variant={confirmStoreToggle?.active ? "destructive" : "default"}
              onClick={() => {
                if (confirmStoreToggle) {
                  const res = toggleStoreActive(confirmStoreToggle.id)
                  setFeedback({ ok: res.ok, text: res.message })
                }
                setConfirmStoreToggle(null)
              }}
            >
              確認
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={Boolean(confirmWhToggle)} onOpenChange={() => setConfirmWhToggle(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認{confirmWhToggle?.active ? "停用" : "重新啟用"}倉庫「{confirmWhToggle?.name}」？</DialogTitle>
            <DialogDescription>倉庫採軟刪除停用保護，歷史 Stock Ledger 與 FIFO 批次紀錄不受影響。</DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => setConfirmWhToggle(null)}>取消</Button>
            <Button
              variant={confirmWhToggle?.active ? "destructive" : "default"}
              onClick={() => {
                if (confirmWhToggle) {
                  const res = toggleWarehouseActive(confirmWhToggle.id)
                  setFeedback({ ok: res.ok, text: res.message })
                }
                setConfirmWhToggle(null)
              }}
            >
              確認
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
