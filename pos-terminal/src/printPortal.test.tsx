import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ReceiptDialog } from "./components/ReceiptDialog";
import { fixtureOrder } from "./test/fixtures";

describe("M06 F-1 printable receipt portal", () => {
  it("M06-print-receipt-portal-survives-main-print-hide-rule", () => {
    // Given the receipt is open; When the print selector hides the operation main; Then the receipt is outside that subtree and visible.
    render(<main data-app-main><p>操作頁</p><ReceiptDialog order={fixtureOrder} productNames={{}} onClose={() => undefined} /></main>);
    const main = document.querySelector("main[data-app-main]")!;
    const dialog = screen.getByRole("dialog", { name: "結帳成功收據" });
    const printArea = dialog.querySelector("[data-print-area]");
    expect(main.contains(dialog)).toBe(false);
    expect(document.body.contains(dialog)).toBe(true);
    expect(dialog.parentElement).toBe(document.body);
    expect(document.querySelector('body:has([role="dialog"]) [data-app-main]')).toBe(main);
    expect(printArea).not.toBeNull();
    // jsdom 不套用 @media print；真正的頁數與第一頁文字由 scripts/print-smoke.mjs 驗證。
    expect(printArea).toHaveTextContent("POS-TEST-0001");
    expect(printArea).toHaveTextContent("46.6849");
  });
});
