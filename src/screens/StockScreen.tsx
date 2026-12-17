// Correction list #5 item 7 (Benedict, Dec 17 2026): the stock screen.
// Every restaurant and bar item with the quantity on hand, derived from
// the stock ledger minus everything sold on the dockets, so the count
// cannot drift from its history. The stock keeper issues stock in and out
// here, and the movement history underneath shows who moved what and when.
import { useCallback, useEffect, useState } from "react";
import { qtyToneClass } from "../lib/stock";
import { stockEntryAdd, stockMovementsList, stockQuantities } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input } from "../components/ui/input";

type StockRow = { id: string; name: string; category: string; reorderLevel: number; qty: number; tracked: boolean };
type MovementRow = { id: string; item: string; day: string; qty: number; reason: string; note: string; createdBy: string };

const REASON_LABEL: Record<string, string> = {
  opening: "Opening count",
  new_stock: "New stock",
  issued: "Issued out",
  exception: "Exception",
  correction: "Correction",
};

export default function StockScreen() {
  const [items, setItems] = useState<StockRow[]>([]);
  const [movements, setMovements] = useState<MovementRow[]>([]);
  const [error, setError] = useState("");
  const [dialog, setDialog] = useState<{ mode: "in" | "out"; item: StockRow } | null>(null);
  const [qty, setQty] = useState("");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    try {
      setItems((await stockQuantities()) as StockRow[]);
      setMovements((await stockMovementsList({})) as MovementRow[]);
      setError("");
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => { void load(); }, [load]);

  const save = async () => {
    if (!dialog) return;
    const n = Number.parseInt(qty, 10);
    if (!Number.isInteger(n) || n <= 0) {
      setError("The quantity must be a whole number of units.");
      return;
    }
    setSaving(true);
    try {
      await stockEntryAdd({
        menuItemId: dialog.item.id,
        qty: dialog.mode === "in" ? n : -n,
        reason: dialog.mode === "in" ? "new_stock" : "issued",
        note,
      });
      setDialog(null);
      setQty("");
      setNote("");
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-4 p-4">
      <h1 className="text-lg font-semibold text-text">Stock</h1>
      {error ? <p className="rounded-[var(--radius-control)] border border-danger bg-danger/10 px-3 py-2 text-xs text-danger">{error}</p> : null}
      <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div>
          <h2 className="text-sm font-semibold text-text">Restaurant and bar items</h2>
          <p className="text-xs text-muted">The quantity on hand derives from every stock movement minus everything sold, so sales drain it without a ledger row.</p>
        </div>
        <DataTable>
          <thead>
            <tr><Th>Item</Th><Th>Outlet</Th><Th>In stock</Th><Th>Reorder level</Th><Th></Th></tr>
          </thead>
          <tbody>
            {items.map((r) => (
              <tr key={r.id}>
                <Td>{r.name}</Td>
                <Td>{r.category === "bar" ? "Bar" : "Restaurant"}</Td>
                <Td>{r.tracked ? <span className={qtyToneClass(r.qty)}>{r.qty}</span> : <span className="text-muted">—</span>}</Td>
                <Td>{r.reorderLevel || "—"}</Td>
                <Td>
                  <div className="flex justify-end gap-2">
                    <Button variant="ghost" size="sm" onClick={() => { setDialog({ mode: "in", item: r }); setQty(""); setNote(""); }}>Stock in</Button>
                    <Button variant="ghost" size="sm" onClick={() => { setDialog({ mode: "out", item: r }); setQty(""); setNote(""); }}>Issue out</Button>
                  </div>
                </Td>
              </tr>
            ))}
            {items.length === 0 ? (
              <tr><Td className="py-6 text-center text-muted" colSpan={5}>No menu items yet</Td></tr>
            ) : null}
          </tbody>
        </DataTable>
      </section>
      <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div>
          <h2 className="text-sm font-semibold text-text">Movement history</h2>
          <p className="text-xs text-muted">Every entry on the stock ledger, newest first.</p>
        </div>
        <DataTable>
          <thead>
            <tr><Th>Day</Th><Th>Item</Th><Th>Quantity</Th><Th>Reason</Th><Th>Note</Th><Th>By</Th></tr>
          </thead>
          <tbody>
            {movements.map((m) => (
              <tr key={m.id}>
                <Td>{m.day}</Td>
                <Td>{m.item}</Td>
                <Td>{m.qty > 0 ? `+${m.qty}` : m.qty}</Td>
                <Td>{REASON_LABEL[m.reason] ?? m.reason}</Td>
                <Td>{m.note}</Td>
                <Td>{m.createdBy}</Td>
              </tr>
            ))}
            {movements.length === 0 ? (
              <tr><Td className="py-6 text-center text-muted" colSpan={6}>No movements yet</Td></tr>
            ) : null}
          </tbody>
        </DataTable>
      </section>
      <Drawer open={!!dialog} onOpenChange={(o) => { if (!o) setDialog(null); }} title={dialog?.mode === "in" ? "Stock in" : "Issue out"} subtitle={dialog ? dialog.item.name : ""} width="max-w-md">
        <div className="space-y-3">
          <Field label="Quantity">
            <Input value={qty} onChange={(e) => setQty(e.target.value)} placeholder="e.g. 12" />
          </Field>
          <Field label="Note">
            <Input value={note} onChange={(e) => setNote(e.target.value)} placeholder="Optional: who, where, why" />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setDialog(null)}>Cancel</Button>
            <Button variant="primary" disabled={saving} onClick={save}>Save</Button>
          </div>
        </div>
      </Drawer>
    </div>
  );
}
