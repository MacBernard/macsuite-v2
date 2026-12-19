// Dev bridge: a faithful in-memory stand-in for the Rust commands, used only
// when the UI runs in a plain browser (vite dev / preview) for screenshots and
// UI checks. Same shapes as src-tauri: UUID ids, kobo money. Money arithmetic
// lives in src/lib/billing.ts, the front-end mirror of billing.rs.
import { todayStr, addDays, toKobo } from "../lib/utils";
import { roomLineTotalKobo, vatExtractKobo } from "../lib/billing";
import type {
  Booking, BookingRoom, Guest, HousekeepingTask, Keycard, Memo, Ok, Payment, Profile, Room, RoomType, RoomBoardRow
} from "../lib/types";

// Other charges a stay incurs outside the room rate (restaurant, bar,
// laundry, misc). Mirrors the charges table in db.rs.
type Charge = {
  id: string; bookingId: string; category: string; description: string;
  amountKobo: number; recordedBy: string; createdAt: string; deletedAt: string | null;
};

// The pick-list behind the Add-charge pane (restaurant / bar items).
type MenuItem = { id: string; name: string; category: string; priceKobo: number };
type LaundryItem = { id: string; name: string; service: string; priceKobo: number };
type LicenseRow = { id: string; code: string; modules: string; expiresAt: string; acceptedBy: string; acceptedAt: string; active: boolean };

let uid = 0;
const uuid = () => `dev-${(++uid).toString().padStart(4, "0")}`;

type State = {
  profile: Profile; uiMode: string;
  roomTypes: RoomType[]; rooms: Room[]; guests: Guest[]; bookings: Booking[];
  bookingRooms: BookingRoom[]; keycards: Keycard[]; payments: Payment[]; memos: Memo[];
  housekeeping: HousekeepingTask[]; charges: Charge[]; menuItems: MenuItem[]; laundryItems: LaundryItem[]; licenses: LicenseRow[];
};

const state: State = {
  profile: {
    hotelName: "Cactus Hotel · Gombe", tagline: "", address: "", phone: "+234 903 283 2467", email: "",
    logoDataUrl: "/macsuite-logo-s.png", paletteBrand: "#1E5B3F", paletteAccent: "#B8892B",
    bankName: "", bankAccountName: "", bankAccountNumber: "", rcNumber: "RC 1824470",
    features: { accommodation: true, bar: false, restaurant: false, laundry: false, smartDoors: true },
    lockVendor: "rfid_generic", version: "MacSuite v2.0.0 (Foundation)", checkoutTime: "12:00",
    // ?setup in the dev bridge only: screenshots can reach the wizard. Tauri never sees this.
    setupComplete: typeof location !== "undefined" && new URLSearchParams(location.search).has("setup") ? 0 : 1
  },
  uiMode: "system",
  // Real Cactus taxonomy, VAT-inclusive rates (Addendum A section 6). The
  // restaurant (old room 0) and the event hall (old room 1) are not rooms in
  // v2: the hall is a separate bookable space, neither counts on the rack.
  roomTypes: [
    { id: uuid(), name: "Standard Suite", rateKobo: toKobo(19250) },
    { id: uuid(), name: "Deluxe Suite", rateKobo: toKobo(25650) },
    { id: uuid(), name: "Luxury Suite", rateKobo: toKobo(31725) },
    { id: uuid(), name: "Diplomatic Suite", rateKobo: toKobo(41125) }
  ],
  rooms: [], guests: [], bookings: [], bookingRooms: [], keycards: [], payments: [], memos: [],
  housekeeping: [], charges: [], menuItems: [], laundryItems: [], licenses: []
};

function seed() {
  const mk = (number: string, typeName: string, st: string) => {
    const t = state.roomTypes.find(x => x.name === typeName)!;
    state.rooms.push({ id: uuid(), number, typeId: t.id, state: st });
  };
  const standard = ["101", "102", "201", "202", "301", "302", "401", "402", "501", "502", "503"];
  const deluxe = ["103", "104", "203", "204", "303", "304", "403", "404"];
  const luxury = ["105", "205", "305", "405"];
  const states: Record<string, string> = { "105": "dirty", "202": "out_of_order" };
  standard.forEach(n => mk(n, "Standard Suite", states[n] ?? "ready"));
  deluxe.forEach(n => mk(n, "Deluxe Suite", states[n] ?? "ready"));
  luxury.forEach(n => mk(n, "Luxury Suite", states[n] ?? "ready"));
  mk("504", "Diplomatic Suite", "ready");

  const g = (fullName: string, phone: string, gender = "Male", st = "Gombe") => {
    const x: Guest = { id: uuid(), fullName, phone, email: "", address: "Gombe", idType: "NIN", idNumber: "", notes: "", gender, state: st, country: "Nigeria" };
    state.guests.push(x); return x;
  };
  const bello = g("A. Bello", "+234 803 111 2233");
  const danjuma = g("Danjuma Adamu", "+234 803 445 5566");
  const musa = g("Musa Idris", "+234 806 778 8899");
  const yusuf = g("Mrs. Yusuf", "+234 809 223 3344", "Female");
  g("GCDA Conference", "+234 800 000 1122");

  const today = todayStr();
  const mkBooking = (guest: Guest, source: string, status: string, ci: string, co: string, roomNum: string, rateKobo: number, discount = 0, adultsArg = 1) => {
    const b: Booking = {
      id: uuid(), code: "MS-DEV-" + String(state.bookings.length + 10001).padStart(5, "0"), guestId: guest.id, source, status,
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

  const memo: Memo = { id: uuid(), body: "Generator diesel delivered — 50L.", author: "Reception", createdAt: new Date().toISOString() };
  state.memos.push(memo);

  // Housekeeping seed: the dirty and out-of-order rooms carry live tasks and
  // one finished task shows today's servicing record.
  const mins = (m: number) => new Date(Date.now() - m * 60000).toISOString();
  state.housekeeping.push(
    { id: uuid(), roomId: state.rooms.find(r => r.number === "105")!.id, task: "clean", status: "in_progress", assignedTo: "dev-staff-2", notes: "Late checkout, deep clean", startedAt: mins(45), completedAt: null, createdAt: mins(50) },
    { id: uuid(), roomId: state.rooms.find(r => r.number === "202")!.id, task: "maintenance", status: "pending", assignedTo: "", notes: "Air conditioner not cooling", startedAt: null, completedAt: null, createdAt: mins(120) },
    { id: uuid(), roomId: state.rooms.find(r => r.number === "304")!.id, task: "clean", status: "done", assignedTo: "dev-staff-2", notes: "", startedAt: mins(150), completedAt: mins(122), createdAt: mins(160) }
  );
  // Guest CRM seed: two VIP profiles with stated preferences.
  const yusufG = state.guests.find(x => x.fullName === "Mrs. Yusuf")!;
  yusufG.vip = true;
  yusufG.preferences = "High floor, quiet room";
  const confG = state.guests.find(x => x.fullName === "GCDA Conference")!;
  confG.vip = true;
  confG.preferences = "Conference block billing, invoice to GCDA";
}
seed();

const ok = (extra: Omit<Ok, "ok"> = {}): Ok => ({ ok: true, ...extra });

function nightsBetween(ci: string, co: string) {
  const n = Math.round((new Date(co).getTime() - new Date(ci).getTime()) / 86400000);
  if (n < 1) throw "Check-out must be at least one night after check-in";
  return n;
}

const naira = (kobo: number) => "\u20a6" + (kobo / 100).toFixed(2);

function billFor(b: Booking) {
  const lines = state.bookingRooms.filter(br => br.bookingId === b.id).map(br => {
    const room = state.rooms.find(r => r.id === br.roomId)!;
    const type = state.roomTypes.find(t => t.id === room.typeId)!.name;
    const disc = br.discountKobo ?? b.discountPerNightKobo;
    return {
      id: br.id, room: room.number, type, nights: b.nights,
      discountPerNight: disc,
      perNightGross: Math.max(br.rateKobo - disc, 0),
      lineTotal: roomLineTotalKobo(br.rateKobo, disc, b.nights)
    };
  });
  const trc = lines.reduce((s, l) => s + l.lineTotal, 0);
  // Other charges (restaurant, bar, laundry, misc) ride on the folio the way
  // desk.rs adds them: totalBills = TRC + other; VAT stays on the room
  // division pending owner question 8.3(1).
  const otherCharges = state.charges.filter(x => x.bookingId === b.id && !x.deletedAt);
  const otherTotal = otherCharges.reduce((s, x) => s + x.amountKobo, 0);
  // VAT once on the folio total, by division (billing.rs mirror).
  const [vat, net] = vatExtractKobo(trc);
  return { trc, vat, net, discountPerNight: b.discountPerNightKobo, vatExempt: false, lines, otherTotal, totalBills: trc + otherTotal };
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

const MOCK_STAFF = [
  { id: "dev-staff-1", fullName: "Benedict Bernard", username: "bernard", role: "Developer" },
  { id: "dev-staff-2", fullName: "Front Desk", username: "reception", role: "Receptionist" }
];

type Args = Record<string, unknown>;
const argStr = (args: Args, key: string): string => args[key] as string;
const argNum = (args: Args, key: string): number => args[key] as number;

type RecordPayload = {
  fullName?: string; phone?: string; email?: string; address?: string; idType?: string; idNumber?: string; notes?: string;
  gender?: string; state?: string; country?: string;
  source?: string; checkInNow?: boolean; checkIn?: string; checkOut?: string; roomIds?: string[]; adults?: number;
  discountPerNight?: number; description?: string; createdBy?: string; guestId?: string;
  vip?: boolean; preferences?: string;
  id?: string;
  category?: string; method?: string; amountKobo?: number; details?: string; paidAt?: string; recordedBy?: string; bookingId?: string;
};

export async function mockInvoke<T>(cmd: string, args: Args): Promise<T> {
  const p = args as RecordPayload;
  switch (cmd) {

    case "db_info":
      return { app: "MacSuite v2.0.0 (Foundation)", schema_version: "7", node_id: "dev-bridge", sqlite_version: "dev bridge" } as T;
    case "profile_get":
      return { ...state.profile } as T;

    case "profile_update": {
      const payload = args.payload as Record<string, string>;
      if (payload.hotelName) state.profile.hotelName = payload.hotelName;
      if (payload.tagline !== undefined) state.profile.tagline = payload.tagline;
      if (payload.address !== undefined) state.profile.address = payload.address;
      if (payload.phone !== undefined) state.profile.phone = payload.phone;
      if (payload.email !== undefined) state.profile.email = payload.email;
      if (payload.bankName !== undefined) state.profile.bankName = payload.bankName;
      if (payload.bankAccountName !== undefined) state.profile.bankAccountName = payload.bankAccountName;
      if (payload.bankAccountNumber !== undefined) state.profile.bankAccountNumber = payload.bankAccountNumber;
      if (payload.rcNumber !== undefined) state.profile.rcNumber = payload.rcNumber;
      if (payload.directorEmail !== undefined) state.profile.directorEmail = payload.directorEmail;
      if (payload.managerSignatureDataUrl !== undefined) state.profile.managerSignature = payload.managerSignatureDataUrl;
      if (payload.hotelStampDataUrl !== undefined) state.profile.hotelStamp = payload.hotelStampDataUrl;
      return ok() as T;
    }
    case "setup_get_state":
      return { setup_complete: state.profile.setupComplete !== 0 && !!(args.forceSetup !== true), hotel_name: state.profile.hotelName } as T;

    case "prefs_get":
      return { mode: state.uiMode } as T;

    case "prefs_set":
      state.uiMode = argStr(args, "value");
      return ok() as T;

    case "login": {
      // Dev bridge: the username decides the role, as in the real seed.
      const username = argStr(args, "username").trim().toLowerCase();
      if (username === "bernard") {
        return { ok: true, role: "Developer", hotel_name: state.profile.hotelName, paletteBrand: state.profile.paletteBrand, paletteAccent: state.profile.paletteAccent, token: "dev-session" } as T;
      }
      if (username === "reception") {
        return { ok: true, role: "Receptionist", hotel_name: state.profile.hotelName, paletteBrand: state.profile.paletteBrand, paletteAccent: state.profile.paletteAccent, token: "dev-session" } as T;
      }
      return { ok: false, error: "Incorrect username or password" } as T;
    }

    case "setup_complete": {
      const payload = args.payload as { hotelName?: string; address?: string; phone?: string; email?: string; logoDataUrl?: string; paletteBrand?: string; paletteAccent?: string; bankName?: string; bankAccountName?: string; bankAccountNumber?: string; rcNumber?: string; directorEmail?: string; managerSignatureDataUrl?: string; hotelStampDataUrl?: string; features?: Profile["features"]; checkoutTime?: string };
      if (payload.hotelName) state.profile.hotelName = payload.hotelName;
      if (payload.address !== undefined) state.profile.address = payload.address;
      if (payload.phone !== undefined) state.profile.phone = payload.phone;
      if (payload.email !== undefined) state.profile.email = payload.email;
      if (payload.logoDataUrl !== undefined) state.profile.logoDataUrl = payload.logoDataUrl;
      if (payload.paletteBrand) state.profile.paletteBrand = payload.paletteBrand;
      if (payload.paletteAccent) state.profile.paletteAccent = payload.paletteAccent;
      if (payload.bankName !== undefined) state.profile.bankName = payload.bankName;
      if (payload.bankAccountName !== undefined) state.profile.bankAccountName = payload.bankAccountName;
      if (payload.bankAccountNumber !== undefined) state.profile.bankAccountNumber = payload.bankAccountNumber;
      if (payload.rcNumber !== undefined) state.profile.rcNumber = payload.rcNumber;
      if (payload.directorEmail !== undefined) state.profile.directorEmail = payload.directorEmail;
      if (payload.managerSignatureDataUrl !== undefined) state.profile.managerSignature = payload.managerSignatureDataUrl;
      if (payload.hotelStampDataUrl !== undefined) state.profile.hotelStamp = payload.hotelStampDataUrl;
      if (payload.features) state.profile.features = payload.features;
      if (payload.checkoutTime) state.profile.checkoutTime = payload.checkoutTime;
      state.profile.setupComplete = 1;
      return ok() as T;
    }

    case "dashboard_stats": {
      const today = todayStr();
      // Occupancy comes from the booking calendar, never the room's state.
      const occupying = (roomId: string) =>
        state.bookings.some(b => b.status === "checked_in" && b.checkIn <= today && b.checkOut > today &&
          state.bookingRooms.some(br => br.bookingId === b.id && br.roomId === roomId));
      const byType = state.roomTypes.map(t => {
        const rooms = state.rooms.filter(r => r.typeId === t.id);
        const co = state.bookingRooms.filter(br => rooms.some(r => r.id === br.roomId) && state.bookings.some(b => b.id === br.bookingId && b.status === "checked_in" && b.checkOut === today)).length;
        const occ = rooms.filter(r => occupying(r.id)).length;
        const ooo = rooms.filter(r => r.state === "out_of_order").length;
        return { name: t.name, rate: t.rateKobo, total: rooms.length, occupied: occ, available: Math.max(rooms.length - occ - ooo, 0), checkingOut: co, outOfOrder: ooo };
      });
      const occAll = state.rooms.filter(r => occupying(r.id)).length;
      const oooAll = state.rooms.filter(r => r.state === "out_of_order").length;
      return {
        totalRooms: state.rooms.length,
        occupied: occAll,
        available: Math.max(state.rooms.length - occAll - oooAll, 0),
        checkingOut: state.bookings.filter(b => b.status === "checked_in" && b.checkOut === today).length,
        arrival: state.bookings.filter(b => b.status === "reserved" && b.checkIn === today).length,
        outOfOrder: oooAll,
        byType
      } as T;
    }

    case "rack_grid": {
      const start: string = argStr(args, "startDate");
      const days: number = argNum(args, "days");
      const dates = Array.from({ length: days }, (_, i) => addDays(start, i));
      const rows = [...state.rooms]
        .sort((a, b) => a.number.localeCompare(b.number, undefined, { numeric: true }))
        .map(room => {
          const type = state.roomTypes.find(t => t.id === room.typeId)!.name;
          const spans = state.bookingRooms.filter(br => br.roomId === room.id).map(br => {
            const b = state.bookings.find(x => x.id === br.bookingId)!;
            if (b.status === "cancelled") return null;
            const guest = state.guests.find(g => g.id === b.guestId)!;
            return { bookingId: b.id, code: b.code, guestName: guest.fullName, status: b.status, checkIn: b.checkIn, checkOut: b.checkOut };
          }).filter((s): s is NonNullable<typeof s> => s !== null);
          return { roomId: room.id, room: room.number, type, state: room.state, spans };
        });
      return { dates, today: todayStr(), rows } as T;
    }

    case "rooms_board": {
      const today = todayStr();
      return state.rooms.map(r => {
        const t = state.roomTypes.find(x => x.id === r.typeId)!;
        const covers = state.bookingRooms.filter(br => br.roomId === r.id).map(br => state.bookings.find(b => b.id === br.bookingId)!).filter(b => b && (b.status === "reserved" || b.status === "checked_in") && b.checkIn <= today && b.checkOut > today);
        const cur = covers.sort((a, b) => (a.status === "checked_in" ? 0 : 1) - (b.status === "checked_in" ? 0 : 1) || a.checkIn.localeCompare(b.checkIn))[0];
        const nxt = state.bookingRooms.filter(br => br.roomId === r.id).map(br => state.bookings.find(b => b.id === br.bookingId)!).filter(b => b && b.status === "reserved" && b.checkIn > today).sort((a, b) => a.checkIn.localeCompare(b.checkIn))[0];
        const name = (x?: Booking) => (x ? state.guests.find(g => g.id === x.guestId)!.fullName : null);
        const status: RoomBoardRow["status"] = r.state === "out_of_order" ? "out_of_order"
          : cur && cur.status === "checked_in" ? "occupied"
          : (cur && cur.status === "reserved") || nxt ? "reserved"
          : "available";
        return { id: r.id, number: r.number, state: r.state, type: t.name, rate: t.rateKobo,
          status,
          occupancy: cur ? (cur.status === "checked_in" ? "occupied" : "reserved") : "free",
          currentGuest: name(cur), nextGuest: name(nxt) };
      }) as T;
    }

    case "room_set_state": {
      const st = argStr(args, "state");
      if (!["ready", "dirty", "out_of_order"].includes(st)) throw "Room state must be Ready (clean), Dirty or Out of order";
      state.rooms.find(r => r.id === argStr(args, "roomId"))!.state = st;
      return ok() as T;
    }

    case "booking_line_discount": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      if (b.status !== "reserved" && b.status !== "checked_in") throw "Only a reservation or an in-house stay can take a discount change";
      const br = state.bookingRooms.find(x => x.id === argStr(args, "bookingRoomId") && x.bookingId === b.id);
      if (!br) throw "That room line was not found on this booking";
      const dk = typeof args.discountKobo === "number" ? args.discountKobo : -1;
      if (dk < 0) throw "A room discount cannot be negative";
      if (dk >= br.rateKobo) throw "Room discount " + naira(dk) + " cannot be equal to or above its rate " + naira(br.rateKobo) + " per night";
      br.discountKobo = dk;
      return { ok: true, discountKobo: dk } as T;
    }

    case "bookings_list": {
      const rows = state.bookings
        .filter(b => (!args.status || b.status === args.status) && (!args.fromDate || b.checkOut >= (args.fromDate as string)))
        .sort((a, b) => a.checkIn.localeCompare(b.checkIn))
        .map(b => ({
          id: b.id, code: b.code, guestName: state.guests.find(g => g.id === b.guestId)!.fullName,
          status: b.status, source: b.source, checkIn: b.checkIn, checkOut: b.checkOut,
          nights: b.nights, roomCount: state.bookingRooms.filter(br => br.bookingId === b.id).length,
          discountPerNight: b.discountPerNightKobo
        }));
      return rows as T;
    }

    case "booking_get": {
      const key = argStr(args, "id");
      const b = state.bookings.find(x => x.id === key || x.code === key);
      if (!b) throw "Booking not found";
      const guest = state.guests.find(g => g.id === b.guestId)!;
      return {
        id: b.id, code: b.code, guestId: b.guestId, status: b.status, source: b.source, checkIn: b.checkIn, checkOut: b.checkOut,
        nights: b.nights, adults: b.adults, discountPerNight: b.discountPerNightKobo, notes: b.notes, createdBy: b.createdBy, createdAt: b.createdAt,
        guestName: guest.fullName, guestPhone: guest.phone, guestEmail: guest.email,
        guestAddress: guest.address, guestIdType: guest.idType, guestIdNumber: guest.idNumber,
        guestGender: guest.gender ?? "", guestState: guest.state ?? "", guestCountry: guest.country ?? "",
        payments: state.payments.filter(x => x.bookingId === b.id).map(x => ({
          id: x.id, bookingId: x.bookingId, category: x.category, method: x.method,
          amountKobo: x.amountKobo, details: x.details, paidAt: x.paidAt, recordedBy: x.recordedBy
        })),
        rooms: state.bookingRooms.filter(br => br.bookingId === b.id).map(br => {
          const r = state.rooms.find(x => x.id === br.roomId)!;
          return { bookingRoomId: br.id, roomId: r.id, room: r.number, type: state.roomTypes.find(t => t.id === r.typeId)!.name, rate: br.rateKobo };
        }),
        charges: state.charges.filter(x => x.bookingId === b.id && !x.deletedAt).map(x => ({
          id: x.id, category: x.category, description: x.description,
          amountKobo: x.amountKobo, recordedBy: x.recordedBy, createdAt: x.createdAt
        })),
        bill: billFor(b),
        keycards: state.keycards.filter(k => k.bookingId === b.id).map(k => ({
          id: k.id, room: state.rooms.find(r => r.id === k.roomId)!.number, cardCode: k.cardCode,
          vendor: k.vendor, status: k.status, issuedAt: k.issuedAt, expiresAt: k.expiresAt, deactivatedAt: k.deactivatedAt
        }))
      } as T;
    }

    case "booking_create": {
      const phone = (p.phone ?? "").trim();
      const idNumber = (p.idNumber ?? "").trim();
      const guestId = p.guestId
        ?? (() => {
          // One person, one record: a returning guest matches on phone or ID.
          const existing = state.guests.find(g => (phone !== "" && g.phone === phone) || (idNumber !== "" && g.idNumber === idNumber));
          if (existing) {
            if (existing.fullName === "") existing.fullName = p.fullName ?? "";
            if (!existing.gender && p.gender) existing.gender = p.gender;
            if (!existing.state && p.state) existing.state = p.state;
            if (!existing.country && p.country) existing.country = p.country;
            if (!existing.idNumber && idNumber) existing.idNumber = idNumber;
            if (!existing.phone && phone) existing.phone = phone;
            return existing.id;
          }
          const g: Guest = { id: uuid(), fullName: p.fullName ?? "", phone, email: p.email ?? "", address: p.address ?? "", idType: p.idType ?? "NIN", idNumber, notes: "", gender: p.gender ?? "", state: p.state ?? "", country: p.country ?? "Nigeria" };
          state.guests.push(g); return g.id;
        })();
      const nights = nightsBetween(p.checkIn ?? "", p.checkOut ?? "");
      const today = todayStr();
      if ((p.checkIn ?? "") > today) throw "This reservation starts on " + p.checkIn + "; check-in opens on the arrival day";
      // The rate is the server's room-type rate; the client's number is ignored.
      // Per-room discounts (Benedict, Dec 19 2026): each room carries its
      // own discount per night; the legacy single field still prices every line.
      const roomPicks: Array<{ roomId?: string; discountKobo?: number }> =
        (p as { rooms?: Array<{ roomId?: string; discountKobo?: number }> }).rooms ??
        (p.roomIds ?? []).map(rid => ({ roomId: rid }));
      const picks = roomPicks.map(x => {
        const room = state.rooms.find(r => r.id === (x.roomId ?? ""));
        if (!room) throw "A selected room no longer exists";
        const type = state.roomTypes.find(t => t.id === room.typeId)!;
        return { rid: x.roomId ?? "", number: room.number, rateKobo: type.rateKobo, discKobo: x.discountKobo ?? 0 };
      });
      if (!picks.length) throw "Pick at least one room";
      const discount = p.discountPerNight ?? 0;
      const minRate = Math.min(...picks.map(x => x.rateKobo));
      if (discount < 0) throw "Discount per night cannot be negative";
      if (discount >= minRate) throw "Discount per night " + naira(discount) + " cannot be equal to or above the room rate " + naira(minRate) + " per night";
      const lineDiscounts = discount > 0 ? picks.map(() => discount) : picks.map(x => x.discKobo);
      for (let i = 0; i < picks.length; i++) {
        if (lineDiscounts[i] < 0) throw "A room discount cannot be negative";
        if (lineDiscounts[i] >= picks[i].rateKobo) throw "Room " + picks[i].number + "'s discount " + naira(lineDiscounts[i]) + " cannot be equal to or above its rate " + naira(picks[i].rateKobo) + " per night";
      }
      // A walk-in that checks in on save passes the same three guards.
      if (p.checkInNow) {
        for (const x of picks) {
          const room = state.rooms.find(r => r.id === x.rid)!;
          if (room.state === "out_of_order") throw "Room " + room.number + " is marked Out of order; it cannot take a guest until it is back in service";
          if (room.state === "dirty") throw "Room " + room.number + " is marked Dirty (needs cleaning); housekeeping must clear it before check-in";
          const other = state.bookings.some(ob => (ob.status === "reserved" || ob.status === "checked_in") && ob.checkIn <= today && ob.checkOut > today && state.bookingRooms.some(br => br.bookingId === ob.id && br.roomId === x.rid));
          if (other) throw "Room " + room.number + " still holds a stay that has not checked out";
        }
      }
      if (!p.checkInNow && (p.checkIn ?? "") <= today) throw "A reservation must start on a date ahead of today; use Check-in for a guest arriving today";
      if (p.checkInNow && (p.checkIn ?? "") !== today) throw "A check-in must be dated today (" + today + "); pick today's date or make it a reservation";
      const b: Booking = {
        id: uuid(), code: "MS-DEV-" + String(state.bookings.length + 10001).padStart(5, "0"), guestId, source: p.source ?? "walk_in",
        status: p.checkInNow ? "checked_in" : "reserved", checkIn: p.checkIn ?? "", checkOut: p.checkOut ?? "",
        nights, adults: p.adults && p.adults > 0 ? p.adults : 1, discountPerNightKobo: discount,
        notes: p.notes ?? "", createdBy: p.createdBy ?? "", createdAt: new Date().toISOString()
      };
      state.bookings.push(b);
      picks.forEach((x, i) => {
        state.bookingRooms.push({ id: uuid(), bookingId: b.id, roomId: x.rid, rateKobo: x.rateKobo, discountKobo: lineDiscounts[i] });
      });
      if (p.checkInNow) {
        issueCards({ bookingId: b.id, rooms: picks.map(x => x.rid) });
      }
      return ok({ id: b.id, code: b.code }) as T;
    }

    case "booking_cancel": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      b.status = "cancelled";
      state.keycards.filter(k => k.bookingId === b.id && k.status === "active").forEach(k => { k.status = "inactive"; k.deactivatedAt = new Date().toISOString(); });
      return ok() as T;
    }

    case "booking_check_in": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      if (b.status !== "reserved") throw "Only a reserved booking can be checked in";
      const today = todayStr();
      if (b.checkIn > today) throw "This reservation starts on " + b.checkIn + "; check-in opens on the arrival day";
      const brs = state.bookingRooms.filter(br => br.bookingId === b.id);
      for (const br of brs) {
        const room = state.rooms.find(r => r.id === br.roomId)!;
        if (room.state === "out_of_order") throw "Room " + room.number + " is marked Out of order; it cannot take a guest until it is back in service";
        if (room.state === "dirty") throw "Room " + room.number + " is marked Dirty (needs cleaning); housekeeping must clear it before check-in";
        const other = state.bookings.some(x => x.id !== b.id && (x.status === "reserved" || x.status === "checked_in") && x.checkIn <= today && x.checkOut > today && state.bookingRooms.some(y => y.bookingId === x.id && y.roomId === br.roomId));
        if (other) throw "Room " + room.number + " still holds a stay that has not checked out";
      }
      b.status = "checked_in";
      issueCards({ bookingId: b.id, rooms: brs.map(br => br.roomId) });
      return ok() as T;
    }

    case "booking_extend": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      if (b.status === "checked_out") throw "A completed stay cannot be extended";
      if (b.status === "cancelled") throw "A cancelled booking cannot be extended";
      const newCo = argStr(args, "newCheckOut");
      // The rack edge drag shortens a stay as well as growing it: the
      // floor is one remaining night, and an in-house check-out never
      // lands in the past.
      if (newCo <= b.checkIn) throw "A stay must keep at least one night: pick a check-out after the check-in";
      if (b.status === "checked_in" && newCo < todayStr()) throw "An in-house stay's check-out cannot be moved into the past";
      const rooms = state.bookingRooms.filter(br => br.bookingId === b.id);
      for (const br of rooms) {
        const room = state.rooms.find(r => r.id === br.roomId)!;
        if (room.state === "out_of_order") throw `Room ${room.number} is out of order and cannot take the extra nights`;
        let d = b.checkOut;
        while (d < newCo) {
          const clash = state.bookingRooms.some(x => {
            if (x.roomId !== br.roomId || x.bookingId === b.id) return false;
            const ob = state.bookings.find(y => y.id === x.bookingId);
            return !!ob && (ob.status === "reserved" || ob.status === "checked_in") && ob.checkIn < d && d < ob.checkOut;
          });
          if (clash) throw `Room ${room.number} is already booked for ${d}`;
          d = addDays(d, 1);
        }
      }
      b.nights = nightsBetween(b.checkIn, newCo);
      b.checkOut = newCo;
      for (const k of state.keycards.filter(x => x.bookingId === b.id && x.status === "active")) k.expiresAt = newCo + " " + state.profile.checkoutTime;
      return { ok: true, id: b.id, nights: b.nights } as unknown as T;
    }

    case "booking_change_room": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      if (b.status !== "reserved" && b.status !== "checked_in") throw "Only a reservation or an in-house stay can change rooms";
      const newRoom = state.rooms.find(r => r.id === argStr(args, "newRoomId"));
      if (!newRoom) throw "The new room was not found";
      if (newRoom.state === "out_of_order") throw "Room " + newRoom.number + " is out of order and cannot take a guest";
      const br = state.bookingRooms.find(x => x.id === argStr(args, "bookingRoomId") && x.bookingId === b.id);
      if (!br) throw "That room assignment was not found on this booking";
      const oldRoom = state.rooms.find(r => r.id === br.roomId)!;
      if (br.roomId === newRoom.id) return ok() as T;
      if (state.bookingRooms.some(x => x.bookingId === b.id && x.id !== br.id && x.roomId === newRoom.id)) throw "Room " + newRoom.number + " is already on this booking";
      for (let i = 0; i < b.nights; i++) {
        const d = addDays(b.checkIn, i);
        const clash = state.bookingRooms.some(x => {
          if (x.roomId !== newRoom.id || x.bookingId === b.id) return false;
          const ob = state.bookings.find(y => y.id === x.bookingId);
          return !!ob && (ob.status === "reserved" || ob.status === "checked_in") && ob.checkIn <= d && d < ob.checkOut;
        });
        if (clash) throw `Room ${newRoom.number} is already booked for ${d}`;
      }
      if (b.status === "checked_in") {
        state.keycards.filter(k => k.bookingId === b.id && k.roomId === br.roomId && k.status === "active").forEach(k => { k.status = "inactive"; k.deactivatedAt = new Date().toISOString(); });
      }
      br.roomId = newRoom.id;
      br.rateKobo = state.roomTypes.find(t => t.id === newRoom.typeId)!.rateKobo;
      return ok() as T;
    }

    case "booking_move": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      if (b.status !== "reserved") throw "Only a reservation can be moved to a new date; an in-house stay is extended instead";
      const newIn = argStr(args, "newCheckIn");
      if (newIn < todayStr()) throw "A reservation cannot move to a day that has passed";
      // A drag can land the reservation on another room as well as another
      // date: the old room's assignment leaves and a new one is written at
      // the target room's own rate. Only a single-room booking moves this
      // way from the rack.
      const srcRoomId = typeof args.sourceRoomId === "string" ? args.sourceRoomId : undefined;
      const dstRoomId = typeof args.newRoomId === "string" ? args.newRoomId : undefined;
      const changingRoom = !!(srcRoomId && dstRoomId && srcRoomId !== dstRoomId);
      const rooms = state.bookingRooms.filter(br => br.bookingId === b.id);
      const dstRoom = changingRoom ? state.rooms.find(r => r.id === dstRoomId) : undefined;
      if (changingRoom && !dstRoom) throw "The target room was not found";
      if (changingRoom && dstRoom!.state === "out_of_order") throw `Room ${dstRoom!.number} is out of order and cannot take a guest`;
      if (changingRoom && rooms.length > 1) throw "This booking holds several rooms; move it from the booking card";
      const nights = nightsBetween(b.checkIn, b.checkOut);
      const newOut = addDays(newIn, nights);
      const checkRooms: { id: string; number: string }[] = changingRoom
        ? [{ id: dstRoom!.id, number: dstRoom!.number }]
        : rooms.map(br => ({ id: br.roomId, number: state.rooms.find(r => r.id === br.roomId)!.number }));
      for (const rm of checkRooms) {
        for (let i = 0; i < nights; i++) {
          const d = addDays(newIn, i);
          const clash = state.bookingRooms.some(x => {
            if (x.roomId !== rm.id || x.bookingId === b.id) return false;
            const ob = state.bookings.find(y => y.id === x.bookingId);
            return !!ob && (ob.status === "reserved" || ob.status === "checked_in") && ob.checkIn <= d && d < ob.checkOut;
          });
          if (clash) throw `Room ${rm.number} is already booked for ${d}`;
        }
      }
      b.checkIn = newIn;
      b.checkOut = newOut;
      if (changingRoom) {
        const br = rooms.find(x => x.roomId === srcRoomId)!;
        br.roomId = dstRoom!.id;
        br.rateKobo = state.roomTypes.find(t => t.id === dstRoom!.typeId)!.rateKobo;
      }
      return { ok: true, checkIn: newIn, checkOut: newOut, nights } as unknown as T;
    }

    case "booking_check_out": {
      const b = state.bookings.find(x => x.id === argStr(args, "id"));
      if (!b) throw "Booking not found";
      if (b.status !== "checked_in") throw "Only a checked-in guest can be checked out";
      // Early check-out releases the unused nights: the bill rebuilds from
      // the nights actually stayed.
      const today = todayStr();
      if (b.checkOut > today) {
        // A guest who arrives and leaves the same day is a day-use stay:
        // zero nights, not an error.
        b.nights = b.checkIn === today ? 0 : nightsBetween(b.checkIn, today);
        b.checkOut = today;
      }
      b.status = "checked_out";
      state.bookingRooms.filter(br => br.bookingId === b.id).forEach(br => {
        state.rooms.find(r => r.id === br.roomId)!.state = "dirty";
        state.housekeeping.push({ id: uuid(), roomId: br.roomId, task: "clean", status: "pending", assignedTo: "", notes: "Auto-opened at check-out", startedAt: null, completedAt: null, createdAt: new Date().toISOString() });
      });
      state.keycards.filter(k => k.bookingId === b.id && k.status === "active").forEach(k => { k.status = "inactive"; k.deactivatedAt = new Date().toISOString(); });
      return ok() as T;
    }

    case "guests_list": {
      const q = (argStr(args, "query") ?? "").toLowerCase();
      return state.guests.filter(g => !q || g.fullName.toLowerCase().includes(q) || g.phone.toLowerCase().includes(q) || g.email.toLowerCase().includes(q)).map(g => ({ ...g })) as T;
    }

    case "guest_add": {
      const phone = (p.phone ?? "").trim();
      const idNumber = (p.idNumber ?? "").trim();
      const existing = state.guests.find(g => (phone !== "" && g.phone === phone) || (idNumber !== "" && g.idNumber === idNumber));
      if (existing) {
        if (existing.fullName === "") existing.fullName = p.fullName ?? "";
        if (!existing.email && p.email) existing.email = p.email;
        if (!existing.gender && p.gender) existing.gender = p.gender;
        if (!existing.state && p.state) existing.state = p.state;
        if (!existing.country && p.country) existing.country = p.country;
        if (!existing.idNumber && idNumber) existing.idNumber = idNumber;
        if (!existing.phone && phone) existing.phone = phone;
        return ok({ id: existing.id, matched: true }) as T;
      }
      const g: Guest = {
        id: uuid(), fullName: p.fullName ?? "", phone, email: p.email ?? "",
        address: p.address ?? "", idType: p.idType ?? "NIN", idNumber, notes: p.notes ?? "",
        gender: p.gender ?? "", state: p.state ?? "", country: p.country ?? "Nigeria"
      };
      state.guests.push(g);
      return ok({ id: g.id, matched: false }) as T;
    }

    case "guest_match": {
      const phone = (argStr(args, "phone") ?? "").trim();
      const idNumber = (argStr(args, "idNumber") ?? "").trim();
      if (!phone && !idNumber) return null as T;
      const g = state.guests.find(g => (phone !== "" && g.phone === phone) || (idNumber !== "" && g.idNumber === idNumber));
      return (g ? { id: g.id, fullName: g.fullName, phone: g.phone, email: g.email, address: g.address, idType: g.idType, idNumber: g.idNumber, gender: g.gender ?? "", state: g.state ?? "", country: g.country ?? "" } : null) as T;
    }

    case "rooms_list":
      return state.rooms.map(r => ({
        id: r.id, number: r.number,
        typeName: state.roomTypes.find(t => t.id === r.typeId)!.name,
        rate: state.roomTypes.find(t => t.id === r.typeId)!.rateKobo, state: r.state
      })) as T;

    case "room_types_list":
      return state.roomTypes.map(t => ({ id: t.id, name: t.name, rate: t.rateKobo })) as T;

    case "room_type_add": {
      const t: RoomType = { id: uuid(), name: argStr(args, "name"), rateKobo: argNum(args, "rateKobo") };
      state.roomTypes.push(t);
      return ok({ id: t.id }) as T;
    }

    case "room_add": {
      const t = state.roomTypes.find(x => x.name === argStr(args, "typeName"))!;
      const r: Room = { id: uuid(), number: argStr(args, "number"), typeId: t.id, state: "ready" };
      state.rooms.push(r);
      return ok({ id: r.id }) as T;
    }

    case "staff_list":
      return MOCK_STAFF as T;

    case "memo_list":
      return [...state.memos].slice(-20).reverse() as T;

    case "memo_add": {
      state.memos.push({ id: uuid(), body: argStr(args, "body"), author: argStr(args, "author"), createdAt: new Date().toISOString() });
      return ok() as T;
    }

    // Dev-bridge sample for the accounting subscription gate: the current
    // month onward is covered so the screens stay browsable, and earlier
    // months show the uncovered warning. Production builds never ship this
    // file; the real answer comes from accounting_gate_impl.
    case "accounting_gate": {
      const now = new Date();
      const y = now.getFullYear();
      const currentMonth = `${y}-${String(now.getMonth() + 1).padStart(2, "0")}`;
      const payload = (args.payload ?? {}) as Record<string, string>;
      const month = payload.month ?? "";
      const year = month ? month.slice(0, 4) : String(y);
      const months: string[] = [];
      for (let m = 1; m <= 12; m++) {
        const ym = `${year}-${String(m).padStart(2, "0")}`;
        if (ym >= currentMonth) months.push(ym);
      }
      return { active: true, month, covered: month !== "" ? months.includes(month) : true, year, months, currentMonth, currentCovered: true } as T;
    }

    // Dev-bridge sample for the Sales analysis view so the screen can be
    // browsed without the Rust backend. Production builds never ship this
    // file; the real numbers always come from sales_analysis_impl.
    case "sales_analysis": {
      const todayStr = new Date().toISOString().slice(0, 10);
      const rate = 19_250;
      const stays = state.bookings.filter((b) => b.status === "checked_in").map((b) => {
        const guest = state.guests.find((g) => g.id === b.guestId)!;
        const br = state.bookingRooms.find((x) => x.bookingId === b.id)!;
        const room = state.rooms.find((r) => r.id === br.roomId)!;
        const type = state.roomTypes.find((t) => t.id === room.typeId)?.name ?? "";
        const deposits = state.payments.filter((pm) => pm.bookingId === b.id && pm.category === "deposit").reduce((t, pm) => t + pm.amountKobo, 0);
        const payouts = state.payments.filter((pm) => pm.bookingId === b.id && pm.category === "payout").reduce((t, pm) => t + pm.amountKobo, 0);
        const charges = state.charges.filter((c) => c.bookingId === b.id && !c.deletedAt);
        const byCat = (cat: string) => charges.filter((c) => c.category === cat).reduce((t, c) => t + c.amountKobo, 0);
        const roomBrs = state.bookingRooms.filter((x) => x.bookingId === b.id);
        const roomCharges = roomBrs.reduce((t, x) => t + roomLineTotalKobo(x.rateKobo, x.discountKobo ?? b.discountPerNightKobo, b.nights), 0);
        const restaurant = byCat("restaurant"), bar = byCat("bar"), laundry = byCat("laundry"), other = byCat("other");
        const totalBills = roomCharges + restaurant + bar + laundry + other;
        return {
          sn: 0, code: b.code, guest: guest.fullName, room: `${room.number} ${type}`, roomId: br.roomId,
          rateKobo: br.rateKobo, checkIn: b.checkIn, checkOut: b.checkOut, nights: b.nights,
          discountKobo: roomBrs.reduce((t, x) => t + (x.discountKobo ?? b.discountPerNightKobo), 0) * b.nights, roomChargesKobo: roomCharges,
          restaurantKobo: restaurant, barKobo: bar, laundryKobo: laundry, otherKobo: other,
          totalBillsKobo: totalBills, depositKobo: deposits, payoutKobo: payouts,
          balanceKobo: totalBills - deposits + payouts, receivedBy: ""
        };
      }).map((g, i) => ({ ...g, sn: i + 1 }));
      const totalRooms = state.rooms.length;
      const occupied = new Set(
        state.bookingRooms.filter((br) => state.bookings.find((b) => b.id === br.bookingId && b.status === "checked_in")?.id).map((br) => br.roomId)
      ).size;
      const revenue = {
        roomKobo: stays.reduce((t, g) => t + g.roomChargesKobo, 0),
        restaurantKobo: stays.reduce((t, g) => t + g.restaurantKobo, 0),
        barKobo: stays.reduce((t, g) => t + g.barKobo, 0),
        laundryKobo: stays.reduce((t, g) => t + g.laundryKobo, 0),
        hallKobo: 0,
        totalKobo: 0, expensesKobo: 0, creditSalesKobo: 0, netKobo: 0
      };
      revenue.totalKobo = revenue.roomKobo + revenue.restaurantKobo + revenue.barKobo + revenue.laundryKobo;
      const expensesKobo = (state as unknown as { expenditures?: { deletedAt: string | null; totalKobo: number }[] }).expenditures?.filter((e) => !e.deletedAt).reduce((t, e) => t + e.totalKobo, 0) ?? 0;
      revenue.expensesKobo = expensesKobo;
      revenue.netKobo = revenue.totalKobo - expensesKobo;
      const rows = ["cash", "pos", "transfer"].map((m) => ({
        method: m, methodLabel: m === "cash" ? "Cash" : m === "pos" ? "Point of Sales" : "Transfer",
        receivedKobo: state.payments.filter((pm) => pm.category === "deposit" && pm.method === m).reduce((t, pm) => t + pm.amountKobo, 0),
        refundedKobo: state.payments.filter((pm) => pm.category === "payout" && pm.method === m).reduce((t, pm) => t + pm.amountKobo, 0)
      }));
      return {
        month: (args.payload as Record<string, string> | undefined)?.month ?? todayStr.slice(0, 7), day: (args.payload as Record<string, string> | undefined)?.day ?? todayStr,
        days: [{
          date: todayStr, guests: stays.length,
          revenueKobo: revenue.totalKobo, depositsKobo: state.payments.filter((pm) => pm.category === "deposit").reduce((t, pm) => t + pm.amountKobo, 0),
          expensesKobo
        }],
        guests: stays,
        occupancy: {
          totalRooms, occupied, vacant: totalRooms - occupied,
          occupancyRateBp: totalRooms > 0 ? Math.round((occupied * 10_000) / totalRooms) : 0,
          checkInsToday: stays.filter((g) => g.checkIn === todayStr).length,
          checkOutsToday: 0, stayOver: 0
        },
        revenue,
        payments: {
          rows, totalReceivedKobo: rows.reduce((t, r) => t + r.receivedKobo, 0),
          totalRefundedKobo: rows.reduce((t, r) => t + r.refundedKobo, 0),
          totalKobo: rows.reduce((t, r) => t + r.receivedKobo - r.refundedKobo, 0)
        }
      } as T;
    }

    case "chart_ledger": {
      const out = state.bookings
        .filter(b => b.status === "checked_in" || b.status === "checked_out")
        .sort((a, b) => a.checkIn.localeCompare(b.checkIn))
        .map(b => {
          const guest = state.guests.find(g => g.id === b.guestId)!;
          const lines = state.bookingRooms.filter(br => br.bookingId === b.id).map(br => {
            const room = state.rooms.find(r => r.id === br.roomId)!;
            return { number: room.number, gross: roomLineTotalKobo(br.rateKobo, b.discountPerNightKobo, b.nights) };
          });
          const dues = lines.reduce((t, l) => t + l.gross, 0);
          const deposits = state.payments.filter(pm => pm.bookingId === b.id && pm.category === "deposit").reduce((t, pm) => t + pm.amountKobo, 0);
          const payouts = state.payments.filter(pm => pm.bookingId === b.id && pm.category === "payout").reduce((t, pm) => t + pm.amountKobo, 0);
          return {
            id: b.id, guestId: b.guestId, code: b.code, guest: guest.fullName, status: b.status,
            checkIn: b.checkIn, checkOut: b.checkOut, adults: b.adults, nights: b.nights,
            discountPerNight: b.discountPerNightKobo,
            rooms: lines.map(l => l.number).join(", "),
            totalDues: dues, balance: dues - deposits + payouts
          };
        });
      return out as T;
    }

    case "payment_record": {
      state.payments.push({
        id: uuid(), bookingId: p.bookingId ?? "", category: p.category ?? "deposit", method: p.method ?? "cash",
        amountKobo: p.amountKobo ?? 0, details: p.details ?? "", paidAt: p.paidAt ?? new Date().toISOString(), recordedBy: ((args.actor as string) ?? "") || p.recordedBy || ""
      });
      return ok() as T;
    }

    case "charge_add": {
      const cat = p.category ?? "";
      if (!["restaurant", "bar", "laundry", "other"].includes(cat)) throw "Category must be Restaurant, Bar, Laundry or Other";
      if (!((p.amountKobo ?? 0) > 0)) throw "Amount must be greater than zero";
      if (!p.bookingId || !state.bookings.some(b => b.id === p.bookingId)) throw "Booking not found";
      state.charges.push({
        id: uuid(), bookingId: p.bookingId ?? "", category: cat, description: p.description ?? "",
        amountKobo: p.amountKobo ?? 0, recordedBy: ((args.actor as string) ?? "") || p.recordedBy || "Reception",
        createdAt: new Date().toISOString(), deletedAt: null
      });
      return ok() as T;
    }

        case "menu_items_list":
      return state.menuItems.map((i) => ({ id: i.id, name: i.name, category: i.category, priceKobo: i.priceKobo })) as unknown as T;

    case "menu_item_add": {
      const pl = p as unknown as Record<string, unknown>;
      const name = String(pl.name ?? "").trim();
      const category = String(pl.category ?? "restaurant");
      const priceKobo = Number(pl.priceKobo ?? 0);
      if (!name) throw "The item name is required.";
      if (!(priceKobo > 0)) throw "The item price must be greater than zero.";
      const existing = state.menuItems.find((i) => i.name === name && i.category === category);
      if (existing) { existing.priceKobo = priceKobo; return { id: existing.id, name, category, priceKobo } as unknown as T; }
      const item: MenuItem = { id: uuid(), name, category, priceKobo };
      state.menuItems.push(item);
      return item as unknown as T;
    }

    case "menu_item_delete": {
      const idx = state.menuItems.findIndex((i) => i.id === args.id);
      if (idx < 0) throw "Menu item not found";
      state.menuItems.splice(idx, 1);
      return ok() as T;
    }

    case "menu_item_update": {
      const pl = p as unknown as Record<string, unknown>;
      const id = String(pl.id ?? "");
      const name = String(pl.name ?? "").trim();
      const category = String(pl.category ?? "restaurant");
      const priceKobo = Number(pl.priceKobo ?? 0);
      const item = state.menuItems.find((i) => i.id === id);
      if (!item) throw "Menu item not found";
      if (!name) throw "The item name is required.";
      if (!(priceKobo > 0)) throw "The item price must be greater than zero.";
      if (state.menuItems.some((i) => i.id !== id && i.name === name && i.category === category))
        throw "Another item already carries this name in this category.";
      item.name = name; item.category = category; item.priceKobo = priceKobo;
      return { id, name, category, priceKobo } as unknown as T;
    }

    case "laundry_services_list":
      return state.laundryItems.map((i) => ({ id: i.id, name: i.name, service: i.service, priceKobo: i.priceKobo })) as unknown as T;

    case "laundry_service_add": {
      const pl = p as unknown as Record<string, unknown>;
      const name = String(pl.name ?? "").trim();
      const service = String(pl.service ?? "Wash").trim();
      const priceKobo = Number(pl.priceKobo ?? 0);
      if (!name) throw "The laundry item name is required.";
      if (!(priceKobo > 0)) throw "The service price must be greater than zero.";
      const existing = state.laundryItems.find((i) => i.name === name && i.service === service);
      if (existing) { existing.priceKobo = priceKobo; return { id: existing.id, name, service, priceKobo } as unknown as T; }
      const item: LaundryItem = { id: uuid(), name, service, priceKobo };
      state.laundryItems.push(item);
      return item as unknown as T;
    }

    case "laundry_service_update": {
      const pl = p as unknown as Record<string, unknown>;
      const id = String(pl.id ?? "");
      const name = String(pl.name ?? "").trim();
      const service = String(pl.service ?? "Wash").trim();
      const priceKobo = Number(pl.priceKobo ?? 0);
      const item = state.laundryItems.find((i) => i.id === id);
      if (!item) throw "Laundry service not found";
      if (!name) throw "The laundry item name is required.";
      if (!(priceKobo > 0)) throw "The service price must be greater than zero.";
      if (state.laundryItems.some((i) => i.id !== id && i.name === name && i.service === service))
        throw "Another laundry item already carries this name for this service.";
      item.name = name; item.service = service; item.priceKobo = priceKobo;
      return { id, name, service, priceKobo } as unknown as T;
    }

    case "laundry_service_delete": {
      const idx = state.laundryItems.findIndex((i) => i.id === args.id);
      if (idx < 0) throw "Laundry service not found";
      state.laundryItems.splice(idx, 1);
      return ok() as T;
    }

    case "license_generate": {
      const pl = p as unknown as { modules?: string[]; expiresAt?: string };
      const mods = (pl.modules ?? []).filter(Boolean);
      if (!mods.length) throw "Pick at least one module to license.";
      return { code: `MS2:${mods.join(",")}:${pl.expiresAt ?? ""}:devmock`, modules: mods, expiresAt: pl.expiresAt ?? "" } as unknown as T;
    }

    case "license_accept": {
      const code = String((p as unknown as { code?: string }).code ?? "").trim();
      if (!code) throw "Type the license code exactly as the Developer issued it.";
      const parts = code.split(":");
      if (parts.length !== 4 || parts[0] !== "MS2" || !parts[1]) throw "That is not a MacSuite license code; check it against the one the Developer sent.";
      if (parts[3] !== "devmock" && parts[3].length < 16) throw "That license code is not genuine; ask the Developer to reissue it.";
      const mods = parts[1].split(",").map((s) => s.trim()).filter(Boolean);
      const expiresAt = parts[2];
      if (expiresAt && new Date(`${expiresAt}T12:00:00Z`).getTime() < Date.now()) throw "That license has expired; ask the Developer for a new one.";
      const actor = typeof args.actor === "string" ? args.actor : "Manager";
      const existing = state.licenses.find((l) => l.code === code);
      if (existing) { existing.modules = mods.join(","); existing.acceptedBy = actor; existing.acceptedAt = new Date().toISOString(); existing.active = true; }
      else state.licenses.push({ id: uuid(), code, modules: mods.join(","), expiresAt, acceptedBy: actor, acceptedAt: new Date().toISOString(), active: true });
      return { ok: true, modules: mods, expiresAt } as unknown as T;
    }

    case "licenses_list":
      return state.licenses.map((l) => ({ id: l.id, code: l.code, modules: l.modules, expiresAt: l.expiresAt, acceptedBy: l.acceptedBy, acceptedAt: l.acceptedAt, active: l.active })) as unknown as T;

    case "charges_summary": {
      const cat = p.category ?? "";
      const live = state.charges.filter((c) => c.category === cat && !c.deletedAt);
      const lagos = new Date(Date.now() + 3600000).toISOString().slice(0, 10);
      const month = lagos.slice(0, 7);
      const dayOf = (iso: string) => new Date(new Date(iso).getTime() + 3600000).toISOString().slice(0, 10);
      const today = live.filter((c) => c.createdAt && dayOf(c.createdAt) === lagos);
      const inMonth = live.filter((c) => c.createdAt && dayOf(c.createdAt).startsWith(month));
      const recent = [...live]
        .sort((a, b) => (b.createdAt ?? "").localeCompare(a.createdAt ?? ""))
        .slice(0, 15)
        .map((c) => {
          const b = state.bookings.find((x) => x.id === c.bookingId);
          return {
            id: c.id, description: c.description, amountKobo: c.amountKobo, createdAt: c.createdAt, recordedBy: c.recordedBy,
            bookingCode: b?.code ?? "", guest: (b as unknown as { guestName?: string })?.guestName ?? "", room: ""
          };
        });
      return {
        today: { count: today.length, kobo: today.reduce((s, c) => s + c.amountKobo, 0) },
        month: { count: inMonth.length, kobo: inMonth.reduce((s, c) => s + c.amountKobo, 0) },
        recent
      } as unknown as T;
    }

case "charge_delete": {
      const c = state.charges.find(x => x.id === (p.id as string));
      if (!c) throw "Charge not found";
      c.deletedAt = new Date().toISOString();
      return ok() as T;
    }

    case "keycards_list":
      return state.keycards.map(k => ({
        id: k.id, bookingCode: state.bookings.find(b => b.id === k.bookingId)?.code ?? "", room: state.rooms.find(r => r.id === k.roomId)?.number ?? "",
        cardCode: k.cardCode, vendor: k.vendor, status: k.status, issuedAt: k.issuedAt, expiresAt: k.expiresAt, deactivatedAt: k.deactivatedAt
      })) as T;

    case "keycard_deactivate": {
      const k = state.keycards.find(x => x.id === argStr(args, "id"));
      if (k) { k.status = "inactive"; k.deactivatedAt = new Date().toISOString(); }
      return ok() as T;
    }

    case "housekeeping_list": {
      const rank = (s: string) => (s === "pending" ? 0 : s === "in_progress" ? 1 : 2);
      const staffOf = (id: string) => MOCK_STAFF.find(s => s.id === id)?.fullName ?? "";
      return state.housekeeping
        .slice()
        .sort((a, b) => rank(a.status) - rank(b.status) || b.createdAt.localeCompare(a.createdAt))
        .map(t => {
          const room = state.rooms.find(r => r.id === t.roomId)!;
          return {
            id: t.id, roomId: t.roomId, room: room.number,
            type: state.roomTypes.find(x => x.id === room.typeId)!.name,
            task: t.task, status: t.status, assignedTo: t.assignedTo,
            assignee: staffOf(t.assignedTo), notes: t.notes,
            startedAt: t.startedAt, completedAt: t.completedAt, createdAt: t.createdAt
          };
        }) as T;
    }

    case "housekeeping_create": {
      const roomId = (args.payload as Record<string, unknown>).roomId as string;
      const task = ((args.payload as Record<string, unknown>).task as string) || "clean";
      const notes = ((args.payload as Record<string, unknown>).notes as string) || "";
      const room = state.rooms.find(r => r.id === roomId);
      if (!room) throw "Room not found";
      const t: HousekeepingTask = {
        id: uuid(), roomId, task, status: "pending", assignedTo: "", notes,
        startedAt: null, completedAt: null, createdAt: new Date().toISOString()
      };
      state.housekeeping.push(t);
      return ok({ id: t.id }) as T;
    }

    case "housekeeping_set_status": {
      const t = state.housekeeping.find(x => x.id === argStr(args, "id"));
      if (!t) throw "Task not found";
      const status = argStr(args, "status");
      const now = new Date().toISOString();
      if (status === "in_progress") t.startedAt = t.startedAt ?? now;
      else if (status === "done") {
        t.startedAt = t.startedAt ?? now;
        t.completedAt = now;
        if (t.task !== "inspection") {
          const room = state.rooms.find(r => r.id === t.roomId)!;
          if (["dirty", "out_of_order"].includes(room.state)) room.state = "ready";
        }
      } else if (status === "pending") t.completedAt = null;
      t.status = status;
      return ok() as T;
    }

    case "housekeeping_assign": {
      const t = state.housekeeping.find(x => x.id === argStr(args, "id"));
      if (!t) throw "Task not found";
      t.assignedTo = argStr(args, "staffId");
      return ok() as T;
    }

    case "guest_get": {
      const g = state.guests.find(x => x.id === argStr(args, "id"));
      if (!g) throw "Guest not found";
      const visits = state.bookings
        .filter(b => b.guestId === g.id)
        .sort((a, b) => b.checkIn.localeCompare(a.checkIn))
        .slice(0, 100)
        .map(b => {
          const rooms = state.bookingRooms.filter(br => br.bookingId === b.id)
            .map(br => state.rooms.find(r => r.id === br.roomId)!.number).join(", ");
          const paid = state.payments.filter(p => p.bookingId === b.id)
            .reduce((t, p) => t + (p.category === "deposit" ? p.amountKobo : -p.amountKobo), 0);
          const roomsTotal = state.bookingRooms.filter(br => br.bookingId === b.id)
            .reduce((t, br) => t + roomLineTotalKobo(br.rateKobo, b.discountPerNightKobo, b.nights), 0);
          const other = state.charges.filter(c => c.bookingId === b.id && !c.deletedAt)
            .reduce((t, c) => t + c.amountKobo, 0);
          const totalBills = roomsTotal + other;
          return { id: b.id, code: b.code, status: b.status, checkIn: b.checkIn, checkOut: b.checkOut, nights: b.nights, adults: b.adults, rooms, paid, totalBills, balance: totalBills - paid };
        });
      return {
        guest: { id: g.id, fullName: g.fullName, phone: g.phone, email: g.email, address: g.address, idType: g.idType, idNumber: g.idNumber, notes: g.notes, gender: g.gender ?? "", state: g.state ?? "", country: g.country ?? "", vip: !!g.vip, preferences: g.preferences ?? "", createdAt: null },
        visits,
        totalVisits: visits.length,
        totalNights: visits.reduce((t, v) => t + v.nights, 0),
        totalPaid: visits.reduce((t, v) => t + v.paid, 0),
        totalBills: visits.reduce((t, v) => t + v.totalBills, 0),
        totalBalance: visits.reduce((t, v) => t + v.balance, 0)
      } as T;
    }

    case "guest_id_image_set": return { ok: true } as T;
    case "guest_id_image_get": return { mime: "", b64: "" } as T;
    case "scan_id_scanner_list": return { devices: [] } as T;
    case "scan_id_scanner_capture": throw "Scanner capture needs a real device; use a file or the camera in dev mode.";

    case "guest_update": {
      const g = state.guests.find(x => x.id === p.id);
      if (!g) throw "Guest not found";
      if (p.fullName !== undefined) g.fullName = p.fullName;
      if (p.phone !== undefined) g.phone = p.phone;
      if (p.email !== undefined) g.email = p.email;
      if (p.address !== undefined) g.address = p.address;
      if (p.idType !== undefined) g.idType = p.idType;
      if (p.idNumber !== undefined) g.idNumber = p.idNumber;
      if (p.notes !== undefined) g.notes = p.notes;
      if (p.preferences !== undefined) g.preferences = p.preferences;
      if (p.vip !== undefined) g.vip = !!p.vip;
      if (p.gender !== undefined) g.gender = p.gender;
      if (p.state !== undefined) g.state = p.state;
      if (p.country !== undefined) g.country = p.country;
      return ok() as T;
    }

    default:
      throw `Unknown command: ${cmd}`;
  }
}
