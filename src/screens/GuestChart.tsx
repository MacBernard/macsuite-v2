import { useEffect, useMemo, useState } from "react";
import { chartLedger } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { naira, todayStr } from "../lib/utils";

// Guest Chart (Addendum A 3.3): the in-stay ledger. Red balance: the guest
// owes the hotel. Green: the hotel owes the guest ("Refund due"). No colour
// without a text label.
type Row = {
  id: string; code: string; guest: string; status: string;
  checkIn: string; checkOut: string; adults: number; nights: number;
  discountPerNight: number; rooms: string; totalDues: number; balance: number;
};

const PAGE = 10;

function balanceTone(balance: number): { tone: string; label: string } {
  if (balance > 0) return { tone: "danger", label: "Owes" };
  if (balance < 0) return { tone: "available", label: "Refund due" };
  return { tone: "checked_out", label: "Settled" };
}

function exportCsv(rows: Row[]) {
  const head = ["Code", "Guest", "Rooms", "Check in", "Check out", "Adults", "Nights", "Discount/night (NGN)", "Total dues (NGN)", "Balance (NGN)"];
  const lines = [head.join(",")].concat(
    rows.map(r =>
      [r.code, JSON.stringify(r.guest), r.rooms, r.checkIn, r.checkOut, r.adults, r.nights,
       (r.discountPerNight / 100).toFixed(2), (r.totalDues / 100).toFixed(2), (r.balance / 100).toFixed(2)].join(",")
    )
  );
  const blob = new Blob([lines.join("\n")], { type: "text/csv" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `guest-chart-${todayStr()}.csv`;
  a.click();
  URL.revokeObjectURL(a.href);
}

export default function GuestChart() {
  const [rows, setRows] = useState<Row[]>([]);
  const [search, setSearch] = useState("");
  const [page, setPage] = useState(0);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => { chartLedger().then((r: any) => { setRows(r as Row[]); setLoaded(true); }); }, []);

  const filtered = useMemo(
    () => rows.filter(r => !search || [r.code, r.guest, r.rooms].join(" ").toLowerCase().includes(search.toLowerCase())),
    [rows, search]
  );
  const pages = Math.max(1, Math.ceil(filtered.length / PAGE));
  const current = filtered.slice(page * PAGE, page * PAGE + PAGE);
  useEffect(() => { if (page >= pages) setPage(0); }, [pages, page]);

  const inHouse = rows.filter(r => r.status === "checked_in").length;

  return (
    <div className="mx-auto max-w-6xl">
      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Input
          value={search}
          onChange={(e: any) => { setSearch(e.target.value); setPage(0); }}
          placeholder="Search guest, booking code or room…"
          className="w-72"
        />
        <span className="text-xs text-muted">{inHouse} in house of {rows.length} on the chart</span>
        <Button variant="ghost" size="sm" className="ml-auto" onClick={() => exportCsv(filtered)} disabled={filtered.length === 0}>
          Export CSV
        </Button>
      </div>

      {loaded && rows.length === 0 ? (
        <div className="rounded-[var(--radius-card)] border border-border bg-surface p-10 text-center text-sm text-muted">
          No guests on the chart yet. Press N in Bookings to create one.
        </div>
      ) : (
        <DataTable>
          <thead>
            <tr>
              <Th>Guest</Th><Th>Rooms</Th><Th>Check in</Th><Th>Check out</Th>
              <Th className="text-right">Adults</Th><Th className="text-right">Nights</Th>
              <Th className="text-right">Discount</Th><Th className="text-right">Total dues</Th>
              <Th className="text-right">Balance</Th>
            </tr>
          </thead>
          <tbody>
            {current.map(r => {
              const t = balanceTone(r.balance);
              return (
                <tr key={r.id}>
                  <Td>
                    <div className="font-medium text-text">{r.guest}</div>
                    <div className="text-[11px] text-muted">{r.code} · {r.status === "checked_in" ? "In house" : "Reserved"}</div>
                  </Td>
                  <Td className="tnum">{r.rooms}</Td>
                  <Td className="tnum">{r.checkIn}</Td>
                  <Td className="tnum">{r.checkOut}</Td>
                  <Td className="tnum text-right">{r.adults}</Td>
                  <Td className="tnum text-right">{r.nights}</Td>
                  <Td className="tnum text-right">{r.discountPerNight > 0 ? `${naira(r.discountPerNight)}/night` : "—"}</Td>
                  <Td className="tnum text-right font-medium">{naira(r.totalDues)}</Td>
                  <Td className="text-right">
                    <Badge tone={t.tone}>{t.label} {naira(Math.abs(r.balance))}</Badge>
                  </Td>
                </tr>
              );
            })}
          </tbody>
        </DataTable>
      )}

      {filtered.length > PAGE && (
        <div className="mt-3 flex items-center justify-between text-xs text-muted">
          <span>Page {page + 1} of {pages} · {filtered.length} rows</span>
          <div className="flex gap-2">
            <Button variant="ghost" size="sm" onClick={() => setPage(p => Math.max(0, p - 1))} disabled={page === 0}>Previous</Button>
            <Button variant="ghost" size="sm" onClick={() => setPage(p => Math.min(pages - 1, p + 1))} disabled={page >= pages - 1}>Next</Button>
          </div>
        </div>
      )}
    </div>
  );
}
