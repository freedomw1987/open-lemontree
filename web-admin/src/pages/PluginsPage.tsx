import { useCallback, useEffect, useState } from "react";

import { ApiError, pluginApi as defaultPluginApi, type Plugin, type PluginToken, type WebhookDelivery } from "../api";
import { Badge, Button, Card, Field, inputClass } from "../components";
import { deliveriesPath, OneTimeCredentials, parseSubscriptions, requiresConfirmation, selectedDeadLetterIds } from "../plugins";

const emptyDeliveries = { items: [], total: 0, page: 1, page_size: 20, total_pages: 0 };

type Confirm = { action: string; id: string; pluginId?: string } | null;

export function PluginsPage({ onUnauthorized, client = defaultPluginApi }: { onUnauthorized: () => void; client?: typeof defaultPluginApi }) {
  const pluginApi = client;
  const [plugins, setPlugins] = useState<Plugin[]>([]);
  const [events, setEvents] = useState<string[]>([]);
  const [scopes, setScopes] = useState<string[]>([]);
  const [selectedEvents, setSelectedEvents] = useState<string[]>(["order.completed"]);
  const [selectedScopes, setSelectedScopes] = useState<string[]>(["catalog:read"]);
  const [editing, setEditing] = useState<Plugin | null>(null);
  const [name, setName] = useState("");
  const [endpoint, setEndpoint] = useState("http://host.docker.internal:9100/webhook");
  const [tokenPlugin, setTokenPlugin] = useState<Plugin | null>(null);
  const [tokens, setTokens] = useState<PluginToken[]>([]);
  const [oneTimeToken, setOneTimeToken] = useState("");
  const [deliveries, setDeliveries] = useState(emptyDeliveries as { items: WebhookDelivery[]; total: number; page: number; page_size: number; total_pages: number });
  const [status, setStatus] = useState("dead_letter");
  const [eventType, setEventType] = useState("");
  const [page, setPage] = useState(1);
  const [checked, setChecked] = useState<string[]>([]);
  const [confirm, setConfirm] = useState<Confirm>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [credentialStore] = useState(() => new OneTimeCredentials());
  const [credentials, setCredentials] = useState(credentialStore.current());

  const showError = useCallback((error: unknown) => {
    if (error instanceof ApiError && error.status === 401) onUnauthorized();
    setMessage(error instanceof Error ? error.message : String(error));
  }, [onUnauthorized]);

  const refresh = useCallback(async () => {
    try {
      const [pluginPage, eventCatalog, scopeCatalog] = await Promise.all([pluginApi.list(), pluginApi.events(), pluginApi.scopes()]);
      setPlugins(pluginPage.items);
      setEvents(eventCatalog.map((event) => event.event_type));
      setScopes(scopeCatalog);
    } catch (error) { showError(error); }
  }, [pluginApi, showError]);

  const refreshDeliveries = useCallback(async () => {
    try {
      const result = await pluginApi.deliveries(deliveriesPath({ status, event_type: eventType || undefined, page, page_size: 20 }));
      setDeliveries(result);
      setChecked([]);
    } catch (error) { showError(error); }
  }, [eventType, page, pluginApi, showError, status]);

  // oxlint-disable-next-line react/set-state-in-effect
  useEffect(() => { void refresh(); }, [refresh]);
  // oxlint-disable-next-line react/set-state-in-effect
  useEffect(() => { void refreshDeliveries(); }, [refreshDeliveries]);

  const submitPlugin = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setMessage("");
    try {
      const input = { name, endpoint_url: endpoint, subscribed_events: parseSubscriptions(events, selectedEvents) };
      if (editing) {
        await pluginApi.update(editing.id, { ...input, is_active: editing.is_active });
        setMessage("插件與訂閱已更新");
      } else {
        const created = await pluginApi.create(input);
        credentialStore.capture(created);
        setCredentials(credentialStore.current());
        setMessage("插件已建立；密鑰只會在上方顯示這一次");
      }
      setEditing(null);
      setName("");
      await refresh();
    } catch (error) { showError(error); } finally { setBusy(false); }
  };

  const edit = (plugin: Plugin) => {
    setEditing(plugin);
    setName(plugin.name);
    setEndpoint(plugin.endpoint_url);
    setSelectedEvents(plugin.subscribed_events);
  };

  const openTokens = async (plugin: Plugin) => {
    setTokenPlugin(plugin);
    setOneTimeToken("");
    try { setTokens(await pluginApi.tokens(plugin.id)); } catch (error) { showError(error); }
  };

  const createToken = async () => {
    if (!tokenPlugin) return;
    try {
      const created = await pluginApi.createToken(tokenPlugin.id, selectedScopes);
      setOneTimeToken(created.api_token);
      setTokens(await pluginApi.tokens(tokenPlugin.id));
      setMessage("Scoped Token 已建立，只顯示這一次");
    } catch (error) { showError(error); }
  };

  const askConfirmation = (action: string, id: string, pluginId?: string) => {
    if (requiresConfirmation(action)) setConfirm({ action, id, pluginId });
  };

  const performConfirmed = async () => {
    if (!confirm) return;
    setBusy(true);
    try {
      if (confirm.action === "deactivate-plugin") await pluginApi.deactivate(confirm.id);
      if (confirm.action === "revoke-token" && confirm.pluginId) {
        await pluginApi.revokeToken(confirm.pluginId, confirm.id);
        if (tokenPlugin) setTokens(await pluginApi.tokens(tokenPlugin.id));
      }
      if (confirm.action === "resend-dead-letter") {
        if (confirm.id === "batch") await pluginApi.resendBatch(checked);
        else await pluginApi.resend(confirm.id);
        await refreshDeliveries();
      }
      setMessage("操作已完成");
      setConfirm(null);
      await refresh();
    } catch (error) { showError(error); } finally { setBusy(false); }
  };

  const toggle = (value: string, values: string[], setter: (next: string[]) => void) => {
    setter(values.includes(value) ? values.filter((item) => item !== value) : [...values, value]);
  };

  return (
    <div className="space-y-6">
      <header>
        <h1 className="text-2xl font-bold">插件與 Webhook</h1>
        <p className="text-sm text-[var(--color-text-secondary)]">版本化事件、一次性密鑰、Scoped Token、死信篩選與手動重送。</p>
      </header>
      {message && <p role="status" className="rounded-[var(--radius-sm)] bg-[var(--color-brand-soft)] p-3 text-sm">{message}</p>}

      {credentials && (
        <Card className="border-[var(--color-semantic-warning)]">
          <h2 className="text-lg font-bold text-[var(--color-semantic-warning)]">立即保存一次性密鑰</h2>
          <p className="mt-2 text-sm font-semibold">{credentialStore.warning()}</p>
          <dl className="mt-4 space-y-3 text-xs">
            <div><dt className="font-bold">API Key</dt><dd><code className="block break-all rounded bg-[var(--color-bg-subtle)] p-2">{credentials.apiKey}</code></dd></div>
            <div><dt className="font-bold">HMAC Signing Secret</dt><dd><code className="block break-all rounded bg-[var(--color-bg-subtle)] p-2">{credentials.hmacSecret}</code></dd></div>
          </dl>
          <Button className="mt-4" onClick={() => { credentialStore.dismiss(); setCredentials(null); }}>我已安全保存，關閉且不再顯示</Button>
        </Card>
      )}

      <Card>
        <h2 className="mb-4 text-lg font-bold">{editing ? "編輯插件" : "註冊外部插件"}</h2>
        <form className="space-y-4" onSubmit={submitPlugin}>
          <div className="grid gap-4 md:grid-cols-2">
            <Field label="插件名稱"><input required className={inputClass} value={name} onChange={(event) => setName(event.target.value)} /></Field>
            <Field label="Webhook Endpoint URL"><input required type="url" className={inputClass} value={endpoint} onChange={(event) => setEndpoint(event.target.value)} /></Field>
          </div>
          <fieldset>
            <legend className="mb-2 text-xs font-medium text-[var(--color-text-secondary)]">訂閱事件（只來自伺服器事件 Schema）</legend>
            <div className="grid gap-2 md:grid-cols-3">
              {events.map((event) => <label key={event} className="flex gap-2 text-xs"><input type="checkbox" checked={selectedEvents.includes(event)} onChange={() => toggle(event, selectedEvents, setSelectedEvents)} />{event}</label>)}
            </div>
          </fieldset>
          <div className="flex gap-2"><Button type="submit" disabled={busy}>{editing ? "保存變更" : "建立並取得一次性密鑰"}</Button>{editing && <Button variant="secondary" onClick={() => setEditing(null)}>取消編輯</Button>}</div>
        </form>
      </Card>

      <Card>
        <h2 className="mb-4 text-lg font-bold">已註冊插件</h2>
        <div className="overflow-x-auto"><table className="w-full text-left text-sm"><thead><tr className="border-b"><th className="p-2">名稱</th><th>Endpoint</th><th>事件</th><th>狀態</th><th>操作</th></tr></thead><tbody>
          {plugins.map((plugin) => <tr key={plugin.id} className="border-b align-top"><td className="p-2 font-semibold">{plugin.name}</td><td className="max-w-xs break-all text-xs">{plugin.endpoint_url}</td><td className="text-xs">{plugin.subscribed_events.join(", ") || "無"}</td><td><Badge tone={plugin.is_active ? "success" : "danger"}>{plugin.is_active ? "啟用" : "停用"}</Badge></td><td className="space-x-2 whitespace-nowrap"><Button variant="secondary" onClick={() => edit(plugin)}>編輯</Button><Button variant="secondary" onClick={() => void openTokens(plugin)}>Token</Button>{plugin.is_active && <Button variant="danger" onClick={() => askConfirmation("deactivate-plugin", plugin.id)}>停用</Button>}</td></tr>)}
          {plugins.length === 0 && <tr><td colSpan={5} className="p-6 text-center text-sm text-[var(--color-text-muted)]">尚無插件，請先註冊。</td></tr>}
        </tbody></table></div>
      </Card>

      {tokenPlugin && <Card>
        <h2 className="text-lg font-bold">{tokenPlugin.name} · Scoped API Token</h2>
        <div className="my-3 flex flex-wrap gap-3">{scopes.map((scope) => <label key={scope} className="flex gap-2 text-xs"><input type="checkbox" checked={selectedScopes.includes(scope)} onChange={() => toggle(scope, selectedScopes, setSelectedScopes)} />{scope}</label>)}</div>
        <Button onClick={() => void createToken()}>建立 Token</Button>
        {oneTimeToken && <div className="mt-3 rounded bg-amber-50 p-3"><p className="text-xs font-bold text-[var(--color-semantic-warning)]">Token 只顯示一次，請立即保存。</p><code className="block break-all text-xs">{oneTimeToken}</code><Button className="mt-2" variant="secondary" onClick={() => setOneTimeToken("")}>已保存</Button></div>}
        <div className="mt-4 space-y-2">{tokens.map((token) => <div key={token.id} className="flex flex-wrap items-center justify-between gap-2 border-b py-2 text-xs"><span>{token.scopes.join(", ")} · 到期 {token.expires_at}</span><Badge tone={token.revoked_at ? "danger" : "success"}>{token.revoked_at ? "已撤銷" : "有效"}</Badge>{!token.revoked_at && <Button variant="danger" onClick={() => askConfirmation("revoke-token", token.id, tokenPlugin.id)}>撤銷</Button>}</div>)}</div>
      </Card>}

      <Card>
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div><h2 className="text-lg font-bold">Webhook 投遞日誌／死信</h2><p className="text-xs text-[var(--color-text-secondary)]">重送保留原 event_id；每次 attempt 重新 timestamp 與 HMAC。</p></div>
          <div className="flex gap-2">
            <select aria-label="派送狀態" className={inputClass} value={status} onChange={(event) => { setStatus(event.target.value); setPage(1); }}><option value="">全部狀態</option><option value="dead_letter">死信</option><option value="pending">待派送</option><option value="delivered">已送達</option><option value="failed">失敗</option></select>
            <select aria-label="事件類型" className={inputClass} value={eventType} onChange={(event) => { setEventType(event.target.value); setPage(1); }}><option value="">全部事件</option>{events.map((event) => <option key={event}>{event}</option>)}</select>
          </div>
        </div>
        {checked.length > 0 && <Button className="my-3" variant="danger" onClick={() => askConfirmation("resend-dead-letter", "batch")}>批次重送 {checked.length} 筆</Button>}
        <div className="mt-4 overflow-x-auto"><table className="w-full text-left text-xs"><thead><tr className="border-b"><th></th><th>事件／ID</th><th>狀態</th><th>嘗試</th><th>最後錯誤</th><th>重送</th><th>操作</th></tr></thead><tbody>
          {deliveries.items.map((delivery) => <tr key={delivery.id} className="border-b align-top"><td className="p-2">{delivery.status === "dead_letter" && <input aria-label={`選擇 ${delivery.id}`} type="checkbox" checked={checked.includes(delivery.id)} onChange={() => toggle(delivery.id, checked, setChecked)} />}</td><td className="p-2"><b>{delivery.event_type}</b><code className="block break-all">{delivery.event_id}</code></td><td><Badge tone={delivery.status === "delivered" ? "success" : delivery.status === "dead_letter" ? "danger" : "warning"}>{delivery.status}</Badge></td><td>{delivery.attempt_count}</td><td className="max-w-sm break-all">{delivery.last_status_code ?? "-"} {delivery.last_error}</td><td>{delivery.resend_count}</td><td>{delivery.status === "dead_letter" && <Button variant="danger" onClick={() => askConfirmation("resend-dead-letter", delivery.id)}>重送</Button>}</td></tr>)}
          {deliveries.items.length === 0 && <tr><td colSpan={7} className="p-6 text-center text-[var(--color-text-muted)]">此篩選沒有派送紀錄。</td></tr>}
        </tbody></table></div>
        <div className="mt-4 flex items-center justify-between text-sm"><span>第 {deliveries.page} 頁 · 共 {deliveries.total} 筆</span><div className="flex gap-2"><Button variant="secondary" disabled={page <= 1} onClick={() => setPage((value) => value - 1)}>上一頁</Button><Button variant="secondary" disabled={page >= deliveries.total_pages} onClick={() => setPage((value) => value + 1)}>下一頁</Button><Button variant="secondary" onClick={() => setChecked(selectedDeadLetterIds(deliveries.items))}>選取本頁死信</Button></div></div>
      </Card>

      {confirm && <Card className="border-[var(--color-semantic-danger)]"><h2 className="text-lg font-bold text-[var(--color-semantic-danger)]">二次確認</h2><p className="my-3 text-sm">此操作會改變插件、Token 或派送狀態。確定執行「{confirm.action}」？</p><div className="flex gap-2"><Button variant="danger" disabled={busy} onClick={() => void performConfirmed()}>確認執行</Button><Button variant="secondary" onClick={() => setConfirm(null)}>取消</Button></div></Card>}
    </div>
  );
}
