import { useCallback, useEffect, useState } from "react";

import { api, clearToken, loadToken, saveToken, type AuthenticatedUser, type HealthResponse, type SetupStatus } from "./api";
import { Badge, Button, Card } from "./components";
import { Dashboard } from "./pages/Dashboard";
import { LoginPage } from "./pages/LoginPage";
import { SetupWizard } from "./pages/SetupWizard";

type Screen = "loading" | "setup" | "login" | "dashboard" | "offline";

/**
 * 應用外殼（M01-foundation）。
 *
 * 路由決策：先讀 `/health` 與 `/api/v1/setup/status`：
 * - 未初始化 → 初始化精靈（AC-2）
 * - 已初始化但未登入 → 登入頁
 * - 已登入 → 系統總覽
 */
export function App() {
  const [screen, setScreen] = useState<Screen>("loading");
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [setupStatus, setSetupStatus] = useState<SetupStatus | null>(null);
  const [user, setUser] = useState<AuthenticatedUser | null>(null);
  const [failure, setFailure] = useState<string>("");
  const [hash, setHash] = useState(() => window.location.hash);

  const bootstrap = useCallback(async () => {
    try {
      const currentHealth = await api.health();
      setHealth(currentHealth);

      const status = await api.setupStatus();
      setSetupStatus(status);

      if (!status.initialized) {
        setScreen("setup");
        return;
      }

      const token = loadToken();
      if (!token) {
        setScreen("login");
        return;
      }

      try {
        setUser(await api.me(token));
        setScreen("dashboard");
      } catch {
        clearToken();
        setScreen("login");
      }
    } catch (error) {
      setFailure(error instanceof Error ? error.message : String(error));
      setScreen("offline");
    }
  }, []);

  // 首次載入必須向外部系統（Rust API）查詢初始化狀態與健康，屬合法 effect 用途；
  // setState 只發生在 await 之後（非同步），不會造成同步 cascading render。
  useEffect(() => {
    // oxlint-disable-next-line react/set-state-in-effect
    void bootstrap();
  }, [bootstrap]);

  // DESIGN.md Hash Route：setup／identity／catalog／inventory；空 hash 走 bootstrap fallback。
  useEffect(() => {
    const onHashChange = () => setHash(window.location.hash);
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  const onNavigate = useCallback((route: string) => {
    window.location.hash = route;
  }, []);

  /** 手動重新檢查（保留 loading 畫面回饋）。 */
  const refresh = useCallback(() => {
    setScreen("loading");
    void bootstrap();
  }, [bootstrap]);

  const onAuthenticated = useCallback((token: string, authenticated: AuthenticatedUser) => {
    saveToken(token);
    setUser(authenticated);
    setScreen("dashboard");
  }, []);

  const onLogout = useCallback(() => {
    clearToken();
    setUser(null);
    setScreen("login");
  }, []);

  if (screen === "loading") {
    return (
      <Centered>
        <Card className="w-full max-w-md text-center">
          <p className="text-sm text-[var(--color-text-secondary)]">連線至 Open LemonTree API…</p>
        </Card>
      </Centered>
    );
  }

  if (screen === "offline") {
    return (
      <Centered>
        <Card className="w-full max-w-lg space-y-4">
          <h1 className="text-lg font-bold">無法連線 API</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            Rust API 尚未就緒或資料庫連線失敗。請於終端機確認：
          </p>
          <pre className="overflow-x-auto rounded-[var(--radius-sm)] bg-[var(--color-bg-subtle)] p-3 text-xs">
            docker compose ps{"\n"}docker compose logs api
          </pre>
          <p className="text-xs text-[var(--color-semantic-danger)]">{failure}</p>
          <Button onClick={refresh}>重新檢查</Button>
        </Card>
      </Centered>
    );
  }

  if (screen === "setup") {
    return (
      <Centered>
        <SetupWizard health={health} onAuthenticated={onAuthenticated} />
      </Centered>
    );
  }

  if (screen === "login") {
    return (
      <Centered>
        <LoginPage
          health={health}
          setupStatus={setupStatus}
          onAuthenticated={onAuthenticated}
        />
      </Centered>
    );
  }

  return (
    <Dashboard
      health={health}
      setupStatus={setupStatus}
      user={user}
      onLogout={onLogout}
      onRefresh={refresh}
      identity={hash === "#/w/identity"}
      catalog={hash === "#/w/catalog"}
      importExport={hash === "#/w/import-export"}
      inventory={hash === "#/w/inventory"}
      accounting={hash === "#/w/accounting"}
      plugins={hash === "#/w/plugins"}
      purchasing={hash === "#/w/purchasing"}
      enterprise={hash === "#/w/enterprise"}
      onNavigate={onNavigate}
    />
  );
}

function Centered({ children }: { children: React.ReactNode }) {
  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col items-center justify-center gap-6 px-6 py-12">
      <header className="text-center">
        <Badge tone="brand">Open LemonTree · CE</Badge>
        <h1 className="mt-3 text-2xl font-bold">自託管控制台</h1>
        <p className="text-sm text-[var(--color-text-secondary)]">
          單組織多門店 · Docker Compose 一鍵部署（目標 5 分鐘起機）
        </p>
      </header>
      {children}
    </main>
  );
}
