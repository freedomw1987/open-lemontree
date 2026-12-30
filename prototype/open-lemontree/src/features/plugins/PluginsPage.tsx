import { useState } from "react"
import { useNavigate } from "react-router-dom"
import { Pencil, Plug, Plus, RefreshCw, Terminal, Trash2 } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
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
import type { PluginConfig } from "@/mock/db"
import { useDemoStore } from "@/mock/store"

export function PluginsPage() {
  const navigate = useNavigate()
  const plugins = useDemoStore((s) => s.plugins)
  const deliveries = useDemoStore((s) => s.webhookDeliveries)
  const retryWebhook = useDemoStore((s) => s.retryWebhook)
  const addPlugin = useDemoStore((s) => s.addPlugin)
  const updatePlugin = useDemoStore((s) => s.updatePlugin)
  const deletePlugin = useDemoStore((s) => s.deletePlugin)

  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)

  // Webhook delivery table filter + pagination
  const [whSearch, setWhSearch] = useState("")
  const [whStatus, setWhStatus] = useState("ALL")
  const [whPlugin, setWhPlugin] = useState("ALL")
  const [whPage, setWhPage] = useState(1)
  const [whPageSize, setWhPageSize] = useState(5)

  // Plugin CRUD modal
  const [modalOpen, setModalOpen] = useState(false)
  const [editingPlg, setEditingPlg] = useState<PluginConfig | null>(null)
  const [plgName, setPlgName] = useState("")
  const [plgUrl, setPlgUrl] = useState("")
  const [plgEvents, setPlgEvents] = useState("order.completed, product.updated")
  const [plgScopes, setPlgScopes] = useState("catalog:custom_fields:read, accounting:post")
  const [plgActive, setPlgActive] = useState(true)
  const [confirmDelete, setConfirmDelete] = useState<PluginConfig | null>(null)

  const filteredDeliveries = deliveries.filter((d) => {
    const q = whSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      d.id.toLowerCase().includes(q) ||
      d.eventType.toLowerCase().includes(q) ||
      d.payloadSummary.toLowerCase().includes(q)
    const matchStatus = whStatus === "ALL" || d.status === whStatus
    const matchPlg = whPlugin === "ALL" || d.pluginId === whPlugin
    return matchSearch && matchStatus && matchPlg
  })
  const deliveryRows = paginate(filteredDeliveries, whPage, whPageSize)

  const openCreate = () => {
    setEditingPlg(null)
    setPlgName("")
    setPlgUrl("http://my-industry-plugin:4300/webhooks")
    setPlgEvents("order.completed, order.refunded")
    setPlgScopes("catalog:custom_fields:read, accounting:post")
    setPlgActive(true)
    setModalOpen(true)
  }

  const openEdit = (p: PluginConfig) => {
    setEditingPlg(p)
    setPlgName(p.name)
    setPlgUrl(p.endpointUrl)
    setPlgEvents(p.events.join(", "))
    setPlgScopes(p.scopes.join(", "))
    setPlgActive(p.active)
    setModalOpen(true)
  }

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = editingPlg
      ? updatePlugin(editingPlg.id, { name: plgName, endpointUrl: plgUrl, active: plgActive })
      : addPlugin({
          name: plgName,
          endpointUrl: plgUrl,
          events: plgEvents.split(",").map((s) => s.trim()).filter(Boolean),
          scopes: plgScopes.split(",").map((s) => s.trim()).filter(Boolean),
        })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setModalOpen(false)
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold">開放插件框架與 Event Webhook 管理（CRUD）</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M07-plugins · 註冊／編輯／撤銷外部插件與 Scoped Token，並篩選與重送 Webhook 投遞日誌
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="outline" size="sm" onClick={() => navigate("/c/plugin-runner")} className="gap-1.5">
            <Terminal className="h-4 w-4" />
            檢視示範插件終端
          </Button>
          <Button
            size="sm"
            className="gap-1.5 bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
            onClick={openCreate}
          >
            <Plus className="h-4 w-4" />
            註冊外部插件
          </Button>
        </div>
      </div>

      {msg && (
        <div
          className={`rounded-[var(--radius-sm)] border px-3 py-2 text-xs font-medium ${
            msg.ok
              ? "bg-[var(--color-brand-soft)] border-emerald-200 text-[var(--color-brand-primary)]"
              : "bg-red-50 border-red-200 text-[var(--color-semantic-danger)]"
          }`}
        >
          {msg.text}
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        {plugins.map((plg) => (
          <Card key={plg.id} className={plg.active ? "" : "opacity-65"}>
            <CardHeader className="pb-2">
              <div className="flex items-center justify-between gap-2">
                <CardTitle className="text-base flex items-center gap-2">
                  <Plug className="h-4 w-4 text-[var(--color-brand-primary)]" />
                  {plg.name}
                </CardTitle>
                <div className="flex items-center gap-1">
                  <Badge className={plg.active ? "bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)]" : "bg-slate-200 text-slate-600"}>
                    {plg.active ? "Active" : "Paused"}
                  </Badge>
                  <Button variant="outline" size="sm" className="h-7 px-2 text-xs" onClick={() => openEdit(plg)}>
                    <Pencil className="h-3 w-3" />
                  </Button>
                  <Button variant="outline" size="sm" className="h-7 px-2 text-xs text-red-600" onClick={() => setConfirmDelete(plg)}>
                    <Trash2 className="h-3 w-3" />
                  </Button>
                </div>
              </div>
              <CardDescription className="font-mono-code text-xs">{plg.endpointUrl}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-2 text-xs">
              <div>
                <span className="text-[var(--color-text-secondary)] mr-1.5">訂閱事件：</span>
                {plg.events.map((ev) => (
                  <Badge key={ev} variant="outline" className="mr-1 font-mono-code text-[11px]">{ev}</Badge>
                ))}
              </div>
              <div>
                <span className="text-[var(--color-text-secondary)] mr-1.5">Scoped API：</span>
                {plg.scopes.map((sc) => (
                  <Badge key={sc} variant="secondary" className="mr-1 font-mono-code text-[11px]">{sc}</Badge>
                ))}
              </div>
              <div className="font-mono-code text-[11px] text-[var(--color-text-muted)]">
                HMAC Secret: {plg.hmacSecret.slice(0, 14)}****
              </div>
            </CardContent>
          </Card>
        ))}
      </div>

      <Card>
        <CardHeader className="pb-3">
          <CardTitle className="text-lg">Webhook 投遞日誌與死信（DLQ）重送</CardTitle>
          <CardDescription>外部插件離線絕不阻塞 POS 結帳；支援依狀態／插件篩選並一鍵手動重送。</CardDescription>
        </CardHeader>
        <CardContent>
          <DataTableToolbar
            search={whSearch}
            onSearchChange={(v) => {
              setWhSearch(v)
              setWhPage(1)
            }}
            searchPlaceholder="搜尋投遞 ID、事件類型或摘要..."
            hasActiveFilters={Boolean(whSearch || whStatus !== "ALL" || whPlugin !== "ALL")}
            onResetFilters={() => {
              setWhSearch("")
              setWhStatus("ALL")
              setWhPlugin("ALL")
              setWhPage(1)
            }}
            filters={
              <>
                <select
                  className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                  value={whStatus}
                  onChange={(e) => {
                    setWhStatus(e.target.value)
                    setWhPage(1)
                  }}
                >
                  <option value="ALL">全部狀態</option>
                  <option value="200 OK">200 OK</option>
                  <option value="DLQ_FAILED">DLQ_FAILED（失敗死信）</option>
                </select>
                <select
                  className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                  value={whPlugin}
                  onChange={(e) => {
                    setWhPlugin(e.target.value)
                    setWhPage(1)
                  }}
                >
                  <option value="ALL">全部插件</option>
                  {plugins.map((p) => (
                    <option key={p.id} value={p.id}>{p.id}</option>
                  ))}
                </select>
              </>
            }
          />

          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>投遞 ID / 時間</TableHead>
                <TableHead>插件 / 事件</TableHead>
                <TableHead>HMAC 簽名摘要</TableHead>
                <TableHead>內容摘要</TableHead>
                <TableHead>狀態</TableHead>
                <TableHead className="text-right">操作</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {deliveryRows.map((d) => (
                <TableRow key={d.id}>
                  <TableCell>
                    <div className="font-mono-code text-xs font-semibold">{d.id}</div>
                    <div className="text-[11px] text-[var(--color-text-secondary)]">{d.timestamp}</div>
                  </TableCell>
                  <TableCell>
                    <div className="font-mono-code text-xs font-semibold">{d.eventType}</div>
                    <div className="text-[11px] text-[var(--color-text-secondary)]">{d.pluginId}</div>
                  </TableCell>
                  <TableCell className="font-mono-code text-[11px]">{d.signature}</TableCell>
                  <TableCell className="text-xs max-w-[280px]">{d.payloadSummary}</TableCell>
                  <TableCell>
                    <Badge variant={d.status === "200 OK" ? "default" : "destructive"}>
                      {d.status} ({d.attempts}x)
                    </Badge>
                  </TableCell>
                  <TableCell className="text-right">
                    {d.status === "DLQ_FAILED" ? (
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-7 text-xs gap-1"
                        onClick={() => setMsg({ ok: true, text: retryWebhook(d.id).message })}
                      >
                        <RefreshCw className="h-3 w-3" />
                        手動重送
                      </Button>
                    ) : (
                      <span className="text-xs text-[var(--color-text-muted)]">—</span>
                    )}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>

          <DataTablePagination
            page={whPage}
            pageSize={whPageSize}
            totalItems={filteredDeliveries.length}
            onPageChange={setWhPage}
            onPageSizeChange={setWhPageSize}
          />
        </CardContent>
      </Card>

      <Dialog open={modalOpen} onOpenChange={setModalOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{editingPlg ? `編輯插件 — ${editingPlg.id}` : "註冊新外部行業插件"}</DialogTitle>
            <DialogDescription>設定外部服務 Endpoint URL、訂閱事件與 Scoped API Token 權限。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit} className="space-y-3">
            <div className="space-y-1">
              <label className="text-xs font-medium">插件名稱 *</label>
              <Input value={plgName} onChange={(e) => setPlgName(e.target.value)} placeholder="例：中醫診所處方與過敏插件" />
            </div>
            <div className="space-y-1">
              <label className="text-xs font-medium">Webhook Endpoint URL *</label>
              <Input value={plgUrl} onChange={(e) => setPlgUrl(e.target.value)} />
            </div>
            {!editingPlg && (
              <>
                <div className="space-y-1">
                  <label className="text-xs font-medium">訂閱事件（逗號分隔）</label>
                  <Input value={plgEvents} onChange={(e) => setPlgEvents(e.target.value)} />
                </div>
                <div className="space-y-1">
                  <label className="text-xs font-medium">Scoped API 權限（逗號分隔）</label>
                  <Input value={plgScopes} onChange={(e) => setPlgScopes(e.target.value)} />
                </div>
              </>
            )}
            {editingPlg && (
              <label className="flex items-center gap-2 text-xs">
                <input type="checkbox" checked={plgActive} onChange={(e) => setPlgActive(e.target.checked)} />
                啟用此插件的 Webhook 事件派送
              </label>
            )}
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setModalOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingPlg ? "儲存變更" : "註冊並簽發密鑰"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={Boolean(confirmDelete)} onOpenChange={() => setConfirmDelete(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認撤銷 Token 並移除插件？</DialogTitle>
            <DialogDescription>
              移除「{confirmDelete?.name}」將立即撤銷其 Scoped API Token 並停止派送 Webhook，歷史投遞紀錄仍保留供審計。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmDelete(null)}>取消</Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (confirmDelete) setMsg({ ok: true, text: deletePlugin(confirmDelete.id).message })
                setConfirmDelete(null)
              }}
            >
              確認移除
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
