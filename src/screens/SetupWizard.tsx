import { useState } from "react";
import { completeSetup, LAUNDRY_SEED, LOCK_VENDORS, VERSION_LABEL } from "../api";

const STEPS = ["Hotel identity", "Features", "Rooms", "Laundry", "Staff", "Finish"];

type RoomType = { name: string; rate: number };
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

  const [roomTypes, setRoomTypes] = useState<RoomType[]>([{ name: "Standard", rate: 0 }]);
  const [rooms, setRooms] = useState<RoomRow[]>([]);

  const [laundryItems, setLaundryItems] = useState<LaundryRow[]>(LAUNDRY_SEED.map(x => ({ ...x })));

  const [staff, setStaff] = useState<StaffRow[]>([{ fullName: "", username: "", password: "", role: "Developer" }]);

  const validate = (): string => {
    if (step === 0 && !hotelName.trim()) return "The hotel name is required.";
    if (step === 1 && features.smartDoors && !lockVendor) return "Pick the lock vendor or manual keys.";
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
        roomTypes,
        rooms,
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
    <div className="wizard-screen">
      <aside className="wizard-rail">
        <div className="brand">
          <img src="/macsuite-logo-s.png" className="app-logo" alt="MacSuite PMS" />
          <div>
            <div className="brand-name">MacSuite</div>
            <div className="brand-sub">{VERSION_LABEL}</div>
          </div>
        </div>
        <ol className="step-list">
          {STEPS.map((label, i) => (
            <li key={label} className={i === step ? "active" : i < step ? "done" : ""}>
              {i < step ? "✓ " : `${i + 1}. `}
              {label}
            </li>
          ))}
        </ol>
        <div className="rail-note">Setup runs once on the server PC. Terminals inherit everything you choose here.</div>
      </aside>

      <main className="wizard-main">
        {step === 0 && (
          <section>
            <h2>Hotel identity</h2>
            <p className="hint">This branding carries into the login portal, every document and report.</p>
            <div className="form-grid">
              <label>Hotel name<input value={hotelName} onChange={e => setHotelName(e.target.value)} placeholder="e.g. Cactus Hotel Gombe" /></label>
              <label>Tagline<input value={tagline} onChange={e => setTagline(e.target.value)} placeholder="Comfort, redefined" /></label>
              <label>Address<input value={address} onChange={e => setAddress(e.target.value)} /></label>
              <label>Phone<input value={phone} onChange={e => setPhone(e.target.value)} /></label>
              <label>Email<input value={email} onChange={e => setEmail(e.target.value)} /></label>
            </div>
          </section>
        )}

        {step === 1 && (
          <section>
            <h2>Features for this hotel</h2>
            <p className="hint">Accommodation is always on. Anything left unticked never appears in the app.</p>
            <div className="feature-grid">
              <label className="feature locked"><input type="checkbox" checked disabled /> Accommodation (core)</label>
              <label className="feature"><input type="checkbox" checked={features.restaurant} onChange={e => setFeatures({ ...features, restaurant: e.target.checked })} /> Restaurant / bar</label>
              <label className="feature"><input type="checkbox" checked={features.laundry} onChange={e => setFeatures({ ...features, laundry: e.target.checked })} /> Laundry</label>
              <label className="feature"><input type="checkbox" checked={features.accounting} onChange={e => setFeatures({ ...features, accounting: e.target.checked })} /> Accounting</label>
              <label className="feature"><input type="checkbox" checked={features.smartDoors} onChange={e => setFeatures({ ...features, smartDoors: e.target.checked })} /> Smart doors / keycards</label>
              <label className="feature"><input type="checkbox" checked={features.mailer} onChange={e => setFeatures({ ...features, mailer: e.target.checked })} /> Mailer</label>
            </div>
            {features.smartDoors && (
              <div className="vendor-pick">
                <label>Lock vendor (the SDK adapter this hotel uses)
                  <select value={lockVendor} onChange={e => setLockVendor(e.target.value)}>
                    {LOCK_VENDORS.map(v => <option key={v.id} value={v.id}>{v.label}</option>)}
                  </select>
                </label>
                <p className="hint">With smart keys, check-in completes only after the key activates, and the key stops working at checkout time. Manual-key hotels check in without an activation step.</p>
              </div>
            )}
          </section>
        )}

        {step === 2 && (
          <section>
            <h2>Rooms</h2>
            <p className="hint">Define the room types with their VAT-inclusive rates, then list the rooms.</p>
            <h3>Room types</h3>
            {roomTypes.map((t, i) => (
              <div className="row" key={i}>
                <input value={t.name} onChange={e => setRoomTypes(roomTypes.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} placeholder="Type name" />
                <input type="number" value={t.rate} onChange={e => setRoomTypes(roomTypes.map((x, j) => j === i ? { ...x, rate: Number(e.target.value) } : x))} placeholder="Rate" />
                <button className="ghost" onClick={() => setRoomTypes(roomTypes.filter((_, j) => j !== i))} disabled={roomTypes.length <= 1}>Remove</button>
              </div>
            ))}
            <button className="ghost" onClick={() => setRoomTypes([...roomTypes, { name: "", rate: 0 }])}>+ Room type</button>

            <h3>Rooms</h3>
            {rooms.map((r, i) => (
              <div className="row" key={i}>
                <input value={r.number} onChange={e => setRooms(rooms.map((x, j) => j === i ? { ...x, number: e.target.value } : x))} placeholder="Room number" />
                <select value={r.typeName} onChange={e => setRooms(rooms.map((x, j) => j === i ? { ...x, typeName: e.target.value } : x))}>
                  {roomTypes.map(t => <option key={t.name} value={t.name}>{t.name}</option>)}
                </select>
                <button className="ghost" onClick={() => setRooms(rooms.filter((_, j) => j !== i))}>Remove</button>
              </div>
            ))}
            <button className="ghost" onClick={() => setRooms([...rooms, { number: "", typeName: roomTypes[0]?.name || "Standard" }])}>+ Room</button>
          </section>
        )}

        {step === 3 && features.laundry && (
          <section>
            <h2>Laundry starter catalogue</h2>
            <p className="hint">Seeded with common items and services. Adjust the rates now or later; the hotel can add its own items anytime.</p>
            {laundryItems.map((it, i) => (
              <div className="row" key={i}>
                <input value={it.name} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} />
                <input value={it.service} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, service: e.target.value } : x))} />
                <input type="number" value={it.price} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, price: Number(e.target.value) } : x))} />
              </div>
            ))}
          </section>
        )}

        {step === 4 && (
          <section>
            <h2>Staff accounts</h2>
            <p className="hint">The first account is the developer/administrator login.</p>
            {staff.map((s, i) => (
              <div className="row" key={i}>
                <input value={s.fullName} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, fullName: e.target.value } : x))} placeholder="Full name" />
                <input value={s.username} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, username: e.target.value } : x))} placeholder="Username" />
                <input type="password" value={s.password} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, password: e.target.value } : x))} placeholder="Password" />
                <select value={s.role} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, role: e.target.value } : x))}>
                  {["Developer", "Manager", "Reception", "Accounting", "Restaurant", "Laundry"].map(r => <option key={r}>{r}</option>)}
                </select>
                {i > 0 && <button className="ghost" onClick={() => setStaff(staff.filter((_, j) => j !== i))}>Remove</button>}
              </div>
            ))}
            <button className="ghost" onClick={() => setStaff([...staff, { fullName: "", username: "", password: "", role: "Reception" }])}>+ Staff account</button>
          </section>
        )}

        {step === 5 && (
          <section>
            <h2>Ready</h2>
            <p className="hint">Review the summary, then finish. You can re-run this wizard from Administration later.</p>
            <div className="summary">
              <div><span>Hotel</span><b>{hotelName}</b></div>
              <div><span>Features</span><b>{["restaurant", "laundry", "accounting", "smartDoors", "mailer"].filter(f => features[f]).map(f => f).join(", ") || "Accommodation only"}</b></div>
              <div><span>Lock vendor</span><b>{LOCK_VENDORS.find(v => v.id === (features.smartDoors ? lockVendor : "manual"))?.label}</b></div>
              <div><span>Room types</span><b>{roomTypes.filter(t => t.name).map(t => `${t.name} (${t.rate})`).join(", ")}</b></div>
              <div><span>Rooms</span><b>{rooms.filter(r => r.number).length}</b></div>
              <div><span>Staff accounts</span><b>{staff.filter(s => s.username).length}</b></div>
              <div><span>Laundry</span><b>{features.laundry ? `${laundryItems.length} seeded items` : "not selected"}</b></div>
            </div>
            {error && <div className="error">{error}</div>}
            <button className="primary big" onClick={finish} disabled={saving}>{saving ? "Saving…" : "Finish setup"}</button>
          </section>
        )}

        {error && step !== 5 && <div className="error">{error}</div>}

        <div className="wizard-nav">
          {step > 0 && <button className="ghost" onClick={back}>Back</button>}
          {step < 5 && <button className="primary" onClick={next}>Continue</button>}
        </div>
      </main>
    </div>
  );
}
