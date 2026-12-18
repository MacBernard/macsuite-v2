import { useCallback, useEffect, useState } from "react";
import { profileGet, statisticsOverview } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { Field, Input } from "../components/ui/input";
import { naira, todayStr } from "../lib/utils";
import Letterhead from "../components/Letterhead";
import type { Profile } from "../lib/types";

// Statistics (correction list #4 item 11, Benedict, Dec 17 2026): the
// house's operational analytics, its own module beside Accounting. The
// money documents live in Accounting; this screen answers the questions a
// manager asks each month: how full the house ran, which rooms sold, what
// each division brought in, and how many guests arrived and left. Every
// figure is computed server-side from the real records; a quiet month
// reads as zero, never a guess.
type OccDay = { day: string; occupied: number; totalRooms: number; rateBp: number };
type RoomRow = { number: string; typeName: string; nights: number; revenueKobo: number };
type Overview = {
  month: string;
  house: { arrivals: number; departures: number; nightsSold: number; uniqueGuests: number; totalRooms: number };
  occupancy: { days: OccDay[] };
  roomPerformance: RoomRow[];
  revenueByDepartment: {
    roomKobo: number; roomExemptKobo: number; restaurantKobo: number; barKobo: number;
    laundryKobo: number; otherKobo: number; totalKobo: number;
  };
};

function monthName(month: string): string {
  const [y, m] = month.split("-").map(Number);
  if (!y || !m) return month;
  return new Date(y, m - 1, 1).toLocaleString("en-GB", { month: "long", year: "numeric" });
}

function dayLabel(day: string): string {
  const [y, m, d] = day.split("-").map(Number);
  if (!y || !m || !d) return day;
  return new Date(y, m - 1, d).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
}

// The occupancy chart, the same column shape the KPIs screen draws.
function OccColumns({ days }: { days: OccDay[] }) {
  const w = 560, h = 170, padL = 38, padR = 12, padT = 20, padB = 26;
  const n = Math.max(1, days.length);
  const stepX = (w - padL - padR) / n;
  const bw = Math.max(5, Math.min(16, stepX * 0.6));
  const baseY = h - padB;
  const y = (bp: number) => padT + (1 - bp / 10_000) * (baseY - padT);
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-44 w-full" role="img" aria-label="Daily occupancy rate, last 30 days">
      {[0, 25, 50, 75, 100].map((g) => (
        <g key={g}>
          <line x1={padL} x2={w - padR} y1={y(g * 100)} y2={y(g * 100)} stroke="#E5E7EB" strokeWidth="1" />
          <text x={padL - 6} y={y(g * 100) + 3} textAnchor="end" style={{ fontSize: 9, fill: "#6B7280" }}>{g}%</text>
        </g>
      ))}
      {days.map((d, i) => {
        const cx = padL + i * stepX + stepX / 2;
        const top = y(d.rateBp);
        return (
          <g key={d.day}>
            <rect x={cx - bw / 2} y={top} width={bw} height={Math.max(0.5, baseY - top)} fill="#1E5B3F">
              <title>{`${dayLabel(d.day)} · ${Math.round(d.rateBp / 100)}% · ${d.occupied} of ${d.totalRooms} rooms`}</title>
            </rect>
            {i % 5 === 4 || i === n - 1 ? (
              <text x={cx} y={h - 8} textAnchor="middle" style={{ fontSize: 9, fill: "#6B7280" }}>{dayLabel(d.day)}</text>
            ) : null}
          </g>
        );
      })}
    </svg>
  );
}

function Tile({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
      <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{value}</div>
      {sub ? <div className="text-xs text-muted">{sub}</div> : null}
    </div>
  );
}

export default function Statistics() {
  const [month, setMonth] = useState(todayStr().slice(0, 7));
  const [data, setData] = useState<Overview | null>(null);
  const [profile, setProfile] = useState<Profile | null>(null);
  const [features, setFeatures] = useState<{ bar: boolean; restaurant: boolean; laundry: boolean } | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [printOpen, setPrintOpen] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const res = (await statisticsOverview({ month })) as unknown as Overview;
      setData(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [month]);

  useEffect(() => { load(); }, [load]);
  useEffect(() => {
    (async () => {
      try {
        const p = (await profileGet()) as unknown as { profile: { hotelName: string; tagline?: string; address?: string; phone?: string; email?: string; logoDataUrl?: string; rcNumber?: string }; features: { bar: boolean; restaurant: boolean; laundry: boolean } };
        setProfile(p.profile as unknown as Profile);
        setFeatures(p.features);
      } catch {
        // The letterhead stays blank rather than guessing the hotel's name.
      }
    })();
  }, []);

  const occ = data?.occupancy.days ?? [];
  const avgBp = occ.length > 0 ? Math.round(occ.reduce((s, d) => s + d.rateBp, 0) / occ.length) : 0;
  const rev = data?.revenueByDepartment;
  const divRows: { label: string; kobo: number; show: boolean }[] = rev
    ? [
        { label: "Room", kobo: rev.roomKobo, show: true },
        { label: "Restaurant", kobo: rev.restaurantKobo, show: features?.restaurant ?? true },
        { label: "Bar", kobo: rev.barKobo, show: features?.bar ?? true },
        { label: "Laundry", kobo: rev.laundryKobo, show: features?.laundry ?? true },
        { label: "Other charges", kobo: rev.otherKobo, show: true },
      ]
    : [];

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}

      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="flex items-end gap-3">
          <Field label="Month">
            <Input type="month" value={month} onChange={(e) => setMonth(e.target.value || todayStr().slice(0, 7))} />
          </Field>
          <Button onClick={load} disabled={loading}>Refresh</Button>
        </div>
        <Button variant="primary" onClick={() => setPrintOpen(true)} disabled={!data}>Print report</Button>
      </div>

      {data ? (
        <>
          <div className="grid gap-3 sm:grid-cols-3 lg:grid-cols-5">
            <Tile label={`Arrivals · ${monthName(data.month)}`} value={String(data.house.arrivals)} />
            <Tile label="Departures" value={String(data.house.departures)} />
            <Tile label="Nights sold" value={String(data.house.nightsSold)} />
            <Tile label="Unique guests" value={String(data.house.uniqueGuests)} />
            <Tile label="Rooms in house" value={String(data.house.totalRooms)} />
          </div>

          <div className="border border-border bg-surface-2 p-4">
            <div className="text-sm font-medium text-text">Occupancy · last 30 days</div>
            <OccColumns days={occ} />
            <div className="text-xs text-muted">
              Rate = rooms occupied that night over the hotel's rooms. Average over the window: {Math.round(avgBp / 100)}%.
            </div>
          </div>

          <div className="grid gap-4 lg:grid-cols-2">
            <div>
              <div className="mb-2 text-sm font-medium text-text">Revenue by department · {monthName(data.month)}</div>
              <DataTable>
                <thead>
                  <tr>
                    <Th>Department</Th>
                    <Th>Revenue</Th>
                  </tr>
                </thead>
                <tbody>
                  {divRows.filter((r) => r.show).map((r) => (
                    <tr key={r.label}>
                      <Td>{r.label}</Td>
                      <Td className="tnum">{naira(r.kobo)}</Td>
                    </tr>
                  ))}
                  <tr>
                    <Td className="font-semibold text-text">Total</Td>
                    <Td className="tnum font-semibold text-text">{naira(rev?.totalKobo ?? 0)}</Td>
                  </tr>
                </tbody>
              </DataTable>
              <div className="mt-2 text-xs text-muted">
                Room revenue counts every night a paying stay held a room, at the stay's nightly rate less its discount,
                the profit and loss's definition. Division figures sum the charges posted to stays.
                {rev && rev.roomExemptKobo > 0 ? ` VAT-exempt stays contributed ${naira(rev.roomExemptKobo)} of the room figure.` : ""}
              </div>
            </div>
            <div>
              <div className="mb-2 text-sm font-medium text-text">Room performance · {monthName(data.month)}</div>
              <DataTable>
                <thead>
                  <tr>
                    <Th>Room</Th>
                    <Th>Type</Th>
                    <Th>Nights sold</Th>
                    <Th>Revenue</Th>
                  </tr>
                </thead>
                <tbody>
                  {data.roomPerformance.map((r) => (
                    <tr key={r.number}>
                      <Td className="font-medium text-text">{r.number}</Td>
                      <Td>{r.typeName || "-"}</Td>
                      <Td className="tnum">{r.nights}</Td>
                      <Td className="tnum">{naira(r.revenueKobo)}</Td>
                    </tr>
                  ))}
                  {data.roomPerformance.length === 0 ? (
                    <tr>
                      <Td className="py-8 text-center text-muted" colSpan={4}>No rooms in the house yet</Td>
                    </tr>
                  ) : null}
                </tbody>
              </DataTable>
            </div>
          </div>
        </>
      ) : !loading ? (
        <div className="text-sm text-muted">No statistics yet</div>
      ) : (
        <div className="text-sm text-muted">Loading the house's statistics…</div>
      )}

      {printOpen && data ? (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
          <div className="no-print mx-auto flex max-w-[1100px] items-center justify-end gap-2 py-3">
            <Button onClick={() => window.print()}>Print</Button>
            <Button variant="ghost" onClick={() => setPrintOpen(false)}>Close</Button>
          </div>
          <div className="print-sheet print-sheet-landscape mx-auto mb-10 max-w-[1100px] bg-white p-10 text-[#111111]">
            {profile ? (
              <Letterhead
                profile={profile}
                documentTitle={`Statistics — ${monthName(data.month)}`}
                meta={[
                  { label: "Rooms in house", value: String(data.house.totalRooms) },
                  { label: "Nights sold", value: String(data.house.nightsSold) },
                  { label: "30-day occupancy", value: `${Math.round(avgBp / 100)}%` },
                ]}
              />
            ) : (
              <div className="text-lg font-semibold">{`Statistics — ${monthName(data.month)}`}</div>
            )}
            <table className="mt-4 w-full text-sm">
              <thead>
                <tr>
                  <th className="border-b pb-1 text-left">Department</th>
                  <th className="border-b pb-1 text-right">Revenue</th>
                </tr>
              </thead>
              <tbody>
                {divRows.filter((r) => r.show).map((r) => (
                  <tr key={r.label}>
                    <td className="border-b py-1">{r.label}</td>
                    <td className="border-b py-1 text-right tabular-nums">{naira(r.kobo)}</td>
                  </tr>
                ))}
                <tr>
                  <td className="border-b py-1 font-semibold">Total</td>
                  <td className="border-b py-1 text-right font-semibold tabular-nums">{naira(rev?.totalKobo ?? 0)}</td>
                </tr>
              </tbody>
            </table>
            <div className="mt-4 text-xs text-muted">
              Arrivals {data.house.arrivals} · Departures {data.house.departures} · Nights sold {data.house.nightsSold} · Unique guests {data.house.uniqueGuests}
            </div>
            <table className="mt-4 w-full text-sm">
              <thead>
                <tr>
                  <th className="border-b pb-1 text-left">Room</th>
                  <th className="border-b pb-1 text-left">Type</th>
                  <th className="border-b pb-1 text-right">Nights sold</th>
                  <th className="border-b pb-1 text-right">Revenue</th>
                </tr>
              </thead>
              <tbody>
                {data.roomPerformance.map((r) => (
                  <tr key={r.number}>
                    <td className="border-b py-1">{r.number}</td>
                    <td className="border-b py-1">{r.typeName || "-"}</td>
                    <td className="border-b py-1 text-right tabular-nums">{r.nights}</td>
                    <td className="border-b py-1 text-right tabular-nums">{naira(r.revenueKobo)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      ) : null}
    </div>
  );
}
