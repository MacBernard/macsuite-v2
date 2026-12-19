// Shared shapes returned by the Rust commands (src-tauri) and mirrored by the
// dev bridge (src/dev/mock.ts). Every id is a UUID string; every amount is
// integer kobo.

export type Guest = {
  id: string; fullName: string; phone: string; email: string;
  address: string; idType: string; idNumber: string; notes: string;
  gender?: string; state?: string; country?: string;
  vip?: boolean; preferences?: string;
  dateOfBirth?: string; idExpiry?: string;
  hasIdImage?: boolean; idImageMime?: string;
};

export type HousekeepingTask = {
  id: string; roomId: string; task: string; status: string;
  assignedTo: string; notes: string;
  startedAt: string | null; completedAt: string | null; createdAt: string;
};

export type RoomType = { id: string; name: string; rateKobo: number };

export type Room = { id: string; number: string; typeId: string; state: string };

export type Booking = {
  id: string; code: string; guestId: string; source: string; status: string;
  checkIn: string; checkOut: string; nights: number; adults: number;
  discountPerNightKobo: number; notes: string; createdBy: string; createdAt: string;
};

export type BookingRoom = { id: string; bookingId: string; roomId: string; rateKobo: number; discountKobo?: number };

export type Keycard = {
  id: string; bookingId: string; roomId: string; cardCode: string; vendor: string;
  status: string; issuedAt: string; expiresAt: string; deactivatedAt: string | null;
};

export type Payment = {
  id: string; bookingId: string; category: string; method: string;
  amountKobo: number; details: string; paidAt: string; recordedBy: string;
};

export type Memo = { id: string; body: string; author: string; createdAt: string };

export type BillLine = { id: string; room: string; type: string; nights: number; discountPerNight: number; perNightGross: number; lineTotal: number };
export type Bill = { trc: number; vat: number; net: number; discountPerNight: number; vatExempt: boolean; lines: BillLine[]; otherTotal: number; totalBills: number };

export type BookingRow = {
  id: string; code: string; guestName: string; status: string; source: string;
  checkIn: string; checkOut: string; nights: number; roomCount: number; discountPerNight: number; vatExempt: boolean;
};

export type BookingDetailRoom = { bookingRoomId: string; roomId: string; room: string; type: string; rate: number };
export type BookingDetailKeycard = {
  id: string; room: string; cardCode: string; vendor: string; status: string;
  issuedAt: string; expiresAt: string; deactivatedAt: string | null;
};
export type BookingDetailPayment = {
  id: string; category: string; method: string; amountKobo: number;
  details: string; paidAt: string; recordedBy: string;
};
export type BookingCharge = {
  id: string; category: string; description: string;
  amountKobo: number; recordedBy: string; createdAt: string;
};
export type BookingDetail = {
  id: string; code: string; status: string; source: string; checkIn: string; checkOut: string;
  nights: number; adults?: number; discountPerNight: number; notes: string; createdBy: string; createdAt: string;
  guestName: string; guestPhone: string; guestEmail: string;
  guestId: string; guestAddress: string; guestIdType: string; guestIdNumber: string;
  guestGender?: string; guestState?: string; guestCountry?: string;
  organisationId?: string; organisationName?: string;
  rooms: BookingDetailRoom[]; bill: Bill; keycards: BookingDetailKeycard[];
  payments?: BookingDetailPayment[];
  charges?: BookingCharge[];
  // Item 8: everyone on the stay besides the primary guest.
  companions?: BookingCompanion[];
  // Correction list #5 item 3: the reservation's status history, newest first.
  history?: BookingStatusHistoryEntry[];
};

export type BookingStatusHistoryEntry = { status: string; recordedBy: string; createdAt: string };

export type BookingCompanion = {
  linkId: string; guestId: string; fullName: string; phone: string;
  idType: string; idNumber: string; relationship: string;
};

export type RoomBoardRow = {
  id: string; number: string; state: string; type: string; rate: number;
  // The status the room card shows, derived on the server from the live
  // calendar: out_of_order > occupied > reserved > available.
  status: "available" | "occupied" | "reserved" | "out_of_order";
  occupancy: "occupied" | "reserved" | "free";
  currentGuest: string | null; nextGuest: string | null;
};

export type RackSpan = {
  bookingId: string; code: string; guestName: string; status: string; checkIn: string; checkOut: string;
};
export type RackRow = { roomId: string; room: string; state: string; type: string; spans: RackSpan[] };
export type RackGrid = { dates: string[]; today: string; rows: RackRow[] };

export type TypeStat = { name: string; rate: number; total: number; occupied: number; available: number; checkingOut: number; outOfOrder: number };
export type DashboardStats = {
  totalRooms: number; occupied: number; available: number; checkingOut: number;
  arrival: number; outOfOrder: number; byType: TypeStat[];
};

export type ChartRow = {
  guestId: string; code: string; guestName: string; room: string; status: string; checkIn: string; checkOut: string;
  ratePerNight: number; nights: number; discountPerNight: number;
  totalDues: number; deposits: number; payouts: number; balance: number;
};

export type LoginResult = { ok: boolean; role?: string; hotel_name?: string; paletteBrand?: string; paletteAccent?: string; error?: string };

export type Ok = { ok: boolean; id?: string; code?: string; matched?: boolean; error?: string };

export type Profile = {
  hotelName: string; tagline: string; address: string; phone: string; email: string;
  logoDataUrl: string | null; paletteBrand: string; paletteAccent: string;
  lhTemplate?: string; lhAccent?: string; lhAccentManual?: number; lhWatermark?: number;
  bankName: string; bankAccountName: string; bankAccountNumber: string; rcNumber?: string;
  directorEmail?: string; managerSignature?: string; hotelStamp?: string;
  features: { accommodation: boolean; bar: boolean; restaurant: boolean; laundry: boolean; smartDoors: boolean };
  lockVendor: string; version: string; checkoutTime: string; setupComplete: number;
};

export type KeycardRow = {
  id: string; bookingCode: string; room: string; cardCode: string; vendor: string;
  status: string; issuedAt: string; expiresAt: string; deactivatedAt: string | null;
};
