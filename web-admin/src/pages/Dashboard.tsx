import type { AuthenticatedUser, HealthResponse, SetupStatus } from "../api";
import { AccountingPage } from "./AccountingPage";
import { Badge, Button, Card, StatusRow } from "../components";
import { CatalogPage } from "./CatalogPage";
import { IdentityPage } from "./IdentityPage";
import { ImportExportPage } from "./ImportExportPage";
import { InventoryPage } from "./InventoryPage";
import { EnterprisePage } from "./EnterprisePage";
import { PluginsPage } from "./PluginsPage";
import { PurchasingPage } from "./PurchasingPage";

/** 系統總覽（登入後）：健康狀態、組織資訊與登入者身份。 */
export function Dashboard({
  health,
  setupStatus,
  user,
  onLogout,
  onRefresh,
  identity,
  catalog,
  importExport,
  inventory,
  accounting,
  plugins,
  purchasing,
  enterprise,
  onNavigate,
}: {
  health: HealthResponse | null;
  setupStatus: SetupStatus | null;
  user: AuthenticatedUser | null;
  onLogout: () => void;
  onRefresh: () => void;
  identity: boolean;
  catalog: boolean;
  importExport: boolean;
  inventory: boolean;
  accounting: boolean;
  plugins: boolean;
  purchasing: boolean;
  enterprise: boolean;
  onNavigate: (hash: string) => void;
}) {
  const databaseOk = health?.database.status === "ok";

  if (identity || catalog || importExport || inventory || accounting || plugins || purchasing || enterprise) {
    return (
      <main className="mx-auto max-w-7xl space-y-6 px-6 py-10">
        <div className="flex justify-end gap-2">
          <Button variant="secondary" onClick={() => onNavigate("/w/setup")}>返回系統總覽</Button>
          <Button variant="secondary" onClick={onLogout}>登出</Button>
        </div>
        {identity ? <IdentityPage onUnauthorized={onLogout} /> : catalog ? <CatalogPage onUnauthorized={onLogout} /> : importExport ? <ImportExportPage onUnauthorized={onLogout} /> : inventory ? <InventoryPage onUnauthorized={onLogout} /> : accounting ? <AccountingPage onUnauthorized={onLogout} /> : plugins ? <PluginsPage onUnauthorized={onLogout} /> : purchasing ? <PurchasingPage onUnauthorized={onLogout} /> : <EnterprisePage onUnauthorized={onLogout} />}
      </main>
    );
  }

  return (
    <main className="mx-auto max-w-5xl space-y-6 px-6 py-10">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-2xl font-bold">{setupStatus?.organization_name ?? "Open LemonTree"}</h1>
            <Badge tone="success">CE</Badge>
          </div>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M01-foundation · 單組織多門店自託管基座
          </p>
        </div>
        <div className="flex items-center gap-3">
          <Button onClick={() => onNavigate("/w/accounting")}>會計帳本</Button>
          <Button onClick={() => onNavigate("/w/plugins")}>插件與 Webhook</Button>
          <Button onClick={() => onNavigate("/w/purchasing")}>供應商與採購</Button>
          <Button onClick={() => onNavigate("/w/inventory")}>倉存與調貨</Button>
          <Button onClick={() => onNavigate("/w/catalog")}>商品與客戶</Button>
          <Button onClick={() => onNavigate("/w/import-export")}>匯入匯出</Button>
          <Button onClick={() => onNavigate("/w/identity")}>權限與門店管理</Button>
          <Button onClick={() => onNavigate("/w/enterprise")}>企業授權與運維</Button>
          <Button variant="secondary" onClick={onRefresh}>重新檢查健康</Button>
          <Button onClick={onLogout}>登出</Button>
        </div>
      </header>

      <div className="grid gap-4 md:grid-cols-3">
        <Card>
          <h2 className="text-sm font-semibold text-[var(--color-text-secondary)]">Rust API</h2>
          <p className="tabular mt-2 text-2xl font-bold text-[var(--color-semantic-success)]">
            {health?.status === "ok" ? "200 OK" : (health?.status ?? "未知")}
          </p>
          <p className="mt-1 text-xs text-[var(--color-text-muted)]">版本 {health?.version ?? "-"}</p>
        </Card>

        <Card>
          <h2 className="text-sm font-semibold text-[var(--color-text-secondary)]">PostgreSQL 16</h2>
          <p
            className={`tabular mt-2 text-2xl font-bold ${
              databaseOk ? "text-[var(--color-semantic-success)]" : "text-[var(--color-semantic-danger)]"
            }`}
          >
            {databaseOk ? `${health?.database.latency_ms ?? 0} ms` : (health?.database.status ?? "未知")}
          </p>
          <p className="mt-1 text-xs text-[var(--color-text-muted)]">
            Migration 已套用 {health?.database.applied_migrations ?? 0} 套
          </p>
        </Card>

        <Card>
          <h2 className="text-sm font-semibold text-[var(--color-text-secondary)]">初始化狀態</h2>
          <p className="mt-2 text-2xl font-bold">
            {setupStatus?.initialized ? "已鎖定" : "未初始化"}
          </p>
          <p className="mt-1 text-xs text-[var(--color-text-muted)]">
            `/api/v1/setup` 完成後永久鎖定（HTTP 403）
          </p>
        </Card>
      </div>

      <div className="grid gap-4 md:grid-cols-2">
        <Card>
          <h2 className="mb-2 text-lg font-bold">登入者</h2>
          <StatusRow label="姓名" value={user?.name ?? "-"} />
          <StatusRow label="Email" value={user?.email ?? "-"} />
          <StatusRow label="角色" value={user?.role ?? "-"} />
          <StatusRow label="組織 ID" value={user?.organization_id ?? "-"} />
        </Card>

        <Card>
          <h2 className="mb-2 text-lg font-bold">首間門店與預設倉庫</h2>
          <StatusRow label="門店" value={setupStatus?.store_name ?? "-"} />
          <StatusRow label="預設倉庫" value={setupStatus?.warehouse_name ?? "-"} />
          <StatusRow label="資料庫延遲" value={`${health?.database.latency_ms ?? 0} ms`} />
        </Card>
      </div>

      <Card>
        <h2 className="mb-2 text-lg font-bold">下一步</h2>
        <p className="text-sm text-[var(--color-text-secondary)]">
          商品、客戶與動態行業欄位已可在「商品與客戶」操作；門店／倉庫範圍 RBAC、員工帳號與完整角色矩陣已可在「權限與門店管理」操作；
          不可變倉存流水、FIFO 成本層、跨倉調貨與盤點已可在「倉存與調貨」操作；CoA、複式分錄、紅沖及 AR/AP 試算表已可在「會計帳本」操作；POS 終端將於後續 Module 提供。
        </p>
        <p className="mt-2 text-xs text-[var(--color-text-muted)]">
          API 文件：<a className="underline" href="/docs">/docs</a>（Swagger UI）·
          OpenAPI：<a className="underline" href="/api-docs/openapi.json">/api-docs/openapi.json</a>
        </p>
      </Card>
    </main>
  );
}
