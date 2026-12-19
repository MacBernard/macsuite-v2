//! Occupancy truth (Benedict's Dec 18 2026 video, stage 1): one checked-in
//! stay that moved around the house must light exactly its live room. Every
//! rack move soft-deletes the assignment it leaves behind and writes a new
//! one, so a stay accumulates stale booking-room rows; the dashboard's
//! occupied tile and the 30-day trends previously counted every room the
//! stay ever touched, so one guest lit rooms 101-105 as 5 occupied while
//! the rack showed 1. The bookings screen also lists strictly current-date
//! activity only: in-house stays, arrivals today and departures today;
//! history lives in the guest chart.

use macsuite_core::accounting::accounting_kpis_occupancy_days_impl;
use macsuite_core::db::{dashboard_stats_impl, lagos_today};
use macsuite_core::desk::{
    booking_check_in_impl, booking_check_out_impl, booking_create_impl,
    booking_move_impl, bookings_list_impl, rooms_board_impl,
};
use macsuite_core::statistics::statistics_overview_impl;
use macsuite_core::{issue_session, open_in_memory};
use serde_json::{json, Value};

fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap()
        + chrono::Duration::days(offset))
        .to_string()
}

fn db() -> rusqlite::Connection {
    let c = open_in_memory().expect("test database opens");
    c.execute(
        "INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('rt1','Standard',20000,'2026-12-18T00:00:00Z','n1')",
        [],
    )
    .unwrap();
    for (id, number) in [
        ("r101", "101"),
        ("r102", "102"),
        ("r103", "103"),
        ("r104", "104"),
        ("r105", "105"),
    ] {
        c.execute(
            "INSERT INTO rooms (id, number, type_id, updated_at, origin_node) VALUES (?1, ?2, 'rt1', '2026-12-18T00:00:00Z', 'n1')",
            rusqlite::params![id, number],
        )
        .unwrap();
    }
    // The booking gate (correction item 2) refuses bookings without an
    // active license; the test hotel carries one so the desk paths run.
    c.execute(
        "INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'admin', '2000-01-01T00:00:00Z', 1)",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','n1')",
        [],
    )
    .unwrap();
    c
}

fn book(conn: &mut rusqlite::Connection, token: &str, check_in: &str, check_out: &str, room: &str) -> (String, String) {
    // Date discipline (Benedict, Dec 19 2026): the command refuses a
    // reservation dated today or earlier, so the seed books strictly ahead
    // and repairs the record to the window the test asked for, the way
    // real front-desk data looks.
    let ci = chrono::NaiveDate::parse_from_str(check_in, "%Y-%m-%d").unwrap();
    let co = chrono::NaiveDate::parse_from_str(check_out, "%Y-%m-%d").unwrap();
    let nights = (co - ci).num_days().max(1);
    let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
    let mut safe_ci = ci.succ_opt().unwrap();
    if safe_ci <= today {
        safe_ci = today.succ_opt().unwrap();
    }
    let b = booking_create_impl(
        conn,
        json!({
            "checkIn": safe_ci.to_string(), "checkOut": safe_ci.succ_opt().unwrap().to_string(), "source": "walk_in",
            "rooms": [{"roomId": room}],
            "guest": {"fullName": "Occupancy Guest", "phone": "08000000001"},
            "checkInNow": false
        }),
        token.to_string(),
    )
    .expect("booking books");
    let id = b["id"].as_str().unwrap().to_string();
    conn.execute("DELETE FROM booking_nights WHERE booking_id = ?1", rusqlite::params![id]).unwrap();
    conn.execute(
        "UPDATE bookings SET check_in = ?2, check_out = ?3, nights = ?4 WHERE id = ?1",
        rusqlite::params![id, check_in, check_out, nights],
    )
    .unwrap();
    for i in 0..nights {
        conn.execute(
            "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, '2026-12-19T00:00:00Z', 'n1')",
            rusqlite::params![format!("{}-seed{}", id, i), id, room, (ci + chrono::Duration::days(i)).to_string()],
        )
        .unwrap();
    }
    (
        id,
        b["code"].as_str().unwrap().to_string(),
    )
}


#[test]
fn a_checked_in_stay_that_changed_rooms_lights_exactly_one_room() {
    let mut conn = db();
    let token = issue_session(&conn, "admin", 1).expect("session issues");

    let (id, _code) = book(&mut conn, &token, &day(-1), &day(2), "r101");

    // The desk drags the reservation around the rack the way the video
    // showed: every move soft-deletes the assignment it leaves behind and
    // writes a new one, so the stay accumulates stale rows across the
    // house before it checks in (his real stay held 26 rows on 5 rooms).
    for (new_in, room) in [
        (day(0), "r102"),
        (day(1), "r103"),
        (day(2), "r104"),
        (day(0), "r105"),
    ] {
        let old_room: String = conn
            .query_row(
                "SELECT room_id FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NULL",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap();
        booking_move_impl(
            &mut conn,
            id.clone(),
            new_in,
            Some(old_room),
            Some(room.to_string()),
            token.clone(),
        )
        .expect("rack move passes");
    }
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");

    let stale: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NOT NULL",
            rusqlite::params![id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(stale >= 4, "the moves left soft-deleted rows behind, got {stale}");
    // The reproduction matches the video: the unfiltered count reads every
    // room the stay ever touched, 5 of 5, while the truth is one guest.
    let unfiltered: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT br.room_id) FROM booking_rooms br
             JOIN bookings b ON b.id = br.booking_id
             WHERE b.deleted_at IS NULL AND b.status = 'checked_in'
               AND b.check_in <= ?1 AND b.check_out > ?1",
            rusqlite::params![day(0)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(unfiltered, 5, "the reproduction mirrors the video's 5-room count");

    let stats = dashboard_stats_impl(&conn).expect("dashboard loads");
    assert_eq!(
        stats["occupied"],
        json!(1),
        "the occupied tile counts the live room, never every room the stay ever touched (the old query read 5)"
    );
    assert_eq!(
        stats["available"],
        json!(4),
        "available mirrors the truth: 5 rooms less the one live stay"
    );

    let board = rooms_board_impl(&conn).expect("rack loads");
    let occupied: Vec<&Value> = board
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["occupancy"] == json!("occupied"))
        .collect();
    assert_eq!(occupied.len(), 1, "the rack shows the one live stay");
    assert_eq!(occupied[0]["number"], json!("105"), "the stay sits on its live room");

    // The 30-day trends read the same truth today.
    let days = accounting_kpis_occupancy_days_impl(&conn, json!({}), token.clone())
        .expect("occupancy days load");
    let today_row = days["days"].as_array().unwrap().last().unwrap();
    assert_eq!(today_row["occupied"], json!(1), "the trend counts the live room today");

    let overview = statistics_overview_impl(&conn, json!({}), token).expect("statistics loads");
    let stat_row = overview["occupancy"]["days"].as_array().unwrap().last().unwrap();
    assert_eq!(stat_row["occupied"], json!(1), "the statistics trend counts the live room today");
}

#[test]
fn the_bookings_screen_lists_strictly_current_date_activity() {
    let mut conn = db();
    let token = issue_session(&conn, "admin", 1).expect("session issues");

    // An in-house stay spanning today is visible.
    let (inhouse, inhouse_code) = book(&mut conn, &token, &day(-1), &day(2), "r101");
    booking_check_in_impl(&mut conn, inhouse.clone(), token.clone()).expect("check in");

    // A stay checked out three days ago is history (the video's complaint:
    // MS-10002 checked out Dec 15 still listed on Dec 18). Under the date
    // rules no command can produce that record any more, so the seed writes
    // the history the way old data looks.
    conn.execute(
        "INSERT INTO guests (id, full_name, phone, created_at, updated_at, origin_node) VALUES ('g-past','Past Guest','08044445555','2026-12-15T00:00:00Z','2026-12-15T00:00:00Z','n1')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO bookings (id, code, guest_id, source, status, check_in, check_out, nights, adults, created_at, updated_at, origin_node) VALUES ('b-past','MS-SEEDPAST','g-past','walk_in','checked_out',?1,?2,1,1,'2026-12-15T00:00:00Z','2026-12-16T00:00:00Z','n1')",
        rusqlite::params![day(-4), day(-3)],
    ).unwrap();
    conn.execute(
        "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo, updated_at, origin_node) VALUES ('br-past','b-past','r102',20000,'2026-12-15T00:00:00Z','n1')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES ('bn-past','b-past','r102',?1,'2026-12-15T00:00:00Z','n1')",
        rusqlite::params![day(-4)],
    ).unwrap();
    let past = "b-past".to_string();
    let past_code = "MS-SEEDPAST".to_string();

    // A reservation arriving today is today's activity.
    let (arriving, arriving_code) = book(&mut conn, &token, &day(0), &day(1), "r103");
    // A guest who arrived yesterday and departs today is a departure today.
    let (departing, departing_code) = book(&mut conn, &token, &day(-1), &day(0), "r104");
    booking_check_in_impl(&mut conn, departing.clone(), token.clone()).expect("check in");
    booking_check_out_impl(&mut conn, departing.clone(), token.clone()).expect("check out");
    let rows = bookings_list_impl(&conn, "".into(), "".into()).expect("list loads");
    let codes: Vec<String> = rows
        .as_array().unwrap().iter()
        .filter_map(|r| r["code"].as_str().map(|s| s.to_string()))
        .collect();
    assert!(codes.contains(&inhouse_code), "the in-house stay lists");
    assert!(
        !codes.contains(&past_code),
        "a stay checked out three days ago is history, not today's activity"
    );
    assert!(codes.contains(&arriving_code), "a reservation arriving today lists");

    // The reservation arrives and the desk checks it in: it stays visible.
    booking_check_in_impl(&mut conn, arriving.clone(), token.clone()).expect("check in");
    let rows = bookings_list_impl(&conn, "".into(), "".into()).expect("list loads");
    let codes: Vec<String> = rows
        .as_array().unwrap().iter()
        .filter_map(|r| r["code"].as_str().map(|s| s.to_string()))
        .collect();
    assert!(
        codes.contains(&arriving_code) && codes.contains(&departing_code),
        "an arrival today and a departure today both still list today"
    );
    let departed = bookings_list_impl(&conn, "checked_out".into(), "".into()).expect("list loads");
    let departed_codes: Vec<String> = departed
        .as_array().unwrap().iter()
        .filter_map(|r| r["code"].as_str().map(|s| s.to_string()))
        .collect();
    assert!(
        departed_codes.contains(&departing_code) && !departed_codes.contains(&past_code),
        "the departed filter lists today's departures, never older history"
    );
}
