import { useEffect, useState } from "react";
import { bookingsList } from "../api";

export default function Reservations() {
  const [rows, setRows] = useState<any[]>([]);
  useEffect(() => {
    (async () => {
      const all = (await bookingsList("", "")) as any[];
      setRows(all.filter(r => r.status === "reserved").sort((a, b) => a.checkIn.localeCompare(b.checkIn)));
    })();
  }, []);

  return (
    <div>
      <table className="data">
        <thead><tr><th>Code</th><th>Guest</th><th>Arriving</th><th>Departing</th><th>Nights</th><th>Rooms</th></tr></thead>
        <tbody>
          {rows.map(r => (
            <tr key={r.id}>
              <td>{r.code}</td><td>{r.guestName}</td><td>{r.checkIn}</td><td>{r.checkOut}</td>
              <td>{r.nights}</td><td>{r.roomCount}</td>
            </tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={6} className="hint">No upcoming reservations.</td></tr>}
        </tbody>
      </table>
    </div>
  );
}
