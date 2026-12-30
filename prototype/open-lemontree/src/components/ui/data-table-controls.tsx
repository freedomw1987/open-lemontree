import { useEffect, useRef, type ReactNode } from "react"
import { ChevronLeft, ChevronRight, Loader2, Search, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"

export function DataTableToolbar({
  search,
  onSearchChange,
  searchPlaceholder = "搜尋關鍵字...",
  filters,
  hasActiveFilters,
  onResetFilters,
  rightAction,
}: {
  search: string
  onSearchChange: (val: string) => void
  searchPlaceholder?: string
  filters?: ReactNode
  hasActiveFilters?: boolean
  onResetFilters?: () => void
  rightAction?: ReactNode
}) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 pb-4">
      <div className="flex flex-wrap items-center gap-2.5 flex-1 min-w-[240px]">
        <div className="relative w-full sm:w-72">
          <Search
            className="h-4 w-4 absolute left-3 top-1/2 -translate-y-1/2 text-[var(--color-text-muted)]"
            aria-hidden="true"
          />
          <Input
            className="h-10 pl-9 text-sm bg-[var(--color-bg-surface)]"
            placeholder={searchPlaceholder}
            value={search}
            onChange={(e) => onSearchChange(e.target.value)}
          />
        </div>
        {filters}
        {hasActiveFilters && onResetFilters && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="h-10 px-3 text-sm text-[var(--color-text-secondary)] gap-1.5"
            onClick={onResetFilters}
          >
            <X className="h-4 w-4" aria-hidden="true" />
            清除篩選
          </Button>
        )}
      </div>
      {rightAction && <div className="flex items-center gap-2">{rightAction}</div>}
    </div>
  )
}

export function DataTablePagination({
  page,
  pageSize,
  totalItems,
  onPageChange,
  onPageSizeChange,
}: {
  page: number
  pageSize: number
  totalItems: number
  onPageChange: (page: number) => void
  onPageSizeChange: (size: number) => void
}) {
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize))
  const safePage = Math.min(page, totalPages)
  const start = totalItems === 0 ? 0 : (safePage - 1) * pageSize + 1
  const end = Math.min(totalItems, safePage * pageSize)

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--color-border-default)] pt-4 mt-4 text-sm text-[var(--color-text-secondary)]">
      <div className="tabular-nums">
        顯示 <strong className="text-[var(--color-text-primary)]">{start}–{end}</strong> / 共{" "}
        <strong className="text-[var(--color-text-primary)]">{totalItems}</strong> 筆
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-2">
          <span>每頁</span>
          <select
            className="h-9 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] px-2.5 text-sm font-medium text-[var(--color-text-primary)]"
            value={pageSize}
            onChange={(e) => {
              onPageSizeChange(Number(e.target.value))
              onPageChange(1)
            }}
          >
            {[5, 10, 20].map((n) => (
              <option key={n} value={n}>
                {n} 筆
              </option>
            ))}
          </select>
        </label>

        <div className="flex items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-9 px-3 text-sm"
            disabled={safePage <= 1}
            onClick={() => onPageChange(safePage - 1)}
          >
            <ChevronLeft className="h-4 w-4 mr-1" aria-hidden="true" />
            上一頁
          </Button>
          <span className="px-2 tabular-nums font-bold text-[var(--color-text-primary)]">
            {safePage} / {totalPages}
          </span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-9 px-3 text-sm"
            disabled={safePage >= totalPages}
            onClick={() => onPageChange(safePage + 1)}
          >
            下一頁
            <ChevronRight className="h-4 w-4 ml-1" aria-hidden="true" />
          </Button>
        </div>
      </div>
    </div>
  )
}

export function paginate<T>(items: T[], page: number, pageSize: number): T[] {
  const totalPages = Math.max(1, Math.ceil(items.length / pageSize))
  const safePage = Math.min(Math.max(1, page), totalPages)
  const start = (safePage - 1) * pageSize
  return items.slice(start, start + pageSize)
}

export function InfiniteScrollSentinel({
  loadedCount,
  totalItems,
  onLoadMore,
}: {
  loadedCount: number
  totalItems: number
  onLoadMore: () => void
}) {
  const ref = useRef<HTMLDivElement | null>(null)
  const hasMore = loadedCount < totalItems

  useEffect(() => {
    if (!hasMore) return
    const node = ref.current
    if (!node) return
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          onLoadMore()
        }
      },
      { rootMargin: "140px" },
    )
    observer.observe(node)
    return () => observer.disconnect()
  }, [hasMore, loadedCount, onLoadMore])

  if (totalItems === 0) return null

  return (
    <div
      ref={ref}
      className="flex items-center justify-center gap-2 py-4 mt-2 border-t border-[var(--color-border-default)] text-sm text-[var(--color-text-secondary)]"
    >
      {hasMore ? (
        <button
          type="button"
          onClick={onLoadMore}
          className="inline-flex items-center gap-2 rounded-full bg-[var(--color-brand-soft)] px-4 py-2 text-[var(--color-brand-primary)] font-semibold hover:bg-emerald-100 transition"
        >
          <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
          捲動自動載入更多（已顯示 {loadedCount} / 共 {totalItems} 筆）
        </button>
      ) : (
        <span className="tabular-nums font-medium text-[var(--color-text-muted)]">
          已顯示全部 {totalItems} 筆商品／紀錄
        </span>
      )}
    </div>
  )
}
