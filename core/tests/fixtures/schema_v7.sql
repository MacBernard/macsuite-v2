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
  director_email TEXT NOT NULL DEFAULT '',
  manager_signature TEXT NOT NULL DEFAULT '',
  hotel_stamp TEXT NOT NULL DEFAULT '',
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
  state TEXT NOT NULL DEFAULT 'ready',
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS staff (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, username TEXT NOT NULL UNIQUE,
  role TEXT NOT NULL DEFAULT 'Reception', password_hash TEXT NOT NULL, created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS orgs (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '', office_address TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT '', country TEXT NOT NULL DEFAULT 'Nigeria',
  -- The corporate discount as basis points (1000 = 10%), so the rate is an
  -- exact integer and never a float in a money path.
  discount_bps INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS laundry_items (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, service TEXT NOT NULL DEFAULT '', price_kobo INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
-- The pick-list behind the Add-charge pane: items the hotel sells
-- (restaurant, bar) with their prices, so the desk picks instead of typing.
CREATE TABLE IF NOT EXISTS menu_items (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, category TEXT NOT NULL DEFAULT 'restaurant', price_kobo INTEGER NOT NULL DEFAULT 0,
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
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0, vat_exempt INTEGER NOT NULL DEFAULT 0, organisation_id TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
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
  forfeited_day TEXT NOT NULL DEFAULT '',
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
  created_at TEXT NOT NULL DEFAULT '',
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
-- Per-module licenses (Benedict, Dec 16 2026, item 7): codes the Developer
-- generates and the Administrator or the Manager accepts on the hotel's own
-- machine, offline. Each code is HMAC-signed and re-verified at acceptance;
-- the row records who accepted it, when, and what it activated.
CREATE TABLE IF NOT EXISTS licenses (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE,
  modules TEXT NOT NULL DEFAULT '', expires_at TEXT NOT NULL DEFAULT '',
  issued_at TEXT, accepted_by TEXT NOT NULL DEFAULT '', accepted_at TEXT,
  active INTEGER NOT NULL DEFAULT 1,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
-- Expenditures: money the hotel spends, posted by the desk or accounts.
-- Every line carries its unit and quantity, and the subtotals are computed
-- server-side in integer kobo (addendum 4.1's money rule), so the books and
-- the screen can never disagree.
CREATE TABLE IF NOT EXISTS expenditures (
  id TEXT PRIMARY KEY, day TEXT NOT NULL,
  incurred_date TEXT NOT NULL DEFAULT '',
  department TEXT NOT NULL, category TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  items TEXT NOT NULL DEFAULT '[]',
  total_kobo INTEGER NOT NULL DEFAULT 0,
  posted_by TEXT NOT NULL DEFAULT '', approved_by TEXT NOT NULL DEFAULT '',
  created_at TEXT, updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE INDEX IF NOT EXISTS ix_expenditures_day ON expenditures(day);
-- Credit sales (audit stage 6): a sale posted on credit to an
-- organisation, settled later through collections. The books stay
-- report-level like v1: no journals; the statement reads these ledgers
-- directly.
CREATE TABLE IF NOT EXISTS credit_sales (
  id TEXT PRIMARY KEY, organisation TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  amount_kobo INTEGER NOT NULL, day TEXT NOT NULL,
  created_at TEXT, updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE INDEX IF NOT EXISTS ix_credit_sales_day ON credit_sales(day);
CREATE TABLE IF NOT EXISTS credit_collections (
  id TEXT PRIMARY KEY, sale_id TEXT NOT NULL REFERENCES credit_sales(id),
  amount_kobo INTEGER NOT NULL, method TEXT NOT NULL DEFAULT 'cash', day TEXT NOT NULL,
  created_at TEXT, updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE INDEX IF NOT EXISTS ix_credit_collections_day ON credit_collections(day);
-- Sessions the backend itself issues at login. A state-changing command
-- resolves who is acting from the token it issued, never from a username
-- the frontend claims (addendum SEC-3; audit finding AUD-04).
CREATE TABLE IF NOT EXISTS sessions (
  token TEXT PRIMARY KEY, username TEXT NOT NULL,
  created_at TEXT NOT NULL, expires_at TEXT NOT NULL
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
