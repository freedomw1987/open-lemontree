import { useCallback, useEffect, useState, type ReactNode } from "react";
import { posApi } from "../api";
import { POS_CHANGED_EVENT } from "../events";
import { localDayUtcRange } from "../localDayRange";
import type { AuthenticatedUser, TerminalConfig } from "../types";
import { FontScaleControl } from "./FontScaleControl";

const ROUTES = [
  { hash: "#/p/register", label: "收銀結帳" },
  { hash: "#/p/returns", label: "訂單與退貨" },
  { hash: "#/p/summary", label: "當日結帳總結" },
];

function today(): string {
  const date = new Date();
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

export function Shell({ route, config, user, onLogout, onNavigate, onEditConfig, children }: {
  route: string;
  config: TerminalConfig;
  user?: AuthenticatedUser;
  onLogout?: () => void;
  onNavigate: (hash: string) => void;
  onEditConfig: () => void;
  children: ReactNode;
}) {
  const [netIncome, setNetIncome] = useState<string | null>(null);
  const [badgeError, setBadgeError] = useState<Error | null>(null);
  const loadBadge = useCallback(async () => {
    if (!config.storeId) return;
    try {
      const summary = await posApi.dayClose(localDayUtcRange(today()), config.storeId);
      setNetIncome(summary.net_income);
      setBadgeError(null);
    } catch (cause) {
      setBadgeError(cause instanceof Error ? cause : new Error(String(cause)));
    }
  }, [config.storeId]);

  // 門店／交易日變更與 POS_CHANGED_EVENT 都需同步外部日結徽章。
  // oxlint-disable-next-line react/set-state-in-effect
  useEffect(() => {
    // oxlint-disable-next-line react/set-state-in-effect
    void loadBadge();
    const refresh = () => { void loadBadge(); };
    // oxlint-disable-next-line react/set-state-in-effect
    window.addEventListener(POS_CHANGED_EVENT, refresh);
    return () => window.removeEventListener(POS_CHANGED_EVENT, refresh);
  }, [loadBadge]);

  return <div className="pos-shell-bg min-h-screen p-2 sm:p-4">
    <div className="mx-auto min-h-[calc(100vh-2rem)] max-w-[1220px] overflow-hidden rounded-[var(--radius-lg)] border border-[var(--color-border-default)] bg-[var(--color-bg-canvas)] shadow-[var(--shadow-popover)]">
      <header data-shell-header className="no-print border-b border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-4 py-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <button type="button" onClick={onEditConfig} className="min-h-[44px] rounded-[var(--radius-sm)] px-2 text-left hover:bg-[var(--color-bg-subtle)]">
            <strong className="block">Open LemonTree POS</strong>
            <span className="text-sm text-[var(--color-text-secondary)]">{config.storeName} · {config.warehouseName}（點按綁定）</span>
          </button>
          <div className="flex flex-wrap items-center gap-2">
            {user && <span className="text-sm font-semibold">{user.name} · {user.role}</span>}
            {onLogout && <button type="button" onClick={onLogout} className="min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3 text-sm">登出</button>}
            <a href={config.webAdminUrl} className="inline-flex min-h-[44px] items-center rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3 text-sm font-semibold">Web Admin ↗</a>
            <span className="inline-flex min-h-[44px] items-center rounded-[var(--radius-sm)] bg-[var(--color-brand-soft)] px-3 text-sm font-semibold text-[var(--color-brand-primary)]">POS Terminal</span>
            <FontScaleControl />
          </div>
        </div>
        <nav aria-label="POS 功能切換" className="mt-3 flex flex-wrap gap-2 border-t border-[var(--color-border-default)] pt-3">
          {ROUTES.map((item) => <button key={item.hash} type="button" onClick={() => onNavigate(item.hash)} aria-current={route === item.hash ? "page" : undefined}
            className={`min-h-[44px] rounded-[var(--radius-sm)] px-4 text-sm font-bold transition ${route === item.hash ? "bg-[var(--color-brand-primary)] text-[var(--color-bg-surface)]" : "bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)]"}`}>
            {item.label}
            {item.hash === "#/p/summary" && <span aria-label={`今日淨收入 ${netIncome ?? "載入中"}`} className="ml-2 rounded bg-[var(--color-brand-soft)] px-2 py-1 font-mono text-xs text-[var(--color-brand-primary)]">{netIncome ?? "…"}</span>}
          </button>)}
        </nav>
        {badgeError && <p role="alert" className="mt-2 text-xs text-[var(--color-semantic-danger)]">今日淨收入徽章載入失敗：{badgeError.message}</p>}
      </header>
      <main data-app-main className="p-4 sm:p-5">{children}</main>
    </div>
  </div>;
}
