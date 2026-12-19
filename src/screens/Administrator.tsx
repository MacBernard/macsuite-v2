import { useCallback, useEffect, useState } from "react";
import { qtyToneClass } from "../lib/stock";
import { deploymentGet, deploymentSet, laundryServiceAdd, laundryServiceDelete, laundryServicesList, laundryServiceUpdate, licenseAccept, licenseGenerate, licensesList, menuItemAdd, menuItemDelete, menuItemUpdate, menuItemsList, stockEntryAdd, roomAdd, roomTypeAdd, roomTypeUpdate, roomUpdate, roomTypesList, roomsList, sessionUser, staffAdd, staffList, staffUpdate } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { ROLE_RANK, canManageRooms } from "../lib/roles";
import { DisciplinePanel } from "./Discipline";
import ConfirmDeleteDialog from "../components/ConfirmDeleteDialog";
import { allCategories, categoryOptionsFor } from "../lib/menuCategories";
import { parseNairaToKobo } from "../lib/money";

// Administrator (v1's Administration screen): the staff accounts, the rooms
// and rates, and the hotel's information. The Administrator and the Manager
// both manage accounts, but only an Administrator (or the Developer) may
// mint an Administrator, and only they add rooms or touch rates. Passwords
// are hashed server-side, so this screen never holds one.
const ROLES = ["Administrator", "Manager", "Accountant", "Reception", "Developer", "Housekeeping", "Waiter", "Cashier", "Bartender", "Laundry attendant"];

type StaffRow = { id: string; fullName: string; username: string; role: string };
type MenuItemRow = { id: string; name: string; category: string; menuCategory?: string; priceKobo: number; reorderLevel?: number; qty: number; tracked: boolean; tiers?: { tier: string; priceKobo: number }[] };
type LicenseRow = { id: string; code: string; modules: string; expiresAt: string; acceptedBy: string; acceptedAt: string; active: boolean };

// Benedict's correction item 7 (Dec 16 2026): features are licensed per
// module. Only the Developer generates a license code (the backend refuses
// everyone else); the Administrator or the Manager accepts a code by typing
// it in, and each licensed module activates from the accepted code.
const KNOWN_MODULES = ["accommodation", "restaurant", "bar", "laundry", "accounting", "smartDoors", "online"];
const MODULE_LABELS: Record<string, string> = {
  accommodation: "Accommodation", restaurant: "Restaurant", bar: "Bar", laundry: "Laundry", accounting: "Accounting", smartDoors: "Smart doors", online: "Online replication"
};
type LaundryRow = { id: string; name: string; service: string; priceKobo: number };

const emptyForm = (): { fullName: string; username: string; role: string; password: string } => ({
  fullName: "", username: "", role: "Reception", password: ""
});

export default function Administrator({ role, onOpenHotelDetails, features }: {
  role: string;
  onOpenHotelDetails: () => void;
  features: Record<string, boolean>;
}) {
  const [rows, setRows] = useState<StaffRow[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);
  const [openNew, setOpenNew] = useState(false);
  const [form, setForm] = useState(emptyForm);
  const [editing, setEditing] = useState<StaffRow | null>(null);
  const [editName, setEditName] = useState("");
  const [editRole, setEditRole] = useState("Reception");
  const [editPassword, setEditPassword] = useState("");
  // Correction list #9 item 1 (Benedict, Dec 18 2026): discipline and
  // tracking live here, one drawer per staff account; the sidebar tab is
  // gone. Everyone who can open Administration (manager and above) can use it.
  const [disciplineFor, setDisciplineFor] = useState<StaffRow | null>(null);
  const [confirmDeactivate, setConfirmDeactivate] = useState(false);
  // Stage 3a: the deployment settings, visible on this screen to the
  // Developer only. The mode the onboarding wizard chose shows here too, so
  // an upgrade from offline to online never needs a reinstall.
  const [deployment, setDeployment] = useState<{ mode: string; hosting: string; onlineLicensed: boolean; hostUrl: string; hasHostToken: boolean } | null>(null);
  const [depMode, setDepMode] = useState("offline");
  const [depHosting, setDepHosting] = useState("vps");
  const [depHostUrl, setDepHostUrl] = useState("");
  const [depHostToken, setDepHostToken] = useState("");
  const [depNotice, setDepNotice] = useState("");
  const [depError, setDepError] = useState("");
  // The strict privilege order: the dropdowns only offer roles at or below
  // the signed-in role, so a manager never sees Administrator or Developer
  // and an Administrator never sees Developer. The backend enforces the
  // same order on every account command.
  const actorRank = ROLE_RANK[role] ?? 0;
  const assignableRoles = ROLES.filter((r) => (ROLE_RANK[r] ?? 0) <= actorRank);
  const [types, setTypes] = useState<{ id: string; name: string; rate: number }[]>([]);
  const [hotelRooms, setHotelRooms] = useState<{ id: string; number: string; typeName: string; state: string }[]>([]);
  const [typeName, setTypeName] = useState("");
  const [typeRate, setTypeRate] = useState("");
  const [newRoomNumber, setNewRoomNumber] = useState("");
  const [newRoomType, setNewRoomType] = useState("");
  // Correction list #6 item 6: editing existing room types (name and rate)
  // and rooms (number and type), not only adding new ones.
  const [editingTypeId, setEditingTypeId] = useState<string | null>(null);
  const [editingRoomId, setEditingRoomId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    setNotice("");
    try {
      setRows((await staffList()) as unknown as StaffRow[]);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  // Stage 3a: the Developer reads the deployment settings on this screen.
  useEffect(() => {
    if (role !== "Developer") return;
    (async () => {
      try {
        const fresh = await deploymentGet();
        setDeployment(fresh);
        setDepMode(fresh.mode);
        setDepHosting(fresh.hosting);
        setDepHostUrl(fresh.hostUrl);
      } catch {
        // the card still renders with the defaults the backend reports
      }
    })();
  }, [role]);

  const saveDeployment = async () => {
    setDepError("");
    setDepNotice("");
    try {
      await deploymentSet({
        mode: depMode,
        hosting: depMode === "online" ? depHosting : "vps",
        hostUrl: depMode === "online" ? depHostUrl.trim() : undefined,
        hostToken: depHostToken.trim() || undefined
      });
      const fresh = (await deploymentGet()) as { mode: string; hosting: string; onlineLicensed: boolean; hostUrl: string; hasHostToken: boolean };
      setDeployment(fresh);
      setDepHostUrl(fresh.hostUrl);
      setDepHostToken("");
      setDepNotice("Deployment settings saved.");
    } catch (err) {
      setDepError(err instanceof Error ? err.message : String(err));
    }
  };


  useEffect(() => { load(); }, [load]);
  const loadRooms = useCallback(async () => {
    try {
      const t = (await roomTypesList()) as unknown as { id: string; name: string; rate: number }[];
      setTypes(t);
      const r = (await roomsList()) as unknown as { id: string; number: string; typeName: string; state: string }[];
      setHotelRooms(r);
      setNewRoomType((prev) => prev || (t[0]?.name ?? ""));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);
  useEffect(() => {
    if (canManageRooms(role)) loadRooms();
  }, [role, loadRooms]);

  const saveNew = async () => {
    setError("");
    setNotice("");
    try {
      const res = (await staffAdd({
        fullName: form.fullName, username: form.username, role: form.role, password: form.password
      })) as unknown as { username?: string };
      setOpenNew(false);
      setForm(emptyForm());
      setNotice(`Account created for ${res?.username ?? "the new staff member"}; they can sign in with the password you set`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const openEdit = (r: StaffRow) => {
    setEditing(r);
    setEditName(r.fullName);
    setEditRole(r.role);
    setEditPassword("");
    setConfirmDeactivate(false);
  };

  const saveEdit = async () => {
    if (!editing) return;
    setError("");
    setNotice("");
    try {
      await staffUpdate({
        id: editing.id, fullName: editName, role: editRole,
        ...(editPassword ? { password: editPassword } : {})
      });
      setEditing(null);
      setNotice(`${editName}'s account updated`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const deactivate = async () => {
    if (!editing) return;
    setError("");
    setNotice("");
    try {
      await staffUpdate({ id: editing.id, deactivate: true });
      setEditing(null);
      setNotice("Account deactivated; they can no longer sign in");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const saveNewType = async () => {
    const naira = parseNairaToKobo(typeRate);
    if (!typeName.trim()) { setError("Give the room type a name"); return; }
    if (naira === null || naira <= 0) { setError("Give the room type a rate in naira"); return; }
    try {
      if (editingTypeId) {
        await roomTypeUpdate({ id: editingTypeId, name: typeName.trim(), rateKobo: naira });
        setNotice(`Room type ${typeName.trim()} updated`);
        setEditingTypeId(null);
      } else {
        await roomTypeAdd(typeName.trim(), naira);
        setNotice(`Room type ${typeName.trim()} added`);
      }
      setTypeName("");
      setTypeRate("");
      await loadRooms();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const openTypeEdit = (t: { id: string; name: string; rate: number }) => {
    setEditingTypeId(t.id); setTypeName(t.name); setTypeRate(String(t.rate / 100));
    setNotice(""); setError("");
  };

  const saveNewRoom = async () => {
    if (!newRoomNumber.trim()) { setError("Give the room a number"); return; }
    if (!newRoomType) { setError("Pick the room's type"); return; }
    try {
      if (editingRoomId) {
        await roomUpdate({ id: editingRoomId, number: newRoomNumber.trim(), typeName: newRoomType });
        setNotice(`Room ${newRoomNumber.trim()} updated`);
        setEditingRoomId(null);
      } else {
        await roomAdd(newRoomNumber.trim(), newRoomType);
        setNotice(`Room ${newRoomNumber.trim()} added`);
      }
      setNewRoomNumber("");
      await loadRooms();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const openRoomEdit = (r: { id: string; number: string; typeName: string }) => {
    setEditingRoomId(r.id); setNewRoomNumber(r.number); setNewRoomType(r.typeName);
    setNotice(""); setError("");
  };

  // ---- Benedict's correction items 4 and 5 (Dec 16 2026): the restaurant
  // and bar menu and the laundry services with their prices. This screen
  // already opens only to the Administrator, the Manager and the Developer;
  // the backend enforces the same gate on every command. ----
  const [menuItems, setMenuItems] = useState<MenuItemRow[]>([]);
  // Item 7: the manager and above add stock straight on this page.
  const [stockItem, setStockItem] = useState<{ id: string; name: string } | null>(null);
  const [stockQty, setStockQty] = useState("");
  const [stockNote, setStockNote] = useState("");
  const [menuName, setMenuName] = useState("");
  const [menuCat, setMenuCat] = useState("restaurant");
  // Correction list #5 item 6: the menu category the POS picker groups by
  // (main dish, desserts, bitters, soft drinks, ...); empty = Products only.
  const [menuGroup, setMenuGroup] = useState("");
  const [menuPrice, setMenuPrice] = useState("");
  // Item 11: the reorder level behind the stock analysis and the optional
  // per-tier prices (Majestic's Club / Lounge / Joint), both managed here
  // with the item's base price.
  const [menuReorder, setMenuReorder] = useState("");
  // Correction list #7 item 7: the editor carries the quantity.
  const [menuQty, setMenuQty] = useState("");
  const [menuTiers, setMenuTiers] = useState<{ tier: string; price: string }[]>([]);
  const [editingMenuId, setEditingMenuId] = useState<string | null>(null);
  const [laundry, setLaundry] = useState<LaundryRow[]>([]);
  const [laundryName, setLaundryName] = useState("");
  const [laundryService, setLaundryService] = useState("Wash");
  const [laundryPrice, setLaundryPrice] = useState("");
  // Correction list #10 item 5 (Benedict, Dec 18 2026): each outlet's list
  // lives in its own tab — the restaurant menu under the Restaurant tab,
  // the bar menu under the Bar tab, laundry services under the Laundry tab
  // (stage B of correction list #6 built those panels). The Administrator
  // keeps a copy ONLY while the outlet's module is switched off and its own
  // tab is therefore not running; once the module is on, the tab owns the
  // list and this screen stops carrying it.
  const menuCats = (!features.restaurant ? ["restaurant"] : []).concat(!features.bar ? ["bar"] : []);
  const menuHomesMissing = menuCats.length > 0;
  const activeMenuCat = menuCats.includes(menuCat) ? menuCat : (menuCats[0] ?? "restaurant");
  const menuHeading = menuCats.length === 2 ? "Restaurant and bar menu" : menuCats[0] === "bar" ? "Bar menu" : "Restaurant menu";
  const visibleMenuItems = menuItems.filter((r) => (r.category === "bar" ? !features.bar : !features.restaurant));
  const showLaundryPanel = !features.laundry;
  const [editingLaundryId, setEditingLaundryId] = useState<string | null>(null);

  const loadMenu = useCallback(async () => {
    try { setMenuItems((await menuItemsList()) as MenuItemRow[]); } catch { /* the screen still opens */ }
  }, []);
  const saveStockIn = async () => {
    if (!stockItem) return;
    const n = Number.parseInt(stockQty, 10);
    if (!Number.isInteger(n) || n <= 0) return;
    try {
      await stockEntryAdd({ menuItemId: stockItem.id, qty: n, reason: "new_stock", note: stockNote });
      setStockItem(null);
      setStockQty("");
      setStockNote("");
      await loadMenu();
    } catch { setError("Adding that stock did not go through."); }
  };
  const saveStockInEnd = () => { void saveStockIn(); };
  const loadLaundry = useCallback(async () => {
    try { setLaundry((await laundryServicesList()) as LaundryRow[]); } catch { /* the screen still opens */ }
  }, []);
  useEffect(() => { loadMenu(); loadLaundry(); }, [loadMenu, loadLaundry]);

  const addTierRow = () => setMenuTiers((rows) => [...rows, { tier: "", price: "" }]);
  const setTierRow = (i: number, key: "tier" | "price", v: string) =>
    setMenuTiers((rows) => rows.map((r, j) => (j === i ? { ...r, [key]: v } : r)));
  const removeTierRow = (i: number) => setMenuTiers((rows) => rows.filter((_, j) => j !== i));

  const saveMenuItem = async () => {
    const amt = parseNairaToKobo(menuPrice);
    if (!menuName.trim()) { setError("Give the item a name"); return; }
    if (amt === null || amt <= 0) { setError("Give the item's price in naira"); return; }
    const tiers = menuTiers
      .filter((t) => t.tier.trim())
      .map((t) => ({ tier: t.tier.trim(), priceKobo: parseNairaToKobo(t.price) ?? 0 }));
    if (tiers.some((t) => !(t.priceKobo > 0))) { setError("Every tier needs a price in naira"); return; }
    const reorderLevel = Math.max(0, Math.round(Number(menuReorder.replace(/[^0-9]/g, "")) || 0));
    const qtyIn = menuQty.trim() === "" ? null : Number.parseInt(menuQty, 10);
    if (qtyIn !== null && (!Number.isInteger(qtyIn) || qtyIn < 0)) { setError("The quantity must be a whole number of units."); return; }
    try {
      const group = menuGroup.trim();
      if (editingMenuId) {
        await menuItemUpdate({ id: editingMenuId, name: menuName.trim(), category: menuCat, menuCategory: group, priceKobo: amt, reorderLevel, tiers, ...(qtyIn !== null ? { quantity: qtyIn } : {}) });
        setNotice("Menu item updated");
      } else {
        await menuItemAdd({ name: menuName.trim(), category: menuCat, menuCategory: group, priceKobo: amt, reorderLevel, tiers, ...(qtyIn !== null && qtyIn > 0 ? { openingQty: qtyIn } : {}) });
        setNotice(`${menuName.trim()} added to the menu`);
      }
      setEditingMenuId(null); setMenuName(""); setMenuCat("restaurant"); setMenuGroup(""); setMenuPrice(""); setMenuReorder(""); setMenuQty(""); setMenuTiers([]);
      await loadMenu();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  const openMenuEdit = (r: MenuItemRow) => {
    setEditingMenuId(r.id); setMenuName(r.name); setMenuCat(r.category); setMenuGroup(r.menuCategory ?? ""); setMenuPrice(String(r.priceKobo / 100));
    setMenuReorder(r.reorderLevel ? String(r.reorderLevel) : "");
    setMenuQty(r.tracked ? String(r.qty) : "");
    setMenuTiers((r.tiers ?? []).map((t) => ({ tier: t.tier, price: String(t.priceKobo / 100) })));
    setNotice(""); setError("");
  };

  // Benedict, Dec 19 2026: a Remove on a saved record confirms first.
  const [confirmDel, setConfirmDel] = useState<null | { kind: "menu"; r: MenuItemRow } | { kind: "laundry"; r: LaundryRow }>(null);

  const removeMenuItem = async (r: MenuItemRow) => {
    setError(""); setNotice("");
    try {
      await menuItemDelete(r.id);
      setNotice(`${r.name} removed from the menu`);
      if (editingMenuId === r.id) setEditingMenuId(null);
      await loadMenu();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  const saveLaundry = async () => {
    const amt = parseNairaToKobo(laundryPrice);
    if (!laundryName.trim()) { setError("Give the laundry item a name"); return; }
    if (amt === null || amt <= 0) { setError("Give the service price in naira"); return; }
    try {
      if (editingLaundryId) {
        await laundryServiceUpdate({ id: editingLaundryId, name: laundryName.trim(), service: laundryService, priceKobo: amt });
        setNotice("Laundry service updated");
      } else {
        await laundryServiceAdd({ name: laundryName.trim(), service: laundryService, priceKobo: amt });
        setNotice(`${laundryName.trim()} added to the laundry price list`);
      }
      setEditingLaundryId(null); setLaundryName(""); setLaundryService("Wash"); setLaundryPrice("");
      await loadLaundry();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  const openLaundryEdit = (r: LaundryRow) => {
    setEditingLaundryId(r.id); setLaundryName(r.name); setLaundryService(r.service || "Wash"); setLaundryPrice(String(r.priceKobo / 100));
    setNotice(""); setError("");
  };

  const removeLaundry = async (r: LaundryRow) => {
    setError(""); setNotice("");
    try {
      await laundryServiceDelete(r.id);
      setNotice(`${r.name} removed from the laundry price list`);
      if (editingLaundryId === r.id) setEditingLaundryId(null);
      await loadLaundry();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  // ---- Licensing (Benedict's correction item 7): the Developer generates
  // a code here and sends it to the hotel; the Administrator or the Manager
  // types it in to activate the licensed modules. ----
  const isDeveloper = role === "Developer";
  // Benedict, Dec 19 2026 (the receptionist warning): licensing is the
  // Developer's, the Administrator's and the Manager's business. Other roles
  // neither fetch the license list (the command would be refused and pop the
  // error banner) nor see the panel at all.
  const canSeeLicensing = role === "Developer" || role === "Administrator" || role === "Manager";
  const [licenses, setLicenses] = useState<LicenseRow[]>([]);
  const [acceptCode, setAcceptCode] = useState("");
  const [genModules, setGenModules] = useState<string[]>(["restaurant", "bar", "laundry"]);
  const [genExpiry, setGenExpiry] = useState("");
  const [generatedCode, setGeneratedCode] = useState("");

  const loadLicenses = useCallback(async () => {
    try { setLicenses((await licensesList()) as LicenseRow[]); } catch { /* the screen still opens */ }
  }, []);
  useEffect(() => {
    if (!canSeeLicensing) return;
    loadLicenses();
  }, [loadLicenses, role, canSeeLicensing]);

  const toggleGenModule = (m: string) =>
    setGenModules((prev) => (prev.includes(m) ? prev.filter((x) => x !== m) : [...prev, m]));

  const generateLicense = async () => {
    setError(""); setNotice(""); setGeneratedCode("");
    if (genModules.length === 0) { setError("Pick at least one module to license"); return; }
    try {
      const res = (await licenseGenerate({ modules: genModules, expiresAt: genExpiry.trim() })) as { code: string };
      setGeneratedCode(res.code ?? "");
      setNotice("License code generated. Copy it and send it to the hotel.");
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  const acceptLicense = async () => {
    setError(""); setNotice("");
    if (!acceptCode.trim()) { setError("Type the license code exactly as issued"); return; }
    try {
      const res = (await licenseAccept({ code: acceptCode.trim() })) as { modules?: string[] };
      setNotice(`License activated: ${(res.modules ?? []).join(", ")}`);
      setAcceptCode("");
      await loadLicenses();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}

      <div className="flex items-center justify-between">
        <div className="text-sm text-muted">Signed in as {sessionUser() || "the desk"} · passwords are hashed on the server and never shown again</div>
        <Button variant="primary" onClick={() => { setForm(emptyForm()); setOpenNew(true); }}>Add staff</Button>
      </div>

      <DataTable>
        <thead>
          <tr>
            <Th>Full name</Th>
            <Th>Username</Th>
            <Th>Role</Th>
            <Th></Th>
          </tr>
        </thead>
        <tbody>
          {rows.map(r => (
            <tr key={r.id}>
              <Td>{r.fullName}</Td>
              <Td>{r.username}</Td>
              <Td><Badge tone={r.role === "Administrator" || r.role === "Manager" ? "occupied" : "reserved"}>{r.role}</Badge></Td>
              <Td>
                <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openEdit(r)}>Edit</button>
                <button className="ml-3 text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => setDisciplineFor(r)}>Discipline</button>
              </Td>
            </tr>
          ))}
          {rows.length === 0 && !loading ? (
            <tr><Td className="py-8 text-center text-muted" colSpan={4}>No staff accounts yet</Td></tr>
          ) : null}
        </tbody>
      </DataTable>

      {canManageRooms(role) ? (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <div>
            <h2 className="text-sm font-semibold text-text">Rooms and rates</h2>
            <p className="text-xs text-muted">Only the Administrator adds rooms or changes rates; the manager runs the desk.</p>
          </div>
          <DataTable>
            <thead>
              <tr><Th>Room type</Th><Th>Rate per night</Th><Th>Rooms</Th><Th></Th></tr>
            </thead>
            <tbody>
              {types.map((t) => (
                <tr key={t.id}>
                  <Td>{t.name}</Td>
                  <Td>₦{(t.rate / 100).toLocaleString()}</Td>
                  <Td>{hotelRooms.filter((r) => r.typeName === t.name).length}</Td>
                  <Td><button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openTypeEdit(t)}>Edit</button></Td>
                </tr>
              ))}
              {types.length === 0 ? (
                <tr><Td className="py-6 text-center text-muted" colSpan={4}>No room types yet</Td></tr>
              ) : null}
            </tbody>
          </DataTable>
          <div className="flex flex-wrap items-end gap-2">
            <Field label="New room type" required><Input value={typeName} onChange={(e) => setTypeName(e.target.value)} placeholder="e.g. Executive Suite" className="w-44" /></Field>
            <Field label="Rate (naira, per night)" required><Input value={typeRate} onChange={(e) => setTypeRate(e.target.value)} placeholder="e.g. 25000" className="w-36" /></Field>
            {editingTypeId ? (
              <>
                <Button variant="primary" onClick={saveNewType}>Save changes</Button>
                <Button variant="ghost" onClick={() => { setEditingTypeId(null); setTypeName(""); setTypeRate(""); }}>Cancel edit</Button>
              </>
            ) : (
              <Button variant="primary" onClick={saveNewType}>Add room type</Button>
            )}
          </div>
          <DataTable>
            <thead>
              <tr><Th>Room</Th><Th>Type</Th><Th>State</Th><Th></Th></tr>
            </thead>
            <tbody>
              {hotelRooms.map((r) => (
                <tr key={r.id}>
                  <Td>{r.number}</Td>
                  <Td>{r.typeName}</Td>
                  <Td>{r.state}</Td>
                  <Td><button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openRoomEdit(r)}>Edit</button></Td>
                </tr>
              ))}
              {hotelRooms.length === 0 ? (
                <tr><Td className="py-6 text-center text-muted" colSpan={4}>No rooms yet</Td></tr>
              ) : null}
            </tbody>
          </DataTable>
          <div className="flex flex-wrap items-end gap-2">
            <Field label="New room" required><Input value={newRoomNumber} onChange={(e) => setNewRoomNumber(e.target.value)} placeholder="e.g. 101" className="w-28" /></Field>
            <Field label="Type" required>
              <Select value={newRoomType} onChange={(e) => setNewRoomType(e.target.value)}>
                {types.map((t) => <option key={t.id}>{t.name}</option>)}
              </Select>
            </Field>
            {editingRoomId ? (
              <>
                <Button variant="primary" onClick={saveNewRoom}>Save changes</Button>
                <Button variant="ghost" onClick={() => { setEditingRoomId(null); setNewRoomNumber(""); }}>Cancel edit</Button>
              </>
            ) : (
              <Button variant="primary" onClick={saveNewRoom}>Add room</Button>
            )}
          </div>
        </section>
      ) : null}

      {menuHomesMissing ? (
      <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div>
          <h2 className="text-sm font-semibold text-text">{menuHeading}</h2>
          <p className="text-xs text-muted">The pick-list the desk charges guests from. The Administrator, the Manager and the Developer keep it current. A module switched off keeps its list here; its own tab takes the list over the moment the module is on.</p>
        </div>
        <DataTable>
          <thead>
            <tr><Th>Item</Th><Th>Category</Th><Th>Price</Th><Th>In stock</Th><Th></Th></tr>
          </thead>
          <tbody>
            {visibleMenuItems.map((r) => (
              <tr key={r.id}>
                <Td>{r.name}{r.menuCategory ? <div className="text-[11px] text-muted">{r.menuCategory}</div> : null}</Td>
                <Td>{r.category === "bar" ? "Bar" : "Restaurant"}</Td>
                <Td>
                  ₦{(r.priceKobo / 100).toLocaleString()}
                  {r.tiers && r.tiers.length > 0 ? (
                    <div className="text-[11px] text-muted">
                      {r.tiers.map((t) => `${t.tier} ₦${(t.priceKobo / 100).toLocaleString()}`).join(" · ")}
                    </div>
                  ) : null}
                </Td>
                <Td>
                  {r.tracked ? <span className={qtyToneClass(r.qty)}>{r.qty}</span> : <span className="text-muted">—</span>}
                  <button className="ml-3 text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => { setStockItem({ id: r.id, name: r.name }); setStockQty(""); setStockNote(""); }}>Stock in</button>
                </Td>
                <Td>
                  <div className="flex justify-end gap-3">
                    <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openMenuEdit(r)}>Edit</button>
                    <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => setConfirmDel({ kind: "menu", r })}>Remove</button>
                  </div>
                </Td>
              </tr>
            ))}
            {visibleMenuItems.length === 0 ? (
              <tr><Td className="py-6 text-center text-muted" colSpan={5}>No menu items yet</Td></tr>
            ) : null}
          </tbody>
        </DataTable>
        <div className="flex flex-wrap items-end gap-2">
          <Field label="Item" required><Input value={menuName} onChange={(e) => setMenuName(e.target.value)} placeholder="e.g. Jollof rice" className="w-44" /></Field>
          <Field label="Category" required>
            <Select value={activeMenuCat} onChange={(e) => setMenuCat(e.target.value)}>
              {menuCats.map((c) => (
                <option key={c} value={c}>{c === "bar" ? "Bar" : "Restaurant"}</option>
              ))}
            </Select>
          </Field>
          <Field label="Menu category">
            <Select value={menuGroup} onChange={(e) => setMenuGroup(e.target.value)}>
              <option value="">No category</option>
              {categoryOptionsFor(activeMenuCat === "bar" ? "bar" : "restaurant").map((g) => (
                <optgroup key={g.group} label={g.group}>
                  {g.options.map((c) => (
                    <option key={c} value={c}>{c}</option>
                  ))}
                </optgroup>
              ))}
              {menuGroup.trim() && !allCategories(activeMenuCat === "bar" ? "bar" : "restaurant").includes(menuGroup.trim()) ? (
                <option value={menuGroup.trim()}>{menuGroup.trim()} (saved)</option>
              ) : null}
            </Select>
          </Field>
          <Field label="Price (naira)" required><Input value={menuPrice} onChange={(e) => setMenuPrice(e.target.value)} placeholder="e.g. 3500" className="w-28" /></Field>
          <Field label="Quantity in store"><Input value={menuQty} onChange={(e) => setMenuQty(e.target.value)} placeholder="e.g. 20" className="w-24" /></Field>
          <Field label="Reorder level"><Input value={menuReorder} onChange={(e) => setMenuReorder(e.target.value)} placeholder="e.g. 10" className="w-24" /></Field>
          {editingMenuId ? (
            <>
              <Button variant="primary" onClick={saveMenuItem}>Save changes</Button>
              <Button variant="ghost" onClick={() => { setEditingMenuId(null); setMenuName(""); setMenuCat("restaurant"); setMenuGroup(""); setMenuPrice(""); setMenuReorder(""); setMenuQty(""); setMenuTiers([]); }}>Cancel edit</Button>
            </>
          ) : (
            <Button variant="primary" onClick={saveMenuItem}>Add item</Button>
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
          {menuTiers.map((t, i) => (
            <div key={i} className="flex flex-wrap items-end gap-2">
              <Field label="Tier name" required><Input value={t.tier} onChange={(e) => setTierRow(i, "tier", e.target.value)} placeholder="e.g. Club Price" className="w-40" /></Field>
              <Field label="Price (naira)" required><Input value={t.price} onChange={(e) => setTierRow(i, "price", e.target.value)} placeholder="e.g. 3500" className="w-28" /></Field>
              <Button variant="ghost" size="sm" onClick={() => removeTierRow(i)}>Remove</Button>
            </div>
          ))}
        </div>
      </section>
      ) : null}

      {showLaundryPanel ? (
      <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div>
          <h2 className="text-sm font-semibold text-text">Laundry services</h2>
          <p className="text-xs text-muted">The hotel's wash-and-press price list. The Administrator, the Manager and the Developer keep it current. The list stays here while the Laundry module is switched off; the Laundry tab takes it over the moment the module is on.</p>
        </div>
        <DataTable>
          <thead>
            <tr><Th>Item</Th><Th>Service</Th><Th>Price</Th><Th></Th></tr>
          </thead>
          <tbody>
            {laundry.map((r) => (
              <tr key={r.id}>
                <Td>{r.name}</Td>
                <Td>{r.service}</Td>
                <Td>₦{(r.priceKobo / 100).toLocaleString()}</Td>
                <Td>
                  <div className="flex justify-end gap-3">
                    <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openLaundryEdit(r)}>Edit</button>
                    <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => setConfirmDel({ kind: "laundry", r })}>Remove</button>
                  </div>
                </Td>
              </tr>
            ))}
            {laundry.length === 0 ? (
              <tr><Td className="py-6 text-center text-muted" colSpan={4}>No laundry services yet</Td></tr>
            ) : null}
          </tbody>
        </DataTable>
        <div className="flex flex-wrap items-end gap-2">
          <Field label="Laundry item" required><Input value={laundryName} onChange={(e) => setLaundryName(e.target.value)} placeholder="e.g. Shirt" className="w-44" /></Field>
          <Field label="Service" required>
            <Select value={laundryService} onChange={(e) => setLaundryService(e.target.value)}>
              <option>Wash</option>
              <option>Iron</option>
              <option>Wash &amp; Iron</option>
              <option>Dry clean</option>
            </Select>
          </Field>
          <Field label="Price per service" required><Input value={laundryPrice} onChange={(e) => setLaundryPrice(e.target.value)} placeholder="e.g. 500" className="w-28" /></Field>
          {editingLaundryId ? (
            <>
              <Button variant="primary" onClick={saveLaundry}>Save changes</Button>
              <Button variant="ghost" onClick={() => { setEditingLaundryId(null); setLaundryName(""); setLaundryService("Wash"); setLaundryPrice(""); }}>Cancel edit</Button>
            </>
          ) : (
            <Button variant="primary" onClick={saveLaundry}>Add service</Button>
          )}
        </div>
      </section>
      ) : null}

      {canSeeLicensing && (
      <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div>
          <h2 className="text-sm font-semibold text-text">Licensing</h2>
          <p className="text-xs text-muted">Features are licensed per module. {isDeveloper ? "Generate a code for a hotel, then they accept it here." : "Type the code the Developer issued to activate the licensed modules."}</p>
        </div>

        {isDeveloper ? (
          <div className="space-y-2 rounded-[var(--radius-control)] border border-border p-3">
            <div className="text-xs font-medium text-muted">Generate a license code (Developer only)</div>
            <div className="flex flex-wrap gap-3">
              {KNOWN_MODULES.map((m) => (
                <label key={m} className="flex items-center gap-1.5 text-sm text-text">
                  <input type="checkbox" checked={genModules.includes(m)} onChange={() => toggleGenModule(m)} />
                  {MODULE_LABELS[m]}
                </label>
              ))}
            </div>
            <div className="flex flex-wrap items-end gap-2">
              <Field label="Expires (optional)"><Input type="date" value={genExpiry} onChange={(e) => setGenExpiry(e.target.value)} className="w-40" /></Field>
              <Button variant="primary" onClick={generateLicense}>Generate license code</Button>
            </div>
            {generatedCode ? (
              <div className="space-y-1">
                <div className="text-xs font-medium text-muted">The code (click to select, then copy)</div>
                <input
                  readOnly
                  value={generatedCode}
                  onClick={(e) => (e.target as HTMLInputElement).select()}
                  className="w-full rounded-[var(--radius-control)] border border-border bg-surface-2 px-2 py-1.5 font-mono text-xs text-text"
                />
              </div>
            ) : null}
          </div>
        ) : null}

        <div className="flex flex-wrap items-end gap-2">
          <Field label="License code" required><Input value={acceptCode} onChange={(e) => setAcceptCode(e.target.value)} placeholder="MS2:..." className="w-full max-w-md font-mono text-xs" /></Field>
          <Button variant="primary" onClick={acceptLicense}>Activate license</Button>
        </div>

        <DataTable>
          <thead>
            <tr><Th>Modules</Th><Th>Expires</Th><Th>Status</Th><Th>Accepted by</Th><Th>When</Th></tr>
          </thead>
          <tbody>
            {licenses.map((l) => (
              <tr key={l.id}>
                <Td>{l.modules.split(",").map((m) => MODULE_LABELS[m] ?? m).join(", ")}</Td>
                <Td>{l.expiresAt || "Perpetual"}</Td>
                <Td><Badge tone={l.active ? "occupied" : "reserved"}>{l.active ? "Active" : "Inactive"}</Badge></Td>
                <Td>{l.acceptedBy}</Td>
                <Td>{l.acceptedAt ? new Date(l.acceptedAt).toLocaleString("en-NG", { timeZone: "Africa/Lagos", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }) : ""}</Td>
              </tr>
            ))}
            {licenses.length === 0 ? (
              <tr><Td className="py-6 text-center text-muted" colSpan={5}>No licenses accepted yet</Td></tr>
            ) : null}
          </tbody>
        </DataTable>
      </section>
      )}

      {role === "Developer" && (
        <section className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Deployment</h2>
          <p className="text-xs text-muted">
            {deployment
              ? `Mode: ${deployment.mode === "online" ? "Offline + online replication" : "100% offline"}. Hosting: ${deployment.hosting === "shared" ? "the hotel's own shared hosting" : "central VPS"}. Online service: ${deployment.onlineLicensed ? "subscribed" : "not subscribed (activate an online license below)"}.`
              : "Loading…"}
          </p>
          <div className="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Field label="Mode">
              <Select value={depMode} onChange={(e) => setDepMode(e.target.value)}>
                <option value="offline">100% offline</option>
                <option value="online">Offline + online replication</option>
              </Select>
            </Field>
            <Field label="Hosting preference">
              <Select value={depHosting} onChange={(e) => setDepHosting(e.target.value)} disabled={depMode !== "online"}>
                <option value="vps">Central VPS (Developer's)</option>
                <option value="shared">The hotel's own shared hosting</option>
              </Select>
            </Field>
            <Field label="Sync server address">
              <Input value={depHostUrl} onChange={(e) => setDepHostUrl(e.target.value)} placeholder="https://sync.example.com" />
            </Field>
            <Field label={deployment?.hasHostToken ? "Access token (set; leave blank to keep)" : "Access token (optional)"}>
              <Input value={depHostToken} onChange={(e) => setDepHostToken(e.target.value)} />
            </Field>
          </div>
          {depError && <p className="mt-2 text-xs text-danger">{depError}</p>}
          {depNotice && <p className="mt-2 text-xs text-muted">{depNotice}</p>}
          <Button variant="primary" className="mt-3" onClick={saveDeployment}>Save deployment</Button>
        </section>
      )}

      <section className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold text-text">Hotel details</h2>
            <p className="text-xs text-muted">The letterhead, bank details and signature the invoices and reports print.</p>
          </div>
          <Button variant="primary" onClick={onOpenHotelDetails}>Open hotel details</Button>
        </div>
      </section>

      <Drawer open={!!stockItem} onOpenChange={(o) => { if (!o) setStockItem(null); }} title="Stock in" subtitle={stockItem?.name ?? ""} width="max-w-md">
        <div className="space-y-3">
          <Field label="Quantity" required>
            <Input value={stockQty} onChange={(e) => setStockQty(e.target.value)} placeholder="e.g. 12" />
          </Field>
          <Field label="Note">
            <Input value={stockNote} onChange={(e) => setStockNote(e.target.value)} placeholder="Optional: who, where, why" />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setStockItem(null)}>Cancel</Button>
            <Button variant="primary" onClick={saveStockInEnd}>Save</Button>
          </div>
        </div>
      </Drawer>
      <Drawer open={openNew} onOpenChange={setOpenNew} title="Add staff" subtitle="A new account for the hotel's system">
        <div className="space-y-3">
          <Field label="Full name" required><Input value={form.fullName} onChange={e => setForm(f => ({ ...f, fullName: e.target.value }))} placeholder="e.g. Hauwa Bala" /></Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Username" required><Input value={form.username} onChange={e => setForm(f => ({ ...f, username: e.target.value }))} placeholder="one word, no spaces" /></Field>
            <Field label="Role" required>
              <Select value={form.role} onChange={e => setForm(f => ({ ...f, role: e.target.value }))}>
                {assignableRoles.map(r => <option key={r}>{r}</option>)}
              </Select>
            </Field>
          </div>
          <Field label="Password" required hint="At least 6 characters; it is hashed on the server and never shown again">
            <Input type="password" value={form.password} onChange={e => setForm(f => ({ ...f, password: e.target.value }))} />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setOpenNew(false)}>Close</Button>
            <Button variant="primary" onClick={saveNew}>Save account</Button>
          </div>
        </div>
      </Drawer>

      <Drawer open={!!editing} onOpenChange={o => { if (!o) setEditing(null); }} title={`Edit ${editing?.fullName ?? ""}`} subtitle={editing ? `@${editing.username}` : ""}>
        <div className="space-y-3">
          <Field label="Full name" required><Input value={editName} onChange={e => setEditName(e.target.value)} /></Field>
          <Field label="Role" required>
            <Select value={editRole} onChange={e => setEditRole(e.target.value)}>
              {assignableRoles.map(r => <option key={r}>{r}</option>)}
            </Select>
          </Field>
          <Field label="New password" hint="Leave blank to keep the current password">
            <Input type="password" value={editPassword} onChange={e => setEditPassword(e.target.value)} />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setEditing(null)}>Close</Button>
            <Button variant="primary" onClick={saveEdit}>Save changes</Button>
          </div>
          {editing ? (
            <div className="border-t border-border pt-3">
              {confirmDeactivate ? (
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs text-danger">They will no longer be able to sign in.</span>
                  <div className="flex gap-2">
                    <Button variant="ghost" size="sm" onClick={() => setConfirmDeactivate(false)}>Keep account</Button>
                    <Button variant="danger" size="sm" onClick={deactivate}>Confirm deactivate</Button>
                  </div>
                </div>
              ) : (
                <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => setConfirmDeactivate(true)}>
                  Deactivate this account
                </button>
              )}
            </div>
          ) : null}
        </div>
      </Drawer>

      <Drawer
        open={!!disciplineFor}
        onOpenChange={(o) => { if (!o) setDisciplineFor(null); }}
        title="Discipline & tracking"
        subtitle={disciplineFor ? `${disciplineFor.fullName} · ${disciplineFor.role}` : ""}
        width="max-w-2xl"
      >
        {disciplineFor ? (
          <DisciplinePanel target={{ username: disciplineFor.username, fullName: disciplineFor.fullName }} />
        ) : null}
      </Drawer>

      <ConfirmDeleteDialog
        open={!!confirmDel}
        onCancel={() => setConfirmDel(null)}
        title={confirmDel?.kind === "laundry" ? "Remove this laundry service" : "Remove this menu item"}
        message={
          confirmDel
            ? `${confirmDel.r.name} will be removed from ${confirmDel.kind === "laundry" ? "the laundry price list" : "the menu"}. This cannot be undone.`
            : ""
        }
        onConfirm={async () => {
          if (!confirmDel) return;
          const target = confirmDel;
          setConfirmDel(null);
          if (target.kind === "menu") await removeMenuItem(target.r);
          else await removeLaundry(target.r);
        }}
      />
    </div>
  );
}
