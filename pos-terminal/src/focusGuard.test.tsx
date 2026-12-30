import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { BarcodeInput } from "./components/BarcodeInput";

function Harness({ initialDialog = true }: { initialDialog?: boolean }) {
  const [dialogOpen, setDialogOpen] = useState(initialDialog);
  return <div>
    <BarcodeInput onScan={vi.fn().mockResolvedValue(undefined)} />
    <button type="button">外部按鈕</button>
    <input aria-label="外部文字欄位" />
    {dialogOpen && <div role="dialog" aria-modal="true" aria-label="測試 Dialog">
      <label>Dialog 文字欄位<input /></label>
      <button type="button">Dialog 其他動作</button>
      <button type="button" onClick={() => setDialogOpen(false)}>關閉 Dialog</button>
    </div>}
  </div>;
}

describe("M06 N-7 unified barcode focus guard", () => {
  it("M06-focus-pointer-outside-button-restores-barcode-focus", async () => {
    const user = userEvent.setup();
    render(<Harness initialDialog={false} />);
    await user.click(screen.getByRole("button", { name: "外部按鈕" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "條碼掃描" })).toHaveFocus());
  });

  it("M06-focus-dialog-close-restores-barcode-after-focused-element-unmounts", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole("button", { name: "關閉 Dialog" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "條碼掃描" })).toHaveFocus());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("M06-focus-slow-200ms-dialog-close-does-not-depend-on-frame-window", async () => {
    render(<Harness />);
    const close = screen.getByRole("button", { name: "關閉 Dialog" });
    close.focus();
    fireEvent.pointerDown(close);
    await new Promise((resolve) => setTimeout(resolve, 200));
    fireEvent.pointerUp(close);
    fireEvent.click(close);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "條碼掃描" })).toHaveFocus());
  });

  it("M06-focus-keyboard-enter-close-restores-barcode", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const close = screen.getByRole("button", { name: "關閉 Dialog" });
    close.focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "條碼掃描" })).toHaveFocus());
  });

  it("M06-focus-keyboard-tab-is-not-recaptured", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.tab();
    expect(screen.getByRole("button", { name: "外部按鈕" })).toHaveFocus();
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(screen.getByRole("button", { name: "外部按鈕" })).toHaveFocus();
  });

  it("M06-focus-dialog-text-input-and-controls-are-not-recaptured", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "Dialog 文字欄位" });
    await user.click(input);
    expect(input).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Dialog 其他動作" }));
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(screen.getByRole("button", { name: "Dialog 其他動作" })).toHaveFocus();
  });
});
