import { useEffect, useMemo, useState } from "react";
import { bookingsList, bookingGet } from "../api";
import { BookingDetail } from "./Bookings";
import type { BookingDetail as BookingDetailT } from "../lib/types";
import type { BookingRow } from "../lib/types";
import { flexRender, getCoreRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import type { Profile } from "../lib/types";
import type { NewBookingPrefill } from "./Bookings";
import { SendMailDialog } from "../components/MailDocs";
import { todayStr } from "../lib/utils";

export default function Reservations({ profile, prefill, onPrefillDone }: {
  profile?: Profile | null; prefill?: NewBookingPrefill | null; onPrefillDone?: () => void;
}) {
  const [rows, setRows] = useState<BookingRow[]>([]);
  const [sorting, setSorting] = useState<SortingState>([]);
  const [detail, setDetail] = useState<BookingDetailT | null>(null);
  // Mail confirmation (correction list #6 item 3) straight from the record.
  const [mailDetail, setMailDetail] = useState<BookingDetailT | null>(null);
  const [error, setError] = useState("");

  const load = async () => {
    // Stage A companion fix (Dec 19): an empty window returns only today's
    // activity, so a reservation for tomorrow never listed. The wide window
    // opens from today and the filter below keeps strictly reserved rows.
    const all = (await bookingsList("", todayStr())) as BookingRow[];
    setRows(all.filter(r => r.status === "reserved").sort((a, b) => a.checkIn.localeCompare(b.checkIn)));
  };
  useEffect(() => { load(); }, []);

  // Clicking a reservation bar on the rack opens its card here, in its own tab.
  useEffect(() => {
    if (prefill && "openBookingId" in prefill) {
      onPrefillDone?.();
      (async () => {
        setError("");
        try { setDetail((await bookingGet(prefill.openBookingId)) as BookingDetailT); }
        catch (e) { setError(String(e)); }
      })();
    }
  }, [prefill]);

  const columns = useMemo<ColumnDef<BookingRow>[]>(() => [
    { accessorKey: "code", header: "Code" },
    { accessorKey: "guestName", header: "Guest" },
    { accessorKey: "checkIn", header: "Arriving" },
    { accessorKey: "checkOut", header: "Departing" },
    { accessorKey: "nights", header: "Nights" },
    { accessorKey: "roomCount", header: "Rooms" },
    { accessorKey: "status", header: "Status", cell: i => <Badge tone="reserved">{STATUS[i.getValue() as string]}</Badge> },
    { id: "mail", header: "Mail", cell: ({ row }) => (
      <button className="text-xs text-brand hover:underline" onClick={async (e) => {
        e.stopPropagation();
        setError("");
        try { setMailDetail((await bookingGet(row.original.id)) as BookingDetailT); } catch (err) { setError(String(err)); }
      }}>Mail confirmation</button>
    ) }
  ], []);
  const table = useReactTable({ data: rows, columns, state: { sorting }, onSortingChange: setSorting, getCoreRowModel: getCoreRowModel(), getSortedRowModel: getSortedRowModel() });

  return (
    <div>
      <DataTable>
        <thead>
          {table.getHeaderGroups().map(hg => (
            <tr key={hg.id}>
              {hg.headers.map(h => (
                <Th key={h.id} className="cursor-pointer select-none" onClick={h.column.getToggleSortingHandler()}>
                  {String(h.column.columnDef.header)}{{ asc: " ↑", desc: " ↓" }[h.column.getIsSorted() as string] ?? ""}
                </Th>
              ))}
            </tr>
          ))}
        </thead>
        <tbody>
          {table.getRowModel().rows.map(row => (
            <tr key={row.id} className="cursor-pointer hover:bg-brand-soft"
              onClick={async () => {
                setError("");
                try { setDetail((await bookingGet(row.original.id)) as BookingDetailT); } catch (e) { setError(String(e)); }
              }}
              title="Open this reservation's card: check it in, extend it, print the proforma invoice">
              {row.getVisibleCells().map(c => <Td key={c.id} className="tnum">{flexRender(c.column.columnDef.cell, c.getContext())}</Td>)}
            </tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={8} className="px-4 py-10 text-center text-sm text-muted">No upcoming reservations.</td></tr>}
        </tbody>
      </DataTable>

      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      {mailDetail && <SendMailDialog open onClose={() => setMailDetail(null)} detail={mailDetail} profile={profile ?? null} kind="confirmation" />}

      {detail && (
        <BookingDetail
          detail={detail}
          profile={profile ?? null}
          error=""
          onClose={() => setDetail(null)}
          refresh={async () => {
            setDetail((await bookingGet(detail.id)) as BookingDetailT);
            await load();
          }}
        />
      )}
    </div>
  );
}

const STATUS: Record<string, string> = { reserved: "Reserved" };
