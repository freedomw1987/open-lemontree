import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { FontScaleControl } from "./components/FontScaleControl";

describe("M06 senior-friendly persistent font scaling", () => {
  it("M06-font-large-updates-root-scale-actual-font-size-and-localStorage", async () => {
    const user = userEvent.setup();
    render(<FontScaleControl />);
    await user.click(screen.getByRole("button", { name: "大字" }));
    expect(document.documentElement).toHaveAttribute("data-font-scale", "large");
    expect(document.documentElement.style.fontSize).toBe("19.5px");
    expect(window.localStorage.getItem("open-lemontree.font-scale")).toBe("large");
    expect(screen.getByRole("button", { name: "大字" })).toHaveAttribute("aria-pressed", "true");
  });

  it("M06-font-xlarge-preference-survives-remount", async () => {
    const user = userEvent.setup();
    const first = render(<FontScaleControl />);
    await user.click(screen.getByRole("button", { name: "特大" }));
    first.unmount();
    render(<FontScaleControl />);
    expect(document.documentElement).toHaveAttribute("data-font-scale", "xlarge");
    expect(document.documentElement.style.fontSize).toBe("21.5px");
    expect(screen.getByRole("button", { name: "特大" })).toHaveAttribute("aria-pressed", "true");
  });
});
