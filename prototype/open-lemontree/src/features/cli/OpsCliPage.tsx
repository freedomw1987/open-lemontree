import { useState } from "react"
import { Cloud, Play, ShieldCheck, Terminal, Trash2 } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { useDemoStore } from "@/mock/store"

export function OpsCliPage({ mode }: { mode: "deploy" | "plugin" }) {
  const cliLogs = useDemoStore((s) => s.cliLogs)
  const runCliCommand = useDemoStore((s) => s.runCliCommand)
  const [confirmDestroy, setConfirmDestroy] = useState(false)

  const logs = cliLogs.filter((l) => l.channel === mode)

  return (
    <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
      <Card className="lg:col-span-4">
        <CardHeader>
          <CardTitle className="text-base flex items-center gap-2">
            {mode === "deploy" ? (
              <>
                <Cloud className="h-4 w-4 text-[var(--color-brand-primary)]" />
                部署與 AWS CDK 指令快捷列
              </>
            ) : (
              <>
                <ShieldCheck className="h-4 w-4 text-[var(--color-semantic-info)]" />
                示範行業插件終端（零改核心）
              </>
            )}
          </CardTitle>
          <CardDescription className="text-xs">
            {mode === "deploy"
              ? "同時支援 5 分鐘 Docker Compose 自託管與 TypeScript AWS CDK v2（ECS Fargate + 私網 RDS + Secrets Manager）生產交付。"
              : "監聽 Open LemonTree 核心派送之 order.completed / product.updated 事件並驗證 HMAC-SHA256 簽名。在 POS 結帳後此終端會即時收到新事件！"}
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-2.5">
          {mode === "deploy" ? (
            <>
              <Button
                variant="outline"
                className="w-full justify-start font-mono-code text-xs gap-2"
                onClick={() => runCliCommand("deploy", "docker-up")}
              >
                <Play className="h-3.5 w-3.5 text-emerald-600" />
                docker compose up -d (M01)
              </Button>
              <Button
                variant="outline"
                className="w-full justify-start font-mono-code text-xs gap-2"
                onClick={() => runCliCommand("deploy", "cdk-synth")}
              >
                <Play className="h-3.5 w-3.5 text-blue-600" />
                cdk synth -c stage=prod (M08)
              </Button>
              <Button
                className="w-full justify-start font-mono-code text-xs gap-2 bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
                onClick={() => runCliCommand("deploy", "cdk-deploy")}
              >
                <Play className="h-3.5 w-3.5" />
                cdk deploy --stage=prod (M08)
              </Button>
              <Button
                variant="outline"
                className="w-full justify-start font-mono-code text-xs gap-2 text-red-600 hover:text-red-700"
                onClick={() => setConfirmDestroy(true)}
              >
                <Trash2 className="h-3.5 w-3.5" />
                cdk destroy --stage=dev
              </Button>
            </>
          ) : (
            <Button
              className="w-full justify-start font-mono-code text-xs gap-2 bg-[var(--color-brand-primary)] text-white"
              onClick={() => runCliCommand("plugin", "verify-hmac")}
            >
              <ShieldCheck className="h-3.5 w-3.5" />
              驗證最新 Webhook HMAC-SHA256 簽名
            </Button>
          )}
        </CardContent>
      </Card>

      <div className="lg:col-span-8 rounded-[var(--radius-lg)] bg-[var(--color-bg-terminal)] text-[var(--color-text-terminal)] border border-slate-700 shadow-lg overflow-hidden flex flex-col min-h-[460px]">
        <div className="px-4 py-2.5 bg-slate-900 border-b border-slate-800 flex items-center justify-between text-xs font-mono-code">
          <span className="flex items-center gap-2 text-slate-300">
            <Terminal className="h-4 w-4 text-emerald-400" />
            {mode === "deploy"
              ? "open-lemontree@infra:~/infra/aws-cdk"
              : "plugin-jewelry-gia@docker:4100 (Node.js External Plugin)"}
          </span>
          <span className="text-emerald-400">● LIVE STREAM</span>
        </div>

        <div className="p-4 font-mono-code text-xs leading-relaxed space-y-2 overflow-y-auto flex-1">
          {logs.map((line) => (
            <div key={line.id} className="flex gap-2.5">
              <span className="text-slate-500 shrink-0">[{line.timestamp}]</span>
              <span
                className={
                  line.level === "success"
                    ? "text-emerald-400"
                    : line.level === "warn"
                      ? "text-amber-400"
                      : line.level === "event"
                        ? "text-sky-300"
                        : "text-slate-200"
                }
              >
                {line.text}
              </span>
            </div>
          ))}
        </div>
      </div>

      <Dialog open={confirmDestroy} onOpenChange={setConfirmDestroy}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認銷毀 AWS Dev 測試環境（cdk destroy）？</DialogTitle>
            <DialogDescription>
              僅銷毀 `stage=dev` 測試 Stack 以釋放雲端資源避免產生費用，不影響 `stage=prod` 生產環境（已啟用 DeletionProtection）。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmDestroy(false)}>
              取消
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                runCliCommand("deploy", "cdk-destroy")
                setConfirmDestroy(false)
              }}
            >
              確認執行 cdk destroy
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
