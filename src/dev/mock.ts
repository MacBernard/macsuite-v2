// Dev bridge: a faithful in-memory stand-in for the Rust commands, used only
// when the UI runs in a plain browser (vite dev / preview) for screenshots and
// UI checks. Same shapes as src-tauri: UUID ids, kobo money.
import { todayStr, addDays, toKobo } from "../lib/utils";

let uid = 0;
const uuid = () => `dev-${(++uid).toString().padStart(4, "0")}`;

type Guest = { id: string; fullName: string; phone: string; email: string; address: string; idType: string; idNumber: string; notes: string };
type RoomType = { id: string; name: string; rateKobo: number };
type Room = { id: string; number: string; typeId: string; state: string };
type Booking = { id: string; code: string; guestId: string; source: string; status: string; checkIn: string; checkOut: string; nights: number; adults: number; discountPerNightKobo: number; notes: string; createdBy: string; createdAt: string };
type BookingRoom = { id: string; bookingId: string; roomId: string; rateKobo: number };
type Keycard = { id: string; bookingId: string; roomId: string; cardCode: string; vendor: string; status: string; issuedAt: string; expiresAt: string; deactivatedAt: string | null };

const state = {
  profile: {
    hotelName: "Cactus Hotel · Gombe", tagline: "", paletteBrand: "#1E5B3F", paletteAccent: "#B8892B",
    features: { accommodation: true, bar: false, restaurant: false, laundry: false, smartDoors: true },
    lockVendor: "rfid_generic", version: "MacSuite v2.0.0 (Foundation)", checkoutTime: "12:00", setupComplete: 1
  },
  staff: [{ id: uuid(), fullName: "Benedict Bernard", username: "bernard", role: "Developer" }],
  // Real Cactus taxonomy, VAT-inclusive rates (Addendum A section 6).
  roomTypes: [
    { id: uuid(), name: "Standard Suite", rateKobo: toKobo(19250) },
    { id: uuid(), name: "Deluxe Suite", rateKobo: toKobo(25650) },
    { id: uuid(), name: "Luxury Suite", rateKobo: toKobo(31725) },
    { id: uuid(), name: "Diplomatic Suite", rateKobo: toKobo(41125) }
  ] as RoomType[],
  rooms: [] as Room[],
  guests: [] as Guest[],
  bookings: [] as Booking[],
  bookingRooms: [] as BookingRoom[],
  keycards: [] as Keycard[],
  payments: [] as { id: string; bookingId: string; category: string; method: string; amountKobo: number; details: string; paidAt: string; recordedBy: string }[],
  memos: [] as { id: string; body: string; author: string; createdAt: string }[]
};

function seed() {
  const mk = (number: string, typeName: string, st: string) => {
    const t = state.roomTypes.find(x => x.name === typeName)!;
    state.rooms.push({ id: uuid(), number, typeId: t.id, state: st });
  };
  const standard = ["101", "102", "201", "202", "301", "302", "401", "402", "501", "502", "503"];
  const deluxe = ["103", "104", "203", "204", "303", "304", "403", "404"];
  const luxury = ["105", "205", "305", "405"];
  const states: Record<string, string> = { "101": "occupied", "102": "occupied", "103": "available", "104": "available", "105": "dirty", "201": "occupied", "202": "out_of_order", "203": "available", "301": "occupied" };
  standard.forEach(n => mk(n, "Standard Suite", states[n] ?? "available"));
  deluxe.forEach(n => mk(n, "Deluxe Suite", states[n] ?? "available"));
  luxury.forEach(n => mk(n, "Luxury Suite", states[n] ?? "available"));
  mk("504", "Diplomatic Suite", "available");

  const g = (fullName: string, phone: string) => {
    const x = { id: uuid(), fullName, phone, email: "", address: "Gombe", idType: "NIN", idNumber: "", notes: "" };
    state.guests.push(x); return x;
  };
  const bello = g("A. Bello", "+234 803 111 2233");
  const danjuma = g("Danjuma Adamu", "+234 803 445 5566");
  const musa = g("Musa Idris", "+234 806 778 8899");
  const yusuf = g("Mrs. Yusuf", "+234 809 223 3344");
  g("GCDA Conference", "+234 800 000 1122");

  const today = todayStr();
  const mkBooking = (guest: Guest, source: string, status: string, ci: string, co: string, roomNum: string, rateKobo: number, discount = 0, adultsArg = 1) => {
    const b: Booking = {
      id: uuid(), code: "MS-" + (state.bookings.length + 10001), guestId: guest.id, source, status,
      checkIn: ci, checkOut: co, nights: Math.round((new Date(co).getTime() - new Date(ci).getTime()) / 86400000),
      adults: adultsArg, discountPerNightKobo: discount, notes: "", createdBy: "Reception", createdAt: new Date().toISOString()
    };
    state.bookings.push(b);
    const room = state.rooms.find(r => r.number === roomNum)!;
    state.bookingRooms.push({ id: uuid(), bookingId: b.id, roomId: room.id, rateKobo });
    return b;
  };

  mkBooking(bello, "walk_in", "checked_in", addDays(today, -1), addDays(today, 1), "101", toKobo(19250), 0, 2);
  mkBooking(danjuma, "reservation", "reserved", today, addDays(today, 3), "102", toKobo(19250));
  const conf = state.guests.find(x => x.fullName === "GCDA Conference")!;
  mkBooking(conf, "reservation", "checked_in", addDays(today, -1), addDays(today, 1), "201", toKobo(25650), 0, 30);
  mkBooking(yusuf, "reservation", "reserved", today, addDays(today, 4), "301", toKobo(25650), toKobo(2000));
  mkBooking(musa, "walk_in", "checked_in", today, addDays(today, 1), "103", toKobo(19250)); // due out today

  state.keycards.push({ id: uuid(), bookingId: state.bookings[0].id, roomId: state.rooms[0].id, cardCode: "MIF-4417", vendor: "rfid_generic", status: "active", issuedAt: new Date().toISOString(), expiresAt: addDays(today, 1) + " 12:00", deactivatedAt: null });
  // Demo payments so the Guest chart shows all three balance colours.
  const pay = (bookingIdx: number, category: string, method: string, nairaAmt: number, details: string) => {
    state.payments.push({ id: uuid(), bookingId: state.bookings[bookingIdx].id, category, method, amountKobo: toKobo(nairaAmt), details, paidAt: new Date().toISOString(), recordedBy: "Reception" });
  };
  pay(0, "deposit", "pos", 30000, "POS receipt 4417");
  pay(2, "deposit", "transfer", 51000, "GTBank transfer");
  pay(3, "deposit", "cash", 120000, "Paid at desk");

  state.memos.push({ id: uuid(), body: "Generator diesel delivered — 50L.", author: "Reception", createdAt: new Date().toISOString() });
}
seed();

const ok = (extra: any = {}) => ({ ok: true, ...extra });

function nightsBetween(ci: string, co: string) {
  const n = Math.round((new Date(co).getTime() - new Date(ci).getTime()) / 86400000);
  if (n < 1) throw "Check-out must be at least one night after check-in";
  return n;
}

function billFor(b: Booking) {
  const lines = state.bookingRooms.filter(br => br.bookingId === b.id).map(br => {
    const room = state.rooms.find(r => r.id === br.roomId)!;
    const type = state.roomTypes.find(t => t.id === room.typeId)!.name;
    const gross = Math.max(br.rateKobo - b.discountPerNightKobo, 0);
    return { room: room.number, type, nights: b.nights, perNightGross: gross, lineTotal: gross * b.nights };
  });
  const trc = lines.reduce((s, l) => s + l.lineTotal, 0);
  // VAT once on the folio total, by division: round_half_up(total x 3/43).
  const vat = Math.floor((2 * trc * 3 + 43) / 86);
  return { trc, vat, net: trc - vat, discountPerNight: b.discountPerNightKobo, lines };
}

function issueCards(tx: { bookingId: string; rooms: string[] }) {
  const b = state.bookings.find(x => x.id === tx.bookingId)!;
  const checkout = b.checkOut + " " + state.profile.checkoutTime;
  tx.rooms.forEach((roomId, i) => {
    state.keycards.push({
      id: uuid(), bookingId: tx.bookingId, roomId,
      cardCode: `MIF-${(state.keycards.length + 4418 + i)}`, vendor: state.profile.lockVendor,
      status: "active", issuedAt: new Date().toISOString(), expiresAt: checkout, deactivatedAt: null
    });
  });
}

export async function mockInvoke<T = any>(cmd: string, args: any): Promise<T> {
  switch (cmd) {
    case "setup_get_state": {
      const forceSetup = typeof location !== "undefined" && location.search.includes("setup=1");
      return { setup_complete: !forceSetup, hotel_name: state.profile.hotelName } as any;
    }

    case "prefs_get":
      return { mode: (state as any).uiMode ?? "system" } as any;

    case "prefs_set":
      (state as any).uiMode = args.value;
      return { ok: true } as any;

    case "profile_get":
      return {
        hotelName: state.profile.hotelName, tagline: state.profile.tagline,
        paletteBrand: state.profile.paletteBrand, paletteAccent: state.profile.paletteAccent,
        features: state.profile.features, version: state.profile.version
      } as any;

    case "login":
      if (args.username.trim().toLowerCase() === "bernard") return { ok: true, role: "Developer", hotel_name: state.profile.hotelName, paletteBrand: state.profile.paletteBrand, paletteAccent: state.profile.paletteAccent } as any;
      return { ok: false, error: "Incorrect username or password" } as any;

    case "dashboard_stats": {
      const today = todayStr();
      const byType = state.roomTypes.map(t => {
        const rooms = state.rooms.filter(r => r.typeId === t.id);
        const ids = new Set(rooms.map(r => r.id));
        const co = state.bookingRooms.filter(br => ids.has(br.roomId) && state.bookings.some(b => b.id === br.bookingId && b.status === "checked_in" && b.checkOut === today)).length;
        return { name: t.name, rate: t.rateKobo, total: rooms.length, occupied: rooms.filter(r => r.state === "occupied").length, available: rooms.filter(r => r.state === "available").length, checkingOut: co, outOfOrder: rooms.filter(r => r.state === "out_of_order").length };
      });
      return {
        totalRooms: state.rooms.length,
        occupied: state.rooms.filter(r => r.state === "occupied").length,
        available: state.rooms.filter(r => r.state === "available").length,
        checkingOut: state.bookings.filter(b => b.status === "checked_in" && b.checkOut === today).length,
        arrival: state.bookings.filter(b => b.status === "reserved" && b.checkIn === today).length,
        outOfOrder: state.rooms.filter(r => r.state === "out_of_order").length,
        byType
      } as any;
    }

    case "rack_grid": {
      const start: string = args.startDate;
      const days: number = args.days;
      const dates = Array.from({ length: days }, (_, i) => addDays(start, i));
      const rows = state.rooms.map(room => {
        const type = state.roomTypes.find(t => t.id === room.typeId)!.name;
        const spans = state.bookingRooms.filter(br => br.roomId === room.id).map(br => {
          const b = state.bookings.find(x => x.id === br.bookingId)!;
          if (b.status === "cancelled") return null;
          const guest = state.guests.find(g => g.id === b.guestId)!;
          return { bookingId: b.id, code: b.code, guestName: guest.fullName, status: b.status, checkIn: b.checkIn, checkOut: b.checkOut };
        }).filter(Boolean) as any[];
        return { roomId: room.id, room: room.number, type, state: room.state, spans };
      });
      return { dates, today: todayStr(), rows } as any;
    }

    case "rooms_board":
      return state.rooms.map(r => {
        const t = state.roomTypes.find(x => x.id === r.typeId)!;
        const nb = state.bookingRooms.filter(br => br.roomId === r.id).map(br => state.bookings.find(b => b.id === br.bookingId)!).filter(b => b && (b.status === "reserved" || b.status === "checked_in")).sort((a, b) => a.checkIn.localeCompare(b.checkIn))[0];
        const nextGuest = nb ? state.guests.find(g => g.id === nb.guestId)!.fullName : null;
        return { id: r.id, number: r.number, state: r.state, type: t.name, rate: t.rateKobo, nextGuest };
      }) as any;

    case "room_set_state":
      state.rooms.find(r => r.id === args.roomId)!.state = args.state;
      return ok() as any;

    case "bookings_list": {
      const rows = state.bookings
        .filter(b => (!args.status || b.status === args.status) && (!args.fromDate || b.checkOut >= args.fromDate))
        .sort((a, b) => a.checkIn.localeCompare(b.checkIn))
        .map(b => ({
          id: b.id, code: b.code, guestName: state.guests.find(g => g.id === b.guestId)!.fullName,
          status: b.status, source: b.source, checkIn: b.checkIn, checkOut: b.checkOut,
          nights: b.nights, roomCount: state.bookingRooms.filter(br => br.bookingId === b.id).length,
          discountPerNight: b.discountPerNightKobo
        }));
      return rows as any;
    }

    case "booking_get": {
      const b = state.bookings.find(x => x.id === args.id);
      if (!b) throw "Booking not found";
      const guest = state.guests.find(g => g.id === b.guestId)!;
      return {
        id: b.id, code: b.code, status: b.status, source: b.source, checkIn: b.checkIn, checkOut: b.checkOut,
        nights: b.nights, discountPerNight: b.discountPerNightKobo, notes: b.notes, createdBy: b.createdBy, createdAt: b.createdAt,
        guestName: guest.fullName, guestPhone: guest.phone, guestEmail: guest.email,
        rooms: state.bookingRooms.filter(br => br.bookingId === b.id).map(br => {
          const r = state.rooms.find(x => x.id === br.roomId)!;
          return { roomId: r.id, room: r.number, type: state.roomTypes.find(t => t.id === r.typeId)!.name, rate: br.rateKobo };
        }),
        bill: billFor(b),
        keycards: state.keycards.filter(k => k.bookingId === b.id).map(k => ({
          id: k.id, room: state.rooms.find(r => r.id === k.roomId)!.number, cardCode: k.cardCode,
          vendor: k.vendor, status: k.status, issuedAt: k.issuedAt, expiresAt: k.expiresAt, deactivatedAt: k.deactivatedAt
        }))
      } as any;
    }

    case "booking_create": {
      const p = args.payload;
      const nights = nightsBetween(p.checkIn, p.checkOut);
      const guestId: string = p.guestId ?? (() => {
        const g = { id: uuid(), fullName: p.guest.fullName, phone: p.guest.phone ?? "", email: p.guest.email ?? "", address: p.guest.address ?? "", idType: p.guest.idType ?? "", idNumber: p.guest.idNumber ?? "", notes: "" };
        state.guests.push(g); return g.id;
      })();
      const rooms = p.rooms as { roomId: string; rate: number }[];
      // availability guard against active nights
      for (const r of rooms) {
        for (let i = 0; i < nights; i++) {
          const d = addDays(p.checkIn, i);
          const clash = state.bookingRooms.some(br => br.roomId === r.roomId && state.bookings.some(b => b.id === br.bookingId && (b.status === "reserved" || b.status === "checked_in") && b.checkIn <= d && b.checkOut > d));
          if (clash) throw "Room is already booked for those dates";
        }
      }
      const b: Booking = { id: uuid(), code: "MS-" + (state.bookings.length + 10001), guestId, source: p.source, status: p.checkInNow ? "checked_in" : "reserved", checkIn: p.checkIn, checkOut: p.checkOut, nights, adults: p.adults && p.adults > 0 ? p.adults : 1, discountPerNightKobo: p.discountPerNight ?? 0, notes: p.notes ?? "", createdBy: p.createdBy ?? "", createdAt: new Date().toISOString() };
      state.bookings.push(b);
      const roomIds = rooms.map(r => { state.bookingRooms.push({ id: uuid(), bookingId: b.id, roomId: r.roomId, rateKobo: r.rate }); return r.roomId; });
      roomIds.forEach(id => { const room = state.rooms.find(r => r.id === id)!; room.state = p.checkInNow ? "occupied" : "reserved"; });
      if (p.checkInNow) issueCards({ bookingId: b.id, rooms: roomIds });
      return { ok: true, id: b.id, code: b.code } as any;
    }

    case "booking_check_in": {
      const b = state.bookings.find(x => x.id === args.id);
      if (!b) throw "Booking not found";
      if (b.status !== "reserved") throw "Only a reserved booking can be checked in";
      if (state.profile.features.smartDoors) {
        const roomIds = state.bookingRooms.filter(br => br.bookingId === b.id).map(br => br.roomId);
        issueCards({ bookingId: b.id, rooms: roomIds });
      }
      b.status = "checked_in";
      state.bookingRooms.filter(br => br.bookingId === b.id).forEach(br => { state.rooms.find(r => r.id === br.roomId)!.state = "occupied"; });
      return ok() as any;
    }

    case "booking_check_out": {
      const b = state.bookings.find(x => x.id === args.id);
      if (!b) throw "Booking not found";
      if (b.status !== "checked_in") throw "Only a checked-in guest can be checked out";
      b.status = "checked_out";
      state.bookingRooms.filter(br => br.bookingId === b.id).forEach(br => { state.rooms.find(r => r.id === br.roomId)!.state = "dirty"; });
      state.keycards.filter(k => k.bookingId === b.id && k.status === "active").forEach(k => { k.status = "inactive"; k.deactivatedAt = new Date().toISOString(); });
      return ok() as any;
    }

    case "booking_cancel": {
      const b = state.bookings.find(x => x.id === args.id);
      if (!b) throw "Booking not found";
      if (b.status === "checked_in") throw "This guest is already checked in; use Check out instead";
      if (b.status === "checked_out") throw "A completed stay cannot be cancelled";
      b.status = "cancelled";
      state.bookingRooms.filter(br => br.bookingId === b.id).forEach(br => { const r = state.rooms.find(x => x.id === br.roomId)!; if (r.state === "reserved") r.state = "available"; });
      return ok() as any;
    }

    case "guests_list": {
      const q = (args.query || "").trim().toLowerCase();
      return state.guests.filter(g => !q || g.fullName.toLowerCase().includes(q) || g.phone.toLowerCase().includes(q) || g.email.toLowerCase().includes(q)).map(g => ({ ...g })) as any;
    }

    case "guest_add": {
      const p = args.payload;
      if (!String(p.fullName || "").trim()) throw "Guest name is required";
      const g = { id: uuid(), fullName: p.fullName, phone: p.phone ?? "", email: p.email ?? "", address: p.address ?? "", idType: p.idType ?? "", idNumber: p.idNumber ?? "", notes: p.notes ?? "" };
      state.guests.push(g);
      return ok({ id: g.id }) as any;
    }

    case "chart_ledger": {
      const out = state.bookings
        .filter(b => b.status === "checked_in" || b.status === "reserved")
        .sort((a, b) => (a.checkIn < b.checkIn ? -1 : a.checkIn > b.checkIn ? 1 : 0))
        .map(b => {
          const guest = state.guests.find(g => g.id === b.guestId)!;
          const lines = state.bookingRooms.filter(br => br.bookingId === b.id).map(br => {
            const room = state.rooms.find(r => r.id === br.roomId)!;
            return { number: room.number, gross: Math.max(br.rateKobo - b.discountPerNightKobo, 0) * b.nights };
          });
          const dues = lines.reduce((t, l) => t + l.gross, 0);
          const deposits = state.payments.filter(p => p.bookingId === b.id && p.category === "deposit").reduce((t, p) => t + p.amountKobo, 0);
          const payouts = state.payments.filter(p => p.bookingId === b.id && p.category === "payout").reduce((t, p) => t + p.amountKobo, 0);
          return {
            id: b.id, code: b.code, guest: guest.fullName, status: b.status,
            checkIn: b.checkIn, checkOut: b.checkOut, adults: b.adults, nights: b.nights,
            discountPerNight: b.discountPerNightKobo,
            rooms: lines.map(l => l.number).join(", "),
            totalDues: dues, balance: dues - deposits + payouts
          };
        });
      return out as any;
    }

    case "payment_record": {
      const p = args.payload;
      if (!["deposit", "payout"].includes(p.category)) throw "Category must be Deposit or Payout";
      if (!["cash", "pos", "transfer"].includes(p.method)) throw "Method must be Cash, Point of Sale or Transfer";
      if (!(p.amountKobo > 0)) throw "Amount must be greater than zero";
      const b = state.bookings.find(x => x.id === p.bookingId);
      if (!b) throw "Booking not found";
      state.payments.push({ id: uuid(), bookingId: p.bookingId, category: p.category, method: p.method, amountKobo: p.amountKobo, details: p.details ?? "", paidAt: p.paidAt ?? new Date().toISOString(), recordedBy: p.recordedBy ?? "" });
      return { ok: true, id: uuid() } as any;
    }

    case "bookings_list":
      return state.keycards.map(k => ({
        id: k.id, bookingId: k.bookingId, bookingCode: state.bookings.find(b => b.id === k.bookingId)?.code ?? "",
        room: state.rooms.find(r => r.id === k.roomId)?.number ?? "", cardCode: k.cardCode, vendor: k.vendor,
        status: k.status, issuedAt: k.issuedAt, expiresAt: k.expiresAt, deactivatedAt: k.deactivatedAt
      })) as any;

    case "keycard_deactivate": {
      const k = state.keycards.find(x => x.id === args.id);
      if (k) { k.status = "inactive"; k.deactivatedAt = new Date().toISOString(); }
      return ok() as any;
    }

    case "rooms_list":
      return state.rooms.map(r => ({ id: r.id, number: r.number, typeName: state.roomTypes.find(t => t.id === r.typeId)!.name, rate: state.roomTypes.find(t => t.id === r.typeId)!.rateKobo, state: r.state })) as any;

    case "room_types_list":
      return state.roomTypes.map(t => ({ id: t.id, name: t.name, rate: t.rateKobo })) as any;

    case "room_type_add": {
      const existing = state.roomTypes.find(t => t.name === args.name);
      if (existing) existing.rateKobo = args.rateKobo; else state.roomTypes.push({ id: uuid(), name: args.name, rateKobo: args.rateKobo });
      return ok() as any;
    }

    case "room_add": {
      const t = state.roomTypes.find(x => x.name === args.typeName);
      if (!t) throw "Room type not found";
      if (!state.rooms.some(r => r.number === args.number)) state.rooms.push({ id: uuid(), number: args.number, typeId: t.id, state: "available" });
      return ok() as any;
    }

    case "staff_list":
      return state.staff.map(s => ({ id: s.id, fullName: s.fullName, username: s.username, role: s.role })) as any;

    case "memo_list":
      return state.memos.slice(-20).reverse() as any;

    case "memo_add":
      state.memos.push({ id: uuid(), body: args.body, author: args.author, createdAt: new Date().toISOString() });
      return ok() as any;

    default:
      throw `Unknown command: ${cmd}`;
  }
}
