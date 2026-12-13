import { useState } from "react";
import { login, VERSION_LABEL } from "../api";

function CactusArt() {
  return (
    <svg viewBox="0 0 420 540" className="login-art" role="img" aria-label="Cactus brand illustration">
      {/* arch outline */}
      <path d="M62 512 L62 218 A148 148 0 0 1 358 218 L358 512" fill="none" stroke="#1F3B2C" strokeWidth="11" strokeLinecap="square" />
      {/* sparkle star */}
      <path d="M296 128 l7 26 26 7 -26 7 -7 26 -7 -26 -26 -7 26 -7 z" fill="#C9A227" />
      {/* cactus trunk */}
      <rect x="196" y="252" width="56" height="238" rx="28" fill="#3F9142" />
      <line x1="212" y1="278" x2="212" y2="480" stroke="#2E6B31" strokeWidth="4" strokeLinecap="round" />
      <line x1="236" y1="278" x2="236" y2="480" stroke="#2E6B31" strokeWidth="4" strokeLinecap="round" />
      {/* left arm */}
      <path d="M196 352 h-52 a14 14 0 0 0 -14 14 v66 a16 16 0 0 0 32 0 v-40 h34 z" fill="#3F9142" />
      <line x1="148" y1="378" x2="148" y2="428" stroke="#2E6B31" strokeWidth="4" strokeLinecap="round" />
      {/* right arm */}
      <path d="M252 300 h46 a14 14 0 0 1 14 14 v84 a16 16 0 0 1 -32 0 v-64 h-28 z" fill="#3F9142" />
      <line x1="296" y1="330" x2="296" y2="392" stroke="#2E6B31" strokeWidth="4" strokeLinecap="round" />
      {/* agave leaves */}
      <g fill="#2E6B31">
        <path d="M118 492 l30 -6 8 12 z" />
        <path d="M124 484 l26 -16 10 10 z" />
        <path d="M140 478 l14 -26 10 8 z" />
        <path d="M116 496 l38 2 4 8 -42 2 z" />
      </g>
      {/* sand mound */}
      <ellipse cx="216" cy="498" rx="118" ry="17" fill="#C9A227" opacity="0.9" />
    </svg>
  );
}

export default function Login({ hotelName, onSuccess }: { hotelName: string; onSuccess: () => void }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      const res: any = await login(username.trim(), password);
      if (res.ok) onSuccess();
      else setError(res.error || "Login failed");
    } catch (err: any) {
      setError(String(err));
    }
    setBusy(false);
  };

  return (
    <div className="login-screen">
      <div className="login-art-panel">
        <CactusArt />
      </div>
      <div className="login-form-panel">
        <div className="login-head">
          <div className="login-title">{(hotelName || "MacSuite PMS").toUpperCase()}</div>
          <div className="login-kicker">LOGIN PORTAL</div>
          <div className="brand-sub">{VERSION_LABEL}</div>
        </div>
        <form onSubmit={submit}>
          <label>Username<input autoFocus value={username} onChange={e => setUsername(e.target.value)} /></label>
          <label>Password<input type="password" value={password} onChange={e => setPassword(e.target.value)} /></label>
          {error && <div className="error">{error}</div>}
          <button className="primary login-go" type="submit" disabled={busy}>{busy ? "Checking…" : "Login"}</button>
        </form>
        <div className="login-foot">
          <span className="ms-mark">MacSuite <b>PMS</b></span>
          <button className="ghost" type="button" onClick={() => window.close()}>Exit</button>
        </div>
      </div>
    </div>
  );
}
