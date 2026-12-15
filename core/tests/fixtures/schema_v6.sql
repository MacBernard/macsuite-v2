CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE IF NOT EXISTS user_prefs (
  user_id TEXT NOT NULL,
  key TEXT NOT NULL,
  value TEXT NOT NULL,
  updated_at TEXT,
  PRIMARY KEY (user_id, key)
);

CREATE TABLE IF NOT EXISTS hotel_profile (
  id TEXT PRIMARY KEY,
  hotel_name TEXT NOT NULL,
  tagline TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  logo_data_url TEXT NOT NULL DEFAULT '',
  palette_brand TEXT NOT NULL DEFAULT '#1E5B3F',
  palette_accent TEXT NOT NULL DEFAULT '#B8892B',
  vat_rate REAL NOT NULL DEFAULT 0.075,
  discount_basis TEXT NOT NULL DEFAULT 'per_night',
  currency TEXT NOT NULL DEFAULT 'NGN',
  features TEXT NOT NULL DEFAULT '{}',
  lock_vendor TEXT NOT NULL DEFAULT '',
  checkout_time TEXT NOT NULL DEFAULT '12:00',
  bank_name TEXT NOT NULL DEFAULT '',
  bank_account_name TEXT NOT NULL DEFAULT '',
  bank_account_number TEXT NOT NULL DEFAULT '',
  terminal_ceiling INTEGER NOT NULL DEFAULT 40,
  setup_complete INTEGER NOT NULL DEFAULT 0,
  created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS room_types (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, rate_kobo INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS rooms (
  id TEXT PRIMARY KEY, number TEXT NOT NULL UNIQUE, type_id TEXT NOT NULL REFERENCES room_types(id),
  state TEXT NOT NULL DEFAULT 'available',
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS staff (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, username TEXT NOT NULL UNIQUE,
  role TEXT NOT NULL DEFAULT 'Reception', password_hash TEXT NOT NULL, created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS laundry_items (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, service TEXT NOT NULL DEFAULT '', price_kobo INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS memos (
  id TEXT PRIMARY KEY, body TEXT NOT NULL, author TEXT NOT NULL DEFAULT '', created_at TEXT
);
CREATE TABLE IF NOT EXISTS guests (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '', id_type TEXT NOT NULL DEFAULT '', id_number TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '', vip INTEGER NOT NULL DEFAULT 0, preferences TEXT NOT NULL DEFAULT '',
  created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS bookings (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, guest_id TEXT NOT NULL REFERENCES guests(id),
  source TEXT NOT NULL DEFAULT 'walk_in', status TEXT NOT NULL DEFAULT 'reserved',
  check_in TEXT NOT NULL, check_out TEXT NOT NULL, nights INTEGER NOT NULL,
  adults INTEGER NOT NULL DEFAULT 1,
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0, notes TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '', created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS booking_rooms (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), rate_kobo INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS booking_nights (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), date TEXT NOT NULL,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_booking_nights_live ON booking_nights(room_id, date) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS ix_booking_nights_booking ON booking_nights(booking_id);
CREATE TABLE IF NOT EXISTS keycards (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), card_code TEXT NOT NULL, vendor TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active', expires_at TEXT NOT NULL DEFAULT '',
  issued_at TEXT, deactivated_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS housekeeping_tasks (
  id TEXT PRIMARY KEY, room_id TEXT NOT NULL REFERENCES rooms(id),
  task TEXT NOT NULL DEFAULT 'clean',
  status TEXT NOT NULL DEFAULT 'pending',
  assigned_to TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '',
  started_at TEXT, completed_at TEXT, created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
-- Payments are append-only: a correction is a new reversing entry, never an
-- edit (addendum 4.1 rule 11). Categories: deposit, payout. Methods: cash,
-- point of sale, transfer.
CREATE TABLE IF NOT EXISTS payments (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  category TEXT NOT NULL, method TEXT NOT NULL, amount_kobo INTEGER NOT NULL,
  details TEXT NOT NULL DEFAULT '', paid_at TEXT NOT NULL, recorded_by TEXT NOT NULL DEFAULT '',
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
-- Other charges a stay can incur outside the room: restaurant, bar,
-- laundry, telephone, misc. Each carries its division so the folio and the
-- VAT-by-division extraction can split them later. Entries post and reverse
-- (soft delete); they are never edited.
CREATE TABLE IF NOT EXISTS charges (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  category TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
  amount_kobo INTEGER NOT NULL, recorded_by TEXT NOT NULL DEFAULT '',
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
-- Audit trail (addendum SEC-2): who, when, before and after, for payments,
-- refunds, discounts, VAT exemptions and room-state changes.
CREATE TABLE IF NOT EXISTS audit_log (
  id TEXT PRIMARY KEY, actor TEXT NOT NULL, action TEXT NOT NULL,
  entity TEXT NOT NULL, entity_id TEXT NOT NULL, reason TEXT NOT NULL DEFAULT '',
  before_json TEXT NOT NULL DEFAULT '', after_json TEXT NOT NULL DEFAULT '', at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_outbox (
  id TEXT PRIMARY KEY, entity TEXT NOT NULL, entity_id TEXT NOT NULL,
  op TEXT NOT NULL, payload TEXT NOT NULL, created_at TEXT NOT NULL
);
