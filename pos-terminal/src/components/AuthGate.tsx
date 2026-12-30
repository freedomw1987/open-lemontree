import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { AUTH_EXPIRED_EVENT, authApi, clearToken, loadRefreshToken, loadToken, saveSession } from "../api";
import type { AuthenticatedUser } from "../types";
import { ErrorMessage } from "./ErrorMessage";

function LoginPage({ onAuthenticated }: { onAuthenticated: (user: AuthenticatedUser) => void }) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Error | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setPending(true);
    setError(null);
    try {
      const session = await authApi.login(email.trim(), password);
      saveSession(session);
      onAuthenticated(session.user);
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error(String(cause)));
    } finally {
      setPending(false);
    }
  };

  return <main className="mx-auto flex min-h-screen max-w-md flex-col justify-center p-6">
    <form onSubmit={(event) => void submit(event)} className="rounded-[var(--radius-lg)] border border-[var(--color-border-default)] bg-[var(--color-bg-surface)] p-6 shadow-[var(--shadow-card)]">
      <h1 className="text-2xl font-bold">POS 店員登入</h1>
      <p className="mt-1 text-sm text-[var(--color-text-secondary)]">POS 使用自己 origin 的工作階段，不依賴 Web Admin 的 localStorage。</p>
      <label htmlFor="pos-email" className="mt-5 block text-sm font-semibold">電郵</label>
      <input id="pos-email" type="email" autoComplete="username" required value={email} onChange={(event) => setEmail(event.target.value)}
        className="mt-1 min-h-[48px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3" />
      <label htmlFor="pos-password" className="mt-3 block text-sm font-semibold">密碼</label>
      <input id="pos-password" type="password" autoComplete="current-password" required value={password} onChange={(event) => setPassword(event.target.value)}
        className="mt-1 min-h-[48px] w-full rounded-[var(--radius-sm)] border border-[var(--color-border-default)] px-3" />
      {error && <div className="mt-3"><ErrorMessage error={error} /></div>}
      <button type="submit" disabled={pending} className="mt-5 min-h-[48px] w-full rounded-[var(--radius-sm)] bg-[var(--color-brand-primary)] font-bold text-[var(--color-bg-surface)] disabled:opacity-50">
        {pending ? "登入中…" : "登入收銀"}
      </button>
    </form>
  </main>;
}

export function AuthGate({ children }: {
  children: (user: AuthenticatedUser, logout: () => void) => ReactNode;
}) {
  const [hasSession] = useState(() => Boolean(loadToken() || loadRefreshToken()));
  const [user, setUser] = useState<AuthenticatedUser | null>(null);
  const [checking, setChecking] = useState(hasSession);

  useEffect(() => {
    const expired = () => { clearToken(); setUser(null); setChecking(false); };
    window.addEventListener(AUTH_EXPIRED_EVENT, expired);
    return () => window.removeEventListener(AUTH_EXPIRED_EVENT, expired);
  }, []);

  useEffect(() => {
    if (!hasSession) return;
    let active = true;
    void authApi.me().then((authenticated) => {
      if (active) { setUser(authenticated); setChecking(false); }
    }).catch(() => {
      if (active) { clearToken(); setUser(null); setChecking(false); }
    });
    return () => { active = false; };
  }, [hasSession]);

  const logout = () => { clearToken(); setUser(null); setChecking(false); };
  if (checking) return <main className="flex min-h-screen items-center justify-center"><p role="status">驗證店員工作階段…</p></main>;
  if (!user) return <LoginPage onAuthenticated={(authenticated) => { setUser(authenticated); setChecking(false); }} />;
  return children(user, logout);
}
