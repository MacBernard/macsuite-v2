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
      <div className="login-card">
        <div className="login-band">
          <div className="brand-mark large">M</div>
          <div>
            <div className="brand-name">{hotelName || "MacSuite PMS"}</div>
            <div className="brand-sub">{VERSION_LABEL}</div>
          </div>
        </div>
        <form onSubmit={submit}>
          <label>Username<input autoFocus value={username} onChange={e => setUsername(e.target.value)} /></label>
          <label>Password<input type="password" value={password} onChange={e => setPassword(e.target.value)} /></label>
          {error && <div className="error">{error}</div>}
          <div className="login-actions">
            <button className="primary" type="submit" disabled={busy}>{busy ? "Checking…" : "Login"}</button>
            <button className="ghost" type="button" onClick={() => window.close()}>Exit</button>
          </div>
        </form>
      </div>
    </div>
  );
}
