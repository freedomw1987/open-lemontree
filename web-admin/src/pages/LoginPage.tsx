import { useState } from "react";

import { api, ApiError, saveRefreshToken, type AuthenticatedUser, type HealthResponse, type SetupStatus } from "../api";
import { Badge, Button, Card, Field, StatusRow, inputClass } from "../components";

/** 管理員登入（AC-2：「管理員可立即登入後台」）。 */
export function LoginPage({
  health,
  setupStatus,
  onAuthenticated,
}: {
  health: HealthResponse | null;
  setupStatus: SetupStatus | null;
  onAuthenticated: (token: string, user: AuthenticatedUser) => void;
}) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setMessage("");
    try {
      const response = await api.login(email, password);
      saveRefreshToken(response.refresh_token);
      onAuthenticated(response.token, response.user);
    } catch (error) {
      setMessage(
        error instanceof ApiError ? error.message : error instanceof Error ? error.message : String(error),
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card className="w-full max-w-md space-y-5">
      <div className="space-y-1">
        <div className="flex items-center gap-2">
          <h2 className="text-lg font-bold">管理員登入</h2>
          <Badge tone="success">已初始化</Badge>
        </div>
        <p className="text-sm text-[var(--color-text-secondary)]">
          {setupStatus?.organization_name ?? "Open LemonTree"}
        </p>
      </div>

      <StatusRow
        label="系統"
        value={health?.status === "ok" ? "就緒" : (health?.status ?? "未知")}
        tone="text-[var(--color-semantic-success)]"
      />

      <form className="space-y-4" onSubmit={submit}>
        <Field label="Email">
          <input
            className={inputClass}
            type="email"
            value={email}
            onChange={(event) => setEmail(event.target.value)}
            autoComplete="username"
            required
          />
        </Field>
        <Field label="密碼">
          <input
            className={inputClass}
            type="password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete="current-password"
            required
          />
        </Field>
        <div className="flex items-center gap-3">
          <Button type="submit" disabled={busy}>
            {busy ? "登入中…" : "登入"}
          </Button>
          {message && (
            <span className="text-xs font-medium text-[var(--color-semantic-danger)]">{message}</span>
          )}
        </div>
      </form>
    </Card>
  );
}
