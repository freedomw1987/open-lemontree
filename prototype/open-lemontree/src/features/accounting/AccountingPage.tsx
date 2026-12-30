import { useState } from "react"
import { BookOpenCheck, Building2, CheckCircle2, Pencil, Plus, Power, RotateCcw, Scale, User } from "lucide-react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import {
  DataTablePagination,
  DataTableToolbar,
  paginate,
} from "@/components/ui/data-table-controls"
import type { Account, JournalLine } from "@/mock/db"
import { computeTrialBalance, useDemoStore } from "@/mock/store"

export function AccountingPage() {
  const accounts = useDemoStore((s) => s.accounts)
  const clients = useDemoStore((s) => s.clients)
  const suppliers = useDemoStore((s) => s.suppliers)
  const journalEntries = useDemoStore((s) => s.journalEntries)
  const postManualJournal = useDemoStore((s) => s.postManualJournal)
  const reverseJournalEntry = useDemoStore((s) => s.reverseJournalEntry)
  const addAccount = useDemoStore((s) => s.addAccount)
  const updateAccount = useDemoStore((s) => s.updateAccount)
  const toggleAccountActive = useDemoStore((s) => s.toggleAccountActive)

  const tb = computeTrialBalance(accounts, journalEntries)

  // Manual journal form (with automatic Party selector when 1101 or 2001 is chosen!)
  const [memo, setMemo] = useState("")
  const [debitAcc, setDebitAcc] = useState("1002")
  const [creditAcc, setCreditAcc] = useState("1101")
  const [debitAmt, setDebitAmt] = useState("1000")
  const [creditAmt, setCreditAmt] = useState("1000")
  const [debitPartyId, setDebitPartyId] = useState("")
  const [creditPartyId, setCreditPartyId] = useState(clients[0]?.id ?? "CLI-001")
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)
  const [confirmReverseId, setConfirmReverseId] = useState<string | null>(null)

  // Journal filter + pagination
  const [jeSearch, setJeSearch] = useState("")
  const [jeSource, setJeSource] = useState("ALL")
  const [jePage, setJePage] = useState(1)
  const [jePageSize, setJePageSize] = useState(5)

  // Trial Balance filter + pagination
  const [tbSearch, setTbSearch] = useState("")
  const [tbType, setTbType] = useState("ALL")
  const [tbSubOnly, setTbSubOnly] = useState(false)
  const [tbPage, setTbPage] = useState(1)
  const [tbPageSize, setTbPageSize] = useState(10)

  // Chart of Accounts CRUD filter + pagination
  const [coaSearch, setCoaSearch] = useState("")
  const [coaType, setCoaType] = useState("ALL")
  const [coaPage, setCoaPage] = useState(1)
  const [coaPageSize, setCoaPageSize] = useState(10)

  const [accModalOpen, setAccModalOpen] = useState(false)
  const [editingAcc, setEditingAcc] = useState<Account | null>(null)
  const [accCode, setAccCode] = useState("")
  const [accName, setAccName] = useState("")
  const [accType, setAccType] = useState<Account["type"]>("expense")

  const debitAccountObj = accounts.find((a) => a.code === debitAcc)
  const creditAccountObj = accounts.find((a) => a.code === creditAcc)

  const resolvePartyForLine = (acc: Account | undefined, selectedId: string): Partial<JournalLine> => {
    if (!acc?.requiresParty || !selectedId) return {}
    if (acc.requiresParty === "client") {
      const c = clients.find((x) => x.id === selectedId)
      if (!c) return {}
      return { partyType: "client", partyId: c.id, partyName: `${c.name} (${c.code})` }
    }
    const sp = suppliers.find((x) => x.id === selectedId)
    if (!sp) return {}
    return { partyType: "supplier", partyId: sp.id, partyName: `${sp.name} (${sp.code})` }
  }

  const filteredJe = journalEntries.filter((je) => {
    const q = jeSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      je.id.toLowerCase().includes(q) ||
      je.memo.toLowerCase().includes(q) ||
      je.sourceId.toLowerCase().includes(q) ||
      je.lines.some((l) => (l.partyName ?? "").toLowerCase().includes(q))
    const matchSource = jeSource === "ALL" || je.sourceType === jeSource
    return matchSearch && matchSource
  })
  const jeRows = paginate(filteredJe, jePage, jePageSize)

  const filteredTb = tb.rows.filter((r) => {
    const q = tbSearch.trim().toLowerCase()
    const matchSearch =
      !q ||
      r.code.includes(q) ||
      r.name.toLowerCase().includes(q) ||
      (r.partyName ?? "").toLowerCase().includes(q)
    const matchType = tbType === "ALL" || r.type === tbType
    const matchSub = !tbSubOnly || Boolean(r.partyType)
    return matchSearch && matchType && matchSub
  })
  const tbRows = paginate(filteredTb, tbPage, tbPageSize)

  const filteredCoa = accounts.filter((a) => {
    const q = coaSearch.trim().toLowerCase()
    const matchSearch = !q || a.code.includes(q) || a.name.toLowerCase().includes(q)
    const matchType = coaType === "ALL" || a.type === coaType
    return matchSearch && matchType
  })
  const coaRows = paginate(filteredCoa, coaPage, coaPageSize)

  const handleManualPost = (e: React.FormEvent) => {
    e.preventDefault()
    const lines: JournalLine[] = [
      {
        accountCode: debitAcc,
        side: "debit",
        amount: Number(debitAmt),
        ...resolvePartyForLine(debitAccountObj, debitPartyId),
      },
      {
        accountCode: creditAcc,
        side: "credit",
        amount: Number(creditAmt),
        ...resolvePartyForLine(creditAccountObj, creditPartyId),
      },
    ]
    const res = postManualJournal({ memo, lines })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setMemo("")
  }

  const openCreateAcc = () => {
    setEditingAcc(null)
    setAccCode("")
    setAccName("")
    setAccType("expense")
    setAccModalOpen(true)
  }

  const openEditAcc = (a: Account) => {
    setEditingAcc(a)
    setAccCode(a.code)
    setAccName(a.name)
    setAccType(a.type)
    setAccModalOpen(true)
  }

  const handleAccSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    const res = editingAcc
      ? updateAccount(editingAcc.code, accName)
      : addAccount({ code: accCode, name: accName, type: accType })
    setMsg({ ok: res.ok, text: res.message })
    if (res.ok) setAccModalOpen(false)
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold">會計複式分錄帳、往來試算表與科目表</h1>
          <p className="text-sm text-[var(--color-text-secondary)]">
            M05-accounting · 強制 Σ Debit == Σ Credit；應收（1101）必標注客戶、應付（2001）必標注供應商並於試算表分開核算
          </p>
        </div>
        <Badge className="bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] border border-[var(--color-brand-primary)]/30 text-sm py-1.5 px-3 font-semibold">
          <Scale className="h-4 w-4 mr-1.5" />
          Trial Balance：{tb.balanced ? "100% 借貸平衡" : "異常不平"}（HK${tb.totalDebit.toFixed(2)}）
        </Badge>
      </div>

      <Card>
        <CardHeader>
          <CardTitle className="text-base flex items-center gap-2">
            <BookOpenCheck className="h-5 w-5 text-[var(--color-brand-primary)]" />
            手工複式分錄過帳（例：收回客戶應收款 / 支付供應商應付款）
          </CardTitle>
          <CardDescription>
            選擇 `1101 應收帳款` 或 `2001 應付帳款` 時會自動要求指定往來客戶或供應商；未標注或借貸不平將回傳 HTTP 422。
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleManualPost} className="space-y-3">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              <div className="space-y-2 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-subtle)]/60 p-3">
                <div className="text-xs font-bold text-[var(--color-semantic-info)]">借方行（Debit）</div>
                <div className="grid grid-cols-1 sm:grid-cols-12 gap-2">
                  <select
                    className="sm:col-span-7 h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2.5 text-sm"
                    value={debitAcc}
                    onChange={(e) => {
                      const code = e.target.value
                      setDebitAcc(code)
                      if (code === "1101") setDebitPartyId(clients[0]?.id ?? "")
                      else if (code === "2001") setDebitPartyId(suppliers[0]?.id ?? "")
                      else setDebitPartyId("")
                    }}
                  >
                    {accounts.filter((a) => a.active).map((a) => (
                      <option key={a.code} value={a.code}>
                        {a.code} {a.name}
                      </option>
                    ))}
                  </select>
                  <Input
                    className="sm:col-span-5 h-10 text-sm font-mono-code bg-white"
                    type="number"
                    step="0.01"
                    value={debitAmt}
                    onChange={(e) => setDebitAmt(e.target.value)}
                    placeholder="借方金額"
                  />
                </div>
                {debitAccountObj?.requiresParty && (
                  <select
                    className="w-full h-10 rounded-[var(--radius-sm)] border border-blue-300 bg-blue-50/40 px-2.5 text-sm font-medium"
                    value={debitPartyId}
                    onChange={(e) => setDebitPartyId(e.target.value)}
                  >
                    <option value="">
                      — 必選往來{debitAccountObj.requiresParty === "client" ? "客戶" : "供應商"} —
                    </option>
                    {debitAccountObj.requiresParty === "client"
                      ? clients.map((c) => (
                          <option key={c.id} value={c.id}>
                            客戶：{c.name} ({c.code})
                          </option>
                        ))
                      : suppliers.map((sp) => (
                          <option key={sp.id} value={sp.id}>
                            供應商：{sp.name} ({sp.code})
                          </option>
                        ))}
                  </select>
                )}
              </div>

              <div className="space-y-2 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-[var(--color-bg-subtle)]/60 p-3">
                <div className="text-xs font-bold text-[var(--color-brand-primary)]">貸方行（Credit）</div>
                <div className="grid grid-cols-1 sm:grid-cols-12 gap-2">
                  <select
                    className="sm:col-span-7 h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2.5 text-sm"
                    value={creditAcc}
                    onChange={(e) => {
                      const code = e.target.value
                      setCreditAcc(code)
                      if (code === "1101") setCreditPartyId(clients[0]?.id ?? "")
                      else if (code === "2001") setCreditPartyId(suppliers[0]?.id ?? "")
                      else setCreditPartyId("")
                    }}
                  >
                    {accounts.filter((a) => a.active).map((a) => (
                      <option key={a.code} value={a.code}>
                        {a.code} {a.name}
                      </option>
                    ))}
                  </select>
                  <Input
                    className="sm:col-span-5 h-10 text-sm font-mono-code bg-white"
                    type="number"
                    step="0.01"
                    value={creditAmt}
                    onChange={(e) => setCreditAmt(e.target.value)}
                    placeholder="貸方金額"
                  />
                </div>
                {creditAccountObj?.requiresParty && (
                  <select
                    className="w-full h-10 rounded-[var(--radius-sm)] border border-emerald-300 bg-emerald-50/40 px-2.5 text-sm font-medium"
                    value={creditPartyId}
                    onChange={(e) => setCreditPartyId(e.target.value)}
                  >
                    <option value="">
                      — 必選往來{creditAccountObj.requiresParty === "client" ? "客戶" : "供應商"} —
                    </option>
                    {creditAccountObj.requiresParty === "client"
                      ? clients.map((c) => (
                          <option key={c.id} value={c.id}>
                            客戶：{c.name} ({c.code})
                          </option>
                        ))
                      : suppliers.map((sp) => (
                          <option key={sp.id} value={sp.id}>
                            供應商：{sp.name} ({sp.code})
                          </option>
                        ))}
                  </select>
                )}
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <Input
                className="flex-1 min-w-[260px] h-10 text-sm"
                placeholder="分錄摘要 Memo *（例：收到陳婉儀小姐應收貨款轉帳）"
                value={memo}
                onChange={(e) => setMemo(e.target.value)}
              />
              <Button
                type="submit"
                className="h-10 px-5 text-sm font-bold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)]"
              >
                過帳不可變分錄
              </Button>
            </div>

            {msg && (
              <div
                className={`rounded-[var(--radius-sm)] border px-3 py-2 text-xs font-semibold ${
                  msg.ok
                    ? "bg-[var(--color-brand-soft)] border-emerald-200 text-[var(--color-brand-primary)]"
                    : "bg-red-50 border-red-200 text-[var(--color-semantic-danger)]"
                }`}
              >
                {msg.text}
              </div>
            )}
          </form>
        </CardContent>
      </Card>

      <Tabs defaultValue="journal">
        <TabsList className="flex-wrap">
          <TabsTrigger value="journal">不可變分錄明細 ({journalEntries.length})</TabsTrigger>
          <TabsTrigger value="tb">試算表 Trial Balance — 含客戶／供應商分拆 ({tb.rows.length})</TabsTrigger>
          <TabsTrigger value="coa">會計科目表 CRUD ({accounts.length})</TabsTrigger>
        </TabsList>

        {/* Tab 1: Double-Entry Journal with Party Tags */}
        <TabsContent value="journal" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={jeSearch}
                onSearchChange={(v) => {
                  setJeSearch(v)
                  setJePage(1)
                }}
                searchPlaceholder="搜尋分錄編號、摘要、往來客戶或供應商..."
                hasActiveFilters={Boolean(jeSearch || jeSource !== "ALL")}
                onResetFilters={() => {
                  setJeSearch("")
                  setJeSource("ALL")
                  setJePage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={jeSource}
                    onChange={(e) => {
                      setJeSource(e.target.value)
                      setJePage(1)
                    }}
                  >
                    <option value="ALL">全部來源類型</option>
                    <option value="purchase_receipt">入貨收貨 (purchase_receipt)</option>
                    <option value="purchase_return">入貨退貨 (purchase_return)</option>
                    <option value="pos_sale">POS 銷售＋COGS (pos_sale)</option>
                    <option value="pos_return">POS 退貨回沖 (pos_return)</option>
                    <option value="manual">手工過帳 (manual)</option>
                    <option value="reversal">紅沖反分錄 (reversal)</option>
                    <option value="opening">開帳期初 (opening)</option>
                  </select>
                }
              />

              <div className="space-y-4">
                {jeRows.map((je) => (
                  <div key={je.id} className="rounded-[var(--radius-md)] border border-[var(--color-border-default)] p-4 bg-white">
                    <div className="flex flex-wrap items-center justify-between gap-2 pb-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-mono-code font-bold text-base">{je.id}</span>
                        <Badge variant="outline" className="font-mono-code text-xs">{je.sourceType}</Badge>
                        {je.reversedById && (
                          <Badge variant="destructive" className="text-xs">已由 {je.reversedById} 紅沖</Badge>
                        )}
                        {je.reversesId && (
                          <Badge className="bg-amber-100 text-amber-800 text-xs">紅沖目標 {je.reversesId}</Badge>
                        )}
                      </div>
                      <div className="flex items-center gap-2">
                        <span className="text-xs text-[var(--color-text-secondary)]">{je.timestamp}</span>
                        {!je.reversedById && !je.reversesId && (
                          <Button
                            variant="outline"
                            size="sm"
                            className="h-8 px-2.5 text-xs font-medium gap-1.5"
                            onClick={() => setConfirmReverseId(je.id)}
                          >
                            <RotateCcw className="h-3.5 w-3.5" />
                            紅沖反分錄
                          </Button>
                        )}
                      </div>
                    </div>
                    <p className="text-sm text-[var(--color-text-secondary)] mb-3">
                      {je.memo} · Idempotency: <span className="font-mono-code text-xs">{je.idempotencyKey}</span>
                    </p>
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <TableHead>會計科目與往來對象（Sub-ledger）</TableHead>
                          <TableHead className="text-right">借方 Debit ({je.baseCurrency})</TableHead>
                          <TableHead className="text-right">貸方 Credit ({je.baseCurrency})</TableHead>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {je.lines.map((line, i) => {
                          const acc = accounts.find((a) => a.code === line.accountCode)
                          return (
                            <TableRow key={`${je.id}-${i}`}>
                              <TableCell>
                                <div className="flex flex-wrap items-center gap-2">
                                  <span className="font-mono-code font-bold">{line.accountCode}</span>
                                  <span className="font-medium">{acc?.name ?? line.accountCode}</span>
                                  {line.partyName && (
                                    <Badge
                                      className={
                                        line.partyType === "client"
                                          ? "bg-blue-50 text-blue-800 border border-blue-200 text-xs font-semibold gap-1"
                                          : "bg-amber-50 text-amber-900 border border-amber-200 text-xs font-semibold gap-1"
                                      }
                                    >
                                      {line.partyType === "client" ? (
                                        <User className="h-3 w-3" aria-hidden="true" />
                                      ) : (
                                        <Building2 className="h-3 w-3" aria-hidden="true" />
                                      )}
                                      {line.partyType === "client" ? "客戶" : "供應商"}：{line.partyName}
                                    </Badge>
                                  )}
                                </div>
                              </TableCell>
                              <TableCell className="text-right tabular-nums font-mono-code text-[var(--color-semantic-info)] font-bold">
                                {line.side === "debit" ? line.amount.toFixed(2) : "—"}
                              </TableCell>
                              <TableCell className="text-right tabular-nums font-mono-code text-[var(--color-brand-primary)] font-bold">
                                {line.side === "credit" ? line.amount.toFixed(2) : "—"}
                              </TableCell>
                            </TableRow>
                          )
                        })}
                      </TableBody>
                    </Table>
                  </div>
                ))}
              </div>

              <DataTablePagination
                page={jePage}
                pageSize={jePageSize}
                totalItems={filteredJe.length}
                onPageChange={setJePage}
                onPageSizeChange={setJePageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        {/* Tab 2: Trial Balance (AR per Client, AP per Supplier!) */}
        <TabsContent value="tb" className="mt-4">
          <Card>
            <CardHeader className="pb-2">
              <CardTitle className="text-base">試算表（Trial Balance · 應收帳款按客戶、應付帳款按供應商獨立核算）</CardTitle>
              <CardDescription>
                可直接在 POS 選擇「應收掛帳」結帳或於採購新增「應付帳款 (2001)」入貨單，試算表會即時拆出對應客戶與供應商明細並保持全帳總借貸 100% 平衡。
              </CardDescription>
            </CardHeader>
            <CardContent className="pt-2">
              <DataTableToolbar
                search={tbSearch}
                onSearchChange={(v) => {
                  setTbSearch(v)
                  setTbPage(1)
                }}
                searchPlaceholder="搜尋科目代碼、名稱、往來客戶或供應商..."
                hasActiveFilters={Boolean(tbSearch || tbType !== "ALL" || tbSubOnly)}
                onResetFilters={() => {
                  setTbSearch("")
                  setTbType("ALL")
                  setTbSubOnly(false)
                  setTbPage(1)
                }}
                filters={
                  <>
                    <select
                      className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                      value={tbType}
                      onChange={(e) => {
                        setTbType(e.target.value)
                        setTbPage(1)
                      }}
                    >
                      <option value="ALL">全部五大類</option>
                      <option value="asset">資產 (asset)</option>
                      <option value="liability">負債 (liability)</option>
                      <option value="equity">權益 (equity)</option>
                      <option value="income">收入 (income)</option>
                      <option value="expense">費用 (expense)</option>
                    </select>
                    <label className="inline-flex items-center gap-2 h-10 px-3 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white text-sm font-medium">
                      <input
                        type="checkbox"
                        checked={tbSubOnly}
                        onChange={(e) => {
                          setTbSubOnly(e.target.checked)
                          setTbPage(1)
                        }}
                      />
                      僅看應收／應付往來戶
                    </label>
                  </>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>科目代碼</TableHead>
                    <TableHead>科目名稱</TableHead>
                    <TableHead>往來客戶／供應商（Sub-ledger）</TableHead>
                    <TableHead>五大類</TableHead>
                    <TableHead className="text-right">借方累計 (HKD)</TableHead>
                    <TableHead className="text-right">貸方累計 (HKD)</TableHead>
                    <TableHead className="text-right">借貸淨額</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {tbRows.map((r) => (
                    <TableRow key={r.rowKey} className={r.active ? "" : "opacity-60"}>
                      <TableCell className="font-mono-code font-bold">{r.code}</TableCell>
                      <TableCell className="font-semibold">{r.name}</TableCell>
                      <TableCell>
                        {r.partyType ? (
                          <Badge
                            className={
                              r.partyType === "client"
                                ? "bg-blue-50 text-blue-800 border border-blue-200 text-xs font-semibold gap-1"
                                : "bg-amber-50 text-amber-900 border border-amber-200 text-xs font-semibold gap-1"
                            }
                          >
                            {r.partyType === "client" ? (
                              <User className="h-3 w-3" aria-hidden="true" />
                            ) : (
                              <Building2 className="h-3 w-3" aria-hidden="true" />
                            )}
                            {r.partyType === "client" ? "客戶" : "供應商"}：{r.partyName}
                          </Badge>
                        ) : (
                          <span className="text-xs text-[var(--color-text-muted)]">—</span>
                        )}
                      </TableCell>
                      <TableCell><Badge variant="outline" className="text-xs">{r.type}</Badge></TableCell>
                      <TableCell className="text-right tabular-nums font-mono-code">{r.debit.toFixed(2)}</TableCell>
                      <TableCell className="text-right tabular-nums font-mono-code">{r.credit.toFixed(2)}</TableCell>
                      <TableCell className="text-right tabular-nums font-mono-code font-bold">{r.net.toFixed(2)}</TableCell>
                    </TableRow>
                  ))}
                  <TableRow className="bg-[var(--color-brand-soft)] font-bold">
                    <TableCell colSpan={4} className="text-[var(--color-brand-primary)]">
                      <span className="inline-flex items-center gap-1.5">
                        <CheckCircle2 className="h-4 w-4" />
                        全帳試算表總計（Σ Debit == Σ Credit，AR／AP 已分拆且零重複計算）
                      </span>
                    </TableCell>
                    <TableCell className="text-right tabular-nums font-mono-code">{tb.totalDebit.toFixed(2)}</TableCell>
                    <TableCell className="text-right tabular-nums font-mono-code">{tb.totalCredit.toFixed(2)}</TableCell>
                    <TableCell className="text-right tabular-nums font-mono-code text-[var(--color-semantic-success)]">0.00</TableCell>
                  </TableRow>
                </TableBody>
              </Table>

              <DataTablePagination
                page={tbPage}
                pageSize={tbPageSize}
                totalItems={filteredTb.length}
                onPageChange={setTbPage}
                onPageSizeChange={setTbPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>

        {/* Tab 3: Chart of Accounts CRUD */}
        <TabsContent value="coa" className="mt-4">
          <Card>
            <CardContent className="pt-4">
              <DataTableToolbar
                search={coaSearch}
                onSearchChange={(v) => {
                  setCoaSearch(v)
                  setCoaPage(1)
                }}
                searchPlaceholder="搜尋科目代碼或名稱..."
                hasActiveFilters={Boolean(coaSearch || coaType !== "ALL")}
                onResetFilters={() => {
                  setCoaSearch("")
                  setCoaType("ALL")
                  setCoaPage(1)
                }}
                filters={
                  <select
                    className="h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-3 text-sm font-medium"
                    value={coaType}
                    onChange={(e) => {
                      setCoaType(e.target.value)
                      setCoaPage(1)
                    }}
                  >
                    <option value="ALL">全部五大類</option>
                    <option value="asset">資產 (asset)</option>
                    <option value="liability">負債 (liability)</option>
                    <option value="equity">權益 (equity)</option>
                    <option value="income">收入 (income)</option>
                    <option value="expense">費用 (expense)</option>
                  </select>
                }
                rightAction={
                  <Button
                    size="sm"
                    className="h-10 px-4 gap-1.5 text-sm font-semibold bg-[var(--color-brand-primary)] text-white hover:bg-[var(--color-brand-primary-hover)] shadow-xs"
                    onClick={openCreateAcc}
                  >
                    <Plus className="h-4 w-4" />
                    新增會計科目
                  </Button>
                }
              />

              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>科目代碼</TableHead>
                    <TableHead>科目名稱</TableHead>
                    <TableHead>五大類</TableHead>
                    <TableHead>往來輔助核算（Sub-ledger）</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead className="text-right">CRUD 操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {coaRows.map((a) => (
                    <TableRow key={a.code} className={a.active ? "" : "opacity-60"}>
                      <TableCell className="font-mono-code font-bold">{a.code}</TableCell>
                      <TableCell className="font-semibold">{a.name}</TableCell>
                      <TableCell><Badge variant="outline" className="text-xs">{a.type}</Badge></TableCell>
                      <TableCell>
                        {a.requiresParty ? (
                          <Badge className="bg-[var(--color-brand-soft)] text-[var(--color-brand-primary)] text-xs">
                            強制標注{a.requiresParty === "client" ? "客戶 (Client)" : "供應商 (Supplier)"}
                          </Badge>
                        ) : (
                          <span className="text-xs text-[var(--color-text-muted)]">一般總帳科目</span>
                        )}
                      </TableCell>
                      <TableCell>
                        <Badge variant={a.active ? "outline" : "destructive"} className="text-xs">
                          {a.active ? "啟用" : "停用"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="outline" size="sm" className="h-8 px-2.5 text-xs font-medium gap-1.5" onClick={() => openEditAcc(a)}>
                            <Pencil className="h-3.5 w-3.5" />
                            編輯
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            className={`h-8 px-2.5 text-xs font-medium gap-1.5 ${a.active ? "text-red-600" : "text-emerald-700"}`}
                            onClick={() => setMsg({ ok: true, text: toggleAccountActive(a.code).message })}
                          >
                            <Power className="h-3.5 w-3.5" />
                            {a.active ? "停用" : "啟用"}
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <DataTablePagination
                page={coaPage}
                pageSize={coaPageSize}
                totalItems={filteredCoa.length}
                onPageChange={setCoaPage}
                onPageSizeChange={setCoaPageSize}
              />
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>

      {/* Account Create/Edit Dialog */}
      <Dialog open={accModalOpen} onOpenChange={setAccModalOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{editingAcc ? `編輯科目 — ${editingAcc.code}` : "新增會計科目"}</DialogTitle>
            <DialogDescription>已過帳科目受不可變保護，僅允許改名或停用、不可物理刪除。</DialogDescription>
          </DialogHeader>
          <form onSubmit={handleAccSubmit} className="space-y-3">
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="text-sm font-medium">科目代碼 *</label>
                <Input className="h-10" disabled={Boolean(editingAcc)} value={accCode} onChange={(e) => setAccCode(e.target.value)} placeholder="5002" />
              </div>
              <div className="space-y-1">
                <label className="text-sm font-medium">五大類</label>
                <select
                  disabled={Boolean(editingAcc)}
                  className="w-full h-10 rounded-[var(--radius-sm)] border border-[var(--color-border-default)] bg-white px-2.5 text-sm"
                  value={accType}
                  onChange={(e) => setAccType(e.target.value as Account["type"])}
                >
                  <option value="asset">資產 (asset)</option>
                  <option value="liability">負債 (liability)</option>
                  <option value="equity">權益 (equity)</option>
                  <option value="income">收入 (income)</option>
                  <option value="expense">費用 (expense)</option>
                </select>
              </div>
            </div>
            <div className="space-y-1">
              <label className="text-sm font-medium">科目名稱 *</label>
              <Input className="h-10" value={accName} onChange={(e) => setAccName(e.target.value)} placeholder="例：門店租金費用" />
            </div>
            <DialogFooter className="gap-2">
              <Button type="button" variant="outline" onClick={() => setAccModalOpen(false)}>取消</Button>
              <Button type="submit" className="bg-[var(--color-brand-primary)] text-white">
                {editingAcc ? "儲存變更" : "建立科目"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Reversing Entry Confirm */}
      <Dialog open={Boolean(confirmReverseId)} onOpenChange={() => setConfirmReverseId(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>確認發起紅沖／反分錄（Reversing Entry）？</DialogTitle>
            <DialogDescription>
              已過帳分錄 {confirmReverseId} 不可修改或刪除；確認後系統將自動建立一筆借貸方向互換且保留原往來客戶／供應商標注的新分錄沖銷原帳。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => setConfirmReverseId(null)}>取消</Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (confirmReverseId) {
                  const res = reverseJournalEntry(confirmReverseId)
                  setMsg({ ok: res.ok, text: res.message })
                }
                setConfirmReverseId(null)
              }}
            >
              確認產生紅沖分錄
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
