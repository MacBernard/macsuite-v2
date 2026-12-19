//! The payment feed (Benedict, Dec 17 2026, approved spec "Payment inbox and
//! bank feed integration"): the feed configuration the hotel saves in the
//! onboarding wizard or Administration, and the normalization of provider
//! rows into the one shape the inbox stores. Money becomes integer kobo
//! exactly once, here, and never floats through the screens or the ledgers.

use rusqlite::Connection;
use serde_json::{json, Value};

/// The providers the feed knows in phase 1: none (manual recording only),
/// the demo generator (try the inbox without credentials), Moniepoint's POS
/// API and Monnify's transfer settlement API. The webhook adapters join in
/// phase 2 with the sync service.
pub const PROVIDERS: [&str; 4] = ["none", "mock", "moniepoint", "monnify"];

/// The saved feed configuration, read from meta on the hotel's own machine,
/// the way every other setting is stored.
pub fn feed_config_read(conn: &Connection) -> Value {
    let raw: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'feed_config'", [], |r| r.get(0))
        .ok();
    raw.and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .map(|mut cfg| {
            // A config saved before the unit existed keeps the auto rule.
            if cfg.get("amountUnit").and_then(|u| u.as_str()).is_none() {
                cfg["amountUnit"] = json!("auto");
            }
            cfg
        })
        .unwrap_or_else(|| json!({ "provider": "none", "mode": "manual", "intervalMinutes": 5, "amountUnit": "auto" }))
}

/// The feed's amount unit: how a provider's amount value becomes kobo.
/// "auto" keeps the documented shapes; a pin settles every shape the same
/// way, so the live API decides nothing by accident (audit fix 2, Benedict,
/// Dec 19 2026).
pub fn feed_amount_unit(cfg: &Value) -> String {
    match cfg["amountUnit"].as_str() {
        Some("kobo") => "kobo".to_string(),
        Some("naira") => "naira".to_string(),
        _ => "auto".to_string(),
    }
}

/// Validate and fill the configuration the wizard or Administration sends.
/// Credentials live in the local database like every other setting; the
/// mode follows the deployment mode the Developer picked: offline captures
/// by polling from the hotel's own machine, online adds the webhook that
/// the sync service will receive once hosting is live.
pub fn feed_config_normalize(payload: &Value) -> Result<Value, String> {
    let provider = payload["provider"].as_str().unwrap_or("none");
    if !PROVIDERS.contains(&provider) {
        return Err("Feed provider must be None, Demo, Moniepoint or Monnify".into());
    }
    let mut mode = payload["mode"].as_str().unwrap_or("").trim().to_string();
    if provider == "none" {
        mode = "manual".to_string();
    } else if mode.is_empty() {
        mode = "polling".to_string();
    }
    if !matches!(mode.as_str(), "manual" | "polling" | "webhook") {
        return Err("Feed mode must be manual, polling or webhook".into());
    }
    // The wizard sends a credentials object; the Settings panel sends the
    // keys at the top level. Fold the top-level keys in so both doors save
    // the same shape (audit fix 2, Benedict, Dec 19 2026).
    let mut creds = payload["credentials"].clone();
    if !creds.is_object() {
        creds = json!({});
    }
    for key in ["apiKey", "secretKey", "merchantReference"] {
        if let Some(v) = payload[key].as_str() {
            let v = v.trim();
            if !v.is_empty() && creds[key].as_str().unwrap_or("").trim().is_empty() {
                creds[key] = json!(v);
            }
        }
    }
    if provider == "moniepoint" {
        let key = creds["apiKey"].as_str().unwrap_or("").trim().to_string();
        if key.len() < 8 {
            return Err("Moniepoint needs the API key from your Moniepoint business dashboard".into());
        }
        creds["apiKey"] = json!(key);
        if let Some(m) = creds["merchantReference"].as_str() {
            creds["merchantReference"] = json!(m.trim());
        }
    }
    if provider == "monnify" {
        let key = creds["apiKey"].as_str().unwrap_or("").trim().to_string();
        // The Settings panel sends secretKey (folded above); the wizard sends
        // credentials.secret. Accept either shape, store both.
        let secret = creds["secretKey"].as_str().or_else(|| creds["secret"].as_str()).unwrap_or("").trim().to_string();
        if key.len() < 8 || secret.len() < 8 {
            return Err("Monnify needs the API key and secret from your Monnify dashboard".into());
        }
        creds["apiKey"] = json!(key);
        creds["secret"] = json!(secret);
        creds["secretKey"] = json!(secret);
    }
    let interval = payload["intervalMinutes"].as_i64().unwrap_or(5).clamp(1, 60);
    let unit = payload["amountUnit"].as_str().unwrap_or("auto").trim().to_string();
    if !matches!(unit.as_str(), "auto" | "kobo" | "naira") {
        return Err("Amount unit must be Auto, Kobo or Naira".into());
    }
    Ok(json!({
        "provider": provider,
        "mode": mode,
        "credentials": if provider == "none" { json!({}) } else { creds },
        "intervalMinutes": interval,
        "webhookUrl": payload["webhookUrl"].as_str().unwrap_or("").trim(),
        "amountUnit": unit,
    }))
}

/// The developer actor for a wizard save: the Developer master password
/// verifies (the wizard runs before any account signs in). Mirrors
/// deployment_set's second key.
pub fn wizard_actor(conn: &Connection, master_password: &str) -> Result<String, String> {
    if master_password.is_empty() || !crate::db::developer_password_ok(conn, master_password) {
        return Err("Only the Developer saves the payment feed.".into());
    }
    Ok(crate::db::DEVELOPER_USERNAME.to_string())
}

/// One provider row, normalized for the inbox: the provider's own
/// transaction id, the money in integer kobo, when it happened, and what
/// the narration says. Ok(None) marks a row the inbox has no business
/// storing (a failed transaction, an outgoing payout, an unreadable
/// amount): skipped and counted, never silently stored. The unit is the
/// feed's saved amount unit ("auto", "kobo" or "naira"), not a guess.
pub fn normalize_row(provider: &str, row: &Value, unit: &str) -> Result<Option<Value>, String> {
    match provider {
        "mock" => normalize_mock(row),
        "moniepoint" => normalize_moniepoint(row, unit),
        "monnify" => normalize_monnify(row, unit),
        other => Err(format!("Unknown feed provider: {other}")),
    }
}

/// An amount pinned to minor units: only a whole number can be kobo. A
/// decimal cannot be, so it is refused loudly instead of guessed into the
/// ledger.
fn whole_kobo_value(v: &Value, provider: &str) -> Result<i64, String> {
    let text = match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.trim().to_string(),
        _ => return Err(format!("A {provider} amount is unreadable")),
    };
    if text.contains('.') {
        return Err(format!(
            "A {provider} amount of {text} cannot be kobo: kobo amounts are whole numbers. Pick Naira for the feed in Settings if the provider sends naira."
        ));
    }
    text.parse::<i64>().map_err(|_| format!("A {provider} amount is unreadable"))
}

fn pick_str(row: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        row[*k]
            .as_str()
            .map(|s| s.to_string())
            .or_else(|| row[*k].as_i64().map(|n| n.to_string()))
    })
}

/// A naira amount of any provider shape, to integer kobo through the
/// decimal's string form, so 7200.10 can never round to 7200.9999... kobo.
fn to_kobo(naira: &Value) -> Option<i64> {
    let text = match naira {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.trim().to_string(),
        _ => return None,
    };
    let mut parts = text.splitn(2, '.');
    let whole: i64 = parts.next()?.trim().parse().ok()?;
    let frac = parts.next().unwrap_or("").to_string();
    let mut kobo = whole.checked_mul(100)?;
    if !frac.is_empty() {
        let mut f = frac.clone();
        // Providers settle to two decimals; anything longer is a display
        // artifact, not hidden money.
        if f.len() > 2 {
            f.truncate(2);
        }
        while f.len() < 2 {
            f.push('0');
        }
        kobo = kobo.checked_add(f.parse().ok()?)?;
    }
    Some(kobo)
}

/// The demo provider's own shape, already normalized apart from kobo.
fn normalize_mock(row: &Value) -> Result<Option<Value>, String> {
    let txn = pick_str(row, &["txnId", "id", "reference"])
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "A demo feed row needs its transaction id".to_string())?;
    let kobo = match row["amountKobo"].as_i64() {
        Some(k) => k,
        None => to_kobo(&row["amount"]).ok_or_else(|| "A demo feed row needs a readable amount".to_string())?,
    };
    if kobo <= 0 {
        return Ok(None);
    }
    Ok(Some(json!({
        "txnId": txn,
        "source": row["source"].as_str().unwrap_or("transfer"),
        "amountKobo": kobo,
        "occurredAt": pick_str(row, &["occurredAt", "createdAt"]).unwrap_or_default(),
        "narration": row["narration"].as_str().unwrap_or(""),
        "raw": row.clone(),
    })))
}

/// Moniepoint POS API transaction rows. Only completed credits become inbox
/// rows; a failed, reversed or outgoing entry is skipped. Amounts arrive in
/// subunits (kobo) wherever the API exposes them explicitly; a bare integer
/// amount is read as kobo and a decimal amount as naira. The first live run
/// with real credentials confirms the field names against the merchant's
/// own records, and the adapter's base URL and paths stay configurable.
fn normalize_moniepoint(row: &Value, unit: &str) -> Result<Option<Value>, String> {
    let status = pick_str(row, &["status", "transactionStatus"]).unwrap_or_default();
    let ok_status = ["successful", "success", "completed"];
    if !status.is_empty() && !ok_status.iter().any(|s| status.eq_ignore_ascii_case(s)) {
        return Ok(None);
    }
    let txn = pick_str(row, &["id", "reference", "transactionReference", "paymentReference"])
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "A Moniepoint row has no transaction reference".to_string())?;
    // A field the API itself names for minor units is kobo under every
    // pin; the saved unit governs only the ambiguous "amount" shapes.
    let kobo = if let Some(k) = row["amount"]["subunit_amount"].as_i64() {
        k
    } else if let Some(k) = row["amountInMinorUnits"].as_i64() {
        k
    } else {
        let amount = &row["amount"];
        match unit {
            "kobo" => whole_kobo_value(amount, "Moniepoint")?,
            "naira" => to_kobo(amount).ok_or_else(|| "A Moniepoint amount is unreadable".to_string())?,
            // Auto keeps the documented shapes: a JSON integer is minor
            // units, a string or a decimal number is naira.
            _ => {
                if let Some(k) = amount.as_i64() {
                    k
                } else {
                    to_kobo(amount).ok_or_else(|| "A Moniepoint amount is unreadable".to_string())?
                }
            }
        }
    };
    if kobo <= 0 {
        return Ok(None);
    }
    let kind = pick_str(row, &["type", "transactionType", "channel"]).unwrap_or_default();
    let source = if kind.to_ascii_lowercase().contains("transfer") {
        "transfer"
    } else {
        "pos"
    };
    Ok(Some(json!({
        "txnId": txn,
        "source": source,
        "amountKobo": kobo,
        "occurredAt": pick_str(row, &["createdAt", "occurredAt", "timestamp", "completedAt"]).unwrap_or_default(),
        "narration": pick_str(row, &["narration", "description", "remarks"]).unwrap_or_default(),
        "raw": row.clone(),
    })))
}

/// Monnify transaction rows: transfers into the hotel's reserved virtual
/// accounts settle as PAID transactions. Amounts arrive as naira decimals.
fn normalize_monnify(row: &Value, unit: &str) -> Result<Option<Value>, String> {
    let status = row["transactionStatus"].as_str().unwrap_or("");
    if !status.eq_ignore_ascii_case("PAID") {
        return Ok(None);
    }
    let txn = pick_str(row, &["transactionReference", "paymentReference", "id"])
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "A Monnify row has no transaction reference".to_string())?;
    let amount = ["amountPaid", "settlementAmount", "totalPayable"]
        .iter()
        .find_map(|k| match &row[*k] {
            Value::String(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
            Value::Number(_) => Some(row[*k].to_string()),
            _ => None,
        })
        .ok_or_else(|| "A Monnify row has no readable amount".to_string())?;
    let kobo = match unit {
        "kobo" => whole_kobo_value(&json!(amount), "Monnify")?,
        _ => to_kobo(&json!(amount)).ok_or_else(|| "A Monnify amount is unreadable".to_string())?,
    };
    if kobo <= 0 {
        return Ok(None);
    }
    let method = row["paymentMethod"].as_str().unwrap_or("").to_ascii_uppercase();
    let source = if method.contains("ACCOUNT") || method.contains("TRANSFER") {
        "transfer"
    } else {
        "pos"
    };
    Ok(Some(json!({
        "txnId": txn,
        "source": source,
        "amountKobo": kobo,
        "occurredAt": pick_str(row, &["paymentDate", "completedAt", "transactionDate"]).unwrap_or_default(),
        "narration": pick_str(row, &["narration", "paymentDescription", "remarks"]).unwrap_or_default(),
        "raw": row.clone(),
    })))
}

/// The booking code a narration may carry, e.g. "MS-GM-10001". Booking
/// codes are minted as MS-<terminal>-<five digits>; a narration match is
/// only a suggestion, the desk still confirms the post.
pub fn booking_code_in(narration: &str) -> Option<String> {
    for word in narration.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        let w = word.trim();
        if !w.starts_with("MS-") {
            continue;
        }
        let parts: Vec<&str> = w.split('-').collect();
        if parts.len() == 3
            && !parts[1].is_empty()
            && parts[1].len() <= 8
            && parts[1].chars().all(|c| c.is_ascii_alphanumeric())
            && parts[2].len() == 5
            && parts[2].chars().all(|c| c.is_ascii_digit())
        {
            return Some(w.to_ascii_uppercase());
        }
    }
    None
}

/// The demo feed's rows (the shell's poll, Benedict, Dec 17 2026): one
/// credit per poll whose narration carries the newest open booking's code,
/// so the auto-suggest and match flow can be walked end to end on any
/// install. A fresh transaction id keeps the dedupe from swallowing the
/// next poll. Lives here so the shell and the LAN host poll the same feed.
pub fn demo_feed_rows(conn: &Connection) -> Vec<Value> {
    let code: Option<String> = conn
        .query_row(
            "SELECT b.code FROM bookings b WHERE b.deleted_at IS NULL AND b.status != 'cancelled'
             ORDER BY b.created_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    let narration = match &code {
        Some(c) => format!("Demo credit - {c}"),
        None => "Demo credit".to_string(),
    };
    vec![json!({
        "txnId": format!("demo-{}", uuid::Uuid::now_v7()),
        "source": "transfer",
        "amountKobo": 250_000i64,
        "occurredAt": crate::db::now_utc(),
        "narration": narration,
    })]
}
