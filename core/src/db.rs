use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand_core::OsRng;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

use crate::reports::{item_qty_on_hand, today_lagos};


pub struct Db(pub Arc<Mutex<Connection>>);

pub const SCHEMA_VERSION: &str = "15";
pub const APP_VERSION: &str = "MacSuite v2.0.0 (Foundation)";

// The hotel's own clock: every date the back end produces ("today" on the
// dashboard and rack, auto-close on the checkout date, backup names) is West
// African time, never the machine's offset.
pub fn lagos_today() -> String {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::Africa::Lagos)
        .date_naive()
        .to_string()
}

pub fn now_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn uuid_v7() -> String {
    uuid::Uuid::now_v7().to_string()
}

// ---- Password hashing -------------------------------------------------------
// Argon2id (PHC string, random salt). Legacy v2-preview rows were
// sha256("username:password"); those still verify, then upgrade in place.

fn hash_password(password: &str) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("argon2 hashing cannot fail with valid params")
        .to_string()
}

fn legacy_sha256_matches(password: &str, salt: &str, stored: &str) -> bool {
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update(b":");
    h.update(password.as_bytes());
    hex::encode(h.finalize()) == stored
}

fn verify_and_upgrade(conn: &Connection, password: &str, username: &str, stored: &str) -> bool {
    if stored.starts_with("$argon2") {
        return PasswordHash::new(stored)
            .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
            .unwrap_or(false);
    }
    // Legacy path: match, then upgrade this account to Argon2id.
    if legacy_sha256_matches(password, username, stored) {
        let _ = conn.execute(
            "UPDATE staff SET password_hash = ?2, updated_at = ?3, rev = rev + 1 WHERE username = ?1",
            params![username, hash_password(password), now_utc()],
        );
        return true;
    }
    false
}

// ---- Schema -----------------------------------------------------------------
// Every business row carries the sync columns (updated_at, deleted_at, rev,
// origin_node) so the replication engine in a later phase can diff without a
// schema change. Money is integer kobo. Booking nights are their own rows with
// UNIQUE(room_id, date) over live rows, which makes double-booking impossible
// at the storage layer, not just in app code.

const SYNC_COLS: &str = "updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT";

fn schema_sql() -> String {
    "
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
  lh_template TEXT NOT NULL DEFAULT 'classic',
  lh_accent TEXT NOT NULL DEFAULT '',
  lh_accent_manual INTEGER NOT NULL DEFAULT 0,
  lh_watermark INTEGER NOT NULL DEFAULT 1,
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
  __SYNC
);
CREATE TABLE IF NOT EXISTS room_types (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, rate_kobo INTEGER NOT NULL DEFAULT 0,
  __SYNC
);
CREATE TABLE IF NOT EXISTS rooms (
  id TEXT PRIMARY KEY, number TEXT NOT NULL UNIQUE, type_id TEXT NOT NULL REFERENCES room_types(id),
  state TEXT NOT NULL DEFAULT 'ready',
  __SYNC
);
CREATE TABLE IF NOT EXISTS staff (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, username TEXT NOT NULL UNIQUE,
  role TEXT NOT NULL DEFAULT 'Reception', password_hash TEXT NOT NULL, created_at TEXT,
  __SYNC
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
  __SYNC
);
-- The pick-list behind the Add-charge pane: items the hotel sells
-- (restaurant, bar) with their prices, so the desk picks instead of typing.
CREATE TABLE IF NOT EXISTS menu_items (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, category TEXT NOT NULL DEFAULT 'restaurant', price_kobo INTEGER NOT NULL DEFAULT 0,
  reorder_level INTEGER NOT NULL DEFAULT 0,
  -- Correction list #5 item 6 (Benedict, Dec 17 2026): the picker's menu
  -- category (main dish, bitters, soft drinks, ...). Empty items surface
  -- under Products only.
  menu_category TEXT NOT NULL DEFAULT '',
  __SYNC
);
-- Tier prices (item 11): an item can carry per-tier prices with
-- client-named tiers (Majestic: Club Price / Lounge Price / Joint Price);
-- an item with no tier rows sells at its base price.
CREATE TABLE IF NOT EXISTS menu_item_prices (
  id TEXT PRIMARY KEY, menu_item_id TEXT NOT NULL REFERENCES menu_items(id),
  tier TEXT NOT NULL, price_kobo INTEGER NOT NULL,
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_menu_item_prices_item ON menu_item_prices(menu_item_id);
CREATE TABLE IF NOT EXISTS memos (
  id TEXT PRIMARY KEY, body TEXT NOT NULL, author TEXT NOT NULL DEFAULT '', created_at TEXT
);
CREATE TABLE IF NOT EXISTS guests (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '', id_type TEXT NOT NULL DEFAULT '', id_number TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '', vip INTEGER NOT NULL DEFAULT 0, preferences TEXT NOT NULL DEFAULT '',
  date_of_birth TEXT NOT NULL DEFAULT '', id_expiry TEXT NOT NULL DEFAULT '',
  id_image_b64 TEXT NOT NULL DEFAULT '', id_image_mime TEXT NOT NULL DEFAULT '',
  created_at TEXT,
  __SYNC
);
CREATE TABLE IF NOT EXISTS bookings (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, guest_id TEXT NOT NULL REFERENCES guests(id),
  source TEXT NOT NULL DEFAULT 'walk_in', status TEXT NOT NULL DEFAULT 'reserved',
  check_in TEXT NOT NULL, check_out TEXT NOT NULL, nights INTEGER NOT NULL,
  adults INTEGER NOT NULL DEFAULT 1,
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0, vat_exempt INTEGER NOT NULL DEFAULT 0, organisation_id TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '', created_at TEXT,
  __SYNC
);
CREATE TABLE IF NOT EXISTS booking_rooms (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), rate_kobo INTEGER NOT NULL DEFAULT 0,
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0,
  __SYNC
);
CREATE TABLE IF NOT EXISTS booking_nights (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), date TEXT NOT NULL,
  __SYNC
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_booking_nights_live ON booking_nights(room_id, date) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS ix_booking_nights_booking ON booking_nights(booking_id);
CREATE TABLE IF NOT EXISTS booking_guests (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  guest_id TEXT NOT NULL REFERENCES guests(id), relationship TEXT NOT NULL DEFAULT '',
  created_at TEXT,
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_booking_guests_booking ON booking_guests(booking_id);
CREATE TABLE IF NOT EXISTS booking_status_history (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  status TEXT NOT NULL, recorded_by TEXT NOT NULL DEFAULT '',
  created_at TEXT,
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_booking_status_history_booking ON booking_status_history(booking_id);
CREATE TABLE IF NOT EXISTS keycards (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), card_code TEXT NOT NULL, vendor TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active', expires_at TEXT NOT NULL DEFAULT '',
  issued_at TEXT, deactivated_at TEXT,
  __SYNC
);
CREATE TABLE IF NOT EXISTS housekeeping_tasks (
  id TEXT PRIMARY KEY, room_id TEXT NOT NULL REFERENCES rooms(id),
  task TEXT NOT NULL DEFAULT 'clean',
  status TEXT NOT NULL DEFAULT 'pending',
  assigned_to TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '',
  started_at TEXT, completed_at TEXT, created_at TEXT,
  __SYNC
);
-- Payments are append-only: a correction is a new reversing entry, never an
-- edit (addendum 4.1 rule 11). Categories: deposit, payout. Methods: cash,
-- point of sale, transfer.
CREATE TABLE IF NOT EXISTS payments (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  category TEXT NOT NULL, method TEXT NOT NULL, amount_kobo INTEGER NOT NULL,
  details TEXT NOT NULL DEFAULT '', paid_at TEXT NOT NULL, recorded_by TEXT NOT NULL DEFAULT '',
  forfeited_day TEXT NOT NULL DEFAULT '',
  __SYNC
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
  __SYNC
);
-- Per-module licenses (Benedict, Dec 16 2026, item 7): codes the Developer
-- generates and the Administrator or the Manager accepts on the hotel's own
-- machine, offline. Each code is HMAC-signed and re-verified at acceptance;
-- the row records who accepted it, when, and what it activated.
-- The Restaurant/Bar point of sale (stage 1, Benedict's go-ahead Dec 16
-- 2026). A docket is one order: walk-in or in-house, dine-in or room
-- service. An in-house docket posts its total to the booking's charges
-- ledger when saved; the posting is a fresh line each time with the old one
-- reversed, never edited. Money is integer kobo; totals are computed
-- server-side in the pos module, never on the screen.
CREATE TABLE IF NOT EXISTS pos_dockets (
  id TEXT PRIMARY KEY, docket_no TEXT NOT NULL UNIQUE,
  division TEXT NOT NULL, customer_type TEXT NOT NULL,
  booking_id TEXT REFERENCES bookings(id), order_type TEXT NOT NULL,
  room_id TEXT, room_number TEXT NOT NULL DEFAULT '',
  guest_name TEXT NOT NULL DEFAULT '',
  service_point TEXT NOT NULL DEFAULT '',
  discount_pct INTEGER NOT NULL DEFAULT 0,
  subtotal_kobo INTEGER NOT NULL DEFAULT 0,
  discount_kobo INTEGER NOT NULL DEFAULT 0,
  total_kobo INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'open',
  charge_id TEXT,
  created_by TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL DEFAULT '',
  paid_at TEXT, voided_at TEXT, voided_by TEXT, void_reason TEXT NOT NULL DEFAULT '',
  __SYNC
);
CREATE TABLE IF NOT EXISTS pos_docket_items (
  id TEXT PRIMARY KEY, docket_id TEXT NOT NULL REFERENCES pos_dockets(id),
  menu_item_id TEXT NOT NULL DEFAULT '', name TEXT NOT NULL,
  unit_kobo INTEGER NOT NULL, qty INTEGER NOT NULL DEFAULT 1,
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_pos_items_docket ON pos_docket_items(docket_id);
CREATE TABLE IF NOT EXISTS pos_payments (
  id TEXT PRIMARY KEY, docket_id TEXT NOT NULL REFERENCES pos_dockets(id),
  method TEXT NOT NULL, amount_kobo INTEGER NOT NULL, details TEXT NOT NULL DEFAULT '',
  received_by TEXT NOT NULL DEFAULT '', received_at TEXT NOT NULL DEFAULT '',
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_pos_payments_docket ON pos_payments(docket_id);
-- The stock ledger (item 11): every change to an item's stock is a dated
-- movement. Opening counts, new stock from the store, exceptions and
-- corrections are ledger rows; items sold derive from POS docket lines.
CREATE TABLE IF NOT EXISTS stock_movements (
  id TEXT PRIMARY KEY, menu_item_id TEXT NOT NULL REFERENCES menu_items(id),
  day TEXT NOT NULL, qty INTEGER NOT NULL,
  reason TEXT NOT NULL DEFAULT 'new_stock', note TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '', created_at TEXT,
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_stock_movements_item ON stock_movements(menu_item_id);
CREATE INDEX IF NOT EXISTS ix_stock_movements_day ON stock_movements(day);
CREATE TABLE IF NOT EXISTS licenses (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE,
  modules TEXT NOT NULL DEFAULT '', expires_at TEXT NOT NULL DEFAULT '',
  issued_at TEXT, accepted_by TEXT NOT NULL DEFAULT '', accepted_at TEXT,
  active INTEGER NOT NULL DEFAULT 1,
  __SYNC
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
-- The payment inbox (Benedict, Dec 17 2026): credits a bank or provider
-- reports that no desk hand recorded yet. The provider's own transaction id
-- is unique per provider, so a repeat poll can never double-count a payment.
-- A row moves one way: new -> matched -> posted, or -> ignored (and back to
-- new on a restore). Posting writes a normal payments row through the desk's
-- payment path, so the folio, invoice and reports keep reading one ledger.
CREATE TABLE IF NOT EXISTS inbox_payments (
  id TEXT PRIMARY KEY, provider TEXT NOT NULL DEFAULT '',
  source TEXT NOT NULL DEFAULT 'transfer',
  provider_txn_id TEXT NOT NULL,
  amount_kobo INTEGER NOT NULL DEFAULT 0,
  occurred_at TEXT NOT NULL DEFAULT '',
  narration TEXT NOT NULL DEFAULT '',
  raw_json TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'new',
  matched_booking_id TEXT NOT NULL DEFAULT '',
  matched_by TEXT NOT NULL DEFAULT '',
  posted_payment_id TEXT NOT NULL DEFAULT '',
  ignored_reason TEXT NOT NULL DEFAULT '',
  __SYNC
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_inbox_provider_txn ON inbox_payments(provider, provider_txn_id);
CREATE INDEX IF NOT EXISTS ix_inbox_status ON inbox_payments(status);
-- Discipline and tracking (correction list #4 item 10, Benedict, Dec 17
-- 2026): the manager and above record commendations, queries, warnings and
-- suspensions against a member of staff; resolving closes the record. The
-- staff activity summary is computed from the audit trail, never stored.
CREATE TABLE IF NOT EXISTS staff_discipline (
  id TEXT PRIMARY KEY, staff_username TEXT NOT NULL, staff_name TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL, issued_on TEXT NOT NULL, recorded_by TEXT NOT NULL DEFAULT '',
  recorded_by_name TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'open', resolved_on TEXT NOT NULL DEFAULT '',
  resolution_note TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL,
  __SYNC
);
CREATE INDEX IF NOT EXISTS ix_discipline_staff ON staff_discipline(staff_username);
CREATE INDEX IF NOT EXISTS ix_discipline_status ON staff_discipline(status);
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
".replace("__SYNC", SYNC_COLS)
}

/// Open the database carrying an older v2 schema forward in place. Only a
/// genuinely pre-foundation dev database (integer keys, no schema version in
/// meta) is set aside; a database with a schema version is backed up as a
/// copy and migrated forward, so installing a new build never wipes the
/// hotel's setup or records.
fn open_fresh_or_migrate(path: &std::path::Path) -> Result<Connection, String> {
    if path.exists() {
        let probe = Connection::open(path).map_err(|e| e.to_string())?;
        let has_meta = probe
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| format!("cannot inspect the existing database: {}", e))?
            .is_some();
        let version: Option<String> = if has_meta {
            probe
                .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get::<_, String>(0))
                .ok()
        } else {
            None
        };
        drop(probe);
        let stamp = chrono::Utc::now()
            .with_timezone(&chrono_tz::Africa::Lagos)
            .format("%Y%m%d-%H%M%S");
        let base = path.to_string_lossy().to_string();
        match version {
            // Pre-foundation preview database (integer keys, no schema
            // version): rename aside, never delete, and start clean.
            None => {
                for suffix in ["", "-wal", "-shm"] {
                    let src = format!("{}{}", base, suffix);
                    if std::path::Path::new(&src).exists() {
                        let dst = format!("{}-legacy-{}{}", base, stamp, suffix);
                        std::fs::rename(&src, &dst).map_err(|e| e.to_string())?;
                    }
                }
            }
            // A v2 database of another schema vintage stays put: copy it to a
            // timestamped backup, then migrate it forward in place.
            Some(v) if v != SCHEMA_VERSION => {
                for suffix in ["", "-wal", "-shm"] {
                    let src = format!("{}{}", base, suffix);
                    if std::path::Path::new(&src).exists() {
                        let dst = format!("{}-backup-{}{}", base, stamp, suffix);
                        let _ = std::fs::copy(&src, &dst);
                    }
                }
            }
            Some(_) => {}
        }
    }
    Connection::open(path).map_err(|e| e.to_string())
}


/// A fully migrated in-memory database for tests: the same schema and
/// normalisation a fresh install gets, without touching any file on disk.
pub fn open_in_memory() -> Result<Connection, String> {
    let mut conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    Db::prepare(&mut conn)?;
    ensure_a_manager(&conn)?;
    crate::desk::ensure_schema(&conn)?;
    Ok(conn)
}

impl Db {
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let mut conn = open_fresh_or_migrate(path)?;
        Db::prepare(&mut conn)?;
        ensure_a_manager(&conn)?;
        Ok(Db(Arc::new(Mutex::new(conn))))
    }

    /// Schema creation plus every in-place migration and meta row: the one
    /// path the real file-backed database and the in-memory test database
    /// both run, so tests exercise exactly what an install runs.
    pub fn prepare(conn: &mut Connection) -> Result<(), String> {
        // Enforce the declared foreign keys on every connection: an orphan
        // row (a charge for a booking that does not exist) must be
        // impossible, not merely unlikely. SQLite honours this pragma per
        // connection, so it is set here where every connection is prepared.
        conn.execute_batch("PRAGMA foreign_keys = ON;").map_err(|e| e.to_string())?;
        conn.execute_batch(&schema_sql()).map_err(|e| e.to_string())?;
        // The hotel logo joined the profile after some dev databases were
        // created; add the column in place when it is missing. Fresh
        // databases already have it from the CREATE TABLE above.
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN logo_data_url TEXT NOT NULL DEFAULT ''", []);
        // Guest CRM columns (vip, preferences) joined the guests table after
        // some databases were created; add them in place when missing.
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN vip INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN preferences TEXT NOT NULL DEFAULT ''", []);
        // Scan ID stage A (Benedict, Dec 17 2026): the guest's ID document
        // travels with the guest record. Date of birth and ID expiry are
        // plain columns; the captured document itself stores base64 so it
        // replicates through the same sync rows as every guest column.
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN date_of_birth TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN id_expiry TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN id_image_b64 TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN id_image_mime TEXT NOT NULL DEFAULT ''", []);
        // Bank details for the printed invoice joined the profile after some
        // dev databases were created; add them in place when missing.
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN bank_name TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN bank_account_name TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN bank_account_number TEXT NOT NULL DEFAULT ''", []);
        // Gender, state and country join the guest record: the sample
        // documents print them, so the desk must capture them.
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN gender TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN state TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE guests ADD COLUMN country TEXT NOT NULL DEFAULT 'Nigeria'", []);
        // The forfeited-deposit flag (audit stage 7): the Lagos day the
        // deposit was forfeited on, empty until the desk forfeits it.
        let _ = conn.execute("ALTER TABLE payments ADD COLUMN forfeited_day TEXT NOT NULL DEFAULT ''", []);
        // The RC number prints on the letterhead of every client document.
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN rc_number TEXT NOT NULL DEFAULT ''", []);
        // Per-room discounts (Benedict, Dec 19 2026): the discount lives on
        // each booking_rooms line. The column joins in place, and only at the
        // moment it is added do existing lines inherit the booking-level
        // discount they were billed with, so no existing bill moves.
        if conn
            .execute("ALTER TABLE booking_rooms ADD COLUMN discount_per_night_kobo INTEGER NOT NULL DEFAULT 0", [])
            .is_ok()
        {
            let _ = conn.execute(
                "UPDATE booking_rooms SET discount_per_night_kobo = COALESCE((SELECT b.discount_per_night_kobo FROM bookings b WHERE b.id = booking_rooms.booking_id), 0)",
                [],
            );
        }
        // Item 11: the stock ledger and the daily reports. Existing items
        // gain a reorder level; existing dockets gain the table or service
        // point text the sales analysis prints.
        let _ = conn.execute("ALTER TABLE menu_items ADD COLUMN reorder_level INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE menu_items ADD COLUMN menu_category TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE pos_dockets ADD COLUMN service_point TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN director_email TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN manager_signature TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN hotel_stamp TEXT NOT NULL DEFAULT ''", []);
        // The letterhead template system (Benedict, Dec 18 2026): the chosen
        // design, its accent line colour and the watermark switch ride on
        // the profile, so every document renders from the one choice.
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN lh_template TEXT NOT NULL DEFAULT 'classic'", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN lh_accent TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN lh_accent_manual INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE hotel_profile ADD COLUMN lh_watermark INTEGER NOT NULL DEFAULT 1", []);
        // The charges table gained created_at when the booking card, folio
        // and guest chart started ordering other charges by it. Databases
        // created before that do not have the column, so every card read
        // failed with "no such column: c.created_at". Add it in place and
        // backfill from updated_at so existing lines keep their order.
        let _ = conn.execute("ALTER TABLE charges ADD COLUMN created_at TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("UPDATE charges SET created_at = COALESCE(updated_at, '') WHERE created_at = ''", []);
        // Corporate accounts (the Organisation tab) joined after some
        // databases were created; bookings carry the account they were
        // booked under, so its discount and name show on the card.
        let _ = conn.execute("ALTER TABLE bookings ADD COLUMN organisation_id TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE bookings ADD COLUMN vat_exempt INTEGER NOT NULL DEFAULT 0", []);
        // Expenditures carry an incurred date beside v1's posted day (audit
        // stage 5, Dec 16 2026): the P&L matches a cost to the month it was
        // incurred; the ledger still lists it on the day it was posted.
        let _ = conn.execute("ALTER TABLE expenditures ADD COLUMN incurred_date TEXT NOT NULL DEFAULT ''", []);
        // The room state narrowed to housekeeping only (ready, dirty,
        // out_of_order); occupancy and reservations now come from the booking
        // calendar, so legacy stored states are normalized once here.
        let _ = conn.execute("UPDATE rooms SET state = 'ready' WHERE state NOT IN ('ready','dirty','out_of_order')", []);
        // The replication engine (stage 3a): review tables, sync columns on
        // older vintages, and the generated outbox triggers.
        crate::sync::prepare(conn)?;
        conn.execute("INSERT INTO meta (key, value) VALUES ('schema_version', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1", params![SCHEMA_VERSION]).map_err(|e| e.to_string())?;
        let node: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'node_id'", [], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if node.is_none() {
            conn.execute("INSERT INTO meta (key, value) VALUES ('node_id', ?1)", params![uuid_v7()])
                .map_err(|e| e.to_string())?;
        }
        // Terminal code for booking codes: a short tag from this machine's
        // node id, so two front-desk terminals on one LAN server never mint
        // the same booking code (MS-<TERM>-NNNNN).
        let term: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'terminal_code'", [], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if term.is_none() {
            let n = node_id(&conn);
            let short: String = n.chars().filter(|c| c.is_ascii_alphanumeric()).take(4).collect();
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('terminal_code', ?1)",
                params![short.to_uppercase()],
            )
            .map_err(|e| e.to_string())?;
        }
        // The Developer master account (stage 3a; healing widened by
        // correction list #7 item 2, Benedict, Dec 18 2026): every open of
        // every database ensures the account exists, is active and opens
        // with the master key, so Benedict signs in on any machine even
        // when the database predates the seeding.
        ensure_developer_account(&conn)?;
        Ok(())
    }
}

/// Append one row to the replication outbox, inside the caller's transaction.
/// Kept for ad-hoc entries; the generated sync triggers now carry every
/// business-table change automatically.
pub fn outbox(tx: &rusqlite::Transaction, entity: &str, entity_id: &str, op: &str, payload: &Value) -> Result<(), String> {
    tx.execute(
        "INSERT INTO sync_outbox (id, entity, entity_id, op, payload, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![uuid_v7(), entity, entity_id, op, payload.to_string(), now_utc()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

pub fn node_id(conn: &Connection) -> String {
    conn.query_row("SELECT value FROM meta WHERE key = 'node_id'", [], |r| r.get(0))
        .unwrap_or_else(|_| "local".to_string())
}

/// The signed-in user's role, read by the server before every state change.
pub fn staff_role(conn: &Connection, username: &str) -> Option<String> {
    conn.query_row(
        "SELECT role FROM staff WHERE username = ?1 AND deleted_at IS NULL",
        params![username],
        |r| r.get(0),
    )
    .ok()
}

/// This terminal's code tag for booking codes (MS-<TERM>-NNNNN).
pub fn terminal_code(conn: &Connection) -> String {
    conn.query_row("SELECT value FROM meta WHERE key = 'terminal_code'", [], |r| r.get(0))
        .unwrap_or_else(|_| "LOCAL".to_string())
}

pub type CmdResult<T> = Result<T, String>;

/// Who may add rooms and change rates: the Administrator only. The manager
/// runs the hotel but does not add rooms or set rates (Benedict,
/// Dec 16 2026); the Developer passes every gate regardless.
const ADMIN_ROLES: [&str; 1] = ["Administrator"];

/// Who may manage the restaurant and bar menu and the laundry services with
/// their prices: the Administrator, the Manager and the Developer
/// (Benedict, Dec 16 2026, correction items 4 and 5). Rooms and rates stay
/// Administrator-only; the hotel's selling prices are the manager's to run.
/// Who may read the menu items: the desk and the service roles inside the
/// POS (correction list #4 item 4); each service role sees only its own
/// outlets' items.
pub const MENU_READ_ROLES: [&str; 10] = [
    "Administrator", "Manager", "Accountant", "Reception", "Developer",
    "Waiter", "Cashier", "Bartender", "Laundry attendant", "Stock keeper",
];
// Correction list #6 item 7 (Benedict, Dec 17 2026): the storekeeper joins
// the menu and laundry management, working it inside each outlet's own tab.
const MENU_SERVICE_ROLES: [&str; 4] = ["Administrator", "Manager", "Developer", "Stock keeper"];

/// Who may write the desk memo (correction list #4 item 6): the desk roles
/// the rack is a working page for. Housekeeping's rack access is view-only
/// and the service roles never reach the rack, so neither writes here.
const DESK_MEMO_ROLES: [&str; 5] = ["Developer", "Administrator", "Manager", "Reception", "Accountant"];

/// What the Diagnostics screen shows: which build is running and exactly
/// which schema vintage this database is on, so a support question ("is the
/// installed build current? did this database migrate?") is answerable on
/// site instead of by guesswork.

pub fn db_info_impl(conn: &Connection) -> CmdResult<Value> {
    let schema_version: String = conn
        .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0))
        .unwrap_or_default();
    let node_id: String = conn
        .query_row("SELECT value FROM meta WHERE key = 'node_id'", [], |r| r.get(0))
        .unwrap_or_default();
    Ok(json!({
        "app": APP_VERSION,
        "schema_version": schema_version,
        "node_id": node_id,
        "sqlite_version": rusqlite::version().to_string()
    }))
}

pub fn setup_get_state_impl(conn: &Connection) -> CmdResult<Value> {
    let row = conn.query_row(
        "SELECT hotel_name, setup_complete FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    );
    match row {
        Ok((name, done)) => Ok(json!({ "setup_complete": done == 1, "hotel_name": name })),
        Err(_) => Ok(json!({ "setup_complete": false, "hotel_name": "" })),
    }
}

pub fn setup_complete_impl(conn: &mut Connection, payload: Value) -> CmdResult<Value> {
    // One hotel, one setup: once a completed profile exists this command is
    // closed. It must never wipe rooms, room types, staff or any operational
    // data on a live hotel; corrections go through profile_update instead.
    let done: Option<i64> = conn
        .query_row("SELECT 1 FROM hotel_profile WHERE setup_complete = 1 LIMIT 1", [], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if done.is_some() {
        return Err("This hotel is already set up. Sign in and make changes in Hotel settings instead.".into());
    }
    let profile = &payload["profile"];
    let name = profile["hotelName"].as_str().unwrap_or("Hotel");
    let tagline = profile["tagline"].as_str().unwrap_or("");
    let address = profile["address"].as_str().unwrap_or("");
    let phone = profile["phone"].as_str().unwrap_or("");
    let email = profile["email"].as_str().unwrap_or("");
    let logo_data_url = profile["logoDataUrl"].as_str().unwrap_or("");
    if logo_data_url.len() > 3_000_000 {
        return Err("The hotel logo is too large. Choose a smaller image; logos are resized to 512px on upload.".into());
    }
    let director_email = profile["directorEmail"].as_str().unwrap_or("").to_string();
    let manager_signature = profile["managerSignatureDataUrl"].as_str().unwrap_or("").to_string();
    let hotel_stamp = profile["hotelStampDataUrl"].as_str().unwrap_or("").to_string();
    if manager_signature.len() > 3_000_000 {
        return Err("The manager's signature image is too large. Choose a smaller image; it is resized to 512px on upload.".into());
    }
    if hotel_stamp.len() > 3_000_000 {
        return Err("The hotel stamp image is too large. Choose a smaller image; it is resized to 512px on upload.".into());
    }
    let palette_brand = profile["paletteBrand"].as_str().unwrap_or("#1E5B3F").to_string();
    let palette_accent = profile["paletteAccent"].as_str().unwrap_or("#B8892B").to_string();
    // The accent line colour, auto-read from the logo's primary colour at
    // setup (Benedict, Dec 18 2026). An empty value keeps any colour already
    // on the profile: editing the details never wipes the choice.
    let lh_accent = profile["lhAccent"].as_str().unwrap_or("").to_string();
    let features = payload["features"].clone();
    let mut lock_vendor = payload["lockVendor"].as_str().unwrap_or("").to_string();
    let smart = features["smartDoors"].as_bool().unwrap_or(false);
    if smart && (lock_vendor.is_empty() || lock_vendor == "manual") {
        return Err("Smart cards are enabled, so the lock vendor is required. Hotels without smart keys should leave smart cards unticked.".into());
    }
    if !smart {
        lock_vendor = "manual".into();
    }

    let node = node_id(&conn);
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let pid = uuid_v7();
    tx.execute(
        "INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, lh_template, lh_accent, lh_accent_manual, lh_watermark, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, features, lock_vendor, setup_complete, created_at, updated_at, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'classic', ?10, 0, 1, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, 1, ?20, ?20, ?21)
         ON CONFLICT(id) DO UPDATE SET hotel_name=?2, tagline=?3, address=?4, phone=?5, email=?6, logo_data_url=?7, palette_brand=?8, palette_accent=?9, lh_accent = CASE WHEN ?10 != '' THEN ?10 ELSE lh_accent END, bank_name=?11, bank_account_name=?12, bank_account_number=?13, rc_number=?14, director_email=?15, manager_signature=?16, hotel_stamp=?17, features=?18, lock_vendor=?19, setup_complete=1, updated_at=?20",
        params![pid, name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, lh_accent,
                profile["bankName"].as_str().unwrap_or(""), profile["bankAccountName"].as_str().unwrap_or(""),
                profile["bankAccountNumber"].as_str().unwrap_or(""), profile["rcNumber"].as_str().unwrap_or(""),
                director_email, manager_signature, hotel_stamp,
                features.to_string(), lock_vendor, now, node],
    )
    .map_err(|e| e.to_string())?;

    tx.execute("DELETE FROM rooms", []).map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM room_types", []).map_err(|e| e.to_string())?;

    let mut type_ids: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Some(types) = payload["roomTypes"].as_array() {
        for t in types {
            let tname = t["name"].as_str().unwrap_or("Standard");
            let trate = t["rateKobo"].as_i64().unwrap_or(0);
            let tid = uuid_v7();
            tx.execute(
                "INSERT OR REPLACE INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![tid, tname, trate, now, node],
            )
            .map_err(|e| e.to_string())?;
            type_ids.insert(tname.to_string(), tid.clone());
        }
    }
    if let Some(rooms) = payload["rooms"].as_array() {
        for r in rooms {
            let num = r["number"].as_str().unwrap_or("");
            if num.is_empty() { continue; }
            let tname = r["typeName"].as_str().unwrap_or("Standard");
            let tid = match type_ids.get(tname) {
                Some(id) => id.clone(),
                None => {
                    let nid = uuid_v7();
                    tx.execute(
                        "INSERT OR REPLACE INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES (?1, ?2, 0, ?3, ?4)",
                        params![nid, tname, now, node],
                    )
                    .map_err(|e| e.to_string())?;
                    type_ids.insert(tname.to_string(), nid.clone());
                    nid
                }
            };
            tx.execute(
                "INSERT OR IGNORE INTO rooms (id, number, type_id, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![uuid_v7(), num, tid, now, node],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if let Some(staff) = payload["staff"].as_array() {
        for s in staff {
            let full = s["fullName"].as_str().unwrap_or("Manager");
            let user = s["username"].as_str().unwrap_or("");
            if user.is_empty() { continue; }
            let role = s["role"].as_str().unwrap_or("Developer");
            let pw = s["password"].as_str().unwrap_or("");
            if pw.is_empty() { continue; }
            tx.execute(
                "INSERT OR REPLACE INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
                params![uuid_v7(), full, user, role, hash_password(pw), now, node],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if features["laundry"].as_bool().unwrap_or(false) {
        tx.execute("DELETE FROM laundry_items", []).map_err(|e| e.to_string())?;
        if let Some(items) = payload["laundryItems"].as_array() {
            for it in items {
                tx.execute(
                    "INSERT INTO laundry_items (id, name, service, price_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![uuid_v7(), it["name"].as_str().unwrap_or(""), it["service"].as_str().unwrap_or(""),
                            (it["price"].as_f64().unwrap_or(0.0) * 100.0).round() as i64, now, node],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    if features["restaurant"].as_bool().unwrap_or(false) {
        tx.execute("DELETE FROM menu_items", []).map_err(|e| e.to_string())?;
        if let Some(items) = payload["menuItems"].as_array() {
            for it in items {
                tx.execute(
                    "INSERT INTO menu_items (id, name, category, price_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![uuid_v7(), it["name"].as_str().unwrap_or(""), it["category"].as_str().unwrap_or("restaurant"),
                            (it["price"].as_f64().unwrap_or(0.0) * 100.0).round() as i64, now, node],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


/// Issue a fresh backend-signed session for a username that just proved
/// itself at login. Sessions live 12 hours; every state-changing command
/// resolves its actor from the token, never from a client-claimed name.
pub fn issue_session(conn: &Connection, username: &str, hours: i64) -> Result<String, String> {
    let token = uuid_v7();
    let expires = (chrono::Utc::now() + chrono::Duration::hours(hours))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    conn.execute(
        "INSERT INTO sessions (token, username, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
        params![token, username, now_utc(), expires],
    )
    .map_err(|e| e.to_string())?;
    Ok(token)
}

/// Resolve the actor of a state-changing command from the session token the
/// client presents, checking the role server-side. A token the backend did
/// not issue, or one that has expired, is refused.
pub fn require_session(conn: &Connection, token: &str, allowed: &[&str]) -> Result<String, String> {
    let username: String = conn
        .query_row(
            "SELECT username FROM sessions WHERE token = ?1 AND expires_at > ?2",
            params![token, now_utc()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Sign in again: your session has expired or is not recognised".to_string())?;
    let role = staff_role(conn, &username)
        .ok_or_else(|| "Sign in again: this account is no longer active".to_string())?;
    // The Developer and the Administrator pass every gate: the builder owns
    // the system, and the Administrator holds the overall privilege over the
    // manager and everybody (Benedict, Dec 16 2026). The lists then govern
    // everyone below them.
    if role == "Developer" || role == "Administrator" || allowed.contains(&role.as_str()) {
        Ok(username)
    } else {
        Err(format!("Your role ({}) is not allowed to do this; sign in with an account that can", role))
    }
}


/// Resolve a signed-in session's role for viewer-scoped reads: staff
/// management (correction list #7 item 1, Benedict, Dec 18 2026) shows the
/// Developer's master account only to the Developer themself, so list reads
/// need the viewer's role, not a privilege gate.
pub fn session_viewer_role(conn: &Connection, token: &str) -> Result<String, String> {
    let username: String = conn
        .query_row(
            "SELECT username FROM sessions WHERE token = ?1 AND expires_at > ?2",
            params![token, now_utc()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Sign in again: your session has expired or is not recognised".to_string())?;
    Ok(staff_role(conn, &username).unwrap_or_default())
}

pub fn login_impl(conn: &Connection, username: String, password: String) -> CmdResult<Value> {
    if let Some(remaining) = login_locked_remaining_secs(conn, &username) {
        let minutes = ((remaining + 59) / 60).max(1);
        let plural = if minutes == 1 { "" } else { "s" };
        return Ok(json!({ "ok": false, "error": format!("Too many failed attempts. Try again in {minutes} minute{plural}.") }));
    }
    let row = conn.query_row(
        "SELECT s.role, s.password_hash, p.hotel_name, p.palette_brand, p.palette_accent FROM staff s, hotel_profile p WHERE s.username = ?1 AND s.deleted_at IS NULL AND p.setup_complete = 1",
        params![username],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)),
    );
    match row {
        Ok((role, hash, hotel, pbrand, paccent)) => {
            if verify_and_upgrade(&conn, &password, &username, &hash) {
                login_record_success(conn, &username);
                let _ = prune_expired_sessions(conn);
                let token = issue_session(&conn, &username, 12).map_err(|e| e.to_string())?;
                Ok(json!({ "ok": true, "role": role, "hotel_name": hotel, "paletteBrand": pbrand, "paletteAccent": paccent, "token": token }))
            } else {
                login_record_failure(conn, &username);
                Ok(json!({ "ok": false, "error": "Incorrect username or password" }))
            }
        }
        Err(_) => Ok(json!({ "ok": false, "error": "Incorrect username or password" })),
    }
}

// ---- Login throttle and session hygiene -------------------------------------
// Audit fix 5 (Benedict, Dec 19 2026 "let's start fixing it one by one"):
// five wrong passwords for one username lock that username out for fifteen
// minutes, recorded on the hotel's own machine so a restart does not forget
// it, and a correct password clears the count. Failures count only for
// usernames that exist, so a stranger probing random names cannot lock an
// account they have never touched. Every sign-in also sweeps expired
// sessions out of the table instead of letting them accumulate forever.

const LOGIN_ATTEMPTS_META: &str = "login_attempts";
const LOGIN_MAX_FAILS: u64 = 5;
const LOGIN_LOCK_SECS: i64 = 900;

fn login_attempts_read(conn: &Connection) -> serde_json::Map<String, Value> {
    conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        [LOGIN_ATTEMPTS_META],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|v| serde_json::from_str::<Value>(&v).ok())
    .and_then(|v| v.as_object().cloned())
    .unwrap_or_default()
}

fn login_attempts_write(conn: &Connection, attempts: &serde_json::Map<String, Value>) {
    let _ = conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![LOGIN_ATTEMPTS_META, Value::Object(attempts.clone()).to_string()],
    );
}

fn login_locked_remaining_secs(conn: &Connection, username: &str) -> Option<i64> {
    let entry = login_attempts_read(conn).get(username)?.as_object()?.clone();
    let locked_until = entry.get("locked_until")?.as_i64()?;
    let now = chrono::Utc::now().timestamp();
    (locked_until > now).then(|| locked_until - now)
}

fn login_record_failure(conn: &Connection, username: &str) {
    let mut attempts = login_attempts_read(conn);
    let now = chrono::Utc::now().timestamp();
    let entry = attempts
        .get(username)
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let locked_until = entry.get("locked_until").and_then(|v| v.as_i64()).unwrap_or(0);
    if locked_until > now {
        return; // the lock stands; further guesses do not extend it
    }
    let fails = entry.get("fails").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
    let mut next = entry;
    next.insert("fails".into(), json!(fails));
    if fails >= LOGIN_MAX_FAILS {
        next.insert("locked_until".into(), json!(now + LOGIN_LOCK_SECS));
    }
    attempts.insert(username.to_string(), Value::Object(next));
    login_attempts_write(conn, &attempts);
}

fn login_record_success(conn: &Connection, username: &str) {
    let mut attempts = login_attempts_read(conn);
    if attempts.remove(username).is_some() {
        login_attempts_write(conn, &attempts);
    }
}

/// Expired sessions are deleted, not left to accumulate forever (audit fix
/// 5): every sign-in sweeps the table clean of rows whose expiry has
/// passed.
fn prune_expired_sessions(conn: &Connection) -> usize {
    conn.execute("DELETE FROM sessions WHERE expires_at < ?1", [now_utc()]).unwrap_or(0)
}

pub fn profile_get_impl(conn: &Connection) -> CmdResult<Value> {
    let row = conn.query_row(
        "SELECT hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, features, checkout_time, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, lh_template, lh_accent, lh_accent_manual, lh_watermark FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
        [],
        |r| {
            Ok(json!({
                "hotelName": r.get::<_, String>(0)?,
                "tagline": r.get::<_, String>(1)?,
                "address": r.get::<_, String>(2)?,
                "phone": r.get::<_, String>(3)?,
                "email": r.get::<_, String>(4)?,
                "logoDataUrl": r.get::<_, String>(5)?,
                "paletteBrand": r.get::<_, String>(6)?,
                "paletteAccent": r.get::<_, String>(7)?,
                "features": serde_json::from_str::<Value>(&r.get::<_, String>(8)?).unwrap_or(json!({})),
                "checkoutTime": r.get::<_, String>(9)?,
                "bankName": r.get::<_, String>(10)?,
                "bankAccountName": r.get::<_, String>(11)?,
                "bankAccountNumber": r.get::<_, String>(12)?,
                "rcNumber": r.get::<_, String>(13)?,
                "directorEmail": r.get::<_, String>(14)?,
                "managerSignature": r.get::<_, String>(15)?,
                "hotelStamp": r.get::<_, String>(16)?,
                "lhTemplate": r.get::<_, String>(17)?,
                "lhAccent": r.get::<_, String>(18)?,
                "lhAccentManual": r.get::<_, i64>(19)?,
                "lhWatermark": r.get::<_, i64>(20)?
            }))
        },
    );
    row.map_err(|e| e.to_string())
}

/// The network-safe profile: everything the login portal, the theme and
/// the printable documents need, with the bank details and the director's
/// email left out. A stranger on the premises network who asks the host
/// directly gets this shape, never the hotel's bank account.
pub fn profile_public_get_impl(conn: &Connection) -> CmdResult<Value> {
    // The unauthenticated answer (the LAN login portal, a stranger probing
    // the host): only what the login screen shows. The manager's signature,
    // the hotel stamp, the RC number, the bank block and the letterhead
    // template stay behind the session; audit fix 1, Benedict, Dec 19 2026:
    // they are exactly what makes a document look official, so no request
    // without a session may read them.
    let row = conn.query_row(
        "SELECT hotel_name, tagline, logo_data_url, palette_brand, palette_accent FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
        [],
        |r| {
            Ok(json!({
                "hotelName": r.get::<_, String>(0)?,
                "tagline": r.get::<_, String>(1)?,
                "logoDataUrl": r.get::<_, String>(2)?,
                "paletteBrand": r.get::<_, String>(3)?,
                "paletteAccent": r.get::<_, String>(4)?
            }))
        },
    );
    row.map_err(|e| e.to_string())
}

pub fn prefs_get_impl(conn: &Connection, username: String) -> CmdResult<Value> {
    let mode: String = conn
        .query_row(
            "SELECT value FROM user_prefs WHERE user_id = ?1 AND key = 'mode'",
            params![username],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "system".to_string());
    Ok(json!({ "mode": mode }))
}

pub fn prefs_set_impl(conn: &Connection, username: String, key: String, value: String) -> CmdResult<Value> {
    if key != "mode" || !["light", "dark", "system"].contains(&value.as_str()) {
        return Err("Unsupported preference".into());
    }
    conn.execute(
        "INSERT INTO user_prefs (user_id, key, value, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(user_id, key) DO UPDATE SET value = ?3, updated_at = ?4",
        params![username, key, value, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

pub fn dashboard_stats_impl(conn: &Connection) -> CmdResult<Value> {
    let today = lagos_today();
    let (checking_out, arrival): (i64, i64) = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM bookings WHERE status='checked_in' AND check_out = ?1 AND deleted_at IS NULL),
                    (SELECT COUNT(*) FROM bookings WHERE status='reserved' AND check_in = ?1 AND deleted_at IS NULL)",
            params![today],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let (total, ooo) = conn
        .query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN state='out_of_order' THEN 1 ELSE 0 END), 0)
             FROM rooms WHERE deleted_at IS NULL",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .map_err(|e| e.to_string())?;
    // Occupancy comes from the booking calendar, not the room's stored state:
    // a room is occupied tonight when a checked-in stay holds it tonight.
    let occupied: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT br.room_id) FROM booking_rooms br
             JOIN bookings b ON b.id = br.booking_id
             WHERE b.deleted_at IS NULL AND b.status = 'checked_in'
               AND b.check_in <= ?1 AND b.check_out > ?1
               AND br.deleted_at IS NULL
               AND br.room_id IN (SELECT id FROM rooms WHERE deleted_at IS NULL)",
            params![today],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // A room a reservation holds from today is not sellable tonight, so the
    // available tile excludes it the same way the room chip does: reserved
    // only when the arrival is today (Benedict's rack review, correction 5).
    let reserved_today: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT br.room_id) FROM booking_rooms br
             JOIN bookings b ON b.id = br.booking_id
             WHERE b.deleted_at IS NULL AND br.deleted_at IS NULL AND b.status = 'reserved'
               AND b.check_in <= ?1 AND b.check_out > ?1
               AND br.room_id IN (SELECT id FROM rooms WHERE deleted_at IS NULL AND state != 'out_of_order')
               AND br.room_id NOT IN (SELECT br2.room_id FROM booking_rooms br2
                     JOIN bookings b2 ON b2.id = br2.booking_id
                     WHERE br2.deleted_at IS NULL AND b2.deleted_at IS NULL AND b2.status = 'checked_in'
                       AND b2.check_in <= ?1 AND b2.check_out > ?1)",
            params![today],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let available = (total - occupied - reserved_today - ooo).max(0);
    let mut by_type = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT t.name, t.rate_kobo, COUNT(r.id),
                    (SELECT COUNT(DISTINCT br.room_id) FROM booking_rooms br
                       JOIN bookings b ON b.id = br.booking_id
                       JOIN rooms r2 ON r2.id = br.room_id
                       WHERE r2.type_id = t.id AND b.deleted_at IS NULL AND b.status = 'checked_in'
                         AND b.check_in <= ?1 AND b.check_out > ?1 AND br.deleted_at IS NULL),
                    (SELECT COUNT(*) FROM rooms r3 WHERE r3.type_id = t.id AND r3.deleted_at IS NULL AND r3.state='out_of_order'),
                    (SELECT COUNT(*) FROM booking_rooms br
                       JOIN bookings b ON b.id = br.booking_id
                       JOIN rooms r2 ON r2.id = br.room_id
                       WHERE r2.type_id = t.id AND b.status = 'checked_in' AND b.check_out = ?1 AND b.deleted_at IS NULL AND br.deleted_at IS NULL),
                    (SELECT COUNT(DISTINCT br.room_id) FROM booking_rooms br
                       JOIN bookings b ON b.id = br.booking_id
                       JOIN rooms r2 ON r2.id = br.room_id
                       WHERE r2.type_id = t.id AND br.deleted_at IS NULL AND b.deleted_at IS NULL
                         AND b.status = 'reserved' AND b.check_in <= ?1 AND b.check_out > ?1
                         AND r2.state != 'out_of_order'
                         AND br.room_id NOT IN (SELECT br2.room_id FROM booking_rooms br2
                               JOIN bookings b2 ON b2.id = br2.booking_id
                               WHERE br2.deleted_at IS NULL AND b2.deleted_at IS NULL AND b2.status = 'checked_in'
                                 AND b2.check_in <= ?1 AND b2.check_out > ?1))
             FROM room_types t LEFT JOIN rooms r ON r.type_id = t.id AND r.deleted_at IS NULL
             WHERE t.deleted_at IS NULL
             GROUP BY t.id ORDER BY t.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![today], |r| {
            let occ = r.get::<_, i64>(3)?;
            let ooo = r.get::<_, i64>(4)?;
            let reserved = r.get::<_, i64>(6)?;
            let total = r.get::<_, i64>(2)?;
            Ok(json!({
                "name": r.get::<_, String>(0)?,
                "rate": r.get::<_, i64>(1)?,
                "total": total,
                "occupied": occ,
                "available": (total - occ - reserved - ooo).max(0),
                "outOfOrder": ooo,
                "checkingOut": r.get::<_, i64>(5)?,
                "reservedToday": reserved
            }))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        by_type.push(row.map_err(|e| e.to_string())?);
    }
    Ok(json!({
        "totalRooms": total, "occupied": occupied, "available": available,
        "checkingOut": checking_out, "arrival": arrival, "outOfOrder": ooo,
        "reservedToday": reserved_today,
        "byType": by_type
    }))
}

pub fn rooms_list_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, t.name, t.rate_kobo, r.state FROM rooms r JOIN room_types t ON t.id = r.type_id WHERE r.deleted_at IS NULL ORDER BY r.number",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "number": r.get::<_, String>(1)?,
                "typeName": r.get::<_, String>(2)?,
                "rate": r.get::<_, i64>(3)?,
                "state": r.get::<_, String>(4)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

pub fn room_types_list_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn.prepare("SELECT id, name, rate_kobo FROM room_types WHERE deleted_at IS NULL ORDER BY name").map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "rate": r.get::<_, i64>(2)? }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

pub fn room_type_add_impl(conn: &mut Connection, name: String, rate_kobo: i64, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &ADMIN_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let existing: Option<String> = tx
        .query_row("SELECT id FROM room_types WHERE name = ?1", params![name], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    match existing {
        Some(id) => tx.execute(
            "UPDATE room_types SET rate_kobo = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
            params![id, rate_kobo, now],
        )
        .map_err(|e| e.to_string())?,
        None => tx.execute(
            "INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![uuid_v7(), name, rate_kobo, now, node_id(&tx)],
        )
        .map_err(|e| e.to_string())?,
    };
    audit(&tx, &actor, "room_type.upsert", "room_type", &name, "", None, Some(&json!({ "name": name, "rateKobo": rate_kobo })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


/// Edit one room type by id: rename it or change its rate (Benedict, Dec 17
/// 2026, correction list #6 item 6: rooms management under the Administrator
/// adds rooms AND changes rates, not only new ones).
pub fn room_type_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &ADMIN_ROLES)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    let rate_kobo = payload["rateKobo"].as_i64().unwrap_or(0);
    if id.is_empty() { return Err("Room type not found".into()); }
    if name.is_empty() { return Err("Give the room type a name".into()); }
    if rate_kobo <= 0 { return Err("The rate must be greater than zero.".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: i64 = tx
        .query_row("SELECT COUNT(*) FROM room_types WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists == 0 { return Err("Room type not found".into()); }
    let dup: i64 = tx
        .query_row("SELECT COUNT(*) FROM room_types WHERE name = ?1 AND id != ?2 AND deleted_at IS NULL", params![name, id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if dup > 0 { return Err("Another room type already carries this name.".into()); }
    tx.execute(
        "UPDATE room_types SET name = ?2, rate_kobo = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
        params![id, name, rate_kobo, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "room_type.update", "room_type", &id, "", None, Some(&json!({ "name": name, "rateKobo": rate_kobo })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


// ---- Settings after onboarding (correction list #6 item 5) -----------------
// The header's Settings screen keeps onboarding's configuration controllable
// after setup. Branding belongs to the manager and the Administrator (the
// Developer passes every gate); the module switches remove whole modules and
// stay with the Administrator. A normal user's Settings shows only their own
// profile, so nothing here reaches a write for the desk.

const SETTINGS_BRAND_ROLES: [&str; 1] = ["Manager"];
const FEATURE_KEYS: [&str; 5] = ["accommodation", "bar", "restaurant", "laundry", "smartDoors"];

fn settings_palette_ok(value: &str) -> bool {
    let v = value.trim();
    v.len() >= 4
        && v.len() <= 9
        && v.starts_with('#')
        && v[1..].chars().all(|c| c.is_ascii_hexdigit())
}

pub fn settings_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let features = payload.get("features").filter(|v| v.is_object());
    let brand = payload["paletteBrand"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let accent = payload["paletteAccent"].as_str().map(str::trim).filter(|s| !s.is_empty());
    // The letterhead template system (Benedict, Dec 18 2026): the chosen
    // design, its accent line colour and the watermark switch. The accent
    // also records the manual flag, so a colour chosen by hand is marked.
    let lh_template = payload["letterheadTemplate"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let lh_accent = payload["letterheadAccent"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let lh_watermark = match payload.get("letterheadWatermark") {
        Some(v) if v.is_i64() && (*v == 0 || *v == 1) => Some(v.as_i64().unwrap()),
        Some(_) => return Err("letterheadWatermark must be 0 or 1".into()),
        None => None,
    };
    let letterhead = lh_template.is_some() || lh_accent.is_some() || lh_watermark.is_some();
    if features.is_none() && brand.is_none() && accent.is_none() && !letterhead {
        return Err("Nothing to update: send the module switches, a palette or the letterhead choice".into());
    }
    if let Some(t) = lh_template {
        let known = !t.is_empty()
            && t.len() <= 40
            && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !known {
            return Err("That letterhead template id is not known".into());
        }
    }
    for colour in [brand, accent, lh_accent].into_iter().flatten() {
        if !settings_palette_ok(colour) {
            return Err(format!("{} is not a colour; use a hex value like #1E5B3F", colour));
        }
    }
    let actor = if features.is_some() {
        // The module switches reshape the whole application: the
        // Administrator's door (the Developer passes every gate).
        require_session(conn, &token, &[])?
    } else {
        // Branding and the letterhead choice belong to the manager and
        // above; the Developer passes every gate.
        require_session(conn, &token, &SETTINGS_BRAND_ROLES)?
    };
    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
    if let Some(f) = features {
        let src = f.as_object().expect("checked object");
        let mut clean = serde_json::Map::new();
        for key in FEATURE_KEYS {
            clean.insert(
                key.to_string(),
                json!(src.get(key).and_then(|v| v.as_bool()).unwrap_or(false)),
            );
        }
        let feats = Value::Object(clean);
        tx.execute(
            "UPDATE hotel_profile SET features = ?1, updated_at = ?2 WHERE id = (SELECT id FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1)",
            params![feats.to_string(), now_utc()],
        )
        .map_err(|e| e.to_string())?;
        audit(
            &tx,
            &actor,
            "settings.update",
            "settings",
            "modules",
            &format!("module switches set to {}", feats),
            None,
            Some(&payload),
        )?;
    }
    if brand.is_some() || accent.is_some() {
        tx.execute(
            "UPDATE hotel_profile SET palette_brand = ?1, palette_accent = ?2, updated_at = ?3 WHERE id = (SELECT id FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1)",
            params![brand.unwrap_or("#1E5B3F"), accent.unwrap_or("#B8892B"), now_utc()],
        )
        .map_err(|e| e.to_string())?;
        audit(
            &tx,
            &actor,
            "settings.update",
            "settings",
            "branding",
            &format!("brand palette set to {} on {}", brand.unwrap_or(""), accent.unwrap_or("")),
            None,
            Some(&payload),
        )?;
    }
    if letterhead {
        tx.execute(
            "UPDATE hotel_profile SET lh_template = COALESCE(?1, lh_template), lh_accent = COALESCE(?2, lh_accent), lh_accent_manual = CASE WHEN ?2 IS NULL THEN lh_accent_manual ELSE 1 END, lh_watermark = COALESCE(?3, lh_watermark), updated_at = ?4 WHERE id = (SELECT id FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1)",
            params![lh_template, lh_accent, lh_watermark, now_utc()],
        )
        .map_err(|e| e.to_string())?;
        audit(
            &tx,
            &actor,
            "settings.update",
            "settings",
            "letterhead",
            &format!(
                "letterhead set: template {:?}, accent {:?}, watermark {:?}",
                lh_template, lh_accent, lh_watermark
            ),
            None,
            Some(&payload),
        )?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


// ---- Mail: SMTP settings and document delivery (correction list #6 items 2, 3) ----
// The hotel's own mail server carries the documents the desk prints: the
// receipt, folio, invoice, guest bill and the reservation confirmation. The
// server settings belong to the Administrator (the Developer passes every
// gate, as with the module switches); every signed-in staff role may send
// through it, because emailing a guest their receipt is desk work. The
// password is stored in the local database only and never reaches an audit
// row, a log or a response.

const SMTP_META_KEY: &str = "smtp";
const MAIL_SEND_ROLES: [&str; 9] = [
    "Manager", "Accountant", "Reception", "Housekeeping", "Stock keeper",
    "Waiter", "Cashier", "Bartender", "Laundry attendant",
];

fn smtp_addr_ok(value: &str) -> bool {
    // Light shape check: one @, a nonempty local part and a dotted domain.
    // The mailbox parser at send time remains the authority.
    let parts: Vec<&str> = value.split('@').collect();
    parts.len() == 2
        && !parts[0].is_empty()
        && parts[1].contains('.')
        && !parts[1].starts_with('.')
        && !parts[1].ends_with('.')
        && !value.contains(char::is_whitespace)
}

fn smtp_config_read(conn: &Connection) -> Result<Option<Value>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![SMTP_META_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
}

fn smtp_masked(cfg: &Value) -> Value {
    json!({
        "configured": true,
        "host": cfg.get("host").and_then(|v| v.as_str()).unwrap_or(""),
        "port": cfg.get("port").and_then(|v| v.as_u64()).unwrap_or(0),
        "username": cfg.get("username").and_then(|v| v.as_str()).unwrap_or(""),
        "fromName": cfg.get("fromName").and_then(|v| v.as_str()).unwrap_or(""),
        "secure": cfg.get("secure").and_then(|v| v.as_str()).unwrap_or("starttls"),
        "hasPassword": cfg
            .get("password")
            .and_then(|v| v.as_str())
            .map(|s| !s.is_empty())
            .unwrap_or(false),
    })
}

pub fn mail_config_get_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    let _actor = require_session(conn, &token, &[])?;
    Ok(match smtp_config_read(conn)? {
        Some(cfg) => smtp_masked(&cfg),
        None => json!({ "configured": false }),
    })
}

pub fn mail_config_save_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &[])?;
    let host = payload["host"].as_str().map(str::trim).unwrap_or("").to_string();
    let port = payload["port"].as_u64().unwrap_or(0);
    let username = payload["username"].as_str().map(str::trim).unwrap_or("").to_string();
    let from_name = payload["fromName"].as_str().map(str::trim).unwrap_or("").to_string();
    let secure = payload["secure"].as_str().map(str::trim).unwrap_or("starttls").to_string();
    let password = payload["password"].as_str().unwrap_or("").trim().to_string();
    if host.is_empty() {
        return Err("The mail server host is required, like smtp.gmail.com".into());
    }
    if port < 1 || port > 65535 {
        return Err("The mail port must be between 1 and 65535 (Gmail's STARTTLS port is 587)".into());
    }
    if !smtp_addr_ok(&username) {
        return Err("The mail username must be the sending email address, like front.desk@cactushotel.com".into());
    }
    if !matches!(secure.as_str(), "tls" | "starttls" | "none") {
        return Err("The security mode must be tls, starttls or none".into());
    }
    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
    let existing = smtp_config_read(&tx)?;
    // An empty password keeps the stored one, so correcting the host or the
    // port never demands retyping the secret.
    let password = if password.is_empty() {
        match existing
            .as_ref()
            .and_then(|e| e.get("password"))
            .and_then(|v| v.as_str())
        {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => return Err("Type the mail password: there is none saved yet".into()),
        }
    } else {
        password
    };
    let cfg = json!({
        "host": host, "port": port, "username": username,
        "password": password, "fromName": from_name, "secure": secure,
    });
    tx.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![SMTP_META_KEY, cfg.to_string()],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "mail.config",
        "settings",
        "smtp",
        "SMTP mail settings saved",
        None,
        Some(&smtp_masked(&cfg)),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

pub fn mail_send_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &MAIL_SEND_ROLES)?;
    let to = payload["to"].as_str().map(str::trim).unwrap_or("").to_string();
    let subject = payload["subject"].as_str().map(str::trim).unwrap_or("").to_string();
    let body_html = payload["bodyHtml"].as_str().unwrap_or("").to_string();
    if !smtp_addr_ok(&to) {
        return Err(format!("\"{}\" is not a valid email address", to));
    }
    if subject.is_empty() {
        return Err("The mail needs a subject".into());
    }
    if body_html.trim().is_empty() {
        return Err("The mail needs a body".into());
    }
    let cfg = smtp_config_read(conn)?.ok_or_else(|| {
        "Mail is not set up yet: an Administrator adds the mail server under Settings".to_string()
    })?;
    let host = cfg.get("host").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let port = cfg.get("port").and_then(|v| v.as_u64()).unwrap_or(587) as u16;
    let username = cfg.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let password = cfg.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let secure = cfg.get("secure").and_then(|v| v.as_str()).unwrap_or("starttls").to_string();
    let saved_from_name = cfg.get("fromName").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let hotel_name: Option<String> = conn
        .query_row(
            "SELECT hotel_name FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let from_name = if saved_from_name.is_empty() {
        hotel_name.unwrap_or_default()
    } else {
        saved_from_name
    };

    use lettre::message::{header::ContentType, Mailbox, Message};
    use lettre::transport::smtp::{
        authentication::Credentials, client::Tls, client::TlsParameters, SmtpTransport,
    };
    use lettre::Transport;

    // Mailbox parses "Name <a@b.com>" and bare addresses alike; the saved
    // username is the sending address and the display name rides on top.
    let mut from_mailbox: Mailbox = username
        .parse()
        .map_err(|_| "The saved mail username is not a valid address; an Administrator fixes it under Settings".to_string())?;
    if !from_name.is_empty() {
        from_mailbox.name = Some(from_name);
    }
    let to_mailbox: Mailbox = to
        .parse()
        .map_err(|_| format!("\"{}\" is not a valid email address", to))?;
    let email = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject(subject.as_str())
        .header(ContentType::TEXT_HTML)
        .body(body_html)
        .map_err(|e| format!("The mail could not be built: {}", e))?;

    let tls_params = TlsParameters::new(host.clone())
        .map_err(|e| format!("The mail server's TLS setup failed: {}", e))?;
    let builder = SmtpTransport::builder_dangerous(host.as_str()).port(port);
    let builder = match secure.as_str() {
        "tls" => builder.tls(Tls::Wrapper(tls_params)),
        "starttls" => builder.tls(Tls::Required(tls_params)),
        _ => builder,
    };
    let mailer = builder
        .credentials(Credentials::new(username, password))
        .timeout(Some(std::time::Duration::from_secs(30)))
        .build();
    mailer
        .send(&email)
        .map_err(|e| format!("Mail could not be sent: {}", e))?;

    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "mail.send",
        "mail",
        "",
        &format!("\"{}\" sent to {}", subject, to),
        None,
        None,
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "to": to }))
}


// ---- Menu items: the pick-list behind the Add-charge dropdown ----

pub fn menu_items_list_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    // The items follow the outlet rule too (correction list #4 item 4): the
    // desk sees every division's menu; each service role sees only its own
    // outlets' items, so a waiter never works the bar's list and a
    // bartender never the restaurant's.
    let actor = require_session(conn, &token, &MENU_READ_ROLES)?;
    let role = staff_role(conn, &actor).unwrap_or_default();
    let (cat_a, cat_b) = match role.as_str() {
        "Waiter" => ("restaurant".to_string(), String::new()),
        "Cashier" => ("restaurant".to_string(), "bar".to_string()),
        "Bartender" => ("bar".to_string(), String::new()),
        "Laundry attendant" => ("laundry".to_string(), String::new()),
        _ => (String::new(), String::new()),
    };
    let mut stmt = conn
        .prepare(concat!(
            "SELECT mi.id, mi.name, mi.category, mi.price_kobo, COALESCE(mi.reorder_level, 0), COALESCE(mi.menu_category, ''), ",
            "(SELECT COALESCE(SUM(m.qty), 0) FROM stock_movements m WHERE m.menu_item_id = mi.id AND m.deleted_at IS NULL), ",
            // Item 9 of correction list #7: a line the order dropped (removed or set
            // to zero) releases its stock at once, so the count on the list
            // rises straight back.
            "(SELECT COALESCE(SUM(i.qty), 0) FROM pos_docket_items i JOIN pos_dockets d ON d.id = i.docket_id WHERE i.menu_item_id = mi.id AND i.deleted_at IS NULL AND d.voided_at IS NULL) ",
            "FROM menu_items mi WHERE (?1 = '' OR mi.category = ?1 OR mi.category = ?2) ORDER BY mi.category, mi.name"))
        .map_err(|e| e.to_string())?;
    let mut items: Vec<Value> = stmt
        .query_map(params![cat_a, cat_b], |r| {
            // Item 7: the on-hand count derives from the ledger and the
            // sold docket lines; an item nobody has stocked reports
            // tracked=false so screens can show a dash instead of a zero.
            let moved: i64 = r.get(6)?;
            let sold: i64 = r.get(7)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "category": r.get::<_, String>(2)?,
                "priceKobo": r.get::<_, i64>(3)?,
                "reorderLevel": r.get::<_, i64>(4)?,
                "menuCategory": r.get::<_, String>(5)?,
                "qty": moved - sold,
                "tracked": moved != 0 || sold != 0,
            }))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    // Tier prices (item 11): attach each item's client-named tiers.
    let mut tstmt = conn
        .prepare("SELECT menu_item_id, tier, price_kobo FROM menu_item_prices WHERE deleted_at IS NULL ORDER BY tier")
        .map_err(|e| e.to_string())?;
    let tiers: Vec<(String, String, i64)> = tstmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    for item in items.iter_mut() {
        let id = item["id"].as_str().unwrap_or("").to_string();
        let mine: Vec<Value> = tiers
            .iter()
            .filter(|(mid, _, _)| *mid == id)
            .map(|(_, tier, price)| json!({ "tier": tier, "priceKobo": price }))
            .collect();
        item["tiers"] = json!(mine);
    }
    Ok(Value::Array(items))
}


/// Write an item's tier prices (item 11): the tiers array replaces every
/// tier row the item carries, so an empty array clears them. Each tier is
/// client-named (Majestic: Club Price / Lounge Price / Joint Price) and
/// carries its own kobo price.
fn write_tiers(tx: &rusqlite::Transaction, item_id: &str, tiers: &Vec<Value>, now: &str) -> Result<(), String> {
    tx.execute("DELETE FROM menu_item_prices WHERE menu_item_id = ?1", params![item_id])
        .map_err(|e| e.to_string())?;
    for t in tiers {
        let tier = t.get("tier").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let kobo = t.get("priceKobo").and_then(|v| v.as_i64()).unwrap_or(0);
        if tier.is_empty() {
            return Err("Every tier needs a name.".into());
        }
        if kobo <= 0 {
            return Err("A tier price must be greater than zero.".into());
        }
        tx.execute(
            "INSERT INTO menu_item_prices (id, menu_item_id, tier, price_kobo, updated_at, rev, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)",
            params![uuid_v7(), item_id, tier, kobo, now, node_id(tx)],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Correction list #7 item 7 (Benedict, Dec 18 2026): the item editor
/// carries the quantity. Saving it posts an opening or correction movement
/// in the same transaction, so the ledger stays the count's single source
/// and the history explains itself.
fn insert_editor_stock_movement(
    tx: &rusqlite::Transaction<'_>,
    item_id: &str,
    qty: i64,
    reason: &str,
    actor: &str,
) -> Result<(), String> {
    let id = uuid_v7();
    let now = now_utc();
    tx.execute(
        "INSERT INTO stock_movements (id, menu_item_id, day, qty, reason, note, created_by, created_at, updated_at, rev, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, 1, ?9)",
        params![id, item_id, today_lagos(), qty, reason, "Set from the item editor", actor, now, node_id(tx)],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}


pub fn menu_item_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    // Prices are rate-bearing configuration: the Administrator, the Manager
    // and the Developer keep them current; the desk picks from them
    // (Benedict, Dec 16 2026, correction item 4).
    let actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    let category = payload["category"].as_str().unwrap_or("restaurant").to_string();
    // Correction list #5 item 6: the picker's menu category. Empty stays
    // empty; Products still lists the item.
    let menu_category = payload["menuCategory"].as_str().unwrap_or("").trim().to_string();
    let price_kobo = payload["priceKobo"].as_i64().unwrap_or(0);
    if name.is_empty() {
        return Err("The item name is required.".into());
    }
    if price_kobo <= 0 {
        return Err("The item price must be greater than zero.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM menu_items WHERE name = ?1 AND category = ?2",
            params![name, category],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let existed = existing.is_some();
    let id = match existing {
        Some(id) => {
            tx.execute(
                "UPDATE menu_items SET price_kobo = ?2, menu_category = CASE WHEN ?3 = '' THEN menu_category ELSE ?3 END, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
                params![id, price_kobo, menu_category, now],
            )
            .map_err(|e| e.to_string())?;
            id
        }
        None => {
            let id = uuid_v7();
            tx.execute(
                "INSERT INTO menu_items (id, name, category, menu_category, price_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, name, category, menu_category, price_kobo, now, node_id(&tx)],
            )
            .map_err(|e| e.to_string())?;
            id
        }
    };
    // Tier prices and the reorder level (item 11), when the payload
    // carries them; left out means leave what is stored alone.
    if let Some(tiers) = payload.get("tiers").and_then(|v| v.as_array()) {
        write_tiers(&tx, &id, tiers, &now)?;
    }
    if let Some(rl) = payload.get("reorderLevel").and_then(|v| v.as_i64()) {
        if rl < 0 {
            return Err("The reorder level cannot be negative.".into());
        }
        tx.execute("UPDATE menu_items SET reorder_level = ?2 WHERE id = ?1", params![id, rl])
            .map_err(|e| e.to_string())?;
    }
    // The editor's quantity (correction list #7 item 7): a new item opens
    // its ledger with an opening movement; re-adding the same name treats
    // the figure as a correction to the stored count.
    if let Some(q) = payload.get("openingQty").and_then(|v| v.as_i64()) {
        if q < 0 {
            return Err("The quantity cannot be negative.".into());
        }
        if category != "restaurant" && category != "bar" {
            return Err("Stock is tracked for the restaurant and bar outlets.".into());
        }
        let on_hand = item_qty_on_hand(&tx, &id)?;
        let (delta, reason) = if existed { (q - on_hand, "correction") } else { (q, "opening") };
        if delta != 0 {
            insert_editor_stock_movement(&tx, &id, delta, reason, &actor)?;
        }
    }
    audit(&tx, &actor, "menu_item.upsert", "menu_item", &id, "",
        None, Some(&json!({ "name": name, "category": category, "menuCategory": menu_category, "priceKobo": price_kobo })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "id": id, "name": name, "category": category, "menuCategory": menu_category, "priceKobo": price_kobo }))
}


/// Edit one menu item by id: rename it, move it between restaurant and bar,
/// or reprice it. Re-adding the same name+category only reprices; this is
/// the command for a real edit.
pub fn menu_item_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    let category = payload["category"].as_str().unwrap_or("restaurant").to_string();
    let menu_category = payload["menuCategory"].as_str().unwrap_or("").trim().to_string();
    let price_kobo = payload["priceKobo"].as_i64().unwrap_or(0);
    if id.is_empty() { return Err("Menu item not found".into()); }
    if name.is_empty() {
        return Err("The item name is required.".into());
    }
    if price_kobo <= 0 {
        return Err("The item price must be greater than zero.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: i64 = tx
        .query_row("SELECT COUNT(*) FROM menu_items WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        return Err("Menu item not found".into());
    }
    let dup: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM menu_items WHERE name = ?1 AND category = ?2 AND id != ?3",
            params![name, category, id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err("Another item already carries this name in this category.".into());
    }
    tx.execute(
        "UPDATE menu_items SET name = ?2, category = ?3, price_kobo = ?4, menu_category = CASE WHEN ?5 = '' THEN menu_category ELSE ?5 END, updated_at = ?6, rev = rev + 1 WHERE id = ?1",
        params![id, name, category, price_kobo, menu_category, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    // Tier prices and the reorder level (item 11), when the payload
    // carries them; left out means leave what is stored alone.
    let now2 = now_utc();
    if let Some(tiers) = payload.get("tiers").and_then(|v| v.as_array()) {
        write_tiers(&tx, &id, tiers, &now2)?;
    }
    if let Some(rl) = payload.get("reorderLevel").and_then(|v| v.as_i64()) {
        if rl < 0 {
            return Err("The reorder level cannot be negative.".into());
        }
        tx.execute("UPDATE menu_items SET reorder_level = ?2 WHERE id = ?1", params![id, rl])
            .map_err(|e| e.to_string())?;
    }
    // The editor's quantity (correction list #7 item 7): a correction
    // movement carries the change, so the count and its history stay one
    // thing.
    if let Some(target) = payload.get("quantity").and_then(|v| v.as_i64()) {
        if target < 0 {
            return Err("The quantity cannot be negative.".into());
        }
        let on_hand = item_qty_on_hand(&tx, &id)?;
        let delta = target - on_hand;
        if delta != 0 {
            insert_editor_stock_movement(&tx, &id, delta, "correction", &actor)?;
        }
    }
    audit(&tx, &actor, "menu_item.update", "menu_item", &id, "", None, Some(&json!({ "name": name, "category": category, "menuCategory": menu_category, "priceKobo": price_kobo })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "id": id, "name": name, "category": category, "menuCategory": menu_category, "priceKobo": price_kobo }))
}


// ---- Laundry services: the hotel's wash-and-press price list; the same
// three roles manage it as the menu (Benedict, Dec 16 2026, item 5) ----

pub fn laundry_services_list_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare("SELECT id, name, service, price_kobo FROM laundry_items ORDER BY service, name")
        .map_err(|e| e.to_string())?;
    let items: Vec<Value> = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "service": r.get::<_, String>(2)?,
                "priceKobo": r.get::<_, i64>(3)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(items))
}


/// Re-adding the same item name for the same service reprices it instead of
/// duplicating, exactly like the menu's add command.
pub fn laundry_service_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    let service = payload["service"].as_str().unwrap_or("Wash").trim().to_string();
    let price_kobo = payload["priceKobo"].as_i64().unwrap_or(0);
    if name.is_empty() {
        return Err("The laundry item name is required.".into());
    }
    if price_kobo <= 0 {
        return Err("The service price must be greater than zero.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM laundry_items WHERE name = ?1 AND service = ?2",
            params![name, service],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let existed = existing.is_some();
    let id = match existing {
        Some(id) => {
            tx.execute(
                "UPDATE laundry_items SET price_kobo = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
                params![id, price_kobo, now],
            )
            .map_err(|e| e.to_string())?;
            id
        }
        None => {
            let id = uuid_v7();
            tx.execute(
                "INSERT INTO laundry_items (id, name, service, price_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, name, service, price_kobo, now, node_id(&tx)],
            )
            .map_err(|e| e.to_string())?;
            id
        }
    };
    audit(&tx, &actor, "laundry_item.upsert", "laundry_item", &id, "",
        None, Some(&json!({ "name": name, "service": service, "priceKobo": price_kobo })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "id": id, "name": name, "service": service, "priceKobo": price_kobo }))
}


/// Edit one laundry item by id: rename it, change its service, or reprice it.
pub fn laundry_service_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    let service = payload["service"].as_str().unwrap_or("Wash").trim().to_string();
    let price_kobo = payload["priceKobo"].as_i64().unwrap_or(0);
    if id.is_empty() { return Err("Laundry service not found".into()); }
    if name.is_empty() {
        return Err("The laundry item name is required.".into());
    }
    if price_kobo <= 0 {
        return Err("The service price must be greater than zero.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: i64 = tx
        .query_row("SELECT COUNT(*) FROM laundry_items WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        return Err("Laundry service not found".into());
    }
    let dup: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM laundry_items WHERE name = ?1 AND service = ?2 AND id != ?3",
            params![name, service, id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err("Another laundry item already carries this name for this service.".into());
    }
    tx.execute(
        "UPDATE laundry_items SET name = ?2, service = ?3, price_kobo = ?4, updated_at = ?5, rev = rev + 1 WHERE id = ?1",
        params![id, name, service, price_kobo, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "laundry_item.update", "laundry_item", &id, "", None, Some(&json!({ "name": name, "service": service, "priceKobo": price_kobo })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "id": id, "name": name, "service": service, "priceKobo": price_kobo }))
}


// ---- Service dashboards: today's and this month's charges per division
// (restaurant, bar, laundry), for the Administrator, the Manager and the
// Developer (Benedict, Dec 16 2026, correction item 6). Every figure is
// computed from the real charges table, integer kobo throughout; the day
// and month boundaries are Lagos days, like every other date here. ----

const SERVICE_CATEGORIES: [&str; 3] = ["restaurant", "bar", "laundry"];

pub fn charges_summary_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    let _actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let category = payload["category"].as_str().unwrap_or("").to_string();
    if !SERVICE_CATEGORIES.contains(&category.as_str()) {
        return Err("The dashboard must be Restaurant, Bar or Laundry.".into());
    }
    let today = lagos_today();
    let month = today.get(..7).unwrap_or("").to_string();
    let (today_count, today_kobo): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(amount_kobo), 0) FROM charges WHERE category = ?1 AND deleted_at IS NULL AND date(created_at, '+1 hour') = ?2",
            params![category, today],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let (month_count, month_kobo): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(amount_kobo), 0) FROM charges WHERE category = ?1 AND deleted_at IS NULL AND strftime('%Y-%m', created_at, '+1 hour') = ?2",
            params![category, month],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.description, c.amount_kobo, c.created_at, c.recorded_by, b.code, g.full_name,                     (SELECT r.number FROM booking_rooms br JOIN rooms r ON r.id = br.room_id WHERE br.booking_id = b.id LIMIT 1)              FROM charges c              JOIN bookings b ON b.id = c.booking_id              LEFT JOIN guests g ON g.id = b.guest_id              WHERE c.category = ?1 AND c.deleted_at IS NULL              ORDER BY c.created_at DESC LIMIT 15",
        )
        .map_err(|e| e.to_string())?;
    let recent: Vec<Value> = stmt
        .query_map(params![category], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "description": r.get::<_, String>(1)?,
                "amountKobo": r.get::<_, i64>(2)?,
                "createdAt": r.get::<_, String>(3)?,
                "recordedBy": r.get::<_, String>(4)?,
                "bookingCode": r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                "guest": r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                "room": r.get::<_, Option<String>>(7)?.unwrap_or_default(),
            }))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "today": { "count": today_count, "kobo": today_kobo },
        "month": { "count": month_count, "kobo": month_kobo },
        "recent": recent,
    }))
}


// ---- Per-module licensing (Benedict, Dec 16 2026, correction item 7):
// the Developer alone generates license codes; the Administrator or the
// Manager accepts one by typing it in, and each licensed module activates
// from the accepted code. The code is HMAC-signed so a typo or a forged
// code is refused offline, with no server round-trip. ----

const LICENSE_SIGNING_KEY: &[u8] = b"macsuite-v2-license-key-2026";
// License signing, stage A (audit F3, Benedict approved the Ed25519 plan
// Dec 19 2026 "go on f3"): the shared HMAC key above mints and verifies in
// one breath and ships in every exe, so once a license is money anyone
// holding a copy of the app can mint more. The fix is asymmetric: the
// private key that signs lives on the Developer's signing machine alone,
// and every installed copy carries only the public keys below, which
// verify and can never sign. The key ceremony (tools/license-keygen, then
// pasting the public key here) fills this list; until it does, every code
// verifies through the HMAC fallback, so existing behaviour is unchanged.
// The HMAC path is removed once every deployed hotel has upgraded.
const LICENSE_ED25519_PUBLIC_KEYS: &[&str] = &[];
// Stage 3a (Benedict, Dec 16 2026): online replication joins the licensed
// modules, so the online side of an install stays dormant until the hotel
// subscribes for the online service.
// Benedict, Dec 19 2026 (~4 AM WAT): accommodation joins as the
// front-desk module: one accommodation license covers both new bookings
// and reservations, and no other module's license opens the desk.
const LICENSE_MODULES: [&str; 7] = ["accommodation", "restaurant", "bar", "laundry", "smartDoors", "accounting", "online"];

/// HMAC-SHA256 over the code's readable payload, first 16 bytes hexed. The
/// key lives in the binary; this stops typos and casual forgeries, which is
/// the threat model a hotel install actually faces.
fn license_signature(payload: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut key_block = [0u8; 64];
    key_block[..LICENSE_SIGNING_KEY.len()].copy_from_slice(LICENSE_SIGNING_KEY);
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(payload.as_bytes());
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner.finalize());
    hex::encode(&outer.finalize()[..16])
}

/// Verify a license signature: an Ed25519 signature (128 hex characters)
/// against every public key the build carries, falling back to the shared
/// HMAC (32 hex characters) during the migration. A 128-character
/// signature is never checked against HMAC and a 32-character one never
/// against Ed25519, so the two formats cannot be confused.
fn license_verify_with(payload: &str, signature: &str, keys: &[ed25519_dalek::VerifyingKey]) -> bool {
    use ed25519_dalek::{Signature, Verifier};
    let sig = signature.to_ascii_lowercase();
    if sig.len() == 128 {
        let mut sig_bytes = [0u8; 64];
        if hex::decode_to_slice(&sig, &mut sig_bytes).is_err() {
            return false;
        }
        let parsed = Signature::from_bytes(&sig_bytes);
        return keys.iter().any(|key| key.verify(payload.as_bytes(), &parsed).is_ok());
    }
    if sig.len() == 32 {
        // The HMAC fallback answers only while no Ed25519 keys are
        // configured; once they are, the baked-in HMAC key must not open
        // doors an attacker could read out of the binary.
        if !keys.is_empty() {
            return false;
        }
        return license_signature(payload) == sig;
    }
    false
}

/// The public keys this build verifies against, decoded once per call. An
/// empty list (the key ceremony has not run) means HMAC-only, exactly as
/// before.
fn license_ed25519_keys() -> Vec<ed25519_dalek::VerifyingKey> {
    LICENSE_ED25519_PUBLIC_KEYS
        .iter()
        .filter_map(|h| {
            let mut b = [0u8; 32];
            hex::decode_to_slice(h.to_ascii_lowercase(), &mut b).ok()?;
            ed25519_dalek::VerifyingKey::from_bytes(&b).ok()
        })
        .collect()
}

fn license_verify(payload: &str, signature: &str) -> bool {
    license_verify_with(payload, signature, &license_ed25519_keys())
}

/// The signed code itself: MS2:<modules>:<expiry or empty>:<signature>. The
/// Developer generates it on their own machine; the hotel types it in.
fn license_code(modules: &[String], expires_at: &str) -> String {
    let payload = format!("MS2:{}:{}", modules.join(","), expires_at);
    format!("{}:{}", payload, license_signature(&payload))
}


pub fn license_generate_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    let username = require_session(conn, &token, &[])?;
    // Only the Developer generates: the Administrator's every-gate pass
    // stops here on purpose (Benedict, Dec 16 2026, item 7).
    if staff_role(conn, &username).unwrap_or_default() != "Developer" {
        return Err("Only the Developer generates license codes.".into());
    }
    let modules: Vec<String> = payload["modules"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if modules.is_empty() {
        return Err("Pick at least one module to license.".into());
    }
    if modules.iter().any(|m| !LICENSE_MODULES.contains(&m.as_str())) {
        return Err("That module is not one this build licenses (accommodation, restaurant, bar, laundry, smartDoors, accounting, online).".into());
    }
    // Deduplicate while keeping the picked order.
    let mut seen = std::collections::HashSet::new();
    let modules: Vec<String> = modules.into_iter().filter(|m| seen.insert(m.clone())).collect();
    let expires_at = payload["expiresAt"].as_str().unwrap_or("").trim().to_string();
    if !expires_at.is_empty() {
        chrono::NaiveDate::parse_from_str(&expires_at, "%Y-%m-%d")
            .map_err(|_| "The expiry date must be a real date (YYYY-MM-DD), or empty for a perpetual license.".to_string())?;
    }
    let code = license_code(&modules, &expires_at);
    Ok(json!({ "code": code, "modules": modules, "expiresAt": expires_at }))
}


/// Accept a license code: verify the signature offline, refuse an expired
/// one, then record it with who accepted it and when. Re-accepting the same
/// code re-records the acceptance instead of duplicating the row.
pub fn license_accept_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &["Manager"])?;
    let code = payload["code"].as_str().unwrap_or("").trim().to_string();
    if code.is_empty() {
        return Err("Type the license code exactly as the Developer issued it.".into());
    }
    let parts: Vec<&str> = code.split(':').collect();
    if parts.len() != 4 || parts[0] != "MS2" || parts[1].is_empty() {
        return Err("That is not a MacSuite license code; check it against the one the Developer sent.".into());
    }
    let payload_str = format!("{}:{}:{}", parts[0], parts[1], parts[2]);
    if !license_verify(&payload_str, parts[3]) {
        return Err("That license code is not genuine; ask the Developer to reissue it.".into());
    }
    let modules: Vec<String> = parts[1]
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if modules.is_empty() || modules.iter().any(|m| !LICENSE_MODULES.contains(&m.as_str())) {
        return Err("That license code names a module this build does not know.".into());
    }
    let expires_at = parts[2].to_string();
    if !expires_at.is_empty() {
        let expiry = chrono::NaiveDate::parse_from_str(&expires_at, "%Y-%m-%d")
            .map_err(|_| "That license code carries a broken expiry date.".to_string())?;
        let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d")
            .map_err(|e| e.to_string())?;
        if expiry < today {
            return Err("That license has expired; ask the Developer for a new one.".into());
        }
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let existing: Option<String> = tx
        .query_row("SELECT id FROM licenses WHERE code = ?1", params![code], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let existed = existing.is_some();
    let (id, modules_str) = match existing {
        Some(id) => {
            tx.execute(
                "UPDATE licenses SET modules = ?2, expires_at = ?3, accepted_by = ?4, accepted_at = ?5, active = 1, updated_at = ?6, rev = rev + 1 WHERE id = ?1",
                params![id, modules.join(","), expires_at, actor, now, now],
            )
            .map_err(|e| e.to_string())?;
            (id, modules.join(","))
        }
        None => {
            let id = uuid_v7();
            tx.execute(
                "INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9)",
                params![id, code, modules.join(","), expires_at, now, actor, now, now, node_id(&tx)],
            )
            .map_err(|e| e.to_string())?;
            (id, modules.join(","))
        }
    };
    audit(&tx, &actor, "license.accept", "license", &id, "", None, Some(&json!({ "modules": modules_str, "expiresAt": expires_at })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "modules": modules, "expiresAt": expires_at }))
}


// ---- Stage 3a: the Developer master login and the deployment mode -----------
//
// Benedict, Dec 16 2026 (~11 PM WAT): one Developer account auto-seeded on
// every fresh install (username macbernard), one password generated once and
// kept only by Benedict (the hash below is all the code carries; the
// password itself is never in this repository, the docs or any other
// machine), changeable per install in Administration. And the deployment
// mode: during onboarding the Developer picks 100% offline or offline +
// online replication, the online settings revealed only for the online
// mode, and the mode stays changeable later under Administration,
// Developer-gated. The online side also needs its subscription: an active
// license naming the "online" module.

pub const DEVELOPER_USERNAME: &str = "macbernard";

/// Argon2id PHC hash of the Developer master password. The password itself
/// lives only with Benedict.
pub const DEVELOPER_SEED_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$oY9Do32qrQk9sC4O/FFwfA$WlZt60rFZqfOMCEQLrC6CfTx7S+hPBsjG+c1s6Yq6JE";

/// The Developer master account (stage 3a; healing widened by correction
/// list #7 item 2, Benedict, Dec 18 2026): every open of every database
/// ensures the account exists, is active and opens with the master key. A
/// database that predates the seeding, a soft-deleted account and a hash
/// left stale by an older seed all heal here, so Benedict's master login
/// works on every machine he touches. The account is the vendor's lifeline,
/// this install's own system config and not hotel data: keep every heal out
/// of the replication outbox, or installs would copy their macbernard into
/// each other.
fn ensure_developer_account(conn: &Connection) -> Result<(), String> {
    // An active account already carrying the current seed hash: done. The
    // hash itself carries the salt, so the comparison is exact.
    let stored: Option<String> = conn
        .query_row(
            "SELECT password_hash FROM staff WHERE username = ?1 AND deleted_at IS NULL",
            params![DEVELOPER_USERNAME],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if stored.as_deref() == Some(DEVELOPER_SEED_HASH) {
        return Ok(());
    }
    let now = now_utc();
    let node = node_id(conn);
    let outbox_before: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(rowid), 0) FROM sync_outbox",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let action;
    if stored.is_some() {
        // An active account with a stale or foreign hash: an old seed from
        // before the master key rotated, or a hash an Administrator set on
        // it. Reset it to the master key, so the account always opens.
        conn.execute(
            "UPDATE staff SET password_hash = ?2, role = 'Developer', updated_at = ?3, rev = rev + 1 \
             WHERE username = ?1 AND deleted_at IS NULL",
            params![DEVELOPER_USERNAME, DEVELOPER_SEED_HASH, now],
        )
        .map_err(|e| e.to_string())?;
        action = "refreshed";
    } else {
        // No active account: restore a soft-deleted one, or create the row
        // when the database has none at all.
        let soft_deleted: Option<String> = conn
            .query_row(
                "SELECT id FROM staff WHERE username = ?1 AND deleted_at IS NOT NULL ORDER BY updated_at DESC LIMIT 1",
                params![DEVELOPER_USERNAME],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match soft_deleted {
            Some(id) => {
                conn.execute(
                    "UPDATE staff SET deleted_at = NULL, role = 'Developer', password_hash = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
                    params![id, DEVELOPER_SEED_HASH, now],
                )
                .map_err(|e| e.to_string())?;
                action = "restored";
            }
            None => {
                conn.execute(
                    "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, origin_node) \
                     VALUES (?1, 'Benedict Bernard', ?2, 'Developer', ?3, ?4, ?4, ?5)",
                    params![uuid_v7(), DEVELOPER_USERNAME, DEVELOPER_SEED_HASH, now, node],
                )
                .map_err(|e| e.to_string())?;
                action = "seeded";
            }
        }
    }
    conn.execute(
        "DELETE FROM sync_outbox WHERE rowid > ?1",
        params![outbox_before],
    )
    .map_err(|e| e.to_string())?;
    audit(
        conn,
        "system",
        "staff.seed_developer",
        "staff",
        DEVELOPER_USERNAME,
        &format!("the Developer master account was {} on this install", action),
        None,
        Some(&json!({ "role": "Developer", "action": action })),
    )?;
    Ok(())
}

fn meta_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0))
        .ok()
}

fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// The deployment mode of this install: "offline" (the default) or "online".
pub fn deployment_mode(conn: &Connection) -> String {
    meta_get(conn, "deployment_mode").unwrap_or_else(|| "offline".to_string())
}

/// True while an accepted, active license names the module; an empty expiry
/// is perpetual. Superseded (active = 0) rows never count.
pub fn license_covers_module(conn: &Connection, module: &str) -> bool {
    let Ok(mut stmt) = conn.prepare("SELECT modules, expires_at FROM licenses WHERE active = 1") else { return false };
    let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) else { return false };
    let Ok(today) = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d") else { return false };
    for row in rows.flatten() {
        let (modules, expiry) = row;
        if !modules.split(',').any(|m| m.trim() == module) {
            continue;
        }
        if expiry.is_empty() {
            return true;
        }
        if let Ok(e) = chrono::NaiveDate::parse_from_str(&expiry, "%Y-%m-%d") {
            if e >= today {
                return true;
            }
        }
    }
    false
}

/// The gate every online-side action passes (stage 3a): the install must run
/// in the online mode the Developer chose, and the hotel must be subscribed
/// to the online service (an active license naming the online module).
pub fn sync_allowed(conn: &Connection) -> Result<(), String> {
    if deployment_mode(conn) != "online" {
        return Err("This hotel runs 100% offline; online replication is switched off.".into());
    }
    if !license_covers_module(conn, "online") {
        return Err("Online replication starts once the hotel subscribes for the online service.".into());
    }
    Ok(())
}

/// Read the deployment settings. The mode, the hosting preference and
/// whether the online service is subscribed go to any signed-in session,
/// and to the setup wizard (which runs before any session exists); the sync
/// server address and whether its token is set go only to the Developer.
pub fn deployment_get_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    let is_developer = if token.trim().is_empty() {
        false
    } else {
        let username = require_session(conn, &token, &MENU_READ_ROLES)?;
        staff_role(conn, &username).unwrap_or_default() == "Developer"
    };
    let mode = deployment_mode(conn);
    let hosting = meta_get(conn, "sync_hosting").unwrap_or_else(|| "vps".to_string());
    let online_licensed = license_covers_module(conn, "online");
    let (host_url, has_host_token) = if is_developer {
        (
            meta_get(conn, "sync_host_url").unwrap_or_default(),
            !meta_get(conn, "sync_host_token").unwrap_or_default().is_empty(),
        )
    } else {
        (String::new(), false)
    };
    Ok(json!({
        "mode": mode,
        "hosting": hosting,
        "onlineLicensed": online_licensed,
        "hostUrl": host_url,
        "hasHostToken": has_host_token
    }))
}

pub fn developer_password_ok(conn: &Connection, password: &str) -> bool {
    let stored = conn
        .query_row(
            "SELECT password_hash FROM staff WHERE username = ?1 AND deleted_at IS NULL",
            params![DEVELOPER_USERNAME],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .unwrap_or(None);
    match stored {
        Some(hash) => verify_and_upgrade(conn, password, DEVELOPER_USERNAME, &hash),
        None => false,
    }
}

/// The setup wizard's Developer section unlocks with the Developer master
/// password, verified against the account this install carries, so a
/// per-install rotation is honored here too.
pub fn deployment_unlock_impl(conn: &Connection, password: String) -> CmdResult<Value> {
    if developer_password_ok(conn, &password) {
        Ok(json!({ "ok": true }))
    } else {
        Ok(json!({ "ok": false, "error": "That is not the Developer master password." }))
    }
}

/// Write the deployment settings. Two keys open this door: a Developer
/// session (the Administration screen after setup), or the Developer master
/// password (the setup wizard, which runs before any account signs in).
pub fn deployment_set_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = if !token.trim().is_empty() {
        let username = require_session(conn, &token, &MENU_READ_ROLES)?;
        if staff_role(conn, &username).unwrap_or_default() != "Developer" {
            return Err("Only the Developer changes the deployment settings.".into());
        }
        username
    } else {
        let password = payload["masterPassword"].as_str().unwrap_or("");
        if password.is_empty() || !developer_password_ok(conn, password) {
            return Err("Only the Developer changes the deployment settings.".into());
        }
        DEVELOPER_USERNAME.to_string()
    };
    let mode = payload["mode"].as_str().unwrap_or("").trim().to_string();
    if mode != "offline" && mode != "online" {
        return Err("Pick a deployment mode: offline or online.".into());
    }
    let hosting = payload["hosting"].as_str().unwrap_or("vps").trim().to_string();
    if hosting != "vps" && hosting != "shared" {
        return Err("The hosting preference is vps or shared.".into());
    }
    let host_url = payload["hostUrl"].as_str().unwrap_or("").trim().to_string();
    if mode == "online" && host_url.is_empty() && meta_get(conn, "sync_host_url").unwrap_or_default().is_empty() {
        return Err("Online replication needs the sync server address.".into());
    }
    let host_token = payload["hostToken"].as_str().unwrap_or("").trim().to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    meta_set(&tx, "deployment_mode", &mode)?;
    meta_set(&tx, "sync_hosting", &hosting)?;
    if !host_url.is_empty() {
        meta_set(&tx, "sync_host_url", &host_url)?;
    }
    if !host_token.is_empty() {
        meta_set(&tx, "sync_host_token", &host_token)?;
    }
    audit(
        &tx,
        &actor,
        "deployment.set",
        "meta",
        "deployment",
        &format!("deployment mode set to {mode}, hosting preference {hosting}"),
        None,
        Some(&json!({ "mode": mode, "hosting": hosting })),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// The online side's own status: what the Administration card and any sync
/// surface read before they show themselves.
pub fn sync_status_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &MENU_READ_ROLES)?;
    let mode = deployment_mode(conn);
    let online_licensed = license_covers_module(conn, "online");
    let pending: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
        .unwrap_or(0);
    Ok(json!({
        "mode": mode,
        "onlineLicensed": online_licensed,
        "allowed": mode == "online" && online_licensed,
        "pending": pending
    }))
}

pub fn licenses_list_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &MENU_SERVICE_ROLES)?;
    let mut stmt = conn
        .prepare("SELECT id, code, modules, expires_at, accepted_by, accepted_at, active FROM licenses ORDER BY accepted_at DESC, id DESC")
        .map_err(|e| e.to_string())?;
    let rows: Vec<Value> = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "code": r.get::<_, String>(1)?,
                "modules": r.get::<_, String>(2)?,
                "expiresAt": r.get::<_, String>(3)?,
                "acceptedBy": r.get::<_, String>(4)?,
                "acceptedAt": r.get::<_, String>(5)?,
                "active": r.get::<_, i64>(6)? != 0,
            }))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(rows))
}


/// Benedict, Dec 19 2026 (review item 3): the expiry reminder. The earliest
/// dated expiry on an active license, in days from today (Lagos), with its
/// modules; an install running on perpetual licenses alone answers
/// daysLeft: null, nothing to remind about. Any signed-in role may read it,
/// so every seat sees the banner, and the expiry day itself still counts as
/// licensed, matching license_covers_module (expires >= today).
pub fn license_expiry_check_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    // Not require_session with an empty list: that would hand the read only
    // to the Developer and the Administrator. Every signed-in role may know
    // when the license runs out, so this resolves the session and passes
    // whatever role holds it.
    session_viewer_role(conn, &token)?;
    let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d")
        .map_err(|_| "The calendar could not be read.".to_string())?;
    let mut stmt = conn
        .prepare("SELECT modules, expires_at FROM licenses WHERE active = 1 AND expires_at != ''")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut best: Option<(i64, String, String)> = None;
    for (modules, expiry) in rows.flatten() {
        let Ok(e) = chrono::NaiveDate::parse_from_str(&expiry, "%Y-%m-%d") else { continue };
        let days = (e - today).num_days();
        let take = best.as_ref().map_or(true, |(d, _, _)| days < *d);
        if take {
            best = Some((days, expiry, modules));
        }
    }
    Ok(match best {
        None => json!({ "daysLeft": Value::Null, "expiresAt": "", "modules": "" }),
        Some((days, expires_at, modules)) => {
            json!({ "daysLeft": days, "expiresAt": expires_at, "modules": modules })
        }
    })
}


pub fn laundry_service_delete_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let n = tx.execute("DELETE FROM laundry_items WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("Laundry service not found".into());
    }
    audit(&tx, &actor, "laundry_item.delete", "laundry_item", &id, "", None, None)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


pub fn menu_item_delete_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &MENU_SERVICE_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // An item with stock history stays: the ledger must not lose the
    // movements that already name it (item 11).
    let moved: i64 = tx
        .query_row("SELECT COUNT(*) FROM stock_movements WHERE menu_item_id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if moved > 0 {
        return Err("This item already carries stock movements; it cannot be deleted.".into());
    }
    let n = tx.execute("DELETE FROM menu_items WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("Menu item not found".into());
    }
    tx.execute("DELETE FROM menu_item_prices WHERE menu_item_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "menu_item.delete", "menu_item", &id, "", None, None)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


pub fn room_add_impl(conn: &mut Connection, number: String, type_name: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &ADMIN_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let tid: String = tx
        .query_row("SELECT id FROM room_types WHERE name = ?1", params![type_name], |r| r.get(0))
        .map_err(|_| "Room type not found".to_string())?;
    tx.execute(
        "INSERT OR IGNORE INTO rooms (id, number, type_id, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![uuid_v7(), number, tid, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "room.add", "room", &number, "", None, Some(&json!({ "number": number, "typeName": type_name })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// Edit one room by id: renumber it or move it to another type (correction
/// list #6 item 6). The room's id is stable, so bookings, charges and
/// housekeeping history keep pointing at the same room.
pub fn room_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &ADMIN_ROLES)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let number = payload["number"].as_str().unwrap_or("").trim().to_string();
    let type_name = payload["typeName"].as_str().unwrap_or("").trim().to_string();
    if id.is_empty() { return Err("Room not found".into()); }
    if number.is_empty() { return Err("Give the room a number".into()); }
    if type_name.is_empty() { return Err("Pick the room's type".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: i64 = tx
        .query_row("SELECT COUNT(*) FROM rooms WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists == 0 { return Err("Room not found".into()); }
    let tid: String = tx
        .query_row("SELECT id FROM room_types WHERE name = ?1 AND deleted_at IS NULL", params![type_name], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Room type not found".to_string())?;
    let dup: i64 = tx
        .query_row("SELECT COUNT(*) FROM rooms WHERE number = ?1 AND id != ?2 AND deleted_at IS NULL", params![number, id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if dup > 0 { return Err("Another room already carries this number.".into()); }
    tx.execute(
        "UPDATE rooms SET number = ?2, type_id = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
        params![id, number, tid, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "room.update", "room", &id, "", None, Some(&json!({ "number": number, "typeName": type_name })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


pub fn staff_list_impl(conn: &Connection, viewer_role: &str) -> CmdResult<Value> {
    // Correction list #7 item 1 (Benedict, Dec 18 2026): the Developer's
    // master account is invisible to every other role. It still signs in and
    // passes every gate; it just never appears on a staff list, and the
    // privilege order already stops anyone below the Developer managing it.
    let mut stmt = conn
        .prepare(
            "SELECT id, full_name, username, role FROM staff \
             WHERE deleted_at IS NULL AND (?1 = 'Developer' OR role != 'Developer') ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![viewer_role], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "fullName": r.get::<_, String>(1)?,
                "username": r.get::<_, String>(2)?,
                "role": r.get::<_, String>(3)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}


/// The staff accounts the app recognises. v1 carried a longer list
/// (Administrator, Accountant, Cashier, Store Keeper); expanding it needs the
/// role-permission map decided first. The Housekeeping role (Benedict, Dec 16
/// 2026, correction list #4 item 1) sits below Reception: interactive rights
/// only on the housekeeping tab and the room status marks, view-only
/// everywhere else.
pub const STAFF_ROLES: [&str; 11] = ["Administrator", "Manager", "Accountant", "Reception", "Developer", "Housekeeping", "Stock keeper", "Waiter", "Cashier", "Bartender", "Laundry attendant"];

/// The strict privilege order (Benedict, Dec 16 2026): nobody assigns a
/// privilege higher than their own, and nobody edits an account at or above
/// their own rank. A manager can never make themselves (or anyone) an
/// Administrator; an Administrator can never mint or manage a Developer.
fn role_rank(role: &str) -> u8 {
    match role {
        // Housekeeping and the four service roles (correction list #4 items
        // 1 and 2) are the least-privileged accounts: they sit below
        // Reception, so any desk role can mint them, and they can never
        // mint anything themselves.
        "Housekeeping" | "Stock keeper" | "Waiter" | "Cashier" | "Bartender" | "Laundry attendant" => 0,
        "Reception" => 1,
        "Accountant" => 2,
        "Manager" => 3,
        "Administrator" => 4,
        "Developer" => 5,
        _ => 0,
    }
}

/// Create a staff account. The Administrator and the Manager both add staff,
/// but the privilege order is strict: nobody assigns a role higher than
/// their own, so a manager can never mint an Administrator and an
/// Administrator can never mint a Developer (Benedict, Dec 16 2026). The
/// password is hashed with the same Argon2id scheme login verifies, never
/// stored in the clear.
pub fn staff_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &["Administrator", "Manager"])?;
    let full_name = payload["fullName"].as_str().unwrap_or("").trim().to_string();
    if full_name.is_empty() {
        return Err("The staff member's full name is required".into());
    }
    let username = payload["username"].as_str().unwrap_or("").trim().to_lowercase();
    if username.is_empty() || username.contains(char::is_whitespace) {
        return Err("The username must be one word with no spaces".into());
    }
    let role = payload["role"].as_str().unwrap_or("").trim().to_string();
    if !STAFF_ROLES.contains(&role.as_str()) {
        return Err(format!("Role must be one of: {}", STAFF_ROLES.join(", ")));
    }
    let actor_role = staff_role(conn, &actor).unwrap_or_default();
    if role_rank(&role) > role_rank(&actor_role) {
        return Err(format!(
            "You cannot create a {} account from a {} sign-in: nobody assigns a privilege higher than their own",
            role, actor_role
        ));
    }
    let password = payload["password"].as_str().unwrap_or("");
    if password.chars().count() < 6 {
        return Err("The password must be at least 6 characters".into());
    }
    let exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM staff WHERE username = ?1", params![username], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists > 0 {
        return Err("That username is already taken".into());
    }
    let id = uuid_v7();
    let now = now_utc();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?6,?7)",
        params![id, full_name, username, role, hash_password(password), now, node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "staff.add", "staff", &id, payload["reason"].as_str().unwrap_or(""), None, Some(&payload))
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "username": username, "role": role }))
}

/// Change a staff account: name, role, a password reset, or deactivation.
/// The hotel always keeps at least one active manager, and nobody changes
/// their own role, so the keys to the building can never be lost.
pub fn staff_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &["Administrator", "Manager"])?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let (username, current_role, full_name): (String, String, String) = conn
        .query_row(
            "SELECT username, role, full_name FROM staff WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "That staff account does not exist".to_string())?;

    let new_full_name = payload["fullName"].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or(full_name);
    let new_role = payload["role"].as_str().map(|s| s.trim().to_string()).unwrap_or(current_role.clone());
    if !STAFF_ROLES.contains(&new_role.as_str()) {
        return Err(format!("Role must be one of: {}", STAFF_ROLES.join(", ")));
    }
    let actor_role = staff_role(conn, &actor).unwrap_or_default();
    if role_rank(&new_role) > role_rank(&actor_role) {
        return Err(format!(
            "You cannot grant a {} role from a {} sign-in: nobody assigns a privilege higher than their own",
            new_role, actor_role
        ));
    }
    if role_rank(&current_role) > role_rank(&actor_role) {
        return Err(format!(
            "You cannot manage a {} account from a {} sign-in: the privilege order is strict",
            current_role, actor_role
        ));
    }
    let deactivate = payload["deactivate"].as_bool().unwrap_or(false);
    let password = payload["password"].as_str().unwrap_or("");
    if !password.is_empty() && password.chars().count() < 6 {
        return Err("The password must be at least 6 characters".into());
    }
    if username == actor && new_role != current_role {
        return Err("You cannot change your own role".into());
    }
    if current_role == "Manager" && (new_role != "Manager" || deactivate) {
        let others: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff WHERE role = 'Manager' AND deleted_at IS NULL AND id != ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if others == 0 {
            return Err("The hotel needs at least one active manager; add another manager first".into());
        }
    }
    if current_role == "Administrator" && (new_role != "Administrator" || deactivate) {
        let other_admins: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff WHERE role = 'Administrator' AND deleted_at IS NULL AND id != ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if other_admins == 0 {
            return Err("The hotel needs at least one active Administrator; add another first".into());
        }
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if deactivate {
        tx.execute(
            "UPDATE staff SET full_name = ?2, role = ?3, password_hash = CASE WHEN ?4 = '' THEN password_hash ELSE ?5 END, deleted_at = ?6, updated_at = ?6, rev = rev + 1 WHERE id = ?1",
            params![id, new_full_name, new_role, password, if password.is_empty() { String::new() } else { hash_password(password) }, now_utc()],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "UPDATE staff SET full_name = ?2, role = ?3, password_hash = CASE WHEN ?4 = '' THEN password_hash ELSE ?5 END, updated_at = ?6, rev = rev + 1 WHERE id = ?1",
            params![id, new_full_name, new_role, password, if password.is_empty() { String::new() } else { hash_password(password) }, now_utc()],
        )
        .map_err(|e| e.to_string())?;
    }
    audit(&tx, &actor, "staff.update", "staff", &id, payload["reason"].as_str().unwrap_or(""), None, Some(&payload))
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "role": new_role, "deactivated": deactivate }))
}

/// Corporate accounts (v1's Organisation screen). The list is open to the
/// desk so a booking can carry one; creating or editing is manager-only.
/// The discount travels as basis points (1000 = 10%), an exact integer, and
/// the backend turns a percent into bps with rounding, never float money.
pub fn org_list_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, phone, email, office_address, state, country, discount_bps
             FROM orgs WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            let bps: i64 = r.get(7)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "phone": r.get::<_, String>(2)?,
                "email": r.get::<_, String>(3)?,
                "officeAddress": r.get::<_, String>(4)?,
                "state": r.get::<_, String>(5)?,
                "country": r.get::<_, String>(6)?,
                "discountBps": bps,
                "discountRatePct": bps as f64 / 100.0
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

fn org_fields_from(payload: &Value) -> Result<(String, String, String, String, String, String, i64), String> {
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err("The organisation's name is required".into());
    }
    let pct = payload["discountRate"].as_f64().unwrap_or(0.0);
    if !(0.0..=99.0).contains(&pct) {
        return Err("The discount rate must be between 0 and 99 percent".into());
    }
    let bps = (pct * 100.0).round() as i64;
    let clean = |k: &str| payload[k].as_str().unwrap_or("").trim().to_string();
    Ok((name, clean("phone"), clean("email"), clean("officeAddress"), clean("state"), clean("country"), bps))
}

pub fn org_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &["Manager", "Accountant"])?;
    let (name, phone, email, address, state, country, bps) = org_fields_from(&payload)?;
    let id = uuid_v7();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO orgs (id, name, phone, email, office_address, state, country, discount_bps, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![id, name, phone, email, address, state, country, bps, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "org.add", "org", &id, payload["reason"].as_str().unwrap_or(""), None, Some(&payload))
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "name": name, "discountBps": bps }))
}

pub fn org_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &["Manager", "Accountant"])?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let existing: Option<String> = conn
        .query_row("SELECT name FROM orgs WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if existing.is_none() {
        return Err("That organisation does not exist".into());
    }
    let (name, phone, email, address, state, country, bps) = org_fields_from(&payload)?;
    let deactivate = payload["deactivate"].as_bool().unwrap_or(false);
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE orgs SET name = ?2, phone = ?3, email = ?4, office_address = ?5, state = ?6, country = ?7, discount_bps = ?8,
           deleted_at = CASE WHEN ?9 THEN ?10 ELSE deleted_at END, updated_at = ?10, rev = rev + 1 WHERE id = ?1",
        params![id, name, phone, email, address, state, country, bps, deactivate, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "org.update", "org", &id, payload["reason"].as_str().unwrap_or(""), None, Some(&payload))
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "name": name, "discountBps": bps, "deactivated": deactivate }))
}
pub fn memo_add_impl(conn: &Connection, body: String, author: String) -> CmdResult<Value> {
    conn.execute(
        "INSERT INTO memos (id, body, author, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![uuid_v7(), body, author, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// Correction list #5 item 2 (Benedict, Dec 17 2026): the desk memo is a
/// list of published memos. Every save appends a NEW entry; the panel reads
/// them newest first, so a memo is a record, never a notepad the next
/// writer overwrites. The author resolves from the signed-in session, never
/// claimed by the client.
pub fn memo_save_impl(conn: &Connection, token: String, body: String) -> CmdResult<Value> {
    let username = require_session(conn, &token, &DESK_MEMO_ROLES)?;
    let author: String = conn
        .query_row(
            "SELECT full_name FROM staff WHERE username = ?1",
            params![username],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| username.clone());
    let now = now_utc();
    let id = uuid_v7();
    conn.execute(
        "INSERT INTO memos (id, body, author, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, body, author, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "memo": { "id": id, "body": body, "author": author, "createdAt": now } }))
}

pub fn memo_list_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare("SELECT id, body, author, created_at FROM memos ORDER BY created_at DESC, id DESC LIMIT 50")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "body": r.get::<_, String>(1)?,
                "author": r.get::<_, String>(2)?,
                "createdAt": r.get::<_, String>(3)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}
/// Robust feature-flag read: parse the profile JSON rather than string matching.
pub fn profile_smart_cards(conn: &Connection) -> bool {
    let raw: String = match conn.query_row(
        "SELECT features FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
        [], |r| r.get(0)) {
        Ok(v) => v,
        Err(_) => return false,
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|f| f["smartDoors"].as_bool())
        .unwrap_or(false)
}

/// Write one audit entry (addendum SEC-2). Best-effort on the write path:
/// callers decide whether failure is fatal.
/// The hotel always keeps at least one active manager. Older v2 builds
/// seeded the wizard's first account with the internal Developer role, which
/// passes every backend check but hides the Administrator tab, and a
/// Reception-only database has no way back in: the screen that changes roles
/// is exactly the one it hides. Every open therefore promotes the oldest
/// active account when no active manager exists, so the keys to the building
/// can never be lost behind a hidden tab.
pub fn ensure_a_manager(conn: &Connection) -> Result<(), String> {
    let managers: i64 = conn
        .query_row("SELECT COUNT(*) FROM staff WHERE role = 'Manager' AND deleted_at IS NULL", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if managers > 0 {
        return Ok(());
    }
    let oldest: Option<(String, String, String)> = conn
        .query_row(
            // The Developer master account (stage 3a) is never the
            // fallback Manager: it stays exactly what it is.
            "SELECT id, full_name, username FROM staff WHERE deleted_at IS NULL AND role != 'Developer' ORDER BY created_at ASC, id ASC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let (id, full_name, username) = match oldest {
        Some(row) => row,
        // A fresh database has no staff yet; the wizard creates the first account.
        None => return Ok(()),
    };
    conn.execute(
        "UPDATE staff SET role = 'Manager', updated_at = ?2 WHERE id = ?1",
        params![id, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(
        conn,
        "system",
        "staff.promote_manager",
        "staff",
        &id,
        &format!("no active manager existed on this database, so the oldest account ({username} - {full_name}) was promoted"),
        None,
        Some(&json!({ "role": "Manager" })),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn audit(
    conn: &Connection,
    actor: &str,
    action: &str,
    entity: &str,
    entity_id: &str,
    reason: &str,
    before: Option<&serde_json::Value>,
    after: Option<&serde_json::Value>,
) -> Result<(), String> {
    let before_json = before.map(|v| v.to_string()).unwrap_or_default();
    let after_json = after.map(|v| v.to_string()).unwrap_or_default();
    conn.execute(
        "INSERT INTO audit_log (id, actor, action, entity, entity_id, reason, before_json, after_json, at)\n         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![uuid_v7(), actor, action, entity, entity_id, reason, before_json, after_json, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// License signing tests (stage A): the verifier's own logic, since the
// real public key arrives only at the key ceremony and the shipped
// constant must stay empty until then.
#[cfg(test)]
mod license_signing_tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const PAYLOAD: &str = "MS2:accommodation:2027-06-30";

    #[test]
    fn an_ed25519_signature_verifies_against_its_own_public_key() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let keys = vec![sk.verifying_key()];
        let hex_sig = hex::encode(sk.sign(PAYLOAD.as_bytes()).to_bytes());
        assert!(license_verify_with(PAYLOAD, &hex_sig, &keys));
    }

    #[test]
    fn a_signature_over_a_different_payload_is_refused() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let keys = vec![sk.verifying_key()];
        let sig = hex::encode(sk.sign(b"MS2:bar:2027-06-30").to_bytes());
        assert!(!license_verify_with(PAYLOAD, &sig, &keys));
    }

    #[test]
    fn a_garbled_ed25519_signature_is_refused() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let keys = vec![sk.verifying_key()];
        let mut hex_sig = hex::encode(sk.sign(PAYLOAD.as_bytes()).to_bytes());
        hex_sig.replace_range(..4, "zzzz");
        assert!(!license_verify_with(PAYLOAD, &hex_sig, &keys));
    }

    #[test]
    fn a_signature_from_a_key_outside_the_list_is_refused() {
        // The configured key is [7u8;32]; a signature from [9u8;32] must be
        // refused, and an HMAC signature never satisfies an Ed25519-only
        // configuration.
        let signer = SigningKey::from_bytes(&[9u8; 32]);
        let keys = vec![SigningKey::from_bytes(&[7u8; 32]).verifying_key()];
        assert!(!license_verify_with(PAYLOAD, &hex::encode(signer.sign(PAYLOAD.as_bytes()).to_bytes()), &keys));
        assert!(!license_verify_with(PAYLOAD, &license_signature(PAYLOAD), &keys));
    }

    #[test]
    fn the_hmac_fallback_still_verifies_through_the_public_path() {
        assert!(license_verify(PAYLOAD, &license_signature(PAYLOAD)));
    }
}
