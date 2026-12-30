import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AuthGate } from "./components/AuthGate";
import { requestApi } from "./api";
import type { Page } from "./types";

const loginBody = {
  token: "new-access",
  token_type: "Bearer",
  expires_in: 3600,
  refresh_token: "new-refresh",
  refresh_expires_in: 7200,
  user: { id: "user-1", name: "陳大文", email: "cashier@example.test", role: "POS Cashier", organization_id: "org-1" },
};

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

function gateChildren(user: { name: string; role: string }, logout: () => void) {
  return <div><p>收銀頁：{user.name}／{user.role}</p><button type="button" onClick={logout}>登出</button></div>;
}

describe("M06 POS own-origin authentication", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("M06-auth-unauthenticated-shows-login-without-blind-api-calls", () => {
    const fetchMock = vi.fn<typeof fetch>();
    vi.stubGlobal("fetch", fetchMock);
    render(<AuthGate>{gateChildren}</AuthGate>);
    expect(screen.getByRole("heading", { name: "POS 店員登入" })).toBeInTheDocument();
    expect(screen.queryByText(/收銀頁：/)).not.toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("M06-auth-login-success-stores-own-origin-tokens-and-enters-register", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(json(200, loginBody));
    vi.stubGlobal("fetch", fetchMock);
    render(<AuthGate>{gateChildren}</AuthGate>);
    await user.type(screen.getByLabelText("電郵"), "cashier@example.test");
    await user.type(screen.getByLabelText("密碼"), "secret-password");
    await user.click(screen.getByRole("button", { name: "登入收銀" }));
    expect(await screen.findByText("收銀頁：陳大文／POS Cashier")).toBeInTheDocument();
    expect(window.localStorage.getItem("open-lemontree.token")).toBe("new-access");
    expect(window.localStorage.getItem("open-lemontree.refresh-token")).toBe("new-refresh");
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(String(fetchMock.mock.calls[0]?.[0])).toBe("/api/v1/auth/login");
  });

  it("M06-auth-401-refreshes-once-and-replays-original-request-with-new-token", async () => {
    window.localStorage.setItem("open-lemontree.token", "expired-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "old-refresh");
    const empty: Page<string> = { items: ["replayed"], total: 1, page: 1, per_page: 20, next_page: null, total_pages: 1 };
    const fetchMock = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(json(401, { code: "UNAUTHORIZED", message: "expired", details: [], request_id: "r1" }))
      .mockResolvedValueOnce(json(200, loginBody))
      .mockResolvedValueOnce(json(200, empty));
    vi.stubGlobal("fetch", fetchMock);
    const result = await requestApi<Page<string>>("/pos/products?q=A&page=1&per_page=20");
    expect(result.items).toEqual(["replayed"]);
    expect(fetchMock).toHaveBeenCalledTimes(3);
    expect(String(fetchMock.mock.calls[1]?.[0])).toBe("/api/v1/auth/refresh");
    expect(JSON.parse(String(fetchMock.mock.calls[1]?.[1]?.body))).toEqual({ refresh_token: "old-refresh" });
    expect(fetchMock.mock.calls[2]?.[1]?.headers).toMatchObject({ authorization: "Bearer new-access" });
    expect(window.localStorage.getItem("open-lemontree.refresh-token")).toBe("new-refresh");
  });

  it("M06-auth-refresh-failure-clears-tokens-and-returns-to-login", async () => {
    window.localStorage.setItem("open-lemontree.token", "expired-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "bad-refresh");
    const fetchMock = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(json(401, { code: "UNAUTHORIZED", message: "expired", details: [], request_id: "r1" }))
      .mockResolvedValueOnce(json(401, { code: "UNAUTHORIZED", message: "refresh expired", details: [], request_id: "r2" }));
    vi.stubGlobal("fetch", fetchMock);
    render(<AuthGate>{gateChildren}</AuthGate>);
    expect(await screen.findByRole("heading", { name: "POS 店員登入" })).toBeInTheDocument();
    expect(window.localStorage.getItem("open-lemontree.token")).toBeNull();
    expect(window.localStorage.getItem("open-lemontree.refresh-token")).toBeNull();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("M06-auth-replayed-401-clears-session-without-second-refresh", async () => {
    window.localStorage.setItem("open-lemontree.token", "expired-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "old-refresh");
    const fetchMock = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(json(401, { code: "UNAUTHORIZED", message: "expired", details: [], request_id: "r1" }))
      .mockResolvedValueOnce(json(200, loginBody))
      .mockResolvedValueOnce(json(401, { code: "UNAUTHORIZED", message: "still invalid", details: [], request_id: "r3" }));
    vi.stubGlobal("fetch", fetchMock);
    await expect(requestApi("/pos/products")).rejects.toThrow(/重新登入/);
    expect(fetchMock).toHaveBeenCalledTimes(3);
    expect(fetchMock.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(1);
    expect(window.localStorage.getItem("open-lemontree.token")).toBeNull();
    expect(window.localStorage.getItem("open-lemontree.refresh-token")).toBeNull();
  });

  it("M06-auth-stale-401-after-token-rotation-retries-once-with-new-token", async () => {
    window.localStorage.setItem("open-lemontree.token", "expired-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "old-refresh");
    let finishStale: ((response: Response) => void) | null = null;
    const staleResponse = new Promise<Response>((resolve) => { finishStale = resolve; });
    const empty: Page<string> = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input, init) => {
      const path = String(input);
      if (path.endsWith("/pos/stale")) {
        const headers = init?.headers as Record<string, string> | undefined;
        return headers?.authorization === "Bearer new-access" ? Promise.resolve(json(200, empty)) : staleResponse;
      }
      if (path.endsWith("/auth/refresh")) return Promise.resolve(json(200, loginBody));
      if (path.endsWith("/pos/trigger")) {
        const headers = init?.headers as Record<string, string> | undefined;
        return Promise.resolve(headers?.authorization === "Bearer new-access" ? json(200, empty) : json(401, { code: "UNAUTHORIZED", message: "expired", details: [], request_id: "trigger" }));
      }
      return Promise.resolve(json(200, empty));
    });
    vi.stubGlobal("fetch", fetchMock);
    const stale = requestApi("/pos/stale");
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1));
    await requestApi("/pos/trigger");
    finishStale!(json(401, { code: "UNAUTHORIZED", message: "late old-token response", details: [], request_id: "stale" }));
    await expect(stale).resolves.toEqual(empty);
    expect(fetchMock.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(1);
    expect(fetchMock).toHaveBeenCalledTimes(5);
    const staleRetry = fetchMock.mock.calls[4];
    expect(String(staleRetry?.[0])).toContain("/pos/stale");
    expect(staleRetry?.[1]?.headers).toMatchObject({ authorization: "Bearer new-access" });
    expect(window.localStorage.getItem("open-lemontree.token")).toBe("new-access");
  });

  it("M06-auth-stale-retry-401-stops-after-one-retry-and-clears-session", async () => {
    window.localStorage.setItem("open-lemontree.token", "expired-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "old-refresh");
    let finishStale: ((response: Response) => void) | null = null;
    const staleResponse = new Promise<Response>((resolve) => { finishStale = resolve; });
    const empty: Page<string> = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input, init) => {
      const path = String(input);
      if (path.endsWith("/pos/stale")) {
        const headers = init?.headers as Record<string, string> | undefined;
        return headers?.authorization === "Bearer new-access"
          ? Promise.resolve(json(401, { code: "UNAUTHORIZED", message: "new token rejected", details: [], request_id: "stale-retry" }))
          : staleResponse;
      }
      if (path.endsWith("/auth/refresh")) return Promise.resolve(json(200, loginBody));
      if (path.endsWith("/pos/trigger")) {
        const headers = init?.headers as Record<string, string> | undefined;
        return Promise.resolve(headers?.authorization === "Bearer new-access" ? json(200, empty) : json(401, { code: "UNAUTHORIZED", message: "expired", details: [], request_id: "trigger" }));
      }
      return Promise.resolve(json(200, empty));
    });
    vi.stubGlobal("fetch", fetchMock);
    const stale = requestApi("/pos/stale");
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1));
    await requestApi("/pos/trigger");
    finishStale!(json(401, { code: "UNAUTHORIZED", message: "late old-token response", details: [], request_id: "stale" }));
    await expect(stale).rejects.toThrow(/重新登入/);
    expect(fetchMock.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(1);
    expect(fetchMock).toHaveBeenCalledTimes(5);
    expect(window.localStorage.getItem("open-lemontree.token")).toBeNull();
    expect(window.localStorage.getItem("open-lemontree.refresh-token")).toBeNull();
  });

  it("M06-auth-logout-clears-both-tokens", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem("open-lemontree.token", "valid-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "valid-refresh");
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(json(200, loginBody.user)));
    render(<AuthGate>{gateChildren}</AuthGate>);
    await user.click(await screen.findByRole("button", { name: "登出" }));
    expect(screen.getByRole("heading", { name: "POS 店員登入" })).toBeInTheDocument();
    expect(window.localStorage.getItem("open-lemontree.token")).toBeNull();
    expect(window.localStorage.getItem("open-lemontree.refresh-token")).toBeNull();
  });

  it("M06-auth-concurrent-401s-share-one-refresh-and-never-loop", async () => {
    window.localStorage.setItem("open-lemontree.token", "expired-access");
    window.localStorage.setItem("open-lemontree.refresh-token", "old-refresh");
    const empty: Page<string> = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((_input, init) => {
      const path = String(_input);
      if (path.endsWith("/auth/refresh")) return Promise.resolve(json(200, loginBody));
      const headers = init?.headers as Record<string, string> | undefined;
      return Promise.resolve(headers?.authorization === "Bearer new-access" ? json(200, empty) : json(401, { code: "UNAUTHORIZED", message: "expired", details: [], request_id: "r" }));
    });
    vi.stubGlobal("fetch", fetchMock);
    await Promise.all([requestApi("/pos/products"), requestApi("/pos/orders")]);
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(5));
    expect(fetchMock.mock.calls.filter(([url]) => String(url).endsWith("/auth/refresh"))).toHaveLength(1);
  });
});
