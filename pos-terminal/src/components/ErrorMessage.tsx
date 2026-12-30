import { ApiError } from "../api";

export function ErrorMessage({ error, onRetry }: { error: Error; onRetry?: () => void }) {
  const apiError = error instanceof ApiError ? error : null;
  return <div role="alert" className="error-surface rounded-[var(--radius-sm)] border border-[var(--color-semantic-danger)] p-3 text-sm text-[var(--color-semantic-danger)]">
    <strong>{apiError?.status === 403 ? "權限不足" : apiError?.status === 401 ? "請重新登入" : apiError?.status === 413 ? "單據內容過大" : "操作未完成"}</strong>
    <p>{error.message}</p>
    {apiError?.details.map((detail) => <p key={`${detail.field}-${detail.message}`}>{detail.field}：{detail.message}</p>)}
    {apiError?.requestId && <p className="font-mono text-xs">Request ID：{apiError.requestId}</p>}
    {onRetry && <button type="button" onClick={onRetry} className="mt-2 min-h-[44px] rounded-[var(--radius-sm)] border border-[var(--color-semantic-danger)] bg-[var(--color-bg-surface)] px-4 font-semibold">重試</button>}
  </div>;
}
