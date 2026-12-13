import { useEffect, useMemo, useState } from "react";
import { dashboardStats, memoAdd, memoList, roomsList, VERSION_LABEL } from "../api";
import Bookings from "./Bookings";
import Rooms from "./Rooms";
import Reservations from "./Reservations";
import Guests from "./Guests";
import Chart from "./Chart";
import Keycards from "./Keycards";

type Stats = {
  totalRooms: number; occupied: number; available: number;
  checkingOut: number; arrival: number; outOfOrder: number;
  byType: { name: string; rate: number; total: number; occupied: number; available: number; checkingOut: number; outOfOrder: number }[];
};
type Memo = { id: number; body: string; author: string; createdAt: string };

const LIVE_TABS = ["Dashboard", "Bookings", "Rooms", "Reservations", "Guests", "Chart", "Keycards"];
const TABS = [...LIVE_TABS, "Payments", "Organisation", "Accounting", "Administration"];

const money = (v: number) => v.toLocaleString("en-NG", { minimumFractionDigits: 2, maximumFractionDigits: 2 });

export default function Dashboard({ hotelName, onLogout }: { hotelName: string; onLogout: () => void }) {
  const [tab, setTab] = useState("Dashboard");
  const [stats, setStats] = useState<Stats | null>(null);
  const [rooms, setRooms] = useState<any[]>([]);
  const [memos, setMemos] = useState<Memo[]>([]);
  const [memoDraft, setMemoDraft] = useState("");
  const [clock, setClock] = useState(new Date());

  useEffect(() => {
    (async () => {
      setStats((await dashboardStats()) as Stats);
      setRooms((await roomsList()) as any[]);
      setMemos((await memoList()) as Memo[]);
    })();
  }, []);

  useEffect(() => {
    const t = setInterval(() => setClock(new Date()), 1000);
    return () => clearInterval(t);
  }, []);

  const dateLine = useMemo(() => clock.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric" }), [clock]);

  const postMemo = async () => {
    if (!memoDraft.trim()) return;
    await memoAdd(memoDraft.trim(), "Reception");
    setMemos((await memoList()) as Memo[]);
    setMemoDraft("");
  };

  const tiles = [
    { label: "Total Rooms", value: stats?.totalRooms ?? 0, cls: "t-teal" },
    { label: "Occupied", value: stats?.occupied ?? 0, cls: "t-green" },
    { label: "Available", value: stats?.available ?? 0, cls: "t-blue" },
    { label: "Checking Out", value: stats?.checkingOut ?? 0, cls: "t-red" },
    { label: "Arrival", value: stats?.arrival ?? 0, cls: "t-amber" },
    { label: "Out of Order", value: stats?.outOfOrder ?? 0, cls: "t-ink" }
  ];

  return (
    <div className="app-shell">
      <header className="app-header">
        <img src="/macsuite-logo-s.png" className="app-logo" alt="MacSuite PMS" />
        <div>
          <div className="brand-name">{hotelName}</div>
          <div className="brand-sub">{VERSION_LABEL}</div>
        </div>
        <nav className="tabs">
          {TABS.map(t => (
            <button key={t} className={t === tab ? "tab active" : "tab"} onClick={() => setTab(t)} disabled={!LIVE_TABS.includes(t)} title={LIVE_TABS.includes(t) ? "" : "Coming in later phases"}>
              {t}
            </button>
          ))}
        </nav>
        <button className="ghost" onClick={onLogout}>Exit</button>
      </header>

      {tab === "Dashboard" && (
        <main className="dash">
          <section className="tiles">
            {tiles.map(t => (
              <div className="tile" key={t.label}>
                <div className={`tile-value ${t.cls}`}>{t.value}</div>
                <div className="tile-label">{t.label}</div>
              </div>
            ))}
          </section>

          <section className="dash-grid">
            <div className="panel">
              <h3>Rooms by type</h3>
              <table className="data">
                <thead><tr><th>Type</th><th>Total</th><th>Occupied</th><th>Available</th><th>Checking Out</th><th>Out of Order</th></tr></thead>
                <tbody>
                  {(stats?.byType ?? []).map((r, i) => (
                    <tr key={i}><td>{r.name}</td><td>{r.total}</td><td>{r.occupied}</td><td>{r.available}</td><td>{r.checkingOut}</td><td>{r.outOfOrder}</td></tr>
                  ))}
                </tbody>
              </table>
              <h3>Room list</h3>
              <div className="room-chips">
                {rooms.map(r => (
                  <span key={r.id} className={`chip state-${r.state}`}>{r.number} · {r.typeName}</span>
                ))}
              </div>
            </div>

            <div className="panel side">
              <div className="date-panel">
                <div className="date-line">{dateLine}</div>
                <div className="clock">{clock.toLocaleTimeString("en-GB")}</div>
              </div>
              <div className="rate-card">
                <h3>Room Rate</h3>
                {(stats?.byType ?? []).map(r => (
                  <div className="rate-row" key={r.name}><span>{r.name}</span><b>₦{money(r.rate)}</b></div>
                ))}
                <div className="hint rate-note">Including VAT</div>
              </div>
              <div className="quick-actions">
                <button onClick={() => setTab("Bookings")}>+ Booking</button>
                <button onClick={() => setTab("Reservations")}>+ Reservation</button>
              </div>
              <h3>Memo</h3>
              <div className="memo-box">
                {memos.length === 0 && <div className="hint">No memos yet.</div>}
                {memos.map(m => (
                  <div className="memo" key={m.id}>
                    <div className="memo-body">{m.body}</div>
                    <div className="memo-meta">{m.author} · {m.createdAt}</div>
                  </div>
                ))}
              </div>
              <div className="row">
                <input value={memoDraft} onChange={e => setMemoDraft(e.target.value)} placeholder="New memo" />
                <button className="primary" onClick={postMemo}>Post</button>
              </div>
            </div>
          </section>
        </main>
      )}

      {tab === "Bookings" && <main className="dash"><Bookings /></main>}
      {tab === "Rooms" && <main className="dash"><Rooms /></main>}
      {tab === "Reservations" && <main className="dash"><Reservations /></main>}
      {tab === "Guests" && <main className="dash"><Guests /></main>}
      {tab === "Chart" && <main className="dash"><Chart /></main>}
      {tab === "Keycards" && <main className="dash"><Keycards /></main>}

      {tab !== "Dashboard" && !LIVE_TABS.includes(tab) && (
        <main className="dash">
          <div className="panel"><h3>{tab}</h3><p className="hint">This module arrives in a later phase of the build.</p></div>
        </main>
      )}

      <footer className="app-footer">Designed &amp; Developed By MacBernard Soft Solutions · {VERSION_LABEL}</footer>
    </div>
  );
}
