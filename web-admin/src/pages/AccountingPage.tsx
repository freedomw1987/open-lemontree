import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";

import { moneyEqual, parseMoneyInput } from "../accounting";
import {
  accountingApi,
  ApiError,
  type Account,
  type JournalEntry,
  type Page,
  type PostJournalLineInput,
  type TrialBalance,
} from "../api";
import { Badge, Button, Card, Field, inputClass } from "../components";

const emptyPage = <T,>(): Page<T> => ({ items: [], total: 0, page: 1, page_size: 10, total_pages: 0 });
const newKey = (prefix: string) => `${prefix}-${crypto.randomUUID()}`;
const typeNames: Record<string, string> = { asset: "資產", liability: "負債", equity: "權益", income: "收入", expense: "費用" };

function errorMessage(reason: unknown): string {
  if (reason instanceof ApiError) {
    const details = reason.details.map((item) => `${item.field}：${item.message}`).join("；");
    return details ? `${reason.message}（${details}）` : reason.message;
  }
  return reason instanceof Error ? reason.message : String(reason);
}

function Th({ children, numeric = false }: { children: ReactNode; numeric?: boolean }) {
  return <th className={`px-3 py-3 font-semibold text-[var(--color-text-secondary)] ${numeric ? "text-right" : "text-left"}`}>{children}</th>;
}

function Td({ children, numeric = false }: { children: ReactNode; numeric?: boolean }) {
  return <td className={`px-3 py-3 align-top ${numeric ? "tabular-nums text-right" : ""} [&_small]:mt-1 [&_small]:block [&_small]:text-xs [&_small]:text-[var(--color-text-muted)]`}>{children}</td>;
}

function SideBadge({ side }: { side: "debit" | "credit" }) {
  return side === "debit"
    ? <Badge tone="info">＋借 Dr</Badge>
    : <Badge tone="warning">－貸 Cr</Badge>;
}

interface PartyInput {
  party_id: string;
  party_name: string;
}

function partyFor(requirement: "client" | "supplier" | null, input: PartyInput): Pick<PostJournalLineInput, "party_type" | "party_id" | "party_name"> {
  if (requirement) return { party_type: requirement, party_id: input.party_id, party_name: input.party_name };
  return { party_type: null, party_id: null, party_name: null };
}

function partyRequirement(accounts: Account[], code: string): "client" | "supplier" | null {
  return accounts.find((account) => account.code === code)?.requires_party_type ?? null;
}

/** DESIGN.md `/w/accounting`：CoA、不可變 Journal（紅沖）與 AR/AP 分拆試算表。 */
export function AccountingPage({ onUnauthorized }: { onUnauthorized: () => void }) {
  const [tab, setTab] = useState<"accounts" | "journals" | "trial">("accounts");
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [accountType, setAccountType] = useState("");
  const [accountStatus, setAccountStatus] = useState("all");
  const [accountPage, setAccountPage] = useState(1);
  const [accountTotal, setAccountTotal] = useState(0);
  const [accountTotalPages, setAccountTotalPages] = useState(0);
  const [newCode, setNewCode] = useState("");
  const [newName, setNewName] = useState("");
  const [newType, setNewType] = useState("asset");
  const [newPartyRequirement, setNewPartyRequirement] = useState<"client" | "supplier" | null>(null);
  const [parentId, setParentId] = useState("");
  const [journals, setJournals] = useState<Page<JournalEntry>>(emptyPage<JournalEntry>);
  const [journalPage, setJournalPage] = useState(1);
  const [selected, setSelected] = useState<JournalEntry | null>(null);
  const [entryDate, setEntryDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [memo, setMemo] = useState("");
  const [currency, setCurrency] = useState("HKD");
  const [debitCode, setDebitCode] = useState("1001");
  const [creditCode, setCreditCode] = useState("4001");
  const [debitAmount, setDebitAmount] = useState("");
  const [creditAmount, setCreditAmount] = useState("");
  const [debitParty, setDebitParty] = useState<PartyInput>({ party_id: "", party_name: "" });
  const [creditParty, setCreditParty] = useState<PartyInput>({ party_id: "", party_name: "" });
  const [trial, setTrial] = useState<TrialBalance | null>(null);
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [partyType, setPartyType] = useState("");
  const [partyId, setPartyId] = useState("");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);

  const guard = useCallback((reason: unknown) => {
    if (reason instanceof ApiError && reason.status === 401) onUnauthorized();
    else setError(errorMessage(reason));
  }, [onUnauthorized]);

  const loadAccounts = useCallback(async () => {
    try {
      const result = await accountingApi.accounts({ account_type: accountType || undefined, status: accountStatus, page: accountPage, per_page: 20 });
      setAccounts(result.items);
      setAccountTotal(result.total);
      setAccountTotalPages(result.total_pages);
      setError("");
    } catch (reason) { guard(reason); }
  }, [accountType, accountStatus, accountPage, guard]);

  const loadJournals = useCallback(async () => {
    try {
      setJournals(await accountingApi.journals({ page: journalPage, per_page: 10 }));
      setError("");
    } catch (reason) { guard(reason); }
  }, [journalPage, guard]);

  const loadTrial = useCallback(async () => {
    try {
      setTrial(await accountingApi.trialBalance({ start_date: startDate || undefined, end_date: endDate || undefined, party_type: partyType || undefined, party_id: partyId || undefined }));
      setError("");
    } catch (reason) { guard(reason); }
  }, [startDate, endDate, partyType, partyId, guard]);

  useEffect(() => {
    // 向 Rust API 同步外部主檔；setState 只在 await 後發生。
    // oxlint-disable-next-line react/set-state-in-effect
    void loadAccounts();
  }, [loadAccounts]);

  useEffect(() => {
    if (tab === "journals") {
      // oxlint-disable-next-line react/set-state-in-effect
      void loadJournals();
    } else if (tab === "trial") {
      // oxlint-disable-next-line react/set-state-in-effect
      void loadTrial();
    }
  }, [tab, loadJournals, loadTrial]);

  const run = async (action: () => Promise<void>) => {
    setBusy(true); setError(""); setNotice("");
    try { await action(); } catch (reason) { guard(reason); } finally { setBusy(false); }
  };

  const createAccount = (event: FormEvent) => {
    event.preventDefault();
    if (!newCode.trim() || !newName.trim()) { setError("科目代碼與名稱不可留白。"); return; }
    void run(async () => {
      await accountingApi.createAccount({ code: newCode.trim(), name: newName.trim(), account_type: newType, parent_id: parentId || null, requires_party_type: newPartyRequirement });
      setNewCode(""); setNewName(""); setParentId("");
      await loadAccounts(); setNotice("自訂子科目已建立。已過帳科目其後只可停用，不可物理刪除。");
    });
  };

  const postJournal = (event: FormEvent) => {
    event.preventDefault();
    const debit = parseMoneyInput(debitAmount);
    const credit = parseMoneyInput(creditAmount);
    if (!debit || !credit) { setError("借方與貸方金額是兩個獨立必填欄位；請輸入大於零、最多四位小數的金額，留白不會當作 0。"); return; }
    if (!moneyEqual(debitAmount, creditAmount)) { setError("總借方與總貸方必須完全相等；請分別核對兩個金額欄位。"); return; }
    for (const [code, party, label, requirement] of [[debitCode, debitParty, "借方", partyRequirement(accounts, debitCode)], [creditCode, creditParty, "貸方", partyRequirement(accounts, creditCode)]] as const) {
      if (requirement && (!party.party_id.trim() || !party.party_name.trim())) {
        setError(`${label} ${code} 必須填寫${requirement === "client" ? "客戶" : "供應商"} UUID 與名稱。`); return;
      }
    }
    void run(async () => {
      const created = await accountingApi.postJournal({
        entry_date: entryDate, memo, source_type: "manual", source_id: null,
        base_currency: currency, orig_currency: null, exchange_rate: null,
        lines: [
          { account_code: debitCode, side: "debit", amount: debit, ...partyFor(partyRequirement(accounts, debitCode), debitParty) },
          { account_code: creditCode, side: "credit", amount: credit, ...partyFor(partyRequirement(accounts, creditCode), creditParty) },
        ],
      }, newKey("manual-journal"));
      setSelected(created); setDebitAmount(""); setCreditAmount(""); setMemo("");
      await loadJournals(); setNotice(`${created.entry_no} 已過帳：分錄、餘額與 Outbox 事件已在同一交易寫入。`);
    });
  };

  const partyFields = (requirement: "client" | "supplier" | null, value: PartyInput, onChange: (next: PartyInput) => void, label: string) => {
    if (!requirement) return null;
    const partyLabel = requirement === "client" ? "客戶" : "供應商";
    return <div className="grid gap-3 md:grid-cols-2"><Field label={`${label}${partyLabel} UUID`}><input required className={inputClass} value={value.party_id} onChange={(event) => onChange({ ...value, party_id: event.target.value })} placeholder="往來對象 UUID（必填）" /></Field><Field label={`${label}${partyLabel}名稱`}><input required className={inputClass} value={value.party_name} onChange={(event) => onChange({ ...value, party_name: event.target.value })} placeholder={`${partyLabel}名稱（必填）`} /></Field></div>;
  };

  return <div className="space-y-5">
    <div><h1 className="text-2xl font-bold">會計複式帳本與試算表</h1><p className="text-sm text-[var(--color-text-secondary)]">M05-accounting · 精確四位小數 · Σ Debit = Σ Credit · Posted append-only · AR/AP Sub-ledger</p></div>
    <div className="flex flex-wrap gap-2"><Button variant={tab === "accounts" ? "primary" : "secondary"} onClick={() => setTab("accounts")}>會計科目表</Button><Button variant={tab === "journals" ? "primary" : "secondary"} onClick={() => setTab("journals")}>分錄與紅沖</Button><Button variant={tab === "trial" ? "primary" : "secondary"} onClick={() => setTab("trial")}>試算表</Button></div>
    {error && <p className="rounded-[var(--radius-sm)] bg-red-50 p-3 text-sm text-[var(--color-semantic-danger)]">{error}</p>}
    {notice && <p className="rounded-[var(--radius-sm)] bg-emerald-50 p-3 text-sm text-emerald-700">{notice}</p>}

    {tab === "accounts" && <>
      <Card><h2 className="mb-4 text-lg font-bold">新增自訂子科目</h2><form className="grid items-end gap-4 md:grid-cols-6" onSubmit={createAccount}><Field label="科目代碼"><input required className={inputClass} value={newCode} onChange={(event) => setNewCode(event.target.value)} /></Field><Field label="科目名稱"><input required className={inputClass} value={newName} onChange={(event) => setNewName(event.target.value)} /></Field><Field label="五大類"><select className={inputClass} value={newType} onChange={(event) => setNewType(event.target.value)}>{Object.entries(typeNames).map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select></Field><Field label="往來要求"><select className={inputClass} value={newPartyRequirement ?? ""} onChange={(event) => setNewPartyRequirement(event.target.value === "" ? null : event.target.value as "client" | "supplier")}><option value="">不需要</option><option value="client">必標客戶（AR）</option><option value="supplier">必標供應商（AP）</option></select></Field><Field label="上級科目（選填）"><select className={inputClass} value={parentId} onChange={(event) => setParentId(event.target.value)}><option value="">無</option>{accounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></Field><Button type="submit" disabled={busy}>新增科目</Button></form></Card>
      <Card><div className="mb-4 flex flex-wrap items-end justify-between gap-3"><h2 className="text-lg font-bold">Chart of Accounts</h2><div className="flex gap-2"><select aria-label="會計五大類篩選" className={inputClass} value={accountType} onChange={(event) => setAccountType(event.target.value)}><option value="">全部類別</option>{Object.entries(typeNames).map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select><select aria-label="科目狀態篩選" className={inputClass} value={accountStatus} onChange={(event) => setAccountStatus(event.target.value)}><option value="all">全部狀態</option><option value="active">啟用</option><option value="inactive">停用</option></select></div></div><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>代碼</Th><Th>名稱</Th><Th>類別</Th><Th>狀態</Th><Th>操作</Th></tr></thead><tbody>{accounts.map((account) => <tr key={account.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{account.code}</b><small>{account.is_system ? "內建系統科目" : "自訂子科目"}</small></Td><Td>{account.name}</Td><Td>{typeNames[account.account_type]}</Td><Td><Badge tone={account.is_active ? "success" : "warning"}>{account.is_active ? "啟用" : "停用"}</Badge></Td><Td><div className="flex gap-2"><Button variant="secondary" disabled={busy} onClick={() => void run(async () => { await accountingApi.updateAccount(account.id, !account.is_active); await loadAccounts(); })}>{account.is_active ? "停用" : "啟用"}</Button>{!account.is_system && <Button variant="danger" disabled={busy} onClick={() => { if (!window.confirm(`確定物理刪除 ${account.code}？已過帳科目會被系統拒絕。`)) return; void run(async () => { await accountingApi.deleteAccount(account.id); await loadAccounts(); setNotice("未使用自訂科目已刪除。"); }); }}>刪除</Button>}</div></Td></tr>)}</tbody></table></div><div className="mt-4 flex items-center justify-end gap-2 text-sm"><span>共 {accountTotal} 筆 · 第 {accountPage}／{Math.max(accountTotalPages, 1)} 頁</span><Button variant="secondary" disabled={accountPage <= 1} onClick={() => setAccountPage((page) => page - 1)}>上一頁</Button><Button variant="secondary" disabled={accountPage >= accountTotalPages} onClick={() => setAccountPage((page) => page + 1)}>下一頁</Button></div></Card>
    </>}

    {tab === "journals" && <>
      <Card><h2 className="mb-1 text-lg font-bold">手動複式記帳</h2><p className="mb-4 text-xs text-[var(--color-text-muted)]">借貸金額各自獨立必填；系統不會把留白靜默填 0。科目資料標示 AR／AP 時必須填往來對象（自訂科目同樣生效）。</p><form className="space-y-4" onSubmit={postJournal}><div className="grid gap-4 md:grid-cols-4"><Field label="分錄日期"><input required type="date" className={inputClass} value={entryDate} onChange={(event) => setEntryDate(event.target.value)} /></Field><Field label="基準幣種"><input required pattern="[A-Z]{3}" className={inputClass} value={currency} onChange={(event) => setCurrency(event.target.value.toUpperCase())} /></Field><div className="md:col-span-2"><Field label="摘要"><input className={inputClass} value={memo} onChange={(event) => setMemo(event.target.value)} placeholder="記帳原因" /></Field></div></div><div className="grid gap-4 rounded-[var(--radius-sm)] bg-blue-50 p-4 md:grid-cols-2"><Field label="借方科目 Dr"><select className={inputClass} value={debitCode} onChange={(event) => setDebitCode(event.target.value)}>{accounts.filter((account) => account.is_active).map((account) => <option key={account.id} value={account.code}>{account.code} · {account.name}</option>)}</select></Field><Field label="借方金額（獨立必填）"><input required inputMode="decimal" className={`${inputClass} tabular-nums text-right`} value={debitAmount} onChange={(event) => setDebitAmount(event.target.value)} placeholder="例如 100.2500" /></Field></div>{partyFields(partyRequirement(accounts, debitCode), debitParty, setDebitParty, "借方")}<div className="grid gap-4 rounded-[var(--radius-sm)] bg-amber-50 p-4 md:grid-cols-2"><Field label="貸方科目 Cr"><select className={inputClass} value={creditCode} onChange={(event) => setCreditCode(event.target.value)}>{accounts.filter((account) => account.is_active).map((account) => <option key={account.id} value={account.code}>{account.code} · {account.name}</option>)}</select></Field><Field label="貸方金額（獨立必填）"><input required inputMode="decimal" className={`${inputClass} tabular-nums text-right`} value={creditAmount} onChange={(event) => setCreditAmount(event.target.value)} placeholder="例如 100.2500" /></Field></div>{partyFields(partyRequirement(accounts, creditCode), creditParty, setCreditParty, "貸方")}<Button type="submit" disabled={busy}>驗證平衡並過帳</Button></form></Card>
      <Card><h2 className="mb-4 text-lg font-bold">不可變 Double-Entry Journal</h2><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>分錄</Th><Th>來源</Th><Th>明細</Th><Th>操作</Th></tr></thead><tbody>{journals.items.map((entry) => <tr key={entry.id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{entry.entry_no}</b><small>{entry.entry_date} · {entry.memo || "無摘要"}</small></Td><Td><Badge tone={entry.source_type === "reversal" ? "warning" : "info"}>{entry.source_type}</Badge>{entry.reversal_of_entry_id && <small>紅沖來源可追溯</small>}</Td><Td>{entry.lines.map((line) => <div key={line.id} className="mb-2 flex items-center gap-2 last:mb-0"><SideBadge side={line.side} /><span>{line.account_code}</span><span className="tabular-nums">{line.amount}</span>{line.party_name && <small>{line.party_name}</small>}</div>)}</Td><Td><div className="flex flex-col gap-2"><Button variant="secondary" onClick={() => setSelected(entry)}>詳情</Button>{entry.source_type !== "reversal" && <Button variant="danger" disabled={busy} onClick={() => { if (!window.confirm(`確定紅沖 ${entry.entry_no}？系統會新增方向互換的反分錄，原分錄永不改變。`)) return; void run(async () => { const reversed = await accountingApi.reverseJournal(entry.id, newKey("reversal")); setSelected(reversed); await loadJournals(); setNotice(`${reversed.entry_no} 紅沖完成，關聯 ${entry.entry_no}。`); }); }}>紅沖</Button>}</div></Td></tr>)}</tbody></table></div>{journals.items.length === 0 && <p className="py-6 text-center text-sm text-[var(--color-text-muted)]">尚無分錄，請用上方表單建立第一筆平衡分錄。</p>}<div className="mt-4 flex items-center justify-end gap-2 text-sm"><span>共 {journals.total} 筆 · 第 {journals.page}／{Math.max(journals.total_pages, 1)} 頁</span><Button variant="secondary" disabled={journalPage <= 1} onClick={() => setJournalPage((page) => page - 1)}>上一頁</Button><Button variant="secondary" disabled={journalPage >= journals.total_pages} onClick={() => setJournalPage((page) => page + 1)}>下一頁</Button></div></Card>
      {selected && <Card><h2 className="mb-2 text-lg font-bold">分錄詳情 {selected.entry_no}</h2><p className="text-sm">UUID：<code className="break-all text-xs">{selected.id}</code></p><p className="text-sm">狀態：<Badge tone="success">Posted · 唯讀不可改</Badge></p>{selected.reversal_of_entry_id && <p className="mt-2 text-sm">紅沖原分錄 UUID：<code className="break-all text-xs">{selected.reversal_of_entry_id}</code></p>}<p className="mt-2 text-xs text-[var(--color-text-muted)]">過帳時間 {new Date(selected.posted_at).toLocaleString()} · 冪等鍵 {selected.idempotency_key}</p></Card>}
    </>}

    {tab === "trial" && <>
      <Card><form className="grid items-end gap-4 md:grid-cols-5" onSubmit={(event) => { event.preventDefault(); void loadTrial(); }}><Field label="開始日期"><input type="date" className={inputClass} value={startDate} onChange={(event) => setStartDate(event.target.value)} /></Field><Field label="結束日期"><input type="date" className={inputClass} value={endDate} onChange={(event) => setEndDate(event.target.value)} /></Field><Field label="往來類型"><select className={inputClass} value={partyType} onChange={(event) => setPartyType(event.target.value)}><option value="">全部</option><option value="client">客戶</option><option value="supplier">供應商</option></select></Field><Field label="往來對象 UUID"><input className={inputClass} value={partyId} onChange={(event) => setPartyId(event.target.value)} /></Field><Button type="submit" disabled={busy}>套用精確篩選</Button></form></Card>
      {trial && <><Card><div className="mb-4 flex flex-wrap justify-between gap-3"><h2 className="text-lg font-bold">Trial Balance</h2><div className="text-sm"><span className="mr-4">總借方 <b className="tabular-nums text-[var(--color-semantic-info)]">{trial.total_debit}</b></span><span>總貸方 <b className="tabular-nums text-[var(--color-semantic-warning)]">{trial.total_credit}</b></span><Badge tone={trial.total_debit === trial.total_credit ? "success" : "danger"}>{trial.total_debit === trial.total_credit ? "100% 平衡" : "不平衡"}</Badge></div></div><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>科目</Th><Th>類別</Th><Th numeric>區間借方發生額</Th><Th numeric>區間貸方發生額</Th><Th numeric>區間淨變動</Th><Th numeric>截至期末餘額</Th></tr></thead><tbody>{trial.items.map((row) => <tr key={row.account_id} className="border-b border-[var(--color-border-default)] last:border-0"><Td><b>{row.code}</b><small>{row.name}</small></Td><Td>{typeNames[row.account_type]}</Td><Td numeric>{row.period_debit}</Td><Td numeric>{row.period_credit}</Td><Td numeric>{row.period_net}</Td><Td numeric>{row.closing_balance}</Td></tr>)}</tbody></table></div></Card><Card><h2 className="mb-4 text-lg font-bold">AR／AP Sub-ledger（個別往來對象）</h2><div className="overflow-x-auto"><table className="w-full text-sm"><thead><tr className="border-b border-[var(--color-border-default)]"><Th>科目</Th><Th>往來對象</Th><Th numeric>區間借方</Th><Th numeric>區間貸方</Th><Th numeric>區間淨變動</Th><Th numeric>截至期末往來餘額</Th></tr></thead><tbody>{trial.sub_ledgers.map((row) => <tr key={`${row.account_id}-${row.party_type}-${row.party_id}`} className="border-b border-[var(--color-border-default)] last:border-0"><Td>{row.account_code}</Td><Td><b>{row.party_name}</b><small>{row.party_type === "client" ? "客戶" : "供應商"} · {row.party_id}</small></Td><Td numeric>{row.period_debit}</Td><Td numeric>{row.period_credit}</Td><Td numeric>{row.period_net}</Td><Td numeric>{row.closing_balance}</Td></tr>)}</tbody></table></div>{trial.sub_ledgers.length === 0 && <p className="py-6 text-center text-sm text-[var(--color-text-muted)]">篩選範圍沒有 AR／AP 往來餘額。</p>}</Card></>}
    </>}
  </div>;
}
