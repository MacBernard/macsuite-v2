//! The hosted mirror (LAN stage 4, Benedict, Dec 18 2026): the hotel's
//! cloud copy. A small headless server the Developer runs on the hotel's
//! own hosting (a Linux VPS or a Windows box); it holds the hotel's
//! mirror database and serves exactly the surface the LAN host serves,
//! so a machine joining over the internet is a machine joining over the
//! LAN with nothing new to learn. It boots empty: the FIRST machine that
//! joins with the join code hands it the hotel, and every machine after
//! that seeds its full copy from the mirror.
//!
//! Deployment notes live in mirror/README.md. Keep this binary on the
//! same build as the hotel's app: the database schema migrates with the
//! core crate, and a mirror behind the clients cannot hold their columns.

use macsuite_core::db::Db;
use macsuite_core::lan::{hotel_name, lan_join_code, start, LAN_PORT};

const HELP: &str = "\
macsuite-mirror: the hosted mirror for MacSuite v2 (online replication)

  --db PATH        the mirror's database file (default macsuite-mirror.db)
  --port NUMBER    the port to serve on (default 5177)
  --join-code CODE set the join code machines pair with (first boot, or to
                   rotate it: every machine must then re-join with the new one)
  --help           this text

On first boot the mirror is empty. Read the JOIN CODE it prints, open the
hotel's main machine, and join it to the mirror by address with that code:
the machine hands the mirror the whole hotel, and every other machine
seeds from the mirror afterwards. Put the mirror behind a TLS reverse
proxy (nginx or Caddy) before exposing it beyond your own network.";

fn die(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn main() {
    let mut db_path = String::from("macsuite-mirror.db");
    let mut port = LAN_PORT;
    let mut join_code: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" => match args.next() {
                Some(v) => db_path = v,
                None => die("--db needs a file path"),
            },
            "--port" => match args.next().and_then(|v| v.parse::<u16>().ok()) {
                Some(v) => port = v,
                None => die("--port needs a number between 1 and 65535"),
            },
            "--join-code" => match args.next() {
                Some(v) => join_code = Some(v.trim().to_string()),
                None => die("--join-code needs a code"),
            },
            "--help" | "-h" => {
                println!("{HELP}");
                return;
            }
            other => die(&format!("unknown argument {other}; try --help")),
        }
    }

    let db = match Db::open(std::path::Path::new(&db_path)) {
        Ok(db) => db,
        Err(e) => die(&format!("could not open the mirror database {db_path}: {e}")),
    };

    if let Some(code) = join_code {
        let conn = db.0.lock().expect("the mirror database locks");
        if let Err(e) = conn.execute(
            "INSERT INTO meta (key, value) VALUES ('lan_join_code', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1",
            rusqlite::params![code],
        ) {
            die(&format!("could not store the join code: {e}"));
        }
    }

    let (code, hotel) = {
        let conn = db.0.lock().expect("the mirror database locks");
        (lan_join_code(&conn), hotel_name(&conn))
    };

    println!("MacSuite v2 hosted mirror");
    println!("  database: {db_path}");
    println!("  serving:  port {port}");
    if hotel.is_empty() {
        println!("  hotel:    none yet; the first machine that joins hands this mirror the hotel");
    } else {
        println!("  hotel:    {hotel}");
    }
    println!();
    println!("  ================================");
    println!("   JOIN CODE:  {code}");
    println!("  ================================");
    println!();
    println!("Machines pair with that code. Keep this window open; the hotel's");
    println!("data lives in {db_path}, so back that file up.");

    let _server = match start(db.0.clone(), port) {
        Ok(server) => server,
        Err(e) => die(&format!("could not start serving on port {port}: {e}")),
    };
    println!("The mirror is up.");
    // Park for the life of the process. Ctrl+C ends it; SQLite is
    // crash-safe, so an unclean stop never damages the hotel's copy.
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
