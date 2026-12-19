import { useEffect, useState } from "react";
import { login, profileGet, VERSION_LABEL } from "../api";
import { Button } from "../components/ui/button";
import { Field, Input } from "../components/ui/input";
import type { Profile } from "../lib/types";

export default function Login({ onSignedIn }: { onSignedIn: (hotelName: string, role: string, username: string) => void }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [profile, setProfile] = useState<Profile | null>(null);

  // The login portal carries the hotel's own identity. Logo and name come
  // straight from the customization profile set at first setup, so every
  // client sees their brand before anyone signs in; hotels that have not
  // uploaded a logo yet fall back to the MacSuite mark.
  useEffect(() => {
    (async () => {
      try { setProfile((await profileGet()) as Profile); } catch { /* first run: no profile yet */ }
    })();
  }, []);

  const hasLogo = !!profile?.logoDataUrl;
  const hotelLogo = hasLogo ? (profile?.logoDataUrl as string) : "/macsuite-logo-s.png";
  const hotelName = profile?.hotelName || "MacSuite";

  const submit = async () => {
    setError("");
    if (!username.trim() || !password) { setError("Enter your username and password."); return; }
    setBusy(true);
    try {
      const res = (await login(username.trim(), password)) as { ok?: boolean; error?: string; hotel_name?: string; role?: string };
      if (res.ok) onSignedIn(res.hotel_name ?? "", res.role ?? "", username.trim());
      else setError(res.error || "Incorrect username or password");
    } catch (e) { setError(String(e)); }
    setBusy(false);
  };

  return (
    <div className="grid min-h-screen grid-cols-1 lg:grid-cols-[1fr_1.15fr]">
      <div className="relative hidden flex-col justify-between overflow-hidden bg-brand-hover p-10 text-brand-ink lg:flex">
        <div className="flex items-center gap-3">
          <img src={hotelLogo} alt={hasLogo ? `${hotelName} logo` : "MacSuite logo"}
            className={hasLogo ? "h-16 w-16 rounded-[var(--radius-card)] bg-surface/95 object-contain p-1.5 shadow-sm" : "h-12 w-12"} />
          <div>
            <div className="text-lg font-semibold">{hotelName}</div>
            <div className="text-xs text-brand-ink/60">{hasLogo ? `Powered by MacSuite · ${VERSION_LABEL}` : VERSION_LABEL}</div>
          </div>
        </div>
        <div>
          <h1 className="max-w-md font-serif text-4xl font-medium leading-tight">Every stay, settled from one desk.</h1>
          <p className="mt-4 max-w-md text-sm leading-6 text-brand-ink/70">
            Offline-first hotel operations: the front desk keeps working even when the network does not, then everything reconciles.
          </p>
        </div>
        <div className="text-[11px] text-brand-ink/40">MacBernard Soft Solutions</div>
        {/* The watermark carries the hotel's own brand once set; a fresh
            install falls back to the neutral MacSuite mark, never another
            client's logo (Benedict, Dec 19 2026). */}
        <img src={hotelLogo} alt="" aria-hidden className="pointer-events-none absolute -bottom-10 -right-16 w-[26rem] opacity-[0.22]" />
      </div>

      <div className="flex items-center justify-center bg-surface-2 p-8">
        <form className="w-full max-w-sm" onSubmit={e => { e.preventDefault(); submit(); }}>
          <img src={hotelLogo} alt={hasLogo ? `${hotelName} logo` : "MacSuite logo"} className="mb-6 h-14 w-14 lg:hidden" />
          <h2 className="text-2xl font-semibold text-text">Sign in</h2>
          <p className="mt-1 mb-6 text-sm text-muted">Use your MacSuite staff account.</p>

          <div className="space-y-4">
            <Field label="Username" required>
              <Input value={username} onChange={e => setUsername(e.target.value)} autoFocus autoComplete="username" />
            </Field>
            <Field label="Password" required>
              <Input type="password" value={password} onChange={e => setPassword(e.target.value)} autoComplete="current-password" />
            </Field>
          </div>

          {error && <p className="mt-4 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

          <Button className="mt-6 w-full" disabled={busy} type="submit">{busy ? "Signing in…" : "Sign in"}</Button>
          <p className="mt-6 text-center text-[11px] text-muted">{hotelName} · {VERSION_LABEL}</p>
        </form>
      </div>
    </div>
  );
}
