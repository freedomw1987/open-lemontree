import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { BarcodeInput } from "./components/BarcodeInput";
import { MobileCartLauncher, ProductCard } from "./components/ProductFeedback";
import { fixtureProduct } from "./test/fixtures";

describe("M06 touch scanner and cart feedback", () => {
  it("M06-barcode-input-autofocuses-enter-scans-clears-and-refocuses-for-next-scan", async () => {
    const user = userEvent.setup();
    const onScan = vi.fn<(value: string) => Promise<void>>().mockResolvedValue(undefined);
    render(<BarcodeInput onScan={onScan} />);
    const input = screen.getByRole("textbox", { name: "條碼掃描" });
    expect(input).toHaveFocus();
    await user.type(input, "4890000000017{Enter}");
    expect(onScan).toHaveBeenCalledWith("4890000000017");
    expect(input).toHaveValue("");
    expect(input).toHaveFocus();
    await user.type(input, "NEXT-SCAN{Enter}");
    expect(onScan).toHaveBeenNthCalledWith(2, "NEXT-SCAN");
  });

  it("M06-add-feedback-has-float-up-and-cart-bump-animation-classes", () => {
    render(<div>
      <ProductCard product={fixtureProduct} justAdded inCartQuantity="1.0000" onAdd={() => undefined} />
      <MobileCartLauncher itemCount="1.0000" total="12.3456" bumpTick={1} onClick={() => undefined} />
    </div>);
    expect(screen.getByText("+1 加入購物車")).toHaveClass("animate-float-up");
    expect(screen.getByRole("button", { name: /開啟結帳購物車/ })).toHaveClass("animate-cart-bump");
    expect(screen.getByRole("button", { name: /開啟結帳購物車/ })).toHaveClass("min-h-[44px]");
  });
});
