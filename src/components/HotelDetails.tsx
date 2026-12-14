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
    bankAccountNumber: profile.bankAccountNumber ?? "", rcNumber: profile.rcNumber ?? ""
  });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setForm({
      hotelName: profile.hotelName, tagline: profile.tagline, address: profile.address,
      phone: profile.phone, email: profile.email,
      bankName: profile.bankName ?? "", bankAccountName: profile.bankAccountName ?? "",
      bankAccountNumber: profile.bankAccountNumber ?? "", rcNumber: profile.rcNumber ?? ""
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

  return (
    <Drawer open onOpenChange={o => !o && onClose()} title="Hotel details"
      subtitle="Letterhead and bank details on every document">
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
      <div className="grid grid-cols-2 gap-4">
        <Field label="Hotel name"><Input value={form.hotelName} onChange={set("hotelName")} /></Field>
        <Field label="Tagline"><Input value={form.tagline} onChange={set("tagline")} /></Field>
        <Field label="Address"><Input value={form.address} onChange={set("address")} /></Field>
        <Field label="Phone"><Input value={form.phone} onChange={set("phone")} /></Field>
        <Field label="Email"><Input value={form.email} onChange={set("email")} /></Field>
        <Field label="RC number"><Input value={form.rcNumber} onChange={set("rcNumber")} placeholder="RC 1824470" /></Field>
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
