import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ReceiptDialog } from "./components/ReceiptDialog";
import { fixtureOrder, fixtureProduct } from "./test/fixtures";

describe("M06 printable receipt reconciliation", () => {
  it("M06-receipt-displays-api-totals-lines-journal-and-fifo-without-recalculation", () => {
    render(<ReceiptDialog order={fixtureOrder} productNames={{ [fixtureProduct.id]: fixtureProduct.name }} onClose={() => undefined} />);
    expect(screen.getByText("POS-TEST-0001")).toBeInTheDocument();
    expect(screen.getByText(/測試商品/)).toBeInTheDocument();
    expect(screen.getByText("37.0368")).toBeInTheDocument();
    expect(screen.getByText("1.6666")).toBeInTheDocument();
    expect(screen.getAllByText("46.6849").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("30.0000")).toBeInTheDocument();
    expect(screen.getByText(/50000000-0000-4000-8000-000000000001/)).toBeInTheDocument();
    expect(screen.getByText(/30000000-0000-4000-8000-000000000004/)).toBeInTheDocument();
  });

  it("M06-receipt-print-button-invokes-native-print", async () => {
    const user = userEvent.setup();
    const print = vi.fn();
    vi.stubGlobal("print", print);
    render(<ReceiptDialog order={fixtureOrder} productNames={{}} onClose={() => undefined} />);
    await user.click(screen.getByRole("button", { name: "列印收據" }));
    expect(print).toHaveBeenCalledTimes(1);
  });
});
