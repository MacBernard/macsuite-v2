import { useEffect, useMemo, useState } from "react";
import { bookingsList } from "../api";
import { flexRender, getCoreRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";

export default function Reservations() {
  const [rows, setRows] = useState<any[]>([]);
  const [sorting, setSorting] = useState<SortingState>([]);
  useEffect(() => {
    (async () => {
      const all = (await bookingsList("", "")) as any[];
      setRows(all.filter(r => r.status === "reserved").sort((a, b) => a.checkIn.localeCompare(b.checkIn)));
    })();
  }, []);

  const columns = useMemo<ColumnDef<any>[]>(() => [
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
            <tr key={row.id} className="hover:bg-brand-100/50">
              {row.getVisibleCells().map(c => <Td key={c.id} className="tnum">{flexRender(c.column.columnDef.cell, c.getContext())}</Td>)}
            </tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={7} className="px-4 py-10 text-center text-sm text-ink-600">No upcoming reservations.</td></tr>}
        </tbody>
      </DataTable>
    </div>
  );
}

const STATUS: Record<string, string> = { reserved: "Reserved" };
