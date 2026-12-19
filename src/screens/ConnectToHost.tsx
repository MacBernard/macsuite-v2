// LAN stages 2 and 3 (Benedict, Dec 18 2026): the client machine's
// onboarding. The LAN variant replaces the setup wizard on a machine that
// chose "client": it finds the host on the premises network and connects
// with one tap. The cloud variant serves the online choice: it joins the
// hotel's mirror by address, pulls a full copy of the data and keeps it
// level from then on. Nothing about the hotel is configured twice; the
// staff accounts that live on the host or the mirror are the ones this
// machine signs in with.
import { useCallback, useEffect, useState } from "react";
import { lanClientConnect, lanDiscover, lanOnlineJoin, type LanDiscovered } from "../api";
import { Button } from "../components/ui/button";
import { Field, Input } from "../components/ui/input";

export default function ConnectToHost({ onDone, onBack, variant = "lan" }: { onDone: () => void; onBack: () => void; variant?: "lan" | "cloud" }) {
  const [found, setFound] = useState<LanDiscovered[]>([]);
  const [scanning, setScanning] = useState(true);
  const [connecting, setConnecting] = useState("");
  const [error, setError] = useState("");
  const [manual, setManual] = useState(false);
  const [addr, setAddr] = useState("");
  const [code, setCode] = useState("");

  const scan = useCallback(async () => {
    setScanning(true);
    setError("");
    setFound([]);
    try {
      setFound(await lanDiscover());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setScanning(false);
  }, []);
  useEffect(() => {
    if (variant === "lan") scan();
  }, [scan, variant]);

  const connect = async (host: { addr: string; port: number; hotelId?: string; joinCode?: string }) => {
    setConnecting(host.addr);
    setError("");
    try {
      await lanClientConnect(host);
      onDone();
      return;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setConnecting("");
  };

  const connectCloud = async () => {
    setConnecting(addr);
    setError("");
    try {
      await lanOnlineJoin({ url: addr.trim(), joinCode: code.trim() });
      onDone();
      return;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setConnecting("");
  };

  const cloud = variant === "cloud";
  return (
    <main className="flex min-h-screen items-center justify-center bg-background p-6">
      <div className="w-full max-w-xl">
        <div className="mb-6 flex items-center gap-3">
          <img src="/macsuite-logo-s.png" alt="MacSuite logo" className="h-11 w-11" />
          <div>
            <div className="text-base font-semibold">MacSuite</div>
            <div className="text-xs text-muted">{cloud ? "Join the hotel's mirror" : "Connect to the host"}</div>
          </div>
        </div>
        <div className="rounded-[var(--radius-card)] border border-border bg-surface p-6">
          <h1 className="text-2xl font-semibold text-text">{cloud ? "Join the hotel's mirror" : "Connect to the host"}</h1>
          <p className="mt-1 text-sm text-muted">
            {cloud
              ? "Enter the hotel's mirror address and its join code. This computer then holds a full copy of the hotel's data and keeps it level with the mirror, working offline between syncs. You will sign in with the staff accounts that live on the mirror."
              : "Another computer on this network already runs MacSuite and holds the hotel's data. Find it below and connect: there is no setup to repeat here. You will sign in with the staff accounts that live on the host."}
          </p>
          {cloud ? (
            <div className="mt-6 space-y-3">
              <Field label="The hotel's mirror address">
                <Input value={addr} onChange={(e) => setAddr(e.target.value)} placeholder="e.g. 102.89.44.10:8080 or cactus.example.com" />
              </Field>
              <Field label="Mirror join code">
                <Input value={code} onChange={(e) => setCode(e.target.value)} placeholder="XXXX-XXXX" />
              </Field>
              <Button onClick={connectCloud} disabled={!addr.trim() || !code.trim() || !!connecting}>
                {connecting ? "Connecting..." : "Connect"}
              </Button>
              <p className="text-xs text-muted">
                The first connect pulls the hotel's full copy, so it may take a moment on a large hotel.
              </p>
            </div>
          ) : (
            <>
              {scanning ? (
                <p className="mt-6 text-sm text-muted">Looking for the host on this network...</p>
              ) : found.length > 0 ? (
                <div className="mt-6 space-y-2">
                  {found.map((h) => (
                    <div key={`${h.hotelId}-${h.addr}`} className="flex items-center justify-between gap-4 rounded-[var(--radius-control)] border border-border bg-surface px-4 py-3">
                      <div>
                        <div className="text-sm font-semibold text-text">{h.hotelName || "MacSuite host"}</div>
                        <div className="text-xs text-muted">{h.addr}:{h.port}</div>
                      </div>
                      <Button onClick={() => connect({ addr: h.addr, port: h.port, hotelId: h.hotelId })} disabled={!!connecting}>
                        {connecting === h.addr ? "Connecting..." : "Connect"}
                      </Button>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="mt-6 text-sm text-muted">
                  No host answered on this network yet. Make sure the host computer is on and running MacSuite, then scan again.
                </p>
              )}
              <div className="mt-4 flex gap-2">
                <Button variant="ghost" onClick={scan} disabled={scanning}>{scanning ? "Scanning..." : "Scan again"}</Button>
                <Button variant="ghost" onClick={() => setManual(!manual)}>{manual ? "Hide address entry" : "Enter the address by hand"}</Button>
              </div>
              {manual && (
                <div className="mt-4 space-y-3 rounded-[var(--radius-control)] border border-border bg-surface p-4">
                  <Field label="Host address" required>
                    <Input value={addr} onChange={(e) => setAddr(e.target.value)} placeholder="e.g. 192.168.1.20" />
                  </Field>
                  <Field label="Join code (optional; shown on the host under Settings)">
                    <Input value={code} onChange={(e) => setCode(e.target.value)} placeholder="XXXX-XXXX" />
                  </Field>
                  <Button onClick={() => connect({ addr: addr.trim(), port: 5177, joinCode: code.trim() || undefined })} disabled={!addr.trim() || !!connecting}>
                    {connecting ? "Connecting..." : "Connect"}
                  </Button>
                </div>
              )}
            </>
          )}
          {error && <p className="mt-4 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
          <div className="mt-6 border-t border-border pt-4">
            <Button variant="ghost" onClick={onBack}>Back</Button>
          </div>
        </div>
      </div>
    </main>
  );
}
