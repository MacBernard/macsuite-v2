//! Stage 3a verification: two simulated nodes diverge offline and converge
//! after exchanging batches. Everything runs on fresh in-memory databases,
//! the same schema an install creates, through the public API only.

use macsuite_core::sync::{apply_batch, apply_batch_relay, export_batch, pull_since, deferred_count, SYNC_TABLES};
use macsuite_core::{node_id, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

fn rows(conn: &Connection, sql: &str) -> Vec<(String, String)> {
    let mut stmt = conn.prepare(sql).unwrap();
    let out: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    out
}

fn one(conn: &Connection, sql: &str) -> String {
    conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap()
}

// ---- 1. Two nodes write offline, then converge both ways ----

#[test]
fn offline_writes_converge() {
    let a = open_in_memory().unwrap();
    let b = open_in_memory().unwrap();
    assert_ne!(node_id(&a), node_id(&b), "fresh nodes must differ");

    let na = node_id(&a);
    let nb = node_id(&b);
    a.execute(
        "INSERT INTO guests (id, full_name, phone, created_at, updated_at, origin_node) \
         VALUES ('g1', 'Ada Bala', '08030000001', '2026-12-16T10:00:00Z', '2026-12-16T10:00:00Z', ?1)",
        params![na],
    )
    .unwrap();
    a.execute(
        "INSERT INTO menu_items (id, name, category, price_kobo, updated_at, origin_node) \
         VALUES ('m1', 'Jollof Rice', 'restaurant', 2500, '2026-12-16T10:01:00Z', ?1)",
        params![na],
    )
    .unwrap();
    b.execute(
        "INSERT INTO guests (id, full_name, phone, created_at, updated_at, origin_node) \
         VALUES ('g2', 'Bola Kolo', '08030000002', '2026-12-16T10:02:00Z', '2026-12-16T10:02:00Z', ?1)",
        params![nb],
    )
    .unwrap();

    // A pushes to B, then B pushes back to A.
    let ea = export_batch(&a, 0, 100).unwrap();
    assert_eq!(ea["entries"].as_array().unwrap().len(), 2, "A's outbox carries both local writes");
    let r = apply_batch(&b, &ea).unwrap();
    assert_eq!(r["applied"].as_i64().unwrap(), 2);
    // pull cursor recorded for A
    assert_eq!(pull_since(&b, &node_id(&a)).unwrap(), ea["maxRowid"].as_i64().unwrap());

    let eb = export_batch(&b, 0, 100).unwrap();
    let r2 = apply_batch(&a, &eb).unwrap();
    // B's batch carries its own g2 plus the relayed copies of g1 and m1
    assert_eq!(r2["applied"].as_i64().unwrap(), 1, "relayed copies must not rewrite A");

    for (c, want) in [(&a, 2), (&b, 2)] {
        let n: i64 = c.query_row("SELECT COUNT(*) FROM guests", [], |r| r.get(0)).unwrap();
        assert_eq!(n, want);
    }
    // money untouched: integer kobo survives the round trip
    let price: i64 = b.query_row("SELECT price_kobo FROM menu_items WHERE id = 'm1'", [], |r| r.get(0)).unwrap();
    assert_eq!(price, 2500);

    // Ack A's push only after B confirmed, as the wire layer will.
    let acked = macsuite_core::sync::ack_pushed(&a, ea["maxRowid"].as_i64().unwrap()).unwrap();
    assert_eq!(acked, 2);
    let left = export_batch(&a, 0, 100).unwrap();
    assert_eq!(left["entries"].as_array().unwrap().len(), 0, "acked entries must not ship twice");
}

// ---- 2. Last writer wins; a losing change is logged, never dropped ----

#[test]
fn last_writer_wins_and_logs_the_loser() {
    let a = open_in_memory().unwrap();
    let b = open_in_memory().unwrap();
    for (c, price, ts) in [(&a, 2500i64, "2026-12-16T10:00:00Z"), (&b, 3000i64, "2026-12-16T11:00:00Z")] {
        c.execute(
            "INSERT INTO menu_items (id, name, category, price_kobo, updated_at, origin_node) \
             VALUES ('m1', 'Jollof Rice', 'restaurant', ?1, ?2, 'x')",
            params![price, ts],
        )
        .unwrap();
    }
    // A's older change loses on B and is recorded there.
    let ea = export_batch(&a, 0, 100).unwrap();
    let r = apply_batch(&b, &ea).unwrap();
    let price: i64 = b.query_row("SELECT price_kobo FROM menu_items WHERE id = 'm1'", [], |r| r.get(0)).unwrap();
    assert_eq!(price, 3000, "B's newer write must stand");
    let conflicts: i64 = b.query_row("SELECT COUNT(*) FROM sync_conflicts", [], |r| r.get(0)).unwrap();
    assert_eq!(conflicts, 1, "the losing change is preserved for review");

    // B's newer change reaches A and wins there too.
    let eb = export_batch(&b, 0, 100).unwrap();
    apply_batch(&a, &eb).unwrap();
    let price: i64 = a.query_row("SELECT price_kobo FROM menu_items WHERE id = 'm1'", [], |r| r.get(0)).unwrap();
    assert_eq!(price, 3000);
    // Both sides now agree, so re-applying is a no-op.
    let eb2 = export_batch(&b, 0, 100).unwrap();
    let r2 = apply_batch(&a, &eb2).unwrap();
    assert_eq!(r2["applied"].as_i64().unwrap(), 0, "converged rows must not rewrite each other");
}

// ---- 3. Applying the same batch twice changes nothing ----

#[test]
fn apply_is_idempotent() {
    let a = open_in_memory().unwrap();
    let b = open_in_memory().unwrap();
    a.execute(
        "INSERT INTO guests (id, full_name, phone, created_at, updated_at, origin_node) \
         VALUES ('g1', 'Ada Bala', '0803', '2026-12-16T10:00:00Z', '2026-12-16T10:00:00Z', 'x')",
        [],
    )
    .unwrap();
    let ea = export_batch(&a, 0, 100).unwrap();
    apply_batch(&b, &ea).unwrap();
    let first = apply_batch(&b, &ea).unwrap();
    assert_eq!(first["applied"].as_i64().unwrap(), 0, "a second pass must be all skips");
    let n: i64 = b.query_row("SELECT COUNT(*) FROM guests", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

// ---- 4. A hard delete becomes a tombstone on the peer ----

#[test]
fn delete_propagates_as_a_tombstone() {
    let a = open_in_memory().unwrap();
    let b = open_in_memory().unwrap();
    a.execute(
        "INSERT INTO menu_items (id, name, category, price_kobo, updated_at, origin_node) \
         VALUES ('m2', 'Suya', 'restaurant', 1200, '2026-12-16T10:00:00Z', 'x')",
        [],
    )
    .unwrap();
    apply_batch(&b, &export_batch(&a, 0, 100).unwrap()).unwrap();
    a.execute("DELETE FROM menu_items WHERE id = 'm2'", []).unwrap();
    let ea = export_batch(&a, 0, 100).unwrap();
    let dels: Vec<&Value> = ea["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == "delete")
        .collect();
    assert_eq!(dels.len(), 1, "the hard delete must leave the outbox as a delete entry");
    apply_batch(&b, &ea).unwrap();
    let deleted: Option<String> = b
        .query_row("SELECT deleted_at FROM menu_items WHERE id = 'm2'", [], |r| r.get(0))
        .unwrap();
    assert!(deleted.is_some(), "the peer soft-deletes the row");
}

// ---- 5. Every real write path lands in the outbox, with full rows ----

#[test]
fn real_write_paths_fill_the_outbox() {
    let mut a = open_in_memory().unwrap();
    // The triggers sit at the database level, so every write path the app
    // takes, session-gated helpers included, lands here the same way.
    a.execute(
        "INSERT INTO menu_items (id, name, category, price_kobo, updated_at, origin_node) \
         VALUES ('m5', 'Egusi Soup', 'restaurant', 3500, '2026-12-16T11:00:00Z', 'x')",
        [],
    )
    .unwrap();
    let ea = export_batch(&a, 0, 100).unwrap();
    let entries = ea["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    let payload = &entries[0]["payload"];
    assert_eq!(payload["name"], "Egusi Soup");
    assert_eq!(payload["price_kobo"], 3500);
    assert_eq!(payload["__v"], 1, "trigger payloads carry the version mark");

    // And an update propagates as a fresh full-row entry.
    a.execute(
        "UPDATE menu_items SET price_kobo = 4000, updated_at = '2026-12-16T12:00:00Z', rev = rev + 1 WHERE name = 'Egusi Soup'",
        [],
    )
    .unwrap();
    let eb = export_batch(&a, ea["maxRowid"].as_i64().unwrap(), 100).unwrap();
    assert_eq!(eb["entries"].as_array().unwrap().len(), 1, "the cursor must return only new entries");
    assert_eq!(eb["entries"][0]["payload"]["price_kobo"], 4000);
}

// ---- 6. A child parked behind its parent arrives on the next pass ----

#[test]
fn orphan_rows_park_until_their_parent_arrives() {
    let a = open_in_memory().unwrap();
    let b = open_in_memory().unwrap();
    a.execute(
        "INSERT INTO guests (id, full_name, phone, created_at, updated_at, origin_node) \
         VALUES ('g1', 'Ada Bala', '0803', '2026-12-16T10:00:00Z', '2026-12-16T10:00:00Z', 'x')",
        [],
    )
    .unwrap();
    a.execute(
        "INSERT INTO bookings (id, code, guest_id, source, status, check_in, check_out, nights, created_at, updated_at, origin_node) \
         VALUES ('b1', 'MS-T-10001', 'g1', 'walk_in', 'reserved', '2026-12-20', '2026-12-22', 2, '2026-12-16T10:01:00Z', '2026-12-16T10:01:00Z', 'x')",
        [],
    )
    .unwrap();
    // Hand B only the booking, without its guest: the FK must park it, not lose it.
    let ea = export_batch(&a, 0, 100).unwrap();
    let only_booking: Vec<Value> = ea["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["entity"] == "bookings")
        .cloned()
        .collect();
    let partial = json!({ "nodeId": ea["nodeId"], "maxRowid": ea["maxRowid"], "entries": only_booking });
    let r = apply_batch(&b, &partial).unwrap();
    assert!(r["deferred"].as_i64().unwrap() >= 1, "the orphan booking parks");
    assert_eq!(deferred_count(&b).unwrap(), 1);
    // Now the guest arrives and the next apply settles the parked row.
    let guests_only: Vec<Value> = ea["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["entity"] == "guests")
        .cloned()
        .collect();
    let guest_batch = json!({ "nodeId": ea["nodeId"], "maxRowid": ea["maxRowid"], "entries": guests_only });
    apply_batch(&b, &guest_batch).unwrap();
    let after = apply_batch(&b, &json!({ "nodeId": ea["nodeId"], "maxRowid": ea["maxRowid"], "entries": [] })).unwrap();
    assert_eq!(after["applied"].as_i64().unwrap(), 1, "the parked booking lands once its guest exists");
    assert_eq!(deferred_count(&b).unwrap(), 0);
}

// ---- 7. The registry order keeps children behind their parents ----

#[test]
fn registry_orders_parents_first() {
    let pos = |t: &str| SYNC_TABLES.iter().position(|x| *x == t).unwrap();
    assert!(pos("hotel_profile") < pos("rooms"));
    assert!(pos("guests") < pos("bookings"));
    assert!(pos("bookings") < pos("booking_rooms"));
    assert!(pos("bookings") < pos("payments"));
    assert!(pos("pos_dockets") < pos("pos_docket_items"));
    assert!(pos("credit_sales") < pos("credit_collections"));
}

// ---- 8. The hub relays what it receives to its other peers ----

#[test]
fn hub_relays_spoke_changes() {
    let a = open_in_memory().unwrap();
    let b = open_in_memory().unwrap();
    let hub = open_in_memory().unwrap();
    let na = node_id(&a);
    a.execute(
        "INSERT INTO guests (id, full_name, phone, created_at, updated_at, origin_node) \
         VALUES ('g1', 'Ada Bala', '0803', '2026-12-16T10:00:00Z', '2026-12-16T10:00:00Z', ?1)",
        params![na],
    )
    .unwrap();

    // A pushes to the hub; the hub relays, so its own outbox carries the row.
    let ea = export_batch(&a, 0, 100).unwrap();
    apply_batch_relay(&hub, &ea).unwrap();
    let relayed = export_batch(&hub, 0, 100).unwrap();
    assert_eq!(relayed["entries"].as_array().unwrap().len(), 1, "the hub re-outboxes what it received");

    // B pulls the hub's feed and converges with A.
    apply_batch(&b, &relayed).unwrap();
    let name: String = b
        .query_row("SELECT full_name FROM guests WHERE id = 'g1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Ada Bala");
    // And the hub's outbox can carry a local hub change onward too.
    hub.execute(
        "INSERT INTO menu_items (id, name, category, price_kobo, updated_at, origin_node) \
         VALUES ('m1', 'Suya', 'restaurant', 900, '2026-12-16T11:00:00Z', ?1)",
        params![node_id(&hub)],
    )
    .unwrap();
    let feed = export_batch(&hub, relayed["maxRowid"].as_i64().unwrap(), 100).unwrap();
    assert_eq!(feed["entries"].as_array().unwrap().len(), 1, "the cursor returns only new entries");
}
