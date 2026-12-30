import { describe, expect, it, vi } from "vitest";
import { ApiError, posApi } from "./api";
import { fixtureConfig, fixtureDayClose, fixtureOrder, fixtureProduct } from "./test/fixtures";

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

const checkoutPayload = {
  store_id: fixtureConfig.storeId,
  warehouse_id: fixtureConfig.warehouseId,
  currency: "HKD",
  client_id: null,
  lines: [{ product_id: fixtureProduct.id, quantity: "1.0000", unit_price: "0.1000", discount_amount: "0.0000" }],
  discount: null,
  tax_rate: "0.0000",
  shipping_total: "0.0000",
  payment: { method: "cash", account_id: fixtureConfig.cashAccountId, client_id: null },
};

describe("M06 POS API contract and error envelope", () => {
  it("M06-api-checkout-sends-string-money-and-idempotency-header", async () => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(jsonResponse(201, fixtureOrder));
    vi.stubGlobal("fetch", fetchMock);
    await posApi.checkout(checkoutPayload, "same-cart-key");
    const [url, init] = fetchMock.mock.calls[0]!;
    expect(url).toBe("/api/v1/pos/checkout");
    expect(init?.headers).toMatchObject({ "Idempotency-Key": "same-cart-key" });
    expect(JSON.parse(String(init?.body)).lines[0]).toMatchObject({ quantity: "1.0000", unit_price: "0.1000" });
  });

  it("M06-api-product-and-order-pagination-use-real-page-per_page-contract", async () => {
    const empty = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation(() => Promise.resolve(jsonResponse(200, empty)));
    vi.stubGlobal("fetch", fetchMock);
    await posApi.products("ABC", 2, 20);
    await posApi.orders(fixtureConfig.storeId, "completed", 3, 20);
    await posApi.orders(fixtureConfig.storeId, "", 1, 20, { from: "2026-12-28T16:00:00.000Z", to: "2026-12-29T15:59:59.999Z" });
    expect(String(fetchMock.mock.calls[0]?.[0])).toBe("/api/v1/pos/products?q=ABC&page=2&per_page=20");
    expect(String(fetchMock.mock.calls[1]?.[0])).toBe(`/api/v1/pos/orders?store_id=${fixtureConfig.storeId}&status=completed&page=3&per_page=20`);
    expect(String(fetchMock.mock.calls[2]?.[0])).toBe(`/api/v1/pos/orders?store_id=${fixtureConfig.storeId}&page=1&per_page=20&occurred_from=2026-12-28T16%3A00%3A00.000Z&occurred_to=2026-12-29T15%3A59%3A59.999Z`);
  });

  it("M06-api-day-close-entries-use-the-same-utc-window", async () => {
    const empty = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(jsonResponse(200, empty));
    vi.stubGlobal("fetch", fetchMock);
    const range = { from: "2026-12-28T16:00:00.000Z", to: "2026-12-29T15:59:59.999Z" };
    await posApi.dayCloseEntries(range, fixtureConfig.storeId, 1, 20);
    expect(String(fetchMock.mock.calls[0]?.[0])).toBe(`/api/v1/pos/day-close/entries?occurred_from=2026-12-28T16%3A00%3A00.000Z&occurred_to=2026-12-29T15%3A59%3A59.999Z&store_id=${fixtureConfig.storeId}&page=1&per_page=20`);
  });

  it("M06-api-403-is-explicit-permission-denied-with-request-id", async () => {
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockImplementation(() => Promise.resolve(jsonResponse(403, {
      code: "FORBIDDEN", message: "缺 pos:day_close", details: [], request_id: "req-403",
    }))));
    const call = posApi.dayClose("2026-12-28", fixtureConfig.storeId);
    await expect(call).rejects.toMatchObject({ status: 403, code: "FORBIDDEN", requestId: "req-403" });
    await expect(posApi.dayClose("2026-12-28", fixtureConfig.storeId)).rejects.toThrow(/權限不足/);
  });

  it("M06-api-401-asks-for-relogin-and-never-labels-it-system-error", async () => {
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(jsonResponse(401, {
      code: "UNAUTHORIZED", message: "token expired", details: [], request_id: "req-401",
    })));
    await expect(posApi.products("", 1, 20)).rejects.toThrow(/重新登入/);
  });

  it("M06-api-day-close-returns-all-fields-without-local-money-coercion", async () => {
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(jsonResponse(200, fixtureDayClose)));
    const range = { from: "2026-12-28T16:00:00.000Z", to: "2026-12-29T15:59:59.999Z" };
    const result = await posApi.dayClose(range, fixtureDayClose.store_id);
    expect(String(vi.mocked(fetch).mock.calls[0]?.[0])).toBe(`/api/v1/pos/day-close?occurred_from=2026-12-28T16%3A00%3A00.000Z&occurred_to=2026-12-29T15%3A59%3A59.999Z&store_id=${fixtureDayClose.store_id}`);
    expect(result).toEqual(fixtureDayClose);
    expect(result.gross_profit).toBe("630.0000");
  });

  it("M06-api-malformed-success-json-fails-loudly", async () => {
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(new Response("not-json", { status: 200 })));
    await expect(posApi.products("", 1, 20)).rejects.toThrow(/回應格式/);
    expect(ApiError).toBeDefined();
  });
});
