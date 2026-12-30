import { useEffect } from "react"
import { Navigate, Route, Routes } from "react-router-dom"
import { useDemoStore } from "@/mock/store"
import { WebAdminShell } from "@/components/shell/WebAdminShell"
import { PosTerminalShell } from "@/components/shell/PosTerminalShell"
import { OpsCliShell } from "@/components/shell/OpsCliShell"
import { SetupPage } from "@/features/foundation/SetupPage"
import { IdentityPage } from "@/features/identity/IdentityPage"
import { CatalogPage } from "@/features/catalog/CatalogPage"
import { ImportExportPage } from "@/features/catalog/ImportExportPage"
import { InventoryPage } from "@/features/inventory/InventoryPage"
import { PurchasingPage } from "@/features/purchasing/PurchasingPage"
import { AccountingPage } from "@/features/accounting/AccountingPage"
import { PosRegisterPage } from "@/features/pos/PosRegisterPage"
import { PosReturnsPage } from "@/features/pos/PosReturnsPage"
import { PosSummaryPage } from "@/features/pos/PosSummaryPage"
import { PluginsPage } from "@/features/plugins/PluginsPage"
import { EnterprisePage } from "@/features/enterprise/EnterprisePage"
import { OpsCliPage } from "@/features/cli/OpsCliPage"

export default function App() {
  const fontScale = useDemoStore((s) => s.uiPrefs?.fontScale ?? "normal")

  useEffect(() => {
    document.documentElement.dataset.fontScale = fontScale
  }, [fontScale])

  return (
    <Routes>
      {/* Surface 1: web-admin (/w/*) */}
      <Route
        path="/w/setup"
        element={
          <WebAdminShell>
            <SetupPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/identity"
        element={
          <WebAdminShell>
            <IdentityPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/catalog"
        element={
          <WebAdminShell>
            <CatalogPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/import-export"
        element={
          <WebAdminShell>
            <ImportExportPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/inventory"
        element={
          <WebAdminShell>
            <InventoryPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/purchasing"
        element={
          <WebAdminShell>
            <PurchasingPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/accounting"
        element={
          <WebAdminShell>
            <AccountingPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/plugins"
        element={
          <WebAdminShell>
            <PluginsPage />
          </WebAdminShell>
        }
      />
      <Route
        path="/w/enterprise"
        element={
          <WebAdminShell>
            <EnterprisePage />
          </WebAdminShell>
        }
      />

      {/* Surface 2: pos-terminal (/p/*) */}
      <Route
        path="/p/register"
        element={
          <PosTerminalShell>
            <PosRegisterPage />
          </PosTerminalShell>
        }
      />
      <Route
        path="/p/returns"
        element={
          <PosTerminalShell>
            <PosReturnsPage />
          </PosTerminalShell>
        }
      />
      <Route
        path="/p/summary"
        element={
          <PosTerminalShell>
            <PosSummaryPage />
          </PosTerminalShell>
        }
      />

      {/* Surface 3: ops-cli (/c/*) */}
      <Route
        path="/c/deploy"
        element={
          <OpsCliShell>
            <OpsCliPage mode="deploy" />
          </OpsCliShell>
        }
      />
      <Route
        path="/c/plugin-runner"
        element={
          <OpsCliShell>
            <OpsCliPage mode="plugin" />
          </OpsCliShell>
        }
      />

      <Route path="*" element={<Navigate to="/c/deploy" replace />} />
    </Routes>
  )
}
