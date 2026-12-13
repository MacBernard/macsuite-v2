import { useState } from "react";
import { login, VERSION_LABEL } from "../api";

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
        <img src="/cactus-arch.png" className="login-art" alt="Cactus Hotels" />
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
          <img src="/macsuite-logo-s.png" className="foot-logo" alt="MacSuite PMS" />
          <span className="ms-mark">MacSuite <b>PMS</b></span>
          <button className="ghost" type="button" onClick={() => window.close()}>Exit</button>
        </div>
      </div>
    </div>
  );
}
