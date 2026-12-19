import { useEffect, useRef, useState } from "react";
import { BAR_SEED, completeSetup, deploymentSet, deploymentUnlock, feedConfigSave, LAUNDRY_SEED, LOCK_VENDORS, lanJoinCodeGet, RESTAURANT_SEED, VERSION_LABEL } from "../api";
import ConnectToHost from "./ConnectToHost";
import { Button } from "../components/ui/button";
import { Field, Input, Select } from "../components/ui/input";
import { cn, toKobo } from "../lib/utils";
import { PRESETS, applyTheme, contrast, type Palette } from "../theme";
import { extractFromCanvas } from "../lib/logoColor";

const STEPS = ["Hotel identity", "Colours", "Features", "Rooms", "Starter menus", "Staff", "Finish"];

type RoomType = { name: string; rate: string };
type RoomRow = { number: string; typeName: string };
type StaffRow = { fullName: string; username: string; password: string; role: string };
type LaundryRow = { name: string; service: string; price: number };
type MenuRow = { name: string; price: number };

export default function SetupWizard({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  // Stage 2 (Benedict, Dec 18 2026): onboarding opens with the role
  // choice. The host runs the profiling wizard below and finishes it
  // holding the hotel's join code; a client never sees the wizard: it
  // finds the host on the network and connects with one tap, signing in
  // with the staff accounts that already live there. The online choice is
  // shown for what it is: dormant until the hotel subscribes and the
  // Developer configures hosting under Settings.
  const [phase, setPhase] = useState<"choose" | "host" | "client" | "online">("choose");
  const [joinCode, setJoinCode] = useState("");

  const [hotelName, setHotelName] = useState("");
  const [tagline, setTagline] = useState("");
  const [address, setAddress] = useState("");
  const [phone, setPhone] = useState("");
  const [email, setEmail] = useState("");
  const [bankName, setBankName] = useState("");
  const [bankAccountName, setBankAccountName] = useState("");
  const [bankAccountNumber, setBankAccountNumber] = useState("");
  const [logo, setLogo] = useState("");
  // The accent line colour, auto-read from the logo's primary colour
  // (Benedict, Dec 18 2026); the admin can still pick it by hand later.
  const [lhAccent, setLhAccent] = useState("");
  const logoInput = useRef<HTMLInputElement>(null);
  // The manager's signature and the hotel stamp are e-signature/e-stamp
  // images: uploaded at onboarding like the logo, stored on the profile.
  const [directorEmail, setDirectorEmail] = useState("");
  const [managerSignature, setManagerSignature] = useState("");
  const [hotelStamp, setHotelStamp] = useState("");
  const sigInput = useRef<HTMLInputElement>(null);
  const stampInput = useRef<HTMLInputElement>(null);

  const [features, setFeatures] = useState<Record<string, boolean>>({
    restaurant: false, laundry: false, accounting: false, smartDoors: false, mailer: false
  });
  const [lockVendor, setLockVendor] = useState("manual");

  const [roomTypes, setRoomTypes] = useState<RoomType[]>([{ name: "Standard", rate: "" }]);
  const [rooms, setRooms] = useState<RoomRow[]>([]);

  const [laundryItems, setLaundryItems] = useState<LaundryRow[]>(LAUNDRY_SEED.map(x => ({ ...x })));
  const [restaurantItems, setRestaurantItems] = useState<MenuRow[]>(RESTAURANT_SEED.map(x => ({ ...x })));
  const [barItems, setBarItems] = useState<MenuRow[]>(BAR_SEED.map(x => ({ ...x })));

  const [staff, setStaff] = useState<StaffRow[]>([{ fullName: "", username: "", password: "", role: "Administrator" }]);

  // Fresh installs start on the neutral MacSuite palette, never a client's
// colours (Benedict, Dec 19 2026): the palette saves on finish even when
// the Colours step is never visited, so a Cactus default would brand
// every other hotel green.
const [palette, setPaletteState] = useState<Palette>(PRESETS.macsuite);
  const setPalette = (p: Palette) => { setPaletteState(p); applyTheme(p, "system"); };
  useEffect(() => { if (step === 1) applyTheme(palette, "system"); }, [step]); // live preview on the Colours step
  // The host's join code, shown on the Ready step: issued from the hotel's
  // node id, so it is stable for the life of the installation.
  useEffect(() => {
    if (step !== 6 || joinCode) return;
    lanJoinCodeGet().then((r) => setJoinCode((r as { code?: string }).code ?? "")).catch(() => {});
  }, [step, joinCode]);
  // The hotel logo is stored as a data URL in the profile and rendered by
  // the login portal and every document's letterhead. It is downscaled to at
  // most 512px on the long edge so terminals load it instantly and the
  // database row stays small; transparency survives because PNG is kept.
  const pickImage = (file: File | undefined, label: string, apply: (dataUrl: string) => void, onCanvas?: (canvas: HTMLCanvasElement) => void) => {
    if (!file) return;
    if (!file.type.startsWith("image/")) { setError(`The ${label} must be an image file (PNG or JPG).`); return; }
    if (file.size > 4 * 1024 * 1024) { setError(`That image is too large. Choose a ${label} under 4 MB.`); return; }
    const reader = new FileReader();
    reader.onload = () => {
      const img = new Image();
      img.onload = () => {
        const max = 512;
        const scale = Math.min(1, max / Math.max(img.width, img.height));
        const w = Math.max(1, Math.round(img.width * scale));
        const h = Math.max(1, Math.round(img.height * scale));
        const canvas = document.createElement("canvas");
        canvas.width = w; canvas.height = h;
        const ctx = canvas.getContext("2d");
        if (!ctx) { setError("Could not read that image. Try a PNG or JPG."); return; }
        ctx.drawImage(img, 0, 0, w, h);
        if (onCanvas) onCanvas(canvas);
        apply(canvas.toDataURL(file.type === "image/jpeg" ? "image/jpeg" : "image/png", 0.92));
        setError("");
      };
      img.onerror = () => setError("Could not read that image. Try a PNG or JPG.");
      img.src = String(reader.result);
    };
    reader.readAsDataURL(file);
  };
  const pickLogo = (file: File | undefined) => pickImage(file, "logo", setLogo, (c) => setLhAccent(extractFromCanvas(c) ?? ""));

  const ink = contrast(palette.brand, "#FFFFFF") >= contrast(palette.brand, "#111111") ? "#FFFFFF" : "#111111";
  const contrastRatio = contrast(palette.brand, ink);
  const contrastOk = contrastRatio >= 4.5;

  const validate = (): string => {
    if (step === 0 && !hotelName.trim()) return "The hotel name is required.";
    if (step === 0 && directorEmail.trim() && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(directorEmail.trim()))
      return "The director email does not look right.";
    if (step === 2 && features.smartDoors && (!lockVendor || lockVendor === "manual"))
      return "Smart cards are enabled, so pick the lock vendor this hotel uses. Hotels without smart keys can leave smart cards unticked.";
    if (step === 3 && rooms.length === 0) return "Add at least one room.";
    if (step === 5) {
      const first = staff[0];
      if (!first.username.trim() || !first.password.trim()) return "The first account needs a username and password.";
    }
    return "";
  };

  // Stage 3a: the Developer's deployment choice, locked behind the master
  // password so only Benedict picks how this install behaves online.
  const [devUnlocked, setDevUnlocked] = useState(false);
  const [devPassword, setDevPassword] = useState("");
  // The payment feed (Benedict, Dec 17 2026): which provider this install
  // reads credits from. Saved through the Developer master password while
  // the wizard runs; Administration can change it after setup.
  const [feedProvider, setFeedProvider] = useState("none");
  const [feedApiKey, setFeedApiKey] = useState("");
  const [feedSecret, setFeedSecret] = useState("");
  const [feedMerchant, setFeedMerchant] = useState("");
  const [feedNote, setFeedNote] = useState("");
  const [devMode, setDevMode] = useState<"offline" | "online">("offline");
  const [devHosting, setDevHosting] = useState("vps");
  const [devHostUrl, setDevHostUrl] = useState("");
  const [devHostToken, setDevHostToken] = useState("");
  const [devError, setDevError] = useState("");

  const next = () => {
    const e = validate();
    if (e) { setError(e); return; }
    setError("");
    if (step === 4 && !features.restaurant && !features.laundry) { setStep(5); return; }
    setStep(step + 1);
  };
  const back = () => { setError(""); setStep(step - 1); };

  const unlockDeveloper = async () => {
    setDevError("");
    try {
      const res = (await deploymentUnlock(devPassword)) as { ok: boolean; error?: string };
      if (res.ok) setDevUnlocked(true);
      else setDevError(res.error ?? "That password did not unlock.");
    } catch (err) {
      setDevError(String(err));
    }
  };

  const finish = async () => {
    const e = validate();
    if (e) { setError(e); return; }
    setSaving(true);
    try {
      await completeSetup({
        profile: {
          hotelName, tagline, address, phone, email, logoDataUrl: logo || undefined, lhAccent: lhAccent || undefined,
          paletteBrand: palette.brand, paletteAccent: palette.accent, bankName, bankAccountName, bankAccountNumber,
          directorEmail: directorEmail.trim() || undefined,
          managerSignatureDataUrl: managerSignature || undefined,
          hotelStampDataUrl: hotelStamp || undefined
        },
        features: {
          accommodation: !!features.accommodation, bar: !!features.bar,
          restaurant: !!features.restaurant, laundry: !!features.laundry,
          smartDoors: !!features.smartDoors
        },
        lockVendor: features.smartDoors ? lockVendor : "manual",
        roomTypes: roomTypes.filter(t => t.name.trim()).map(t => ({ name: t.name.trim(), rateKobo: toKobo(t.rate || "0") })),
        rooms: rooms.filter(r => r.number.trim()),
        staff,
        laundryItems: features.laundry ? laundryItems : [],
        menuItems: features.restaurant
          ? [
              ...restaurantItems.map(x => ({ ...x, category: "restaurant" as const })),
              ...barItems.map(x => ({ ...x, category: "bar" as const }))
            ]
          : []
      });
      if (devUnlocked) {
        await deploymentSet({
          mode: devMode,
          hosting: devMode === "online" ? devHosting : "vps",
          hostUrl: devMode === "online" ? devHostUrl.trim() : undefined,
          hostToken: devHostToken.trim() || undefined,
          masterPassword: devPassword
        });
      }
      onDone();
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  };

  if (phase === "client") {
    return <ConnectToHost onDone={onDone} onBack={() => setPhase("choose")} />;
  }

  if (phase === "online") {
    return <ConnectToHost variant="cloud" onDone={onDone} onBack={() => setPhase("choose")} />;
  }

  if (phase === "choose") {
    return (
      <main className="flex min-h-screen items-center justify-center bg-background p-6">
        <div className="w-full max-w-2xl">
          <div className="mb-6 flex items-center gap-3">
            <img src="/macsuite-logo-s.png" alt="MacSuite logo" className="h-11 w-11" />
            <div>
              <div className="text-base font-semibold">MacSuite</div>
              <div className="text-xs text-muted">Setup</div>
            </div>
          </div>
          <div className="rounded-[var(--radius-card)] border border-border bg-surface p-6">
            <h1 className="text-2xl font-semibold text-text">How will this MacSuite run?</h1>
            <p className="mt-1 text-sm text-muted">
              One hotel, many computers: the data lives in one place, and every other computer connects to it. Setup happens once, on the computer that holds the data.
            </p>
            <div className="mt-6 grid gap-4 sm:grid-cols-2">
              <button
                onClick={() => setPhase("host")}
                className="rounded-[var(--radius-card)] border border-border bg-surface p-5 text-left transition-colors hover:border-brand"
              >
                <div className="text-sm font-semibold text-text">Offline: this computer is the host</div>
                <p className="mt-2 text-xs text-muted">
                  The hotel's data will live here. Run the full setup on this computer, then other computers on the premises network join it as clients.
                </p>
              </button>
              <button
                onClick={() => setPhase("client")}
                className="rounded-[var(--radius-card)] border border-border bg-surface p-5 text-left transition-colors hover:border-brand"
              >
                <div className="text-sm font-semibold text-text">Offline: this computer is a client</div>
                <p className="mt-2 text-xs text-muted">
                  Another computer here already runs MacSuite as the host. This computer finds it, connects with one tap and signs in with its staff accounts. Nothing is configured twice.
                </p>
              </button>
            </div>
            <div className="mt-4 rounded-[var(--radius-control)] border border-border bg-surface p-4">
              <div className="flex items-center justify-between gap-4">
                <div>
                  <div className="text-sm font-semibold text-text">Online</div>
                  <p className="mt-1 text-xs text-muted">
                    This computer keeps a full copy of the hotel's data and keeps it level with the hotel's mirror over the internet, working offline between syncs. The hosted mirror service itself arrives with the next stage; the join below already speaks to it.
                  </p>
                </div>
                <Button variant="ghost" onClick={() => setPhase("online")}>Join a mirror</Button>
              </div>
            </div>
          </div>
        </div>
      </main>
    );
  }

  return (
    <div className="flex min-h-screen">
      <aside className="hidden w-80 shrink-0 flex-col bg-brand-hover p-8 text-brand-ink md:flex">
        <div className="flex items-center gap-3">
          <img src="/macsuite-logo-s.png" alt="MacSuite logo" className="h-11 w-11" />
          <div>
            <div className="text-base font-semibold">MacSuite</div>
            <div className="text-[11px] text-brand-ink/60">{VERSION_LABEL}</div>
          </div>
        </div>
        <ol className="mt-10 space-y-1">
          {STEPS.map((label, i) => (
            <li key={label} className={cn(
              "flex items-center gap-3 rounded-[var(--radius-control)] px-3 py-2 text-sm",
              i === step ? "bg-surface-2 font-semibold text-brand-text" : i < step ? "text-brand-ink/80" : "text-brand-ink/45"
            )}>
              <span className={cn("flex h-6 w-6 items-center justify-center rounded-full text-xs",
                i === step ? "bg-brand text-brand-ink" : i < step ? "bg-ok text-brand-ink" : "bg-surface/10")}>
                {i < step ? "✓" : i + 1}
              </span>
              {label}
            </li>
          ))}
        </ol>
        <div className="mt-auto text-xs leading-5 text-brand-ink/50">
          Setup runs once on the server PC. Terminals inherit everything you choose here.
        </div>
      </aside>

      <main className="flex-1 overflow-y-auto bg-surface-2 p-8 lg:p-12">
        <div className="mx-auto max-w-2xl">
          {step === 0 && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Hotel identity</h2>
              <p className="mt-1 mb-6 text-sm text-muted">This branding carries into the login portal, every document and report.</p>
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <Field label="Hotel name" required><Input value={hotelName} onChange={e => setHotelName(e.target.value)} placeholder="e.g. Cactus Hotel Gombe" /></Field>
                <Field label="Tagline"><Input value={tagline} onChange={e => setTagline(e.target.value)} placeholder="Comfort, redefined" /></Field>
                <Field label="Address"><Input value={address} onChange={e => setAddress(e.target.value)} /></Field>
                <Field label="Phone"><Input value={phone} onChange={e => setPhone(e.target.value)} /></Field>
                <Field label="Email"><Input value={email} onChange={e => setEmail(e.target.value)} /></Field>
                {/* Bank details print on the guest invoice's payment section;
                    optional here, editable later from Hotel details. */}
                <Field label="Bank name (optional)"><Input value={bankName} onChange={e => setBankName(e.target.value)} placeholder="e.g. Moniepoint" /></Field>
                <Field label="Account name (optional)"><Input value={bankAccountName} onChange={e => setBankAccountName(e.target.value)} /></Field>
                <Field label="Account number (optional)"><Input value={bankAccountNumber} onChange={e => setBankAccountNumber(e.target.value)} /></Field>
                <Field label="Director email (optional)"><Input value={directorEmail} onChange={e => setDirectorEmail(e.target.value)} placeholder="director@hotel.com" /></Field>
              </div>
              <div className="mt-6 rounded-[var(--radius-card)] border border-border bg-surface p-4">
                <div className="flex items-start gap-4">
                  {logo ? (
                    <img src={logo} alt="Hotel logo preview" className="h-16 w-16 shrink-0 rounded-[var(--radius-sm)] border border-border bg-surface-2 object-contain p-1" />
                  ) : (
                    <span className="flex h-16 w-16 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border border-dashed border-border bg-surface-2 text-xs text-muted">Logo</span>
                  )}
                  <div className="min-w-0">
                    <p className="text-sm font-medium text-text">Hotel logo</p>
                    <p className="mt-0.5 text-xs text-muted">Appears on the login portal and on every printed document's letterhead. PNG or JPG, under 4 MB.</p>
                    <div className="mt-2 flex items-center gap-2">
                      <input ref={logoInput} type="file" accept="image/png,image/jpeg" className="hidden"
                        onChange={(e) => { pickLogo(e.target.files?.[0]); e.target.value = ""; }} />
                      <Button variant="ghost" size="sm" onClick={() => logoInput.current?.click()}>Upload logo</Button>
                      {logo && <Button variant="ghost" size="sm" onClick={() => setLogo("")}>Remove</Button>}
                    </div>
                  </div>
                </div>
              </div>

              <div className="mt-4 rounded-[var(--radius-card)] border border-border bg-surface p-4">
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  {([["managerSignature", "Manager's signature", sigInput, setManagerSignature, "E-signature image (PNG or JPG). It signs the hotel's documents.", "Signature"],
                     ["hotelStamp", "Hotel stamp", stampInput, setHotelStamp, "E-stamp image (PNG or JPG). It stamps the hotel's documents.", "Stamp"]] as const).map(([key, label, ref, setter, hint, box]) => (
                    <div key={key} className="flex items-start gap-4">
                      {(key === "managerSignature" ? managerSignature : hotelStamp) ? (
                        <img src={key === "managerSignature" ? managerSignature : hotelStamp} alt={`${label} preview`} className="h-16 w-16 shrink-0 rounded-[var(--radius-sm)] border border-border bg-surface-2 object-contain p-1" />
                      ) : (
                        <span className="flex h-16 w-16 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border border-dashed border-border bg-surface-2 text-center text-[10px] leading-tight text-muted">{box}</span>
                      )}
                      <div className="min-w-0">
                        <p className="text-sm font-medium text-text">{label}</p>
                        <p className="mt-0.5 text-xs text-muted">{hint}</p>
                        <div className="mt-2 flex items-center gap-2">
                          <input ref={ref} type="file" accept="image/png,image/jpeg" className="hidden"
                            onChange={(e) => { pickImage(e.target.files?.[0], key === "managerSignature" ? "signature" : "stamp", setter); e.target.value = ""; }} />
                          <Button variant="ghost" size="sm" onClick={() => ref.current?.click()}>Upload</Button>
                          {(key === "managerSignature" ? managerSignature : hotelStamp) &&
                            <Button variant="ghost" size="sm" onClick={() => setter("")}>Remove</Button>}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>

            </section>
          )}

          {step === 1 && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Colours</h2>
              <p className="mt-1 mb-6 text-sm text-muted">Pick this hotel's palette. Everything in the app derives from these two colours, and the preview here is live. The swatches show the chosen values themselves; that is the picker's job, not a component colour.</p>
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                {Object.entries(PRESETS).map(([key, p]) => (
                  <button key={key} type="button" onClick={() => setPalette(p)}
                    className={cn("rounded-[var(--radius-card)] border-2 p-3 text-left",
                      palette.brand.toLowerCase() === p.brand.toLowerCase() && palette.accent.toLowerCase() === p.accent.toLowerCase()
                        ? "border-brand" : "border-border bg-surface hover:border-brand/40")}>
                    <span className="flex gap-1.5">
                      <span className="h-9 w-9 rounded-[var(--radius-sm)]" style={{ background: p.brand }} />
                      <span className="h-9 w-9 rounded-[var(--radius-sm)]" style={{ background: p.accent }} />
                    </span>
                    <span className="mt-2 block text-sm font-medium capitalize text-text">{key}</span>
                  </button>
                ))}
              </div>
              <div className="mt-6 rounded-[var(--radius-card)] border border-border bg-surface p-4">
                <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
                  <label className="flex items-center gap-2 text-sm text-muted">
                    Brand colour
                    <input type="color" value={palette.brand} onChange={(e) => setPalette({ ...palette, brand: e.target.value })}
                      className="h-8 w-12 cursor-pointer rounded-[var(--radius-sm)] border border-border bg-surface" />
                  </label>
                  <label className="flex items-center gap-2 text-sm text-muted">
                    Accent colour
                    <input type="color" value={palette.accent} onChange={(e) => setPalette({ ...palette, accent: e.target.value })}
                      className="h-8 w-12 cursor-pointer rounded-[var(--radius-sm)] border border-border bg-surface" />
                  </label>
                  <Button variant="primary" size="sm">Preview button</Button>
                </div>
                <div className="mt-3 flex items-center gap-2 text-xs">
                  <span className={cn("rounded-[var(--radius-pill)] border px-2.5 py-0.5 font-medium",
                    contrastOk ? "border-ok/30 bg-ok/10 text-ok" : "border-danger/30 bg-danger/10 text-danger")}>
                    {contrastOk ? "Passes AA" : "Below AA"}
                  </span>
                  <span className="text-muted">
                    Button text contrast {contrastRatio.toFixed(2)}:1{contrastOk ? "" : " — lighten or darken the brand colour"}
                  </span>
                </div>
              </div>
            </section>
          )}

          {step === 2 && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Features for this hotel</h2>
              <p className="mt-1 mb-6 text-sm text-muted">Accommodation is always on. Anything left unticked never appears in the app.</p>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <label className="flex items-center gap-3 rounded-[var(--radius-control)] border border-border bg-surface px-4 py-3 text-sm opacity-60">
                  <input type="checkbox" checked disabled /> Accommodation (core)
                </label>
                {([["restaurant", "Restaurant / bar"], ["laundry", "Laundry"], ["accounting", "Accounting"], ["smartDoors", "Smart doors / keycards"], ["mailer", "Mailer"]] as const).map(([k, label]) => (
                  <label key={k} className="flex items-center gap-3 rounded-[var(--radius-control)] border border-border bg-surface px-4 py-3 text-sm hover:bg-brand-soft">
                    <input type="checkbox" checked={features[k]} onChange={e => setFeatures({ ...features, [k]: e.target.checked })} /> {label}
                  </label>
                ))}
              </div>
              {features.smartDoors && (
                <div className="mt-4 rounded-[var(--radius-card)] border border-border bg-surface p-4">
                  <Field label="Lock vendor (the SDK adapter this hotel uses)">
                    <Select value={lockVendor} onChange={e => setLockVendor(e.target.value)}>
                      {LOCK_VENDORS.map(v => <option key={v.id} value={v.id}>{v.label}</option>)}
                    </Select>
                  </Field>
                  <p className="mt-2 text-xs leading-5 text-muted">
                    With smart keys, check-in completes only after the key activates, and the key stops working at checkout time. Manual-key hotels check in without an activation step.
                  </p>
                </div>
              )}
            </section>
          )}

          {step === 3 && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Rooms</h2>
              <p className="mt-1 mb-6 text-sm text-muted">Define the room types with their VAT-inclusive rates, then list the rooms.</p>
              <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Room types</h3>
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

              <h3 className="mb-2 mt-6 text-xs font-semibold uppercase tracking-wider text-muted">Rooms</h3>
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

          {step === 4 && (features.restaurant || features.laundry) && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Starter menus</h2>
              <p className="mt-1 mb-6 text-sm text-muted">Seeded with common items and services. Adjust the names and rates now or later; the hotel can add and remove its own items anytime in the controls.</p>
              {features.restaurant && (
                <>
                  <h3 className="text-sm font-semibold uppercase tracking-wide text-muted">Restaurant menu</h3>
                  <div className="mt-2 space-y-2">
                    {restaurantItems.map((it, i) => (
                      <div className="flex gap-2" key={i}>
                        <Input value={it.name} onChange={e => setRestaurantItems(restaurantItems.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} />
                        <Input type="number" value={it.price} onChange={e => setRestaurantItems(restaurantItems.map((x, j) => j === i ? { ...x, price: Number(e.target.value) } : x))} className="max-w-32" />
                      </div>
                    ))}
                  </div>
                  <h3 className="mt-6 text-sm font-semibold uppercase tracking-wide text-muted">Bar menu</h3>
                  <div className="mt-2 space-y-2">
                    {barItems.map((it, i) => (
                      <div className="flex gap-2" key={i}>
                        <Input value={it.name} onChange={e => setBarItems(barItems.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} />
                        <Input type="number" value={it.price} onChange={e => setBarItems(barItems.map((x, j) => j === i ? { ...x, price: Number(e.target.value) } : x))} className="max-w-32" />
                      </div>
                    ))}
                  </div>
                </>
              )}
              {features.laundry && (
                <>
                  <h3 className={features.restaurant ? "mt-6 text-sm font-semibold uppercase tracking-wide text-muted" : "text-sm font-semibold uppercase tracking-wide text-muted"}>Laundry menu</h3>
                  <div className="mt-2 space-y-2">
                    {laundryItems.map((it, i) => (
                      <div className="flex gap-2" key={i}>
                        <Input value={it.name} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, name: e.target.value } : x))} />
                        <Input value={it.service} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, service: e.target.value } : x))} />
                        <Input type="number" value={it.price} onChange={e => setLaundryItems(laundryItems.map((x, j) => j === i ? { ...x, price: Number(e.target.value) } : x))} className="max-w-32" />
                      </div>
                    ))}
                  </div>
                </>
              )}
            </section>
          )}

          {step === 5 && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Staff accounts</h2>
              <p className="mt-1 mb-6 text-sm text-muted">The first account is the hotel's manager login. Passwords are stored salted and hashed.</p>
              <div className="space-y-2">
                {staff.map((s, i) => (
                  <div className="flex flex-wrap gap-2" key={i}>
                    <Input value={s.fullName} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, fullName: e.target.value } : x))} placeholder="Full name" className="max-w-44" />
                    <Input value={s.username} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, username: e.target.value } : x))} placeholder="Username" className="max-w-36" />
                    <Input type="password" value={s.password} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, password: e.target.value } : x))} placeholder="Password" className="max-w-36" />
                    <Select value={s.role} onChange={e => setStaff(staff.map((x, j) => j === i ? { ...x, role: e.target.value } : x))} className="max-w-36">
                      {["Administrator", "Manager", "Accountant", "Reception", "Developer", "Housekeeping", "Waiter", "Cashier", "Bartender", "Laundry attendant"].map(r => <option key={r}>{r}</option>)}
                    </Select>
                    {i > 0 && <Button variant="ghost" onClick={() => setStaff(staff.filter((_, j) => j !== i))}>Remove</Button>}
                  </div>
                ))}
                <Button variant="ghost" onClick={() => setStaff([...staff, { fullName: "", username: "", password: "", role: "Reception" }])}>+ Staff account</Button>
              </div>
            </section>
          )}

          {step === 6 && (
            <section>
              <h2 className="text-2xl font-semibold text-text">Ready</h2>
              <p className="mt-1 mb-6 text-sm text-muted">Review the summary, then finish. You can re-run this wizard from Administration later.</p>
              <div className="divide-y divide-border rounded-[var(--radius-card)] border border-border bg-surface">
                {([
                  ["Hotel", hotelName],
                  ["Hotel logo", logo ? "Set (appears on the login portal and every document)" : "Not set"],
                  ["Features", ["restaurant", "laundry", "accounting", "smartDoors", "mailer"].filter(f => features[f]).map(f => ({ restaurant: "Restaurant / bar", laundry: "Laundry", accounting: "Accounting", smartDoors: "Smart doors / keycards", mailer: "Mailer" }[f])).join(", ") || "Accommodation only"],
                  ["Lock vendor", LOCK_VENDORS.find(v => v.id === (features.smartDoors ? lockVendor : "manual"))?.label ?? ""],
                  ["Room types", roomTypes.filter(t => t.name.trim()).map(t => `${t.name} (₦${Number(t.rate || 0).toLocaleString()})`).join(", ")],
                  ["Rooms", String(rooms.filter(r => r.number.trim()).length)],
                  ["Staff accounts", String(staff.filter(s => s.username).length)],
                  ["Restaurant / bar menus", features.restaurant ? `${restaurantItems.length + barItems.length} seeded items` : "not selected"],
                  ["Laundry", features.laundry ? `${laundryItems.length} seeded items` : "not selected"]
                ] as const).map(([k, v]) => (
                  <div key={k} className="flex items-start justify-between gap-6 px-4 py-3 text-sm">
                    <span className="shrink-0 text-muted">{k}</span><span className="text-right font-medium text-text">{v}</span>
                  </div>
                ))}
              </div>
              {joinCode && (
                <div className="mt-4 rounded-[var(--radius-card)] border border-border bg-brand/5 p-4">
                  <p className="text-sm font-semibold text-text">Clients join with this code</p>
                  <p className="mt-1 text-2xl font-bold tracking-[0.25em] text-text">{joinCode}</p>
                  <p className="mt-1 text-xs text-muted">
                    Other computers on this network choose "client" at their own setup, find {hotelName || "this hotel"} by name and connect with one tap. The code is the fallback when the network hides the host; it stays under Settings, Network.
                  </p>
                </div>
              )}
              <div className="mt-4 rounded-[var(--radius-card)] border border-border bg-surface p-4">
                <p className="text-sm font-semibold text-text">Developer: deployment mode</p>
                <p className="text-xs text-muted">How this install behaves online. Locked to the Developer; changeable later in Administration.</p>
                {!devUnlocked ? (
                  <div className="mt-3 flex items-end gap-2">
                    <Field label="Developer master password" required>
                      <Input type="password" value={devPassword} onChange={(e) => setDevPassword(e.target.value)} />
                    </Field>
                    <Button variant="ghost" onClick={unlockDeveloper}>Unlock</Button>
                  </div>
                ) : (
                  <div className="mt-3 space-y-3">
                    <div className="flex flex-wrap gap-5 text-sm">
                      <label className="flex items-center gap-2">
                        <input type="radio" name="devMode" checked={devMode === "offline"} onChange={() => setDevMode("offline")} />
                        100% offline
                      </label>
                      <label className="flex items-center gap-2">
                        <input type="radio" name="devMode" checked={devMode === "online"} onChange={() => setDevMode("online")} />
                        Offline + online replication
                      </label>
                    </div>
                    {devMode === "online" && (
                      <div className="grid gap-3 sm:grid-cols-3">
                        <Field label="Hosting preference">
                          <Select value={devHosting} onChange={(e) => setDevHosting(e.target.value)}>
                            <option value="vps">Central VPS (Developer's)</option>
                            <option value="shared">The hotel's own shared hosting</option>
                          </Select>
                        </Field>
                        <Field label="Sync server address">
                          <Input value={devHostUrl} onChange={(e) => setDevHostUrl(e.target.value)} placeholder="https://sync.example.com" />
                        </Field>
                        <Field label="Access token (optional)">
                          <Input value={devHostToken} onChange={(e) => setDevHostToken(e.target.value)} />
                        </Field>
                      </div>
                    )}
                    {devMode === "online" && <p className="text-xs text-muted">The online side stays dormant until this hotel subscribes for the online service.</p>}
                    <div className="rounded-[var(--radius-control)] border border-border bg-surface p-3 space-y-2">
                      <p className="text-sm font-semibold text-text">Payment feed</p>
                      <p className="text-xs text-muted">Which provider reports payments the desk did not record. Money always waits in the payment inbox until a person matches it to a booking.</p>
                      <div className="grid gap-3 sm:grid-cols-2">
                        <Field label="Provider">
                          <Select value={feedProvider} onChange={(e) => setFeedProvider(e.target.value)}>
                            <option value="none">None for now</option>
                            <option value="mock">Demo feed (walk the flow)</option>
                            <option value="moniepoint">Moniepoint POS (live polling comes next)</option>
                            <option value="monnify">Monnify transfers (live polling comes next)</option>
                          </Select>
                        </Field>
                        {feedProvider === "moniepoint" && (
                          <Field label="Moniepoint merchant reference">
                            <Input value={feedMerchant} onChange={(e) => setFeedMerchant(e.target.value)} placeholder="e.g. CACTUS-GOMBE" />
                          </Field>
                        )}
                        {(feedProvider === "moniepoint" || feedProvider === "monnify") && (
                          <Field label="API key">
                            <Input type="password" value={feedApiKey} onChange={(e) => setFeedApiKey(e.target.value)} />
                          </Field>
                        )}
                        {feedProvider === "monnify" && (
                          <Field label="Monnify secret key">
                            <Input type="password" value={feedSecret} onChange={(e) => setFeedSecret(e.target.value)} />
                          </Field>
                        )}
                      </div>
                      {feedProvider !== "none" && (
                        <div className="flex items-center gap-2">
                          <Button variant="ghost" onClick={async () => {
                            try {
                              await feedConfigSave({ provider: feedProvider, mode: "manual", apiKey: feedApiKey, secretKey: feedSecret, merchantReference: feedMerchant, masterPassword: devPassword });
                              setFeedNote("Feed saved. The payment inbox can poll it after setup.");
                            } catch (e) {
                              setFeedNote(e instanceof Error ? e.message : String(e));
                            }
                          }}>Save feed</Button>
                          {feedNote && <span className="text-xs text-muted">{feedNote}</span>}
                        </div>
                      )}
                    </div>
                    {devError && <p className="text-xs text-danger">{devError}</p>}
                  </div>
                )}
              </div>
              {error && <p className="mt-4 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
              <Button size="lg" className="mt-6" onClick={finish} disabled={saving}>{saving ? "Saving…" : "Finish setup"}</Button>
            </section>
          )}

          {error && step !== 6 && <p className="mt-4 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

          <div className="mt-8 flex justify-between border-t border-border pt-5">
            {step > 0 ? (
              <Button variant="ghost" onClick={back}>Back</Button>
            ) : (
              <Button variant="ghost" onClick={() => setPhase("choose")}>Back</Button>
            )}
            {step < 6 && <Button onClick={next}>Continue</Button>}
          </div>
        </div>
      </main>
    </div>
  );
}
