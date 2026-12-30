import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { BarcodeInput } from "./components/BarcodeInput";
import { ProductCard } from "./components/ProductFeedback";
import { ReturnsPage } from "./pages/ReturnsPage";
import { RegisterPage } from "./pages/RegisterPage";
import { fixtureConfig, fixtureOrder, fixtureProduct } from "./test/fixtures";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

describe("M06 F-3 scanner focus recovery", () => {
  it("M06-barcode-product-click-preserves-scanner-focus-for-next-scan", async () => {
    const user = userEvent.setup();
    const onScan = vi.fn<(value: string) => Promise<void>>().mockResolvedValue(undefined);
    const onAdd = vi.fn();
    render(<div><BarcodeInput onScan={onScan} /><ProductCard product={fixtureProduct} justAdded={false} inCartQuantity="0.0000" onAdd={onAdd} /></div>);
    const input = screen.getByRole("textbox", { name: "條碼掃描" });
    await user.click(screen.getByRole("button", { name: `加入 ${fixtureProduct.name}` }));
    await waitFor(() => expect(input).toHaveFocus());
    expect(onAdd).toHaveBeenCalledTimes(1);
    await user.type(input, "NEXT-AFTER-CLICK{Enter}");
    expect(onScan).toHaveBeenCalledWith("NEXT-AFTER-CLICK");
  });
});

describe("M06 F-3 payment-button focus recovery", () => {
  it("M06-barcode-payment-method-click-preserves-scanner-focus-and-next-scan-adds-product", async () => {
    const user = userEvent.setup();
    const emptyCatalog = { items: [], total: 0, page: 1, page_size: 100, total_pages: 0 };
    const products = { items: [fixtureProduct], total: 1, page: 1, per_page: 20, next_page: null, total_pages: 1 };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input) => {
      const path = String(input);
      return Promise.resolve(json(200, path.includes("/catalog/") ? emptyCatalog : products));
    });
    vi.stubGlobal("fetch", fetchMock);
    render(<RegisterPage config={fixtureConfig} />);
    const input = screen.getByRole("textbox", { name: "條碼掃描" });
    await user.click(screen.getByRole("button", { name: /銀行／刷卡/ }));
    await waitFor(() => expect(input).toHaveFocus());
    await user.type(input, `${fixtureProduct.barcode}{Enter}`);
    expect(await screen.findByText("已選 1.0000")).toBeInTheDocument();
    expect(input).toHaveFocus();
    expect(fetchMock.mock.calls.some(([url]) => String(url).includes(`q=${fixtureProduct.barcode}`))).toBe(true);
  });
});

describe("M06 F-4 refund confirmation", () => {
  it("M06-refund-confirmation-dialog-sends-zero-post-before-confirm", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn<typeof fetch>().mockImplementation(() => Promise.resolve(json(200, {
      items: [fixtureOrder], total: 1, page: 1, per_page: 20, next_page: null, total_pages: 1,
    })));
    vi.stubGlobal("fetch", fetchMock);
    render(<ReturnsPage config={fixtureConfig} />);
    await user.click(await screen.findByRole("button", { name: "全額／部分退貨" }));
    await user.click(screen.getByRole("button", { name: "填入全部可退數量" }));
    await user.click(screen.getByRole("button", { name: "發起退貨確認" }));
    expect(screen.getByRole("dialog", { name: "確認退貨" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^確認退貨$/ })).toHaveClass("bg-[var(--color-semantic-danger)]");
    expect(fetchMock.mock.calls.filter(([url]) => String(url).includes("/returns"))).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "取消退貨" }));
    expect(screen.queryByRole("dialog", { name: "確認退貨" })).not.toBeInTheDocument();
    expect(fetchMock.mock.calls.filter(([url]) => String(url).includes("/returns"))).toHaveLength(0);
  });
});

describe("M06 F-14 independent scan and checkout errors", () => {
  it("M06-scan-error-does-not-turn-checkout-into-retry", async () => {
    const user = userEvent.setup();
    const emptyCatalog = { items: [], total: 0, page: 1, page_size: 100, total_pages: 0 };
    const emptyProducts = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((input) => {
      const path = String(input);
      if (path.includes("/catalog/")) return Promise.resolve(json(200, emptyCatalog));
      if (path.includes("q=FAIL")) return Promise.resolve(json(500, { code: "INTERNAL", message: "scan failed", details: [], request_id: "scan-500" }));
      return Promise.resolve(json(200, emptyProducts));
    });
    vi.stubGlobal("fetch", fetchMock);
    render(<RegisterPage config={fixtureConfig} />);
    await user.type(screen.getByRole("textbox", { name: "條碼掃描" }), "FAIL{Enter}");
    expect(await screen.findByText(/scan failed/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "收款結帳" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /重試結帳/ })).not.toBeInTheDocument();
  });
});
