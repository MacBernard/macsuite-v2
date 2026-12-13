import { useEffect, useState } from "react";
import { chartGrid, todayStr } from "../api";

export default function Chart() {
  const [startDate, setStartDate] = useState(todayStr());
  const [days, setDays] = useState(14);
  const [data, setData] = useState<{ dates: string[]; rows: any[] } | null>(null);

  useEffect(() => {
    (async () => setData((await chartGrid(startDate, days)) as any))();
  }, [startDate, days]);

  return (
    <div>
      <div className="toolbar">
        <label style={{ margin: 0 }}>From <input type="date" value={startDate} onChange={e => setStartDate(e.target.value)} /></label>
        <label style={{ margin: 0 }}>
          Days
          <select value={days} onChange={e => setDays(Number(e.target.value))}>
            {[7, 14, 21, 31].map(d => <option key={d} value={d}>{d}</option>)}
          </select>
        </label>
      </div>
      {data && (
        <div className="chart-wrap">
          <table className="data chart">
            <thead>
              <tr>
                <th>Room</th>
                {data.dates.map(d => <th key={d} title={d}>{d.slice(8)}/{d.slice(5, 7)}</th>)}
              </tr>
            </thead>
            <tbody>
              {data.rows.map((r, i) => (
                <tr key={i}>
                  <td className="chart-room">{r.room} <span className="hint">{r.type}</span></td>
                  {r.cells.map((c: boolean, j: number) => (
                    <td key={j} className={c ? "chart-on" : ""}>{c ? "" : ""}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
