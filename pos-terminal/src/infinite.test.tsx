import { act, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { InfiniteSentinel } from "./components/InfiniteSentinel";
import { useInfinitePage } from "./hooks/useInfinitePage";
import type { Page } from "./types";

let observerCallback: IntersectionObserverCallback = () => undefined;
const observe = vi.fn();
const disconnect = vi.fn();

class FakeIntersectionObserver {
  constructor(callback: IntersectionObserverCallback) { observerCallback = callback; }
  observe = observe;
  disconnect = disconnect;
  unobserve = vi.fn();
  root = null;
  rootMargin = "";
  thresholds = [];
  takeRecords = () => [];
}

function page(items: string[], nextPage: number | null): Page<string> {
  return { items, total: items.length, page: nextPage === 2 ? 1 : 2, per_page: 1, next_page: nextPage, total_pages: nextPage === null ? 2 : 2 };
}

function Probe({ fetchPage }: { fetchPage: (page: number) => Promise<Page<string>> }) {
  const list = useInfinitePage(fetchPage);
  return <div>
    {list.items.map((item) => <p key={item}>{item}</p>)}
    {list.error && <p role="alert">{list.error.message}</p>}
    <InfiniteSentinel loaded={list.loaded} itemCount={list.items.length} hasNext={list.nextPage !== null}
      loading={list.loading} onLoadMore={list.loadMore} emptyText="暫無資料" />
  </div>;
}

describe("M06 real next_page infinite scrolling", () => {
  it("M06-infinite-loads-next-page-once-and-stops-at-next_page-null", async () => {
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    const fetchPage = vi.fn<(page: number) => Promise<Page<string>>>()
      .mockResolvedValueOnce(page(["第一批"], 2))
      .mockResolvedValueOnce(page(["第二批"], null));
    render(<Probe fetchPage={fetchPage} />);
    expect(await screen.findByText("第一批")).toBeInTheDocument();
    await waitFor(() => expect(observe).toHaveBeenCalled());

    act(() => { observerCallback([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver); });
    expect(await screen.findByText("第二批")).toBeInTheDocument();
    expect(screen.getByText("冇更多")).toBeInTheDocument();
    act(() => { observerCallback([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver); });
    expect(fetchPage).toHaveBeenCalledTimes(2);
    expect(fetchPage.mock.calls.map(([value]) => value)).toEqual([1, 2]);
  });

  it("M06-infinite-error-stops-automatic-retry-loop", async () => {
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    const fetchPage = vi.fn<(page: number) => Promise<Page<string>>>().mockRejectedValue(new Error("API 500"));
    render(<Probe fetchPage={fetchPage} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("API 500");
    act(() => { observerCallback([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver); });
    act(() => { observerCallback([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver); });
    expect(fetchPage).toHaveBeenCalledTimes(1);
  });

  it("M06-infinite-empty-response-has-empty-state-and-zero-extra-request", async () => {
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    const empty: Page<string> = { items: [], total: 0, page: 1, per_page: 20, next_page: null, total_pages: 0 };
    const fetchPage = vi.fn<(page: number) => Promise<Page<string>>>().mockResolvedValue(empty);
    render(<Probe fetchPage={fetchPage} />);
    expect(await screen.findByText("暫無資料")).toBeInTheDocument();
    act(() => { observerCallback([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver); });
    expect(fetchPage).toHaveBeenCalledTimes(1);
    expect(screen.getByText("冇更多")).toBeInTheDocument();
  });
});
