// Hotel details: the standing way to correct the letterhead and bank details
// after setup, without re-running the wizard. These are the fields every
// printed document leads with (name, address, phone, email, logo via setup)
// plus the bank block the guest invoice prints.
import { useEffect, useState } from "react";
import { profileUpdate } from "../api";
import { Button } from "./ui/button";
import { Drawer } from "./ui/dialog";
import { Field, Input } from "./ui/input";
import type { Profile } from "../lib/types";

export default function HotelDetails({ profile, onSaved, onClose }: {
  profile: Profile; onSaved: (p: Profile) => void; onClose: () => void;
}) {
  const [form, setForm] = useState({
    hotelName: profile.hotelName, tagline: profile.tagline, address: profile.address,
    phone: profile.phone, email: profile.email,
    bankName: profile.bankName ?? "", bankAccountName: profile.bankAccountName ?? "",
    bankAccountNumber: profile.bankAccountNumber ?? "", rcNumber: profile.rcNumber ?? "",
    directorEmail: profile.directorEmail ?? "", managerSignature: profile.managerSignature ?? "",
    hotelStamp: profile.hotelStamp ?? ""
  });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setForm({
      hotelName: profile.hotelName, tagline: profile.tagline, address: profile.address,
      phone: profile.phone, email: profile.email,
      bankName: profile.bankName ?? "", bankAccountName: profile.bankAccountName ?? "",
      bankAccountNumber: profile.bankAccountNumber ?? "", rcNumber: profile.rcNumber ?? "",
      directorEmail: profile.directorEmail ?? "", managerSignature: profile.managerSignature ?? "",
      hotelStamp: profile.hotelStamp ?? ""
    });
  }, [profile]);

  const save = async () => {
    if (!form.hotelName.trim()) { setError("The hotel name is required."); return; }
    setBusy(true); setError("");
    try {
      await profileUpdate(form);
      onSaved({ ...profile, ...form });
      onClose();
    } catch (e) { setError(String(e)); } finally { setBusy(false); }
  };

  const set = (k: keyof typeof form) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm({ ...form, [k]: e.target.value });

  const pickImage = (file: File | undefined, label: string, apply: (dataUrl: string) => void) => {
    if (!file) return;
    if (!file.type.startsWith("image/")) { setError(`The ${label} must be an image file (PNG or JPG).`); return; }
    if (file.size > 4 * 1024 * 1024) { setError(`That image is too large. Choose a ${label} under 4 MB.`); return; }
    const reader = new FileReader();
    reader.onload = () => {
      const img = new Image();
      img.onload = () => {
        const max = 512;
        const scale = Math.min(1, max / Math.max(img.width, img.height));
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(img.width * scale));
        canvas.height = Math.max(1, Math.round(img.height * scale));
        const ctx = canvas.getContext("2d");
        if (!ctx) { setError("Could not read that image. Try a PNG or JPG."); return; }
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        apply(canvas.toDataURL(file.type === "image/jpeg" ? "image/jpeg" : "image/png", 0.92));
        setError("");
      };
      img.onerror = () => setError("Could not read that image. Try a PNG or JPG.");
      img.src = String(reader.result);
    };
    reader.readAsDataURL(file);
  };

  return (
    <Drawer open onOpenChange={o => !o && onClose()} title="Hotel details"
      subtitle="Letterhead and bank details on every document">
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
      <div className="grid grid-cols-2 gap-4">
        <Field label="Hotel name" required><Input value={form.hotelName} onChange={set("hotelName")} /></Field>
        <Field label="Tagline"><Input value={form.tagline} onChange={set("tagline")} /></Field>
        <Field label="Address"><Input value={form.address} onChange={set("address")} /></Field>
        <Field label="Phone"><Input value={form.phone} onChange={set("phone")} /></Field>
        <Field label="Email"><Input value={form.email} onChange={set("email")} /></Field>
        <Field label="RC number"><Input value={form.rcNumber} onChange={set("rcNumber")} placeholder="RC 1824470" /></Field>
        <Field label="Director email"><Input value={form.directorEmail} onChange={set("directorEmail")} placeholder="director@hotel.com" /></Field>
      </div>
      <h3 className="mb-2 mt-5 text-xs font-semibold uppercase tracking-wider text-muted">Manager's signature and hotel stamp</h3>
      <p className="mb-2 text-xs text-muted">E-signature and e-stamp images, uploaded here as PNG or JPG.</p>
      <div className="grid grid-cols-2 gap-4">
        <div>
          {form.managerSignature
            ? <img src={form.managerSignature} alt="Manager's signature preview" className="h-16 w-32 rounded-[var(--radius-sm)] border border-border bg-surface-2 object-contain p-1" />
            : <span className="flex h-16 w-32 items-center justify-center rounded-[var(--radius-sm)] border border-dashed border-border bg-surface-2 text-xs text-muted">Signature</span>}
          <div className="mt-2 flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={() => document.getElementById("sig-file-input")?.click()}>Upload signature</Button>
            {form.managerSignature && <Button variant="ghost" size="sm" onClick={() => setForm(f => ({ ...f, managerSignature: "" }))}>Remove</Button>}
          </div>
        </div>
        <div>
          {form.hotelStamp
            ? <img src={form.hotelStamp} alt="Hotel stamp preview" className="h-16 w-32 rounded-[var(--radius-sm)] border border-border bg-surface-2 object-contain p-1" />
            : <span className="flex h-16 w-32 items-center justify-center rounded-[var(--radius-sm)] border border-dashed border-border bg-surface-2 text-xs text-muted">Stamp</span>}
          <div className="mt-2 flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={() => document.getElementById("stamp-file-input")?.click()}>Upload stamp</Button>
            {form.hotelStamp && <Button variant="ghost" size="sm" onClick={() => setForm(f => ({ ...f, hotelStamp: "" }))}>Remove</Button>}
          </div>
        </div>
        <input id="sig-file-input" type="file" accept="image/png,image/jpeg" className="hidden"
          onChange={(e) => { pickImage(e.target.files?.[0], "signature", v => setForm(f => ({ ...f, managerSignature: v }))); e.target.value = ""; }} />
        <input id="stamp-file-input" type="file" accept="image/png,image/jpeg" className="hidden"
          onChange={(e) => { pickImage(e.target.files?.[0], "stamp", v => setForm(f => ({ ...f, hotelStamp: v }))); e.target.value = ""; }} />
      </div>

      <h3 className="mb-2 mt-5 text-xs font-semibold uppercase tracking-wider text-muted">Bank details (printed on the guest invoice)</h3>
      <div className="grid grid-cols-2 gap-4">
        <Field label="Bank name"><Input value={form.bankName} onChange={set("bankName")} /></Field>
        <Field label="Account name"><Input value={form.bankAccountName} onChange={set("bankAccountName")} /></Field>
        <Field label="Account number"><Input value={form.bankAccountNumber} onChange={set("bankAccountNumber")} /></Field>
      </div>
      <div className="mt-5 flex justify-end gap-2 border-t border-border pt-4">
        <Button variant="ghost" onClick={onClose}>Close</Button>
        <Button onClick={save} disabled={busy}>{busy ? "Saving…" : "Save details"}</Button>
      </div>
    </Drawer>
  );
}
