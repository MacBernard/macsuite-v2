import { useCallback, useEffect, useState } from "react";
import {
  chargesSummary, laundryServiceAdd, laundryServiceDelete, laundryServicesList,
  laundryServiceUpdate, menuItemAdd, menuItemDelete, menuItemUpdate, menuItemsList,
} from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { Field, Input, Select } from "../components/ui/input";
import { canManageMenus } from "../lib/roles";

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

  // Management panel state (restaurant and bar share the menu commands with
  // the category fixed to this tab; laundry has its own three commands).
  const [itemName, setItemName] = useState("");
  const [itemGroup, setItemGroup] = useState("");
  const [itemPrice, setItemPrice] = useState("");
  const [itemReorder, setItemReorder] = useState("");
  const [itemTiers, setItemTiers] = useState<{ tier: string; price: string }[]>([]);
  const [editingItemId, setEditingItemId] = useState<string | null>(null);
  const [serviceName, setServiceName] = useState("");
  const [serviceKind, setServiceKind] = useState("Wash");
  const [servicePrice, setServicePrice] = useState("");
  const [editingServiceId, setEditingServiceId] = useState<string | null>(null);
  const [panelMsg, setPanelMsg] = useState("");
  const [panelErr, setPanelErr] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const s = (await chargesSummary(kind)) as Summary;
      setSummary(s);
      setItems(
        isLaundry
          ? (((await laundryServicesList()) as ItemRow[]) ?? [])
          : ((((await menuItemsList()) as ItemRow[]) ?? []).filter((i) => i.category === kind)),
      );
      setError("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [kind, isLaundry]);

  useEffect(() => { void load(); }, [load]);

  const clearForm = () => {
    setItemName(""); setItemGroup(""); setItemPrice(""); setItemReorder(""); setItemTiers([]);
    setEditingItemId(null); setServiceName(""); setServiceKind("Wash"); setServicePrice(""); setEditingServiceId(null);
  };

  const addTierRow = () => setItemTiers((rows) => [...rows, { tier: "", price: "" }]);
  const setTierRow = (i: number, key: "tier" | "price", v: string) =>
    setItemTiers((rows) => rows.map((r, j) => (j === i ? { ...r, [key]: v } : r)));
  const removeTierRow = (i: number) => setItemTiers((rows) => rows.filter((_, j) => j !== i));

  const saveItem = async () => {
    setPanelErr(""); setPanelMsg("");
    const amt = Number(itemPrice.replace(/[^0-9.]/g, ""));
    if (!itemName.trim()) { setPanelErr("Give the item a name"); return; }
    if (!(amt > 0)) { setPanelErr("Give the item's price in naira"); return; }
    const tiers = itemTiers
      .filter((t) => t.tier.trim())
      .map((t) => ({ tier: t.tier.trim(), priceKobo: Math.round(Number(t.price.replace(/[^0-9.]/g, "")) * 100) }));
    if (tiers.some((t) => !(t.priceKobo > 0))) { setPanelErr("Every tier needs a price in naira"); return; }
    const reorderLevel = Math.max(0, Math.round(Number(itemReorder.replace(/[^0-9]/g, "")) || 0));
    try {
      const payload = { name: itemName.trim(), category: kind, menuCategory: itemGroup.trim(), priceKobo: Math.round(amt * 100), reorderLevel, tiers };
      if (editingItemId) {
        await menuItemUpdate({ id: editingItemId, ...payload });
        setPanelMsg(`${itemName.trim()} updated`);
      } else {
        await menuItemAdd(payload);
        setPanelMsg(`${itemName.trim()} added to the menu`);
      }
      clearForm();
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
  };

  const openItemEdit = (r: ItemRow) => {
    setEditingItemId(r.id); setItemName(r.name); setItemGroup(r.menuCategory ?? ""); setItemPrice(String(r.priceKobo / 100));
    setItemReorder(r.reorderLevel ? String(r.reorderLevel) : "");
    setItemTiers((r.tiers ?? []).map((t) => ({ tier: t.tier, price: String(t.priceKobo / 100) })));
    setPanelMsg(""); setPanelErr("");
  };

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
    const amt = Number(servicePrice.replace(/[^0-9.]/g, ""));
    if (!serviceName.trim()) { setPanelErr("Give the laundry item a name"); return; }
    if (!(amt > 0)) { setPanelErr("Give the service price in naira"); return; }
    try {
      if (editingServiceId) {
        await laundryServiceUpdate({ id: editingServiceId, name: serviceName.trim(), service: serviceKind, priceKobo: Math.round(amt * 100) });
        setPanelMsg(`${serviceName.trim()} updated`);
      } else {
        await laundryServiceAdd({ name: serviceName.trim(), service: serviceKind, priceKobo: Math.round(amt * 100) });
        setPanelMsg(`${serviceName.trim()} added to the laundry price list`);
      }
      clearForm();
      await load();
    } catch (err) { setPanelErr(err instanceof Error ? err.message : String(err)); }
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
                    <Td>{naira(i.priceKobo)}</Td>
                    {manage ? (
                      <Td>
                        <div className="flex justify-end gap-3">
                          <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => (isLaundry ? openServiceEdit(i) : openItemEdit(i))}>Edit</button>
                          <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => (isLaundry ? removeService(i) : removeItem(i))}>Remove</button>
                        </div>
                      </Td>
                    ) : null}
                  </tr>
                ))}
                {items.length === 0 ? (
                  <tr><Td className="py-6 text-center text-muted" colSpan={manage ? (isLaundry ? 4 : 4) : (isLaundry ? 3 : 2)}>{labels.empty}</Td></tr>
                ) : null}
              </tbody>
            </DataTable>

            {manage ? (
              isLaundry ? (
                <div className="flex flex-wrap items-end gap-2">
                  <Field label="Laundry item"><Input value={serviceName} onChange={(e) => setServiceName(e.target.value)} placeholder="e.g. Shirt" className="w-44" /></Field>
                  <Field label="Service">
                    <Select value={serviceKind} onChange={(e) => setServiceKind(e.target.value)}>
                      <option>Wash</option>
                      <option>Iron</option>
                      <option>Wash &amp; Iron</option>
                      <option>Dry clean</option>
                    </Select>
                  </Field>
                  <Field label="Price per service"><Input value={servicePrice} onChange={(e) => setServicePrice(e.target.value)} placeholder="e.g. 500" className="w-28" /></Field>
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
                    <Field label="Item"><Input value={itemName} onChange={(e) => setItemName(e.target.value)} placeholder="e.g. Jollof rice" className="w-44" /></Field>
                    <Field label="Menu category">
                      <Input value={itemGroup} onChange={(e) => setItemGroup(e.target.value)} list={`${kind}-category-options`} placeholder="e.g. Main dish" className="w-36" />
                      <datalist id={`${kind}-category-options`}>
                        {[...new Set(items.filter((i) => (i.menuCategory ?? "").trim()).map((i) => (i.menuCategory ?? "").trim()))].map((c) => (
                          <option key={c} value={c} />
                        ))}
                      </datalist>
                    </Field>
                    <Field label="Price (naira)"><Input value={itemPrice} onChange={(e) => setItemPrice(e.target.value)} placeholder="e.g. 3500" className="w-28" /></Field>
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
                        <Field label="Tier name"><Input value={t.tier} onChange={(e) => setTierRow(i, "tier", e.target.value)} placeholder="e.g. Club Price" className="w-40" /></Field>
                        <Field label="Price (naira)"><Input value={t.price} onChange={(e) => setTierRow(i, "price", e.target.value)} placeholder="e.g. 3500" className="w-28" /></Field>
                        <Button variant="ghost" size="sm" onClick={() => removeTierRow(i)}>Remove</Button>
                      </div>
                    ))}
                  </div>
                </>
              )
            ) : null}
          </section>
        </>
      )}
    </div>
  );
}
