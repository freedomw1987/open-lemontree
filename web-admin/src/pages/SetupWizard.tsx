import { useState } from "react";

import { api, ApiError, saveRefreshToken, type AuthenticatedUser, type HealthResponse, type SetupRequest } from "../api";
import { Badge, Button, Card, Field, StatusRow, inputClass } from "../components";

const EMPTY: SetupRequest = {
  company_name: "",
  base_currency: "HKD",
  admin_name: "",
  admin_email: "",
  admin_password: "",
  store_name: "",
  store_code: "S01",
  warehouse_name: "",
  warehouse_code: "WH01",
};

/**
 * 首次系統初始化精靈（AC-2）。
 *
 * 提交後自動以剛建立的帳密登入，令管理員「立即」進入後台。
 */
export function SetupWizard({
  health,
  onAuthenticated,
}: {
  health: HealthResponse | null;
  onAuthenticated: (token: string, user: AuthenticatedUser) => void;
}) {
  const [form, setForm] = useState<SetupRequest>(EMPTY);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string>("");
  const [apiError, setApiError] = useState<ApiError | null>(null);

  const update = (key: keyof SetupRequest, value: string) => {
    setForm((current) => ({ ...current, [key]: value }));
  };

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setMessage("");
    setApiError(null);
    try {
      await api.setup(form);
      const login = await api.login(form.admin_email, form.admin_password);
      saveRefreshToken(login.refresh_token);
      onAuthenticated(login.token, login.user);
    } catch (error) {
      if (error instanceof ApiError) {
        setApiError(error);
        setMessage(
          error.code === "SETUP_ALREADY_COMPLETED"
            ? "系統已完成初始化，初始化端點已鎖定。請改用登入頁。"
            : error.message,
        );
      } else {
        setMessage(error instanceof Error ? error.message : String(error));
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card className="w-full max-w-3xl space-y-6">
      <div className="space-y-1">
        <div className="flex items-center gap-2">
          <h2 className="text-lg font-bold">系統初始化</h2>
          <Badge tone="info">僅可執行一次</Badge>
        </div>
        <p className="text-sm text-[var(--color-text-secondary)]">
          建立組織、首位超級管理員、首間門店與預設倉庫。完成後初始化端點將永久鎖定。
        </p>
      </div>

      <div className="grid gap-1 sm:grid-cols-3">
        <StatusRow
          label="API"
          value={health?.status === "ok" ? "200 OK" : (health?.status ?? "未知")}
          tone="text-[var(--color-semantic-success)]"
        />
        <StatusRow
          label="PostgreSQL"
          value={
            health?.database.status === "ok"
              ? `${health.database.latency_ms} ms`
              : (health?.database.status ?? "未知")
          }
          tone={
            health?.database.status === "ok"
              ? "text-[var(--color-semantic-success)]"
              : "text-[var(--color-semantic-danger)]"
          }
        />
        <StatusRow
          label="Migration"
          value={`${health?.database.applied_migrations ?? 0} 套用`}
        />
      </div>

      <form className="grid gap-4 sm:grid-cols-2" onSubmit={submit}>
        <Field label="公司名稱 *" error={apiError?.fieldError("company_name")}>
          <input
            className={inputClass}
            value={form.company_name}
            onChange={(event) => update("company_name", event.target.value)}
            placeholder="例：Open LemonTree Retail Ltd."
            required
          />
        </Field>

        <Field
          label="基準幣種 *"
          hint="ISO-4217 三碼，例如 HKD／TWD／USD"
          error={apiError?.fieldError("base_currency")}
        >
          <input
            className={inputClass}
            value={form.base_currency ?? ""}
            onChange={(event) => update("base_currency", event.target.value.toUpperCase())}
            maxLength={3}
          />
        </Field>

        <Field label="超級管理員姓名 *" error={apiError?.fieldError("admin_name")}>
          <input
            className={inputClass}
            value={form.admin_name}
            onChange={(event) => update("admin_name", event.target.value)}
            required
          />
        </Field>

        <Field label="管理員登入 Email *" error={apiError?.fieldError("admin_email")}>
          <input
            className={inputClass}
            type="email"
            value={form.admin_email}
            onChange={(event) => update("admin_email", event.target.value)}
            placeholder="admin@example.com"
            required
          />
        </Field>

        <Field
          label="管理員密碼 *"
          hint="至少 12 字元；將以 Argon2id 雜湊儲存"
          error={apiError?.fieldError("admin_password")}
        >
          <input
            className={inputClass}
            type="password"
            value={form.admin_password}
            onChange={(event) => update("admin_password", event.target.value)}
            minLength={12}
            required
          />
        </Field>

        <Field label="首間門店名稱 *" error={apiError?.fieldError("store_name")}>
          <input
            className={inputClass}
            value={form.store_name}
            onChange={(event) => update("store_name", event.target.value)}
            placeholder="例：中環旗艦店"
            required
          />
        </Field>

        <Field label="門店編號" error={apiError?.fieldError("store_code")}>
          <input
            className={inputClass}
            value={form.store_code ?? ""}
            onChange={(event) => update("store_code", event.target.value.toUpperCase())}
          />
        </Field>

        <Field label="預設倉庫名稱 *" error={apiError?.fieldError("warehouse_name")}>
          <input
            className={inputClass}
            value={form.warehouse_name}
            onChange={(event) => update("warehouse_name", event.target.value)}
            placeholder="例：中環主倉"
            required
          />
        </Field>

        <Field label="倉庫編號" error={apiError?.fieldError("warehouse_code")}>
          <input
            className={inputClass}
            value={form.warehouse_code ?? ""}
            onChange={(event) => update("warehouse_code", event.target.value.toUpperCase())}
          />
        </Field>

        <div className="flex items-center gap-3 sm:col-span-2">
          <Button type="submit" disabled={busy}>
            {busy ? "初始化中…" : "完成初始化並登入後台"}
          </Button>
          {message && (
            <span className="text-xs font-medium text-[var(--color-semantic-danger)]">{message}</span>
          )}
        </div>
      </form>
    </Card>
  );
}
