import { useEffect, useRef } from "react";

export function InfiniteSentinel({ loaded, itemCount, hasNext, loading, onLoadMore, emptyText }: {
  loaded: boolean;
  itemCount: number;
  hasNext: boolean;
  loading: boolean;
  onLoadMore: () => void;
  emptyText: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const element = ref.current;
    if (!element || !loaded || !hasNext || loading || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) onLoadMore();
    }, { rootMargin: "160px" });
    observer.observe(element);
    return () => observer.disconnect();
  }, [loaded, hasNext, loading, onLoadMore]);

  return <div ref={ref} className="no-print min-h-[44px] py-3 text-center text-sm text-[var(--color-text-secondary)]" aria-live="polite">
    {loading && <span>載入中…</span>}
    {!loading && loaded && itemCount === 0 && <span>{emptyText}</span>}
    {!loading && loaded && !hasNext && <span>冇更多</span>}
  </div>;
}
