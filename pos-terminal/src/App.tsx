import { useEffect, useState } from "react";
import { AuthGate } from "./components/AuthGate";
import { Shell } from "./components/Shell";
import { TerminalBindingDialog } from "./components/TerminalBindingDialog";
import { RegisterPage } from "./pages/RegisterPage";
import { ReturnsPage } from "./pages/ReturnsPage";
import { SummaryPage } from "./pages/SummaryPage";
import { loadTerminalConfig, paperPageRule } from "./terminalConfig";
import type { TerminalConfig } from "./types";

const ROUTES = new Set(["#/p/register", "#/p/returns", "#/p/summary"]);

export function App() {
  const [route, setRoute] = useState(() => ROUTES.has(window.location.hash) ? window.location.hash : "#/p/register");
  const [config, setConfig] = useState<TerminalConfig>(loadTerminalConfig);
  const [editing, setEditing] = useState(false);

  useEffect(() => {
    document.documentElement.dataset.paperSize = config.paperSize;
    return () => { delete document.documentElement.dataset.paperSize; };
  }, [config.paperSize]);

  useEffect(() => {
    if (!ROUTES.has(window.location.hash)) window.location.hash = "#/p/register";
    const change = () => setRoute(ROUTES.has(window.location.hash) ? window.location.hash : "#/p/register");
    window.addEventListener("hashchange", change);
    return () => window.removeEventListener("hashchange", change);
  }, []);

  const navigate = (hash: string) => { window.location.hash = hash; };
  return <AuthGate>{(user, logout) => <>
    <style>{paperPageRule(config.paperSize)}</style>
    <Shell route={route} config={config} user={user} onLogout={logout} onNavigate={navigate} onEditConfig={() => setEditing(true)}>
      {route === "#/p/returns" ? <ReturnsPage config={config} /> : route === "#/p/summary" ? <SummaryPage config={config} /> : <RegisterPage config={config} />}
    </Shell>
    {editing && <TerminalBindingDialog initial={config} onClose={() => setEditing(false)} onSave={(next) => { setConfig(next); setEditing(false); }} />}
  </>}</AuthGate>;
}
