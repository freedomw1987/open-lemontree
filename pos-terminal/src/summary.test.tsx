import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { SummaryReport } from "./components/SummaryReport";
import { fixtureDayClose } from "./test/fixtures";

describe("M06 AC-5 day-close presentation", () => {
  it("M06-summary-renders-every-required-total-count-and-1001-1002-1101-split", () => {
    render(<SummaryReport summary={fixtureDayClose} />);
    for (const value of ["800.0000", "12.3456", "100.0000", "700.0000", "70.0000", "630.0000"]) {
      expect(screen.getAllByText(value).length).toBeGreaterThan(0);
    }
    expect(screen.getByText("4")).toBeInTheDocument();
    expect(screen.getByText("1")).toBeInTheDocument();
    for (const code of ["1001", "1002", "1101"]) expect(screen.getByText(code)).toBeInTheDocument();
    expect(screen.getByText("300.0000")).toBeInTheDocument();
    expect(screen.getAllByText("200.0000")).toHaveLength(4);
  });

  it("M06-summary-print-button-invokes-native-print", async () => {
    const user = userEvent.setup();
    const print = vi.fn();
    vi.stubGlobal("print", print);
    render(<SummaryReport summary={fixtureDayClose} onPrint={() => window.print()} />);
    await user.click(screen.getByRole("button", { name: "列印日結單" }));
    expect(print).toHaveBeenCalledTimes(1);
  });
});
