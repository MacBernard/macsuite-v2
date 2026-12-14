import { useEffect, useMemo, useState } from "react";
import { bookingsList } from "../api";
import type { BookingRow } from "../lib/types";
import { flexRender, getCoreRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";

export default function Reservations() {
  const [rows, setRows] = useState<BookingRow[]>([]);
  const [sorting, setSorting] = useState<SortingState>([]);
  useEffect(() => {
    (async () => {
      const all = (await bookingsList("", "")) as BookingRow[];
      setRows(all.filter(r => r.status === "reserved").sort((a, b) => a.checkIn.localeCompare(b.checkIn)));
    })();
  }, []);

  const columns = useMemo<ColumnDef<BookingRow>[]>(() => [
    { accessorKey: "code", header: "Code" },
    { accessorKey: "guestName", header: "Guest" },
    { accessorKey: "checkIn", header: "Arriving" },
    { accessorKey: "checkOut", header: "Departing" },
    { accessorKey: "nights", header: "Nights" },
    { accessorKey: "roomCount", header: "Rooms" },
    { accessorKey: "status", header: "Status", cell: i => <Badge tone="reserved">{STATUS[i.getValue() as string]}</Badge> }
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
            <tr key={row.id} className="hover:bg-brand-soft">
              {row.getVisibleCells().map(c => <Td key={c.id} className="tnum">{flexRender(c.column.columnDef.cell, c.getContext())}</Td>)}
            </tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={7} className="px-4 py-10 text-center text-sm text-muted">No upcoming reservations.</td></tr>}
        </tbody>
      </DataTable>
    </div>
  );
}

const STATUS: Record<string, string> = { reserved: "Reserved" };
