import { useCallback, useEffect, useState } from "react";
import {
  chargesSummary, laundryServiceAdd, laundryServiceDelete, laundryServicesList,
  laundryServiceUpdate, menuItemAdd, menuItemDelete, menuItemUpdate, menuItemsList,
  stockEntryAdd, stockMovementsList, stockQuantities,
} from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import ConfirmDeleteDialog from "../components/ConfirmDeleteDialog";
import { Field, Input, Select } from "../components/ui/input";
import { canManageMenus, canStockEntry } from "../lib/roles";
import { allCategories, categoryOptionsFor } from "../lib/menuCategories";
import { qtyToneClass } from "../lib/stock";
import { parseNairaToKobo } from "../lib/money";

// The Restaurant, Bar and Laundry dashboards (Benedict's correction item 6,
// Dec 16 2026). One screen, three kinds: today's and this month's charges
// from the real charges table, the most recent entries, and the price list
// that feeds the desk's Add-charge dropdown. Every figure is real; an empty
// state says so plainly, never a placeholder number.
type Summary = {
  today: { count: number; kobo: number };
  month: { count: number; kobo: number };
  recent: { id: string; description: string; amountKobo: number; createdAt: string; recordedBy: string; bookingCode: string; guest: string; room: string }[];
};
type ItemRow = { id: string; name: string; category?: string; service?: string; menuCategory?: string; priceKobo: number; reorderLevel?: number; tiers?: { tier: string; priceKobo: number }[] };
type StockQtyRow = { id: string; qty: number; tracked: boolean };
type MovementRow = { id: string; item: string; day: string; qty: number; reason: string; note: string; createdBy: string };

const STOCK_REASON_LABEL: Record<string, string> = {
  opening: "Opening count",
  new_stock: "New stock",
  issued: "Issued out",
  exception: "Exception",
  correction: "Correction",
};

const naira = (kobo: number) => `₦${(kobo / 100).toLocaleString()}`;
const fmtTime = (iso: string) =>
  iso
    ? new Date(iso).toLocaleString("en-NG", { timeZone: "Africa/Lagos", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })
    : "";

const LABELS: Record<"restaurant" | "bar" | "laundry", { priceCard: string; priceNote: string; empty: string }> = {
  restaurant: { priceCard: "Restaurant menu", priceNote: "The items the desk charges guests from.", empty: "No items on the restaurant menu yet" },
  bar: { priceCard: "Bar menu", priceNote: "The drinks the desk charges guests from.", empty: "No items on the bar menu yet" },
  laundry: { priceCard: "Laundry price list", priceNote: "The hotel's wash-and-press services.", empty: "No laundry services yet" },
};

// Correction list #6 item 7 (Benedict, Dec 17 2026): each outlet's menu is
// managed inside its own tab, by the storekeeper, the manager and the
// Administrator (the Developer passes every gate). The management panel and
// the desk's price list read the same list, so the Add-charge picker never
// drifts from what is managed here.
export default function ServiceDashboard({ kind, role = "" }: { kind: "restaurant" | "bar" | "laundry"; role?: string }) {
  const [summary, setSummary] = useState<Summary | null>(null);
  const [items, setItems] = useState<ItemRow[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const isLaundry = kind === "laundry";
  const labels = LABELS[kind];
  const manage = canManageMenus(role);
  // Correction list #9 item 3: the service roles see the stock levels but
  // never move stock; stock in and issue out stay with the stock keeper
  // and above (mirroring STOCK_ENTRY_ROLES).
  const stockEntry = canStockEntry(role);

  // Management panel state (restaurant and bar share the menu commands with
  // the category fixed to this tab; laundry has its own three commands).
  const [itemName, setItemName] = useState("");
  const [itemGroup, setItemGroup] = useState("");
  const [itemPrice, setItemPrice] = useState("");
  const [itemReorder, setItemReorder] = useState("");
  // Correction list #7 item 7: the editor carries the quantity.
  const [itemQty, setItemQty] = useState("");
  const [itemTiers, setItemTiers] = useState<{ tier: string; price: string }[]>([]);
  const [editingItemId, setEditingItemId] = useState<string | null>(null);
  const [serviceName, setServiceName] = useState("");
  const [serviceKind, setServiceKind] = useState("Wash");
  const [servicePrice, setServicePrice] = useState("");
  const [editingServiceId, setEditingServiceId] = useState<string | null>(null);
  const [panelMsg, setPanelMsg] = useState("");
  const [panelErr, setPanelErr] = useState("");
  // Correction list #7 items 3 and 4 (Benedict, Dec 18 2026): the standalone
  // Stock tab is gone; every outlet manages its own stock right here. The
  // stock keeper lands in an outlet tab and issues stock in and out on the
  // same table as the menu, with the movement history underneath.
  const [stockQty, setStockQty] = useState<Record<string, { qty: number; tracked: boolean }>>({});
  const [movements, setMovements] = useState<MovementRow[]>([]);
  const [stockDialog, setStockDialog] = useState<{ mode: "in" | "out"; item: ItemRow } | null>(null);
  const [stockQtyField, setStockQtyField] = useState("");
  const [stockNote, setStockNote] = useState("");
  const [stockSaving, setStockSaving] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      // Correction list #9 item 3: the summary cards, the stock ledger and
      // the stock history stay with the stock keeper and above; the service
      // roles view the menu only, so none of those reads fire for them.
      setSummary(null);
      setStockQty({});
      setMovements([]);
      if (stockEntry) {
        setSummary((await chargesSummary(kind)) as Summary);
      }
      setItems(
        isLaundry
          ? (((await laundryServicesList()) as ItemRow[]) ?? [])
          : ((((await menuItemsList()) as ItemRow[]) ?? []).filter((i) => i.category === kind)),
      );
      if (stockEntry && !isLaundry) {
        const qtyRows = ((await stockQuantities()) as StockQtyRow[]) ?? [];
        setStockQty(Object.fromEntries(qtyRows.map((r) => [r.id, { qty: r.qty, tracked: r.tracked }])));
        setMovements(((await stockMovementsList({})) as MovementRow[]) ?? []);
      }
      setError("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [kind, isLaundry, stockEntry]);

  useEffect(() => { void load(); }, [load]);

  const clearForm = () => {
    setItemName(""); setItemGroup(""); setItemPrice(""); setItemReorder(""); setItemQty(""); setItemTiers([]);
    setEditingItemId(null); setServiceName(""); setServiceKind("Wash"); setServicePrice(""); setEditingServiceId(null);
  };

  const addTierRow = () => setItemTiers((rows) => [...rows, { tier: "", price: "" }]);
  const setTierRow = (i: number, key: "tier" | "price", v: string) =>
    setItemTiers((rows) => rows.map((r, j) => (j === i ? { ...r, [key]: v } : r)));
  const removeTierRow = (i: number) => setItemTiers((rows) => rows.filter((_, j) => j !== i));

  const saveItem = async () => {
    setPanelErr(""); setPanelMsg("");
    const amt = parseNairaToKobo(itemPrice);
    if (!itemName.trim()) { setPanelErr("Give the item a name"); return; }
    if (amt === null || amt <= 0) { setPanelErr("Give the item's price in naira"); return; }
    const tiers = itemTiers
      .filter((t) => t.tier.trim())
      .map((t) => ({ tier: t.tier.trim(), priceKobo: parseNairaToKobo(t.price) ?? 0 }));
    if (tiers.some((t) => !(t.priceKobo > 0))) { setPanelErr("Every tier needs a price in naira"); return; }
    const reorderLevel = Math.max(0, Math.round(Number(itemReorder.replace(/[^0-9]/g, "")) || 0));
    const qtyIn = itemQty.trim() === "" ? null : Number.parseInt(itemQty, 10);
    if (qtyIn !== null && (!Number.isInteger(qtyIn) || qtyIn < 0)) { setPanelErr("The quantity must be a whole number of units."); return; }
    try {
      const base = { name: itemName.trim(), category: kind, menuCategory: itemGroup.trim(), priceKobo: amt, reorderLevel, tiers };
      if (editingItemId) {
        await menuItemUpdate({ id: editingItemId, ...base, ...(qtyIn !== null ? { quantity: qtyIn } : {}) });
        setPanelMsg(`${itemName.trim()} updated`);
      } else {
        await menuItemAdd({ ...base, ...(qtyIn !== null && qtyIn > 0 ? { openingQty: qtyIn } : {}) });
        setPanelMsg(`${itemName.trim()} added to the menu`);
      }
      clearForm();
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
  };

  const openItemEdit = (r: ItemRow) => {
    setEditingItemId(r.id); setItemName(r.name); setItemGroup(r.menuCategory ?? ""); setItemPrice(String(r.priceKobo / 100));
    setItemReorder(r.reorderLevel ? String(r.reorderLevel) : "");
    setItemQty(stockQty[r.id] ? String(stockQty[r.id].qty) : "");
    setItemTiers((r.tiers ?? []).map((t) => ({ tier: t.tier, price: String(t.priceKobo / 100) })));
    setPanelMsg(""); setPanelErr("");
  };

  // Benedict, Dec 19 2026: a Remove on a saved price-list row confirms first.
  const [confirmDel, setConfirmDel] = useState<null | { laundry: boolean; r: ItemRow }>(null);

  const removeItem = async (r: ItemRow) => {
    setPanelErr(""); setPanelMsg("");
    try {
      await menuItemDelete(r.id);
      setPanelMsg(`${r.name} removed from the menu`);
      if (editingItemId === r.id) clearForm();
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
  };

  const saveService = async () => {
    setPanelErr(""); setPanelMsg("");
    const amt = parseNairaToKobo(servicePrice);
    if (!serviceName.trim()) { setPanelErr("Give the laundry item a name"); return; }
    if (amt === null || amt <= 0) { setPanelErr("Give the service price in naira"); return; }
    try {
      if (editingServiceId) {
        await laundryServiceUpdate({ id: editingServiceId, name: serviceName.trim(), service: serviceKind, priceKobo: amt });
        setPanelMsg(`${serviceName.trim()} updated`);
      } else {
        await laundryServiceAdd({ name: serviceName.trim(), service: serviceKind, priceKobo: amt });
        setPanelMsg(`${serviceName.trim()} added to the laundry price list`);
      }
      clearForm();
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
  };

  const saveStock = async () => {
    if (!stockDialog) return;
    setPanelErr(""); setPanelMsg("");
    const n = Number.parseInt(stockQtyField, 10);
    if (!Number.isInteger(n) || n <= 0) { setPanelErr("The quantity must be a whole number of units."); return; }
    setStockSaving(true);
    try {
      await stockEntryAdd({
        menuItemId: stockDialog.item.id,
        qty: stockDialog.mode === "in" ? n : -n,
        reason: stockDialog.mode === "in" ? "new_stock" : "issued",
        note: stockNote,
      });
      setStockDialog(null); setStockQtyField(""); setStockNote("");
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
    finally { setStockSaving(false); }
  };

  const openServiceEdit = (r: ItemRow) => {
    setEditingServiceId(r.id); setServiceName(r.name); setServiceKind(r.service || "Wash"); setServicePrice(String(r.priceKobo / 100));
    setPanelMsg(""); setPanelErr("");
  };

  const removeService = async (r: ItemRow) => {
    setPanelErr(""); setPanelMsg("");
    try {
      await laundryServiceDelete(r.id);
      setPanelMsg(`${r.name} removed from the laundry price list`);
      if (editingServiceId === r.id) clearForm();
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
  };

  const outletNames = new Set(items.map((i) => i.name));
  const outletMovements = movements.filter((m) => outletNames.has(m.item));

  const stat = (label: string, count: number | undefined, kobo: number | undefined) => (
    <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
      <div className="text-xs font-medium text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{count === undefined ? "—" : String(count)}</div>
      <div className="text-sm text-brand-text">{kobo === undefined ? "" : naira(kobo)}</div>
    </div>
  );

  return (
    <div className="space-y-4">
      {error ? (
        <div className="rounded-[var(--radius-card)] border border-red-300 bg-red-50 p-3 text-sm text-red-700">{error}</div>
      ) : null}
      {loading ? (
        <p className="text-sm text-muted">Loading…</p>
      ) : (
        <>
          <div className="grid gap-3 sm:grid-cols-3">
            {stat("Charges today", summary?.today.count, summary?.today.kobo)}
            {stat("Charges this month", summary?.month.count, summary?.month.kobo)}
            {stat(isLaundry ? "Services on the price list" : "Items on the menu", items.length, undefined)}
          </div>

          <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
            <div>
              <h2 className="text-sm font-semibold text-text">Recent charges</h2>
              <p className="text-xs text-muted">The newest entries posted to guest stays.</p>
            </div>
            <DataTable>
              <thead>
                <tr><Th>Time</Th><Th>Guest</Th><Th>Room</Th><Th>Description</Th><Th>Amount</Th><Th>By</Th></tr>
              </thead>
              <tbody>
                {(summary?.recent ?? []).map((r) => (
                  <tr key={r.id}>
                    <Td>{fmtTime(r.createdAt)}</Td>
                    <Td>{r.guest || r.bookingCode}</Td>
                    <Td>{r.room}</Td>
                    <Td>{r.description}</Td>
                    <Td>{naira(r.amountKobo)}</Td>
                    <Td>{r.recordedBy}</Td>
                  </tr>
                ))}
                {(summary?.recent ?? []).length === 0 ? (
                  <tr><Td className="py-6 text-center text-muted" colSpan={6}>No charges yet</Td></tr>
                ) : null}
              </tbody>
            </DataTable>
          </section>

          <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
            <div>
              <h2 className="text-sm font-semibold text-text">{labels.priceCard}</h2>
              <p className="text-xs text-muted">
                {labels.priceNote}
                {manage ? " Managed right here: the storekeeper, the manager and the Administrator keep it current." : ""}
              </p>
            </div>
            {panelMsg ? <p className="text-xs text-ok">{panelMsg}</p> : null}
            {panelErr ? <p className="rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-xs text-danger">{panelErr}</p> : null}
            <DataTable>
              <thead>
                <tr>
                  <Th>Item</Th>
                  {isLaundry ? <Th>Service</Th> : null}
                  {!isLaundry && manage ? <Th>Menu category</Th> : null}
                  {!isLaundry && stockEntry ? <Th>In stock</Th> : null}
                  <Th>Price</Th>
                  {manage ? <Th></Th> : null}
                </tr>
              </thead>
              <tbody>
                {items.map((i) => (
                  <tr key={i.id}>
                    <Td>{i.name}</Td>
                    {isLaundry ? <Td>{i.service}</Td> : null}
                    {!isLaundry && manage ? <Td>{i.menuCategory ? <span className="text-[11px] text-muted">{i.menuCategory}</span> : <span className="text-muted">—</span>}</Td> : null}
                    {!isLaundry && stockEntry ? (
                      <Td>
                        <span className={stockQty[i.id]?.tracked ? qtyToneClass(stockQty[i.id].qty) : "text-muted"}>
                          {stockQty[i.id]?.tracked ? stockQty[i.id].qty : "—"}
                        </span>
                        {stockEntry ? (
                          <div className="mt-1 flex gap-3">
                            <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => { setStockDialog({ mode: "in", item: i }); setStockQtyField(""); setStockNote(""); }}>Stock in</button>
                            <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => { setStockDialog({ mode: "out", item: i }); setStockQtyField(""); setStockNote(""); }}>Issue out</button>
                          </div>
                        ) : null}
                      </Td>
                    ) : null}
                    <Td>{naira(i.priceKobo)}</Td>
                    {manage ? (
                      <Td>
                        <div className="flex justify-end gap-3">
                          <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => (isLaundry ? openServiceEdit(i) : openItemEdit(i))}>Edit</button>
                          <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => setConfirmDel({ laundry: isLaundry, r: i })}>Remove</button>
                        </div>
                      </Td>
                    ) : null}
                  </tr>
                ))}
                {items.length === 0 ? (
                  <tr><Td className="py-6 text-center text-muted" colSpan={manage ? (isLaundry ? 4 : 5) : (isLaundry ? 3 : 2)}>{labels.empty}</Td></tr>
                ) : null}
              </tbody>
            </DataTable>

            {manage ? (
              isLaundry ? (
                <div className="flex flex-wrap items-end gap-2">
                  <Field label="Laundry item" required><Input value={serviceName} onChange={(e) => setServiceName(e.target.value)} placeholder="e.g. Shirt" className="w-44" /></Field>
                  <Field label="Service" required>
                    <Select value={serviceKind} onChange={(e) => setServiceKind(e.target.value)}>
                      <option>Wash</option>
                      <option>Iron</option>
                      <option>Wash &amp; Iron</option>
                      <option>Dry clean</option>
                    </Select>
                  </Field>
                  <Field label="Price per service" required><Input value={servicePrice} onChange={(e) => setServicePrice(e.target.value)} placeholder="e.g. 500" className="w-28" /></Field>
                  {editingServiceId ? (
                    <>
                      <Button variant="primary" onClick={saveService}>Save changes</Button>
                      <Button variant="ghost" onClick={clearForm}>Cancel edit</Button>
                    </>
                  ) : (
                    <Button variant="primary" onClick={saveService}>Add service</Button>
                  )}
                </div>
              ) : (
                <>
                  <div className="flex flex-wrap items-end gap-2">
                    <Field label="Item" required><Input value={itemName} onChange={(e) => setItemName(e.target.value)} placeholder="e.g. Jollof rice" className="w-44" /></Field>
                    <Field label="Menu category">
                      <Select value={itemGroup} onChange={(e) => setItemGroup(e.target.value)}>
                        <option value="">No category</option>
                        {categoryOptionsFor(kind).map((g) => (
                          <optgroup key={g.group} label={g.group}>
                            {g.options.map((c) => (
                              <option key={c} value={c}>{c}</option>
                            ))}
                          </optgroup>
                        ))}
                        {itemGroup.trim() && !allCategories(kind).includes(itemGroup.trim()) ? (
                          <option value={itemGroup.trim()}>{itemGroup.trim()} (saved)</option>
                        ) : null}
                      </Select>
                    </Field>
                    <Field label="Price (naira)" required><Input value={itemPrice} onChange={(e) => setItemPrice(e.target.value)} placeholder="e.g. 3500" className="w-28" /></Field>
                    <Field label="Quantity in store"><Input value={itemQty} onChange={(e) => setItemQty(e.target.value)} placeholder="e.g. 20" className="w-24" /></Field>
                    <Field label="Reorder level"><Input value={itemReorder} onChange={(e) => setItemReorder(e.target.value)} placeholder="e.g. 10" className="w-24" /></Field>
                    {editingItemId ? (
                      <>
                        <Button variant="primary" onClick={saveItem}>Save changes</Button>
                        <Button variant="ghost" onClick={clearForm}>Cancel edit</Button>
                      </>
                    ) : (
                      <Button variant="primary" onClick={saveItem}>Add item</Button>
                    )}
                  </div>
                  <div className="space-y-2">
                    <div className="flex items-center justify-between">
                      <div>
                        <div className="text-xs font-semibold text-text">Tier prices (optional)</div>
                        <div className="text-[11px] text-muted">Extra prices the same item sells at, each with its own name, like Club Price, Lounge Price, Joint Price.</div>
                      </div>
                      <Button variant="ghost" size="sm" onClick={addTierRow}>+ Add tier</Button>
                    </div>
                    {itemTiers.map((t, i) => (
                      <div key={i} className="flex flex-wrap items-end gap-2">
                        <Field label="Tier name" required><Input value={t.tier} onChange={(e) => setTierRow(i, "tier", e.target.value)} placeholder="e.g. Club Price" className="w-40" /></Field>
                        <Field label="Price (naira)" required><Input value={t.price} onChange={(e) => setTierRow(i, "price", e.target.value)} placeholder="e.g. 3500" className="w-28" /></Field>
                        <Button variant="ghost" size="sm" onClick={() => removeTierRow(i)}>Remove</Button>
                      </div>
                    ))}
                  </div>
                </>
              )
            ) : null}
          </section>

          {!isLaundry && stockEntry ? (
            <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
              <div>
                <h2 className="text-sm font-semibold text-text">Stock movements</h2>
                <p className="text-xs text-muted">Every entry on this outlet's stock ledger, newest first.</p>
              </div>
              <DataTable>
                <thead>
                  <tr><Th>Day</Th><Th>Item</Th><Th>Quantity</Th><Th>Reason</Th><Th>Note</Th><Th>By</Th></tr>
                </thead>
                <tbody>
                  {outletMovements.map((m) => (
                    <tr key={m.id}>
                      <Td>{m.day}</Td>
                      <Td>{m.item}</Td>
                      <Td>{m.qty > 0 ? `+${m.qty}` : m.qty}</Td>
                      <Td>{STOCK_REASON_LABEL[m.reason] ?? m.reason}</Td>
                      <Td>{m.note}</Td>
                      <Td>{m.createdBy}</Td>
                    </tr>
                  ))}
                  {outletMovements.length === 0 ? (
                    <tr><Td className="py-6 text-center text-muted" colSpan={6}>No movements yet</Td></tr>
                  ) : null}
                </tbody>
              </DataTable>
            </section>
          ) : null}
        </>
      )}
      <Drawer
        open={!!stockDialog}
        onOpenChange={(o) => { if (!o) setStockDialog(null); }}
        title={stockDialog?.mode === "in" ? "Stock in" : "Issue out"}
        subtitle={stockDialog?.item.name ?? ""}
        width="max-w-md"
      >
        <div className="space-y-3">
          <Field label="Quantity" required><Input value={stockQtyField} onChange={(e) => setStockQtyField(e.target.value)} placeholder="e.g. 12" /></Field>
          <Field label="Note"><Input value={stockNote} onChange={(e) => setStockNote(e.target.value)} placeholder="Optional: who, where, why" /></Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setStockDialog(null)}>Cancel</Button>
            <Button variant="primary" disabled={stockSaving} onClick={saveStock}>Save</Button>
          </div>
        </div>
      </Drawer>

      <ConfirmDeleteDialog
        open={!!confirmDel}
        onCancel={() => setConfirmDel(null)}
        title={confirmDel?.laundry ? "Remove this laundry service" : "Remove this menu item"}
        message={confirmDel ? `${confirmDel.r.name} will be removed from the price list. This cannot be undone.` : ""}
        onConfirm={async () => {
          if (!confirmDel) return;
          const target = confirmDel;
          setConfirmDel(null);
          if (target.laundry) await removeService(target.r);
          else await removeItem(target.r);
        }}
      />
    </div>
  );
}
