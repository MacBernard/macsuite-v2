import { useState } from "react";
import { completeSetup, LAUNDRY_SEED, LOCK_VENDORS, VERSION_LABEL } from "../api";
import { Button } from "../components/ui/button";
import { Field, Input, Select } from "../components/ui/input";
import { cn, toKobo } from "../lib/utils";

const STEPS = ["Hotel identity", "Features", "Rooms", "Laundry", "Staff", "Finish"];

type RoomType = { name: string; rate: string };
type RoomRow = { number: string; typeName: string };
type StaffRow = { fullName: string; username: string; password: string; role: string };
type LaundryRow = { name: string; service: string; price: number };

export default function SetupWizard({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  const [hotelName, setHotelName] = useState("");
  const [tagline, setTagline] = useState("");
  const [address, setAddress] = useState("");
  const [phone, setPhone] = useState("");
  const [email, setEmail] = useState("");

  const [features, setFeatures] = useState<Record<string, boolean>>({
    restaurant: false, laundry: false, accounting: false, smartDoors: false, mailer: false
  });
  const [lockVendor, setLockVendor] = useState("manual");

  const [roomTypes, setRoomTypes] = useState<RoomType[]>([{ name: "Standard", rate: "" }]);
  const [rooms, setRooms] = useState<RoomRow[]>([]);

  const [laundryItems, setLaundryItems] = useState<LaundryRow[]>(LAUNDRY_SEED.map(x => ({ ...x })));

  const [staff, setStaff] = useState<StaffRow[]>([{ fullName: "", username: "", password: "", role: "Developer" }]);

  const validate = (): string => {
    if (step === 0 && !hotelName.trim()) return "The hotel name is required.";
    if (step === 1 && features.smartDoors && (!lockVendor || lockVendor === "manual"))
      return "Smart cards are enabled, so pick the lock vendor this hotel uses. Hotels without smart keys can leave smart cards unticked.";
    if (step === 2 && rooms.length === 0) return "Add at least one room.";
    if (step === 4) {
      const first = staff[0];
      if (!first.username.trim() || !first.password.trim()) return "The first account needs a username and password.";
    }
    return "";
  };

  const next = () => {
    const e = validate();
    if (e) { setError(e); return; }
    setError("");
    if (step === 3 && !features.laundry) { setStep(4); return; }
    setStep(step + 1);
  };
  const back = () => { setError(""); setStep(step - 1); };

  const finish = async () => {
    const e = validate();
    if (e) { setError(e); return; }
    setSaving(true);
    try {
      await completeSetup({
        profile: { hotelName, tagline, address, phone, email },
        features,
        lockVendor: features.smartDoors ? lockVendor : "manual",
        roomTypes: roomTypes.filter(t => t.name.trim()).map(t => ({ name: t.name.trim(), rateKobo: toKobo(t.rate || "0") })),
        rooms: rooms.filter(r => r.number.trim()),
        staff,
        laundryItems: features.laundry ? laundryItems : []
      });
      onDone();
    } catch (err: any) {
      setError(String(err));
      setSaving(false);
    }
  };

  return (
    <div className="flex min-h-screen">
      <aside className="hidden w-80 shrink-0 flex-col bg-brand-900 p-8 text-cream-100 md:flex">
        <div className="flex items-center gap-3">
          <img src="/macsuite-logo-s.png" alt="MacSuite logo" className="h-11 w-11" />
          <div>
            <div className="text-base font-semibold">MacSuite</div>
            <div className="text-[11px] text-cream-100/60">{VERSION_LABEL}</div>
          </div>
        </div>
        <ol className="mt-10 space-y-1">
          {STEPS.map((label, i) => (
            <li key={label} className={cn(
              "flex items-center gap-3 rounded-[var(--radius-control)] px-3 py-2 text-sm",
              i === step ? "bg-cream-50 font-semibold text-brand-900" : i < step ? "text-cream-100/80" : "text-cream-100/45"
            )}>
              <span className={cn("flex h-6 w-6 items-center justify-center rounded-full text-xs",
                i === step ? "bg-brand-700 text-cream-50" : i < step ? "bg-ok/70 text-white" : "bg-white/10")}>
                {i < step ? "✓" : i + 1}
              </span>
              {label}
            </li>
          ))}
        </ol>
        <div className="mt-auto text-xs leading-5 text-cream-100/50">
          Setup runs once on the server PC. Terminals inherit everything you choose here.
        </div>
      </aside>

      <main className="flex-1 overflow-y-auto bg-cream-50 p-8 lg:p-12">
        <div className="mx-auto max-w-2xl">
          {step === 0 && (
            <section>
              <h2 className="text-2xl font-semibold text-ink-900">Hotel identity</h2>
              <p className="mt-1 mb-6 text-sm text-ink-600">This branding carries into the login portal, every document and report.</p>
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <Field label="Hotel name"><Input value={hotelName} onChange={e => setHotelName(e.target.value)} placeholder="e.g. Cactus Hotel Gombe" /></Field>
                <Field label="Tagline"><Input value={tagline} onChange={e => setTagline(e.target.value)} placeholder="Comfort, redefined" /></Field>
                <Field label="Address"><Input value={address} onChange={e => setAddress(e.target.value)} /></Field>
                <Field label="Phone"><Input value={phone} onChange={e => setPhone(e.target.value)} /></Field>
                <Field label="Email"><Input value={email} onChange={e => setEmail(e.target.value)} /></Field>
              </div>
            </section>
          )}

          {step === 1 && (
            <section>
              <h2 className="text-2xl font-semibold text-ink-900">Features for this hotel</h2>
              <p className="mt-1 mb-6 text-sm text-ink-600">Accommodation is always on. Anything left unticked never appears in the app.</p>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <label className="flex items-center gap-3 rounded-[var(--radius-control)] border border-line bg-cream-100 px-4 py-3 text-sm opacity-60">
                  <input type="checkbox" checked disabled /> Accommodation (core)
                </label>
                {([["restaurant", "Restaurant / bar"], ["laundry", "Laundry"], ["accounting", "Accounting"], ["smartDoors", "Smart doors / keycards"], ["mailer", "Mailer"]] as const).map(([k, label]) => (
                  <label key={k} className="flex items-center gap-3 rounded-[var(--radius-control)] border border-line bg-cream-100 px-4 py-3 text-sm hover:bg-brand-100/40">
                    <input type="checkbox" checked={features[k]} onChange={e => setFeatures({ ...features, [k]: e.target.checked })} /> {label}
                  </label>
                ))}
              </div>
              {features.smartDoors && (
                <div className="mt-4 rounded-[var(--radius-card)] border border-line bg-cream-100 p-4">
                  <Field label="Lock vendor (the SDK adapter this hotel uses)">
                    <Select value={lockVendor} onChange={e => setLockVendor(e.target.value)}>
                      {LOCK_VENDORS.map(v => <option key={v.id} value={v.id}>{v.label}</option>)}
                    </Select>
                  </Field>
                  <p className="mt-2 text-xs leading-5 text-ink-600">
                    With smart keys, check-in completes only after the key activates, and the key stops working at checkout time. Manual-key hotels check in without an activation step.
                  </p>
                </div>
              )}
            </section>
          )}

          {step === 2 && (
            <section>
              <h2 className="text-2xl font-semibold text-ink-900">Rooms</h2>
              <p className="mt-1 mb-6 text-sm text-ink-600">Define the room types with their VAT-inclusive rates, then list the rooms.</p>
              <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-ink-600">Room types</h3>
              <div className="space-y-2">
                {roomTypes.map((t, i) => (
                  <div className="flex gap-2" key={i}>
                    <Input value={t.name} onChange={e => setRoomTypes(roomTypes.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} placeholder="Type name" />
                    <Input type="number" value={t.rate} onChange={e => setRoomTypes(roomTypes.map((x, j) => j === i ? { ...x, rate: e.target.value } : x))} placeholder="Rate per night (₦)" className="max-w-40" />
                    <Button variant="ghost" onClick={() => setRoomTypes(roomTypes.filter((_, j) => j !== i))} disabled={roomTypes.length <= 1}>Remove</Button>
                  </div>
                ))}
                <Button variant="ghost" onClick={() => setRoomTypes([...roomTypes, { name: "", rate: "" }])}>+ Room type</Button>
              </div>

              <h3 className="mb-2 mt-6 text-xs font-semibold uppercase tracking-wider text-ink-600">Rooms</h3>
              <div className="space-y-2">
                {rooms.map((r, i) => (
                  <div className="flex gap-2" key={i}>
                    <Input value={r.number} onChange={e => setRooms(rooms.map((x, j) => j === i ? { ...x, number: e.target.value } : x))} placeholder="Room number" />
                    <Select value={r.typeName} onChange={e => setRooms(rooms.map((x, j) => j === i ? { ...x, typeName: e.target.value } : x))}>
                      {roomTypes.map(t => <option key={t.name} value={t.name}>{t.name}</option>)}
                    </Select>
                    <Button variant="ghost" onClick={() => setRooms(rooms.filter((_, j) => j !== i))}>Remove</Button>
                  </div>
                ))}
                <Button variant="ghost" onClick={() => setRooms([...rooms, { number: "", typeName: roomTypes[0]?.name || "Standard" }])}>+ Room</Button>
              </div>
            </section>
          )}

          {step === 3 && features.laundry && (
            <section>
              <h2 className="text-2xl font-semibold text-ink-900">Laundry starter catalogue</h2>
              <p className="mt-1 mb-6 text-sm text-ink-600">Seeded with common items and services. Adjust the rates now or later; the hotel can add its own items anytime.</p>
              <div className="space-y-2">
                {laundryItems.map((it, i) => (
                  <div className="flex gap-2" key={i}>
                    <Input value={it.name} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} />
                    <Input value={it.service} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, service: e.target.value } : x))} />
                    <Input type="number" value={it.price} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, price: Number(e.target.value) } : x))} className="max-w-32" />
                  </div>
                ))}
              </div>
            </section>
          )}

          {step === 4 && (
            <section>
              <h2 className="text-2xl font-semibold text-ink-900">Staff accounts</h2>
              <p className="mt-1 mb-6 text-sm text-ink-600">The first account is the developer/administrator login. Passwords are stored salted and hashed.</p>
              <div className="space-y-2">
                {staff.map((s, i) => (
                  <div className="flex flex-wrap gap-2" key={i}>
                    <Input value={s.fullName} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, fullName: e.target.value } : x))} placeholder="Full name" className="max-w-44" />
                    <Input value={s.username} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, username: e.target.value } : x))} placeholder="Username" className="max-w-36" />
                    <Input type="password" value={s.password} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, password: e.target.value } : x))} placeholder="Password" className="max-w-36" />
                    <Select value={s.role} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, role: e.target.value } : x))} className="max-w-36">
                      {["Developer", "Manager", "Reception", "Accounting", "Restaurant", "Laundry"].map(r => <option key={r}>{r}</option>)}
                    </Select>
                    {i > 0 && <Button variant="ghost" onClick={() => setStaff(staff.filter((_, j) => j !== i))}>Remove</Button>}
                  </div>
                ))}
                <Button variant="ghost" onClick={() => setStaff([...staff, { fullName: "", username: "", password: "", role: "Reception" }])}>+ Staff account</Button>
              </div>
            </section>
          )}

          {step === 5 && (
            <section>
              <h2 className="text-2xl font-semibold text-ink-900">Ready</h2>
              <p className="mt-1 mb-6 text-sm text-ink-600">Review the summary, then finish. You can re-run this wizard from Administration later.</p>
              <div className="divide-y divide-line rounded-[var(--radius-card)] border border-line bg-cream-100">
                {([
                  ["Hotel", hotelName],
                  ["Features", ["restaurant", "laundry", "accounting", "smartDoors", "mailer"].filter(f => features[f]).map(f => ({ restaurant: "Restaurant / bar", laundry: "Laundry", accounting: "Accounting", smartDoors: "Smart doors / keycards", mailer: "Mailer" }[f])).join(", ") || "Accommodation only"],
                  ["Lock vendor", LOCK_VENDORS.find(v => v.id === (features.smartDoors ? lockVendor : "manual"))?.label ?? ""],
                  ["Room types", roomTypes.filter(t => t.name.trim()).map(t => `${t.name} (₦${Number(t.rate || 0).toLocaleString()})`).join(", ")],
                  ["Rooms", String(rooms.filter(r => r.number.trim()).length)],
                  ["Staff accounts", String(staff.filter(s => s.username).length)],
                  ["Laundry", features.laundry ? `${laundryItems.length} seeded items` : "not selected"]
                ] as const).map(([k, v]) => (
                  <div key={k} className="flex items-start justify-between gap-6 px-4 py-3 text-sm">
                    <span className="shrink-0 text-ink-600">{k}</span><span className="text-right font-medium text-ink-900">{v}</span>
                  </div>
                ))}
              </div>
              {error && <p className="mt-4 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
              <Button size="lg" className="mt-6" onClick={finish} disabled={saving}>{saving ? "Saving…" : "Finish setup"}</Button>
            </section>
          )}

          {error && step !== 5 && <p className="mt-4 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

          <div className="mt-8 flex justify-between border-t border-line pt-5">
            {step > 0 ? <Button variant="ghost" onClick={back}>Back</Button> : <span />}
            {step < 5 && <Button onClick={next}>Continue</Button>}
          </div>
        </div>
      </main>
    </div>
  );
}
