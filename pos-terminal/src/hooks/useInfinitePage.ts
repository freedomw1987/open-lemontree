import { useCallback, useEffect, useRef, useState } from "react";
import type { Page } from "../types";

export function useInfinitePage<T>(fetchPage: (page: number) => Promise<Page<T>>) {
  const [items, setItems] = useState<T[]>([]);
  const [nextPage, setNextPage] = useState<number | null>(1);
  const [loading, setLoading] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<Error | null>(null);
  const loadingRef = useRef(false);
  const nextRef = useRef<number | null>(1);
  const generationRef = useRef(0);

  const loadMore = useCallback(async () => {
    const target = nextRef.current;
    if (target === null || loadingRef.current) return;
    const generation = generationRef.current;
    loadingRef.current = true;
    setLoading(true);
    setError(null);
    try {
      const result = await fetchPage(target);
      if (generation !== generationRef.current) return;
      setItems((current) => target === 1 ? result.items : [...current, ...result.items]);
      nextRef.current = result.next_page;
      setNextPage(result.next_page);
      setLoaded(true);
    } catch (cause) {
      if (generation === generationRef.current) {
        // 失敗時切斷 observer；只可由 ErrorMessage 的 reload 人手重試，避免持續 5xx 請求迴圈。
        nextRef.current = null;
        setNextPage(null);
        setError(cause instanceof Error ? cause : new Error(String(cause)));
        setLoaded(true);
      }
    } finally {
      if (generation === generationRef.current) {
        loadingRef.current = false;
        setLoading(false);
      }
    }
  }, [fetchPage]);

  useEffect(() => {
    generationRef.current += 1;
    loadingRef.current = false;
    nextRef.current = 1;
    // 重設真 API 查詢嘅分頁狀態，屬外部系統同步，唔係 render 衍生值。
    // oxlint-disable-next-line react/set-state-in-effect
    setItems([]);
    setNextPage(1);
    setLoaded(false);
    setError(null);
    void loadMore();
    return () => { generationRef.current += 1; };
  }, [loadMore]);

  const reload = useCallback(() => {
    generationRef.current += 1;
    loadingRef.current = false;
    nextRef.current = 1;
    setItems([]);
    setNextPage(1);
    setLoaded(false);
    setError(null);
    void loadMore();
  }, [loadMore]);

  return { items, nextPage, loading, loaded, error, loadMore, reload };
}
