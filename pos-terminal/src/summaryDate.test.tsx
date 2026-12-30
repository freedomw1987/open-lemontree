import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SummaryPage } from "./pages/SummaryPage";
import { fixtureConfig, fixtureDayClose, fixtureOrder } from "./test/fixtures";

function json(body: unknown): Response {
  return new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });
}

afterEach(() => vi.unstubAllEnvs());

describe("M06 POS-D1 server-side day-close order filtering", () => {
  it("M06-summary-hong-kong-local-day-sends-utc-instants-without-client-history-filter", async () => {
    vi.stubEnv("TZ", "Asia/Hong_Kong");
    expect(Intl.DateTimeFormat().resolvedOptions().timeZone).toBe("Asia/Hong_Kong");
    // Given 伺服器回應（故意放一張非當日單，證明 UI 不再自己做日期 filter）。
    const serverEntries = {
      items: [{
        id: fixtureOrder.id, kind: "sale", direction: "income", order_id: fixtureOrder.id,
        order_no: "POS-TEST-0001", return_id: null, return_no: null,
        journal_entry_id: fixtureOrder.journal_entry_id, occurred_at: "1999-01-01T00:00:00Z",
        status: "completed", payment_method: "cash", currency: "HKD",
        gross_sales: "46.6849", discount_total: "0.0000", refund_total: "0.0000", net_income: "46.6849",
        sale_count: 1, return_count: 0,
      }],
      total: 1, page: 1, per_page: 20, next_page: null, total_pages: 1,
    };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input) => {
      const path = String(input);
      return Promise.resolve(path.includes("/pos/day-close?") ? json(fixtureDayClose) : json(serverEntries));
    });
    vi.stubGlobal("fetch", fetchMock);
    render(<SummaryPage config={fixtureConfig} />);
    await waitFor(() => expect(fetchMock.mock.calls.filter(([url]) => String(url).includes("/pos/day-close/entries?"))).toHaveLength(1));
    const initialDate = (screen.getByLabelText("日結日期") as HTMLInputElement).value;
    const firstUrl = String(fetchMock.mock.calls.filter(([url]) => String(url).includes("/pos/day-close/entries?"))[0]?.[0]);
    const firstParams = new URL(firstUrl, "http://pos.test").searchParams;
    const [year, month, day] = initialDate.split("-").map(Number);
    expect(firstParams.get("occurred_from")).toBe(new Date(year, month - 1, day, 0, 0, 0, 0).toISOString());
    expect(firstParams.get("occurred_to")).toBe(new Date(year, month - 1, day, 23, 59, 59, 999).toISOString());
    expect(firstParams.get("occurred_from")).not.toBe(initialDate);
    expect(firstParams.get("occurred_to")).not.toBe(initialDate);
    const firstSummaryUrl = String(fetchMock.mock.calls.filter(([url]) => String(url).includes("/pos/day-close?"))[0]?.[0]);
    const firstSummaryParams = new URL(firstSummaryUrl, "http://pos.test").searchParams;
    expect(firstSummaryParams.get("occurred_from")).toBe(firstParams.get("occurred_from"));
    expect(firstSummaryParams.get("occurred_to")).toBe(firstParams.get("occurred_to"));
    expect(firstSummaryParams.get("date")).toBeNull();
    expect(firstUrl).toContain("page=1");
    expect(screen.getByText(/伺服器端篩選/)).toBeInTheDocument();
    expect(screen.queryByText(/API 暫無日結明細日期參數/)).not.toBeInTheDocument();
    // Then 信任伺服器篩選結果，不再因 occurred_at 而 client-side 剔除。
    expect(await screen.findByText("POS-TEST-0001")).toBeInTheDocument();
    expect(screen.getByText("銷售")).toBeInTheDocument();

    // When 改日期；Then 只按新範圍由 page 1 請求，絕不先擈無日期歷史。
    fireEvent.change(screen.getByLabelText("日結日期"), { target: { value: "2026-12-27" } });
    await waitFor(() => expect(fetchMock.mock.calls.filter(([url]) => String(url).includes("/pos/day-close/entries?"))).toHaveLength(2));
    const entryUrls = fetchMock.mock.calls.map(([url]) => String(url)).filter((url) => url.includes("/pos/day-close/entries?"));
    const changedParams = new URL(entryUrls[1], "http://pos.test").searchParams;
    expect(changedParams.get("occurred_from")).toBe("2026-12-26T16:00:00.000Z");
    expect(changedParams.get("occurred_to")).toBe("2026-12-27T15:59:59.999Z");
    expect(changedParams.get("occurred_from")).not.toBe("2026-12-27");
    expect(changedParams.get("occurred_to")).not.toBe("2026-12-27");
    const summaryUrls = fetchMock.mock.calls.map(([url]) => String(url)).filter((url) => url.includes("/pos/day-close?"));
    const changedSummaryParams = new URL(summaryUrls[1], "http://pos.test").searchParams;
    expect(changedSummaryParams.get("occurred_from")).toBe(changedParams.get("occurred_from"));
    expect(changedSummaryParams.get("occurred_to")).toBe(changedParams.get("occurred_to"));
    expect(changedSummaryParams.get("date")).toBeNull();
    expect(entryUrls.every((url) => url.includes("page=1") && url.includes("occurred_from=") && url.includes("occurred_to="))).toBe(true);
    process.stdout.write(`POS_TZ_FRONTEND timezone=Asia/Hong_Kong date=2026-12-27 from=${changedParams.get("occurred_from")} to=${changedParams.get("occurred_to")} entries_url=${entryUrls[1]} day_close_url=${summaryUrls[1]}\n`);
  });
});
