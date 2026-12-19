// Real-exe verification driver (Benedict's standard, Dec 15 2026).
// Connects to the running macsuite.exe (WebView2 remote debugging) and
// drives the real window end to end: setup wizard, sign-in, the Settings
// a booking created in the UI, check-in, a posted charge, a recorded
// payment, and the guest documents. Every step screenshots the real
// window; any failure fails the run, so a feature is never reported done
// from a mock.
import { chromium } from "playwright-core";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import crypto from "node:crypto";

const CDP = "http://127.0.0.1:9222";
const SHOTS = "verify-shots";
fs.mkdirSync(SHOTS, { recursive: true });
let shotIndex = 0;
const results = [];
let page;

// Every check gets a ~15s budget so a hung renderer or a missing element
// costs seconds, not minutes (Benedict's standard, Dec 15 2026).
const STEP_MS = 15000;
const withBudget = (p, ms) => new Promise((resolve, reject) => {
  const t = setTimeout(() => reject(new Error(`timed out after ${Math.round(ms / 1000)}s`)), ms);
  p.then((v) => { clearTimeout(t); resolve(v); }, (e) => { clearTimeout(t); reject(e); });
});

const shot = async (name) => {
  shotIndex++;
  const file = `${SHOTS}/${String(shotIndex).padStart(2, "0")}-${name}.png`;
  await page.screenshot({ path: file, timeout: 5000 });
  console.log(`shot  ${file}`);
};

async function step(name, fn, budget = STEP_MS) {
  try {
    await withBudget(Promise.resolve().then(fn), budget);
    results.push(`PASS ${name}`);
    console.log(`PASS  ${name}`);
  } catch (e) {
    // The FAIL line carries the exact error and the screenshot that shows it,
    // so the run summary pairs every failure with its evidence.
    let shotName = "";
    try {
      const file = `${SHOTS}/${String(shotIndex + 1).padStart(2, "0")}-fail-${name.replace(/[^a-z0-9]+/gi, "-").toLowerCase()}.png`;
      await shot(`fail-${name.replace(/[^a-z0-9]+/gi, "-").toLowerCase()}`);
      shotName = ` (screenshot ${file})`;
    } catch {}
    const msg = String(e.message || e);
    results.push(`FAIL ${name}: ${msg}${shotName}`);
    console.error(`FAIL  ${name}: ${msg}${shotName}`);
  } finally {
    // A failed step must never leave a drawer or toast overlay open: the
    // next step then hangs on a click the overlay blocks and the whole run
    // cascades (the Dec 17 13:55 WAT run). Escape is harmless when nothing
    // is open, and the fail screenshot above is taken before this cleanup.
    try {
      await page.keyboard.press("Escape");
      await page.waitForTimeout(300);
      await page.keyboard.press("Escape");
    } catch {}
  }
}

async function portUp() {
  try {
    const r = await fetch(`${CDP}/json/version`);
    return r.ok;
  } catch { return false; }
}

async function waitCdp() {
  // Grace for the instance the launch step already started.
  for (let i = 0; i < 15; i++) {
    if (await portUp()) return;
    await sleep(1000);
  }
  // The launch-step instance never exposed the port: kill it and start the
  // exe ourselves with the WebView2 debug arguments in THIS process env, so
  // the driver is self-sufficient regardless of how the launch step ran.
  if (process.platform === "win32") {
    const cp = await import("node:child_process");
    try { cp.execSync("taskkill /IM macsuite.exe /F", { stdio: "ignore" }); } catch {}
    await sleep(2000);
    const exe = process.env.MACSUITE_EXE || "src-tauri/target/release/macsuite.exe";
    const child = cp.spawn(exe, [], {
      cwd: process.cwd(),
      env: {
        ...process.env,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222",
        WEBVIEW2_USER_DATA_FOLDER: process.env.WEBVIEW2_USER_DATA_FOLDER || "wv2-profile",
      },
      detached: true,
      stdio: "ignore",
    });
    child.unref();
  }
  const deadline = Date.now() + 120000;
  while (Date.now() < deadline) {
    if (await portUp()) return;
    await sleep(1000);
  }
  throw new Error("the built exe never exposed its debug port; is WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS set?");
}

// Fill the input inside the Field whose visible label matches.
async function fillField(label, value) {
  const byLabel = page.getByLabel(label, { exact: true });
  if (await byLabel.count()) return byLabel.first().fill(value);
  const row = page.locator("label", { hasText: label }).first();
  if (await row.count()) {
    const inp = row.locator("input");
    if (await inp.count()) return inp.first().fill(value);
  }
  const wrap = page.locator("div", { hasText: label }).locator("input").last();
  if (await wrap.count()) return wrap.fill(value);
  throw new Error(`no input found for label "${label}"`);
}


// A write lands in SQLite and the screen reloads its list afterwards, so a
// fixed wait races the refresh (the Dec 17 14:55 WAT run: the row already
// showed 20 in the fail screenshot one second after the assert). Poll for
// the value instead.
async function waitRowContains(row, pattern, timeoutMs = 8000) {
  const deadline = Date.now() + timeoutMs;
  let text = "";
  while (Date.now() < deadline) {
    text = await row.innerText();
    if (pattern.test(text)) return text;
    await page.waitForTimeout(250);
  }
  throw new Error(`the row never showed ${pattern} within ${timeoutMs}ms (last read: ${text.slice(0, 140)})`);
}

await waitCdp();
const lagosToday = new Date().toLocaleDateString("en-CA", { timeZone: "Africa/Lagos" });
// A real license code, generated with the same HMAC scheme the backend
// verifies (key macsuite-v2-license-key-2026, payload
// MS2:accommodation,restaurant,bar,laundry,accounting:2027-12-31; the
// signature is the HMAC-SHA256 of that payload, first 16 bytes hexed).
// Accommodation leads because it is the license new bookings and
// reservations need (Benedict, Dec 19 2026). Accounting rides along so
// the books are open for the current month (correction item 2), and
// because the license is accepted during this run, the month before
// this one is always uncovered for the gating step.
// payload
// MS2:restaurant,bar,laundry:2027-12-31). Valid until end of 2027.
const LICENSE_CODE = "MS2:accommodation,restaurant,bar,laundry,accounting:2027-12-31:2611f2d11361a498e492d09ae9962b21";
const lagosYesterday = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() - 86400000).toISOString().slice(0, 10);

const browser = await chromium.connectOverCDP(CDP);
const context = browser.contexts()[0] ?? (await browser.waitForEvent("context", { timeout: 30000 }));
page = context.pages()[0] ?? (await context.waitForEvent("page", { timeout: 30000 }));
await page.waitForLoadState("domcontentloaded");
// Uncaught page errors land in the log so a silent frontend failure is visible.
page.on("pageerror", (e) => console.log("PAGE-ERROR:", String(e).slice(0, 300)));

// ---- Setup wizard on the real exe ----
// Stage 2: onboarding opens with the offline/online and host/client
// choice; the walk takes the host path, which runs the full profiling
// wizard and finishes holding the hotel's join code.
await step("setup: choose how this computer runs", async () => {
  await page.getByRole("button", { name: "Offline: this computer is the host" }).click({ timeout: 30000 });
  await shot("setup-mode-host");
});
await step("setup: hotel details", async () => {
  await page.getByPlaceholder("e.g. Cactus Hotel Gombe").fill("CI Verify Hotel", { timeout: 30000 });
  await shot("setup-hotel");
  await page.getByRole("button", { name: "Continue" }).first().click();
});
await step("setup: colours", async () => {
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "Continue" }).first().click();
});
await step("setup: features", async () => {
  await page.waitForTimeout(500);
  await shot("setup-features");
  await page.getByRole("button", { name: "Continue" }).first().click();
});
await step("setup: rooms", async () => {
  await page.waitForTimeout(500);
  await page.getByPlaceholder("Type name").first().fill("Standard");
  await page.getByPlaceholder(/Rate per night/).first().fill("20000");
  // exact: true — "+ Room type" also contains "+ Room" and sits earlier in
  // the DOM, so a substring match adds a type row and no room field appears.
  await page.getByRole("button", { name: "+ Room", exact: true }).first().click();
  await page.getByPlaceholder("Room number").first().fill("101");
  // Two spare rooms for the rack steps: the due-out scenario needs a free
  // room, and a second attempt when the auto-close sweep (every minute once
  // the checkout time has passed) closes the first guest before the read.
  await page.getByRole("button", { name: "+ Room", exact: true }).first().click();
  await page.getByPlaceholder("Room number").last().fill("102");
  await page.getByRole("button", { name: "+ Room", exact: true }).first().click();
  await page.getByPlaceholder("Room number").last().fill("103");
  // A fourth room for the item-8 party step, which books room 201.
  await page.getByRole("button", { name: "+ Room", exact: true }).first().click();
  await page.getByPlaceholder("Room number").last().fill("201");
  await shot("setup-rooms");
  await page.getByRole("button", { name: "Continue" }).first().click();
});
await step("setup: staff", async () => {
  await page.waitForTimeout(500);
  // Laundry is not selected, so the wizard lands on its empty laundry step
  // and needs one more Continue before the staff accounts appear.
  try { await page.getByPlaceholder("Full name").waitFor({ timeout: 3000 }); }
  catch { await page.getByRole("button", { name: "Continue" }).first().click(); await page.waitForTimeout(800); }
  await page.getByPlaceholder("Full name").first().fill("CI Manager");
  await page.getByPlaceholder("Username").first().fill("manager");
  await page.getByPlaceholder("Password").first().fill("ci-pass-1");
  await page.locator("select").first().selectOption("Manager");
  await shot("setup-staff");
  // The lan step signs in as the Administrator; create that account here,
  // where the wizard takes it (Benedict's LAN spec: the admin holds the
  // host switch).
  await page.getByRole("button", { name: "+ Staff account" }).first().click();
  await page.getByPlaceholder("Full name").nth(1).fill("CI Administrator");
  await page.getByPlaceholder("Username").nth(1).fill("admin");
  await page.getByPlaceholder("Password").nth(1).fill("admin-ci-pass-1");
  await page.locator("select").nth(1).selectOption("Administrator");
  await shot("setup-staff-admin");
  await page.getByRole("button", { name: "Continue" }).first().click();
});
await step("setup: finish", async () => {
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "Finish setup" }).first().click();
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 60000 });
  await shot("setup-done");
});

// ---- Sign in on the real exe ----
await step("sign in", async () => {
  await page.locator('input[autocomplete="username"]').first().fill("manager");
  await page.locator('input[type="password"]').first().fill("ci-pass-1");
  await shot("login");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(1500);
  await shot("app-home");
});

// ---- Stage 3a: the Developer master seed is present, the deployment card is Developer-only ----
await step("deployment: developer seed present, administrator sees no deployment card", async () => {
  await page.getByRole("button", { name: "Administrator", exact: true }).first().click();
  try {
    await page.getByRole("heading", { name: "Administrator" }).first().waitFor({ state: "visible", timeout: 8000 });
    // The Developer master account rides every install (macbernard, seeded).
    await page.getByText("macbernard", { exact: true }).first().waitFor({ timeout: 8000 });
  } catch (e) {
    console.log("DEPLOY-DIAG:", (await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 400));
    throw e;
  }
  // The deployment card must not show for the Administrator.
  if (await page.getByText("Deployment", { exact: true }).count()) {
    throw new Error("the Administrator can see the Developer's deployment card");
  }
  await shot("30-admin-no-deployment-card");
});

// ---- Diagnostics: build number, database version, last error. Correction
// list #9 item 2 (Benedict, Dec 18 2026): diagnostics moved under the
// header's Settings; the sidebar tab is gone. ----
await step("diagnostics under settings", async () => {
  // The prefs fix: switching the theme saves per user through prefs_set,
  // which used to fail with "invalid args `username`" (Benedict's Dec 15
  // screenshot). Click Dark mode, then read the diagnostics section: the
  // last backend error must stay empty.
  await page.getByRole("button", { name: "Dark mode" }).first().click();
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Settings", exact: true }).first().click();
  await page.getByRole("heading", { name: "Diagnostics" }).first().waitFor({ state: "visible", timeout: 15000 });
  await page.waitForTimeout(800);
  await shot("diagnostics");
  const body = await page.locator("body").innerText();
  if (!/schema version/i.test(body)) throw new Error("schema version not shown");
  if (!/build 20/.test(body)) throw new Error("build number not shown");
  if (!new RegExp("schema version[\\s\\S]{0,40}\\b15\\b", "i").test(body)) throw new Error("database schema version is not 15");
  if (/invalid args|missing required key/.test(body))
    throw new Error(`the last backend error is not empty after the theme change: ${body.match(/invalid args[\s\S]{0,120}|missing required key[\s\S]{0,120}/)?.[0] ?? "unknown"}`);
});

// ---- Benedict, Dec 18 2026: the letterhead template system. Settings
// carries the design gallery; the chosen design leads every printed and
// emailed document. The walk switches the design, saves it, and proves a
// real sheet renders with it. ----
await step("letterhead: the chosen template leads every document", async () => {
  await page.getByRole("button", { name: "Settings", exact: true }).first().click();
  await page.getByRole("heading", { name: "Letterhead" }).first().waitFor({ state: "visible", timeout: 15000 });
  await page.waitForTimeout(900);
  await shot("letterhead-panel");
  await page.getByRole("button", { name: /Serif double rule/ }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Save letterhead" }).first().click();
  await page.waitForTimeout(1000);
  const body = await page.locator("body").innerText();
  if (!/letterhead saved/i.test(body)) throw new Error("the letterhead choice did not save");
  // A real document: the KPIs analysis sheet must lead with the chosen design.
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "KPIs" }).first().click();
  await page.waitForTimeout(1400);
  await page.getByRole("button", { name: "Print report" }).first().click();
  // The print sheet must never outlive this step: an open full-screen
  // overlay swallows every later click and turns one real finding into a
  // cascade of timeouts. Close it whether or not the assertion holds.
  try {
    await page.locator('[data-lh="serif-double"]').first().waitFor({ state: "visible", timeout: 8000 });
    await shot("letterhead-on-sheet");
  } catch (err) {
    const all = await page.locator("[data-lh]").evaluateAll((els) => els.map((e) => e.getAttribute("data-lh")));
    const fallback = await page.locator('text=Statistics —').count();
    await shot("letterhead-on-sheet");
    throw new Error(`the printed sheet does not carry the chosen letterhead design (data-lh markers found: ${JSON.stringify(all)}; letterhead fallback title rendered instead: ${fallback > 0})`);
  } finally {
    const overlay = page.locator(".fixed.inset-0").first();
    await overlay.getByRole("button", { name: "Close" }).first().click({ timeout: 5000 }).catch(() => page.keyboard.press("Escape"));
    await page.waitForTimeout(400);
  }
});

// ---- Benedict, Dec 17: the license gates bookings. No active
// accommodation license, no new booking or reservation, however it is
// raised (Benedict, Dec 19 2026): the drawer refuses with the renewal
// warning and nothing is created. ----

await step("booking gate: no subscription, no booking", async () => {
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("reservation");
  await fillField("Full name", "CI Gate");
  await fillField("Phone", "08099990000");
  await fillField("Address", "1 CI Way, Gombe");
  await fillField("State", "Gombe");
  await page.getByRole("button", { name: /101 ·/ }).first().click();
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.waitForTimeout(1500);
  const body = await page.locator("body").innerText();
  if (!/accommodation license is not active/i.test(body))
    throw new Error("saving a booking without an accommodation license did not show the renewal warning");
  await shot("booking-gate-refusal");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

// ---- Tamusa onboarding review, item 2 (Benedict, Dec 19 2026): a docket
// was opened, took orders and collected payment with zero licenses
// accepted. POS now sits behind each outlet's own module license. This
// step runs before the license below is accepted, so a restaurant docket
// must be refused with the renewal warning. ----

await step("pos gate: no subscription, no docket", async () => {
  await page.getByRole("button", { name: "POS", exact: true }).first().click();
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Open docket" }).first().click();
  await page.waitForTimeout(1500);
  const body = await page.locator("body").innerText();
  if (!/restaurant license is not active/i.test(body))
    throw new Error("opening a docket without a restaurant license did not show the renewal warning");
  await shot("pos-gate-refusal");
});

// ---- Benedict, Dec 17: licensing softened to month-level. Without an
// active subscription the Accounting section still opens and its covered
// months stay viewable; only adding new records and uncovered months stay
// shut. The expired-license cases are covered by the Rust tests. ----
await step("accounting opens without an active subscription", async () => {
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await shot("accounting-opens-no-license");
});

// Developer generates a license code (that gate is covered by the Rust
// tests); the CI login is a Manager, so this step proves acceptance on the
// real exe: the code is typed in, the license activates, and the licenses
// table shows the modules it activated. ----
// ---- Correction list #4 item 11, folded by correction list #7 item 5
// (Benedict, Dec 18 2026): the statistics module now lives inside
// Accounting's KPIs tab; the CI login is a Manager, who reads them. ----
await step("statistics opens", async () => {
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.getByRole("button", { name: "KPIs" }).first().click();
  await page.waitForTimeout(1200);
  await shot("statistics-opens");
  const body = await page.locator("body").innerText();
  if (!/Revenue by department/i.test(body) || !/Room performance/i.test(body))
    throw new Error("the KPIs tab does not show the revenue and room performance tables");
});

// ---- Correction list #4 item 10, moved per correction list #9 item 1
// (Benedict, Dec 18 2026): discipline lives under the Administrator's staff
// accounts; each account carries a Discipline button whose drawer records
// against that one member of staff, and the register starts empty. ----
await step("discipline: per-user drawer under the administrator", async () => {
  await page.getByRole("button", { name: "Administrator", exact: true }).first().click();
  await page.getByText("Full name", { exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "Discipline", exact: true }).first().click();
  await page.getByRole("heading", { name: "Discipline & tracking" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(600);
  await shot("discipline-drawer");
  await page.getByRole("button", { name: "Record discipline" }).first().click();
  await page.getByText("What happened", { exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.locator("textarea").first().fill("CI commendation: handled the front desk well");
  await page.getByRole("button", { name: "Save record" }).first().click();
  await page.waitForTimeout(1500);
  const drawerBody = await page.locator("body").innerText();
  if (!/CI commendation: handled the front desk well/.test(drawerBody))
    throw new Error("the discipline drawer does not show the record just saved");
  await shot("discipline-recorded");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

await step("license acceptance", async () => {
  await page.getByRole("button", { name: "Administrator" }).first().click();
  await page.getByRole("heading", { name: "Licensing" }).first().waitFor({ state: "visible", timeout: 10000 });
  await page.waitForTimeout(400);
  await fillField("License code", LICENSE_CODE);
  await shot("license-form");
  await page.getByRole("button", { name: "Activate license" }).first().click();
  await page.waitForTimeout(1200);
  await shot("license-activated");
  const body = await page.locator("body").innerText();
  if (!/License activated/i.test(body))
    throw new Error("accepting the license code did not activate the licensed modules");
  if (!/Restaurant, Bar, Laundry/.test(body))
    throw new Error("the licenses table does not show the activated modules");
});

// ---- Item 8 (Benedict, Dec 17 2026): the stay carries its party and the
// guest chart carries the guest's contact, ID and preferences. Self-contained:
// its own reservation on room 201, checked in, one companion linked from the
// card, then the chart asserts. ----
await step("guest chart: party and detail", async () => {
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("walk_in");
  await fillField("Full name", "Party Lead");
  await fillField("Phone", "08055556666");
  await fillField("Address", "1 CI Way, Gombe");
  await page.getByRole("button", { name: /201 \u00b7/ }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(600);
  // The walk-in checked in as it saved, so the card is already in-house.
  await page.getByRole("button", { name: "Link a guest" }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "New guest" }).first().click();
  await page.waitForTimeout(300);
  await fillField("Companion name", "Party Companion");
  await fillField("Companion phone", "08077778888");
  await page.getByRole("button", { name: /Create & link/ }).first().click();
  await page.getByText("Party Companion").first().waitFor({ timeout: 10000 });
  await shot("stay-party-card");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByText("Guest chart", { exact: true }).first().click();
  await page.waitForTimeout(800);
  const chart = await page.locator("body").innerText();
  if (!/08055556666/.test(chart)) throw new Error("the guest chart row does not carry the guest's contact");
  if (!/Party Companion/.test(chart)) throw new Error("the guest chart row does not carry the stay's party");
  await shot("guest-chart-party");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

// ---- Scan ID stage A (Benedict, Dec 17 2026): the desk attaches an ID
// document from a file; the webcam and scanner sources need hardware, so
// CI verifies the file path end to end: the date fields save, the document
// attaches, and the stored preview reads back on the guest row. ----
await step("scan id: file capture on the guest profile", async () => {
  const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
  const pngPath = `${process.env.TEMP || "/tmp"}/macsuite-scan-id-test.png`;
  fs.writeFileSync(pngPath, png);
  await page.getByRole("button", { name: "Guests", exact: true }).first().click();
  await page.waitForTimeout(800);
  const row = page.getByRole("row", { name: /Party Lead/ }).first();
  await row.getByRole("button", { name: "Profile" }).click();
  await page.getByRole("button", { name: "Scan ID" }).first().waitFor({ state: "visible", timeout: 8000 });
  // Date of birth and ID expiry (stage A schema bump): edit, save, read back.
  await page.getByRole("button", { name: "Edit details" }).first().click();
  await page.waitForTimeout(400);
  await page.getByLabel("Date of birth", { exact: true }).fill("1992-05-14");
  await page.getByLabel("ID expiry", { exact: true }).fill("2027-08-31");
  await page.getByRole("button", { name: "Save profile" }).first().click();
  await page.waitForTimeout(1200);
  const body = await page.locator("body").innerText();
  if (!/1992-05-14/.test(body)) throw new Error("the saved date of birth does not read back on the profile");
  if (!/2027-08-31/.test(body)) throw new Error("the saved ID expiry does not read back on the profile");
  // The file capture: pick the file, the preview appears, save it.
  await page.getByRole("button", { name: "Scan ID" }).first().click();
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "File (PDF or image)" }).first().click();
  await page.waitForTimeout(400);
  await page.setInputFiles('input[data-testid="scan-id-file"]', pngPath);
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Use this" }).first().click();
  await page.locator('img[alt="Guest ID document"]').first().waitFor({ state: "visible", timeout: 10000 });
  await shot("scan-id-on-profile");
  // The document is not a one-screen trick: close and reopen the profile.
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await row.getByRole("button", { name: "Profile" }).click();
  await page.locator('img[alt="Guest ID document"]').first().waitFor({ state: "visible", timeout: 10000 });
  await shot("scan-id-reopened");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

// ---- New booking, created in the UI ----
await step("new booking", async () => {
  await page.getByText("Bookings", { exact: true }).first().click();
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("reservation");
  await fillField("Full name", "CI Guest");
  await fillField("Phone", "08011112222");
  await fillField("Address", "1 CI Way, Gombe");
  // Issue 10: the State field suggests Nigeria's 36 states and the FCT as
  // the desk types; opening it on an empty field lists all of them. Pick
  // Gombe from the list and check the value lands in the field.
  await fillField("State", "Go");
  const stateList = page.getByRole("listbox");
  await stateList.waitFor({ state: "visible", timeout: 8000 });
  await shot("state-autocomplete");
  await stateList.getByRole("option", { name: "Gombe", exact: true }).first().click({ timeout: 8000 });
  const stateVal = await page.getByLabel("State", { exact: true }).first().inputValue();
  if (stateVal !== "Gombe") throw new Error(`State autocomplete did not fill Gombe (value: ${stateVal})`);
  // Date discipline (Benedict, Dec 19 2026): a reservation sits strictly
  // ahead of today, so the walk books CI Guest for tomorrow and the
  // check-in step moves the stay onto today.
  const lagosTomorrow = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 86400000).toISOString().slice(0, 10);
  const lagosPlus3 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 3 * 86400000).toISOString().slice(0, 10);
  await fillField("Check in", lagosTomorrow);
  await fillField("Check out", lagosPlus3);
  await page.getByRole("button", { name: /101 ·/ }).first().click();
  await page.waitForTimeout(400);
  await shot("new-booking");
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.waitForTimeout(2000);
  // The save itself must open the booking's own card (Benedict, Dec 15 2026);
  // "Edit details" only exists on that card.
  await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
  await shot("after-save");
  // Dump what the window actually shows right after the save, then read the
  // Diagnostics page so the recorded last backend error lands in the log.
  const afterSave = await page.locator("body").innerText();
  console.log("PAGE-AFTER-SAVE:", afterSave.replace(/\s+/g, " ").slice(0, 1200));
  // The saved booking's card stays open over the screen (the fix Benedict
  // asked for), and its backdrop blocks sidebar clicks: close it first
  // (run 49558772652, FAIL new booking).
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  // Diagnostics moved under Settings (correction list #9 item 2).
  await page.getByRole("button", { name: "Settings", exact: true }).first().click();
  await page.getByRole("heading", { name: "Diagnostics" }).first().waitFor({ state: "visible", timeout: 15000 });
  await page.waitForTimeout(800);
  await shot("diag-after-save");
  // A saved reservation lists on the Reservations screen; open its card from there.
  await page.getByText("Reservations", { exact: true }).first().click();
  await page.waitForTimeout(800);
  await shot("reservations-after-save");
  // The card the save opened still sits over the list; close it so the
  // list row is clickable, then reopen the card from Reservations.
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByText("CI Guest", { exact: true }).first().click();
  await page.waitForTimeout(1000);
  await shot("booking-card");
  await page.getByText(/MS-/).first().waitFor({ timeout: 30000 });
  // Issue 11: a booking that is not checked in must print a PROFORMA
  // INVOICE, not the guest folio. The reserved card offers the proforma
  // (with the guest receipt) and must not offer folio/invoice/bill.
  if (await page.getByRole("button", { name: "Guest folio" }).count())
    throw new Error("the reserved card still offers Guest folio; it must print the proforma invoice instead (issue 11)");
  if ((await page.getByRole("button", { name: "Proforma invoice" }).count()) !== 1)
    throw new Error("the reserved card does not offer exactly one Proforma invoice button (issue 11)");
  await page.getByRole("button", { name: "Proforma invoice" }).first().click();
  await page.waitForTimeout(600);
  await shot("proforma-invoice");
  const proformaBody = await page.locator("body").innerText();
  if (!/Proforma invoice \u00b7/.test(proformaBody))
    throw new Error("the proforma invoice pane did not open on the reserved card");
  await page.getByRole("button", { name: "Close document" }).first().click();
  await page.waitForTimeout(500);
  // Issue 12: on a reservation the cancel action reads "Cancel reservation".
  if ((await page.getByRole("button", { name: "Cancel reservation" }).count()) !== 1)
    throw new Error("the reserved card does not offer exactly one Cancel reservation button (issue 12)");
  if (await page.getByRole("button", { name: "Cancel booking" }).count())
    throw new Error("the reserved card still says Cancel booking; on a reservation it must read Cancel reservation (issue 12)");
  // Issue 13: the two date actions say what each does before you use them.
  await page.getByRole("button", { name: "Extend stay" }).first().click();
  await page.waitForTimeout(400);
  if (!/adds nights/.test(await page.locator("body").innerText()))
    throw new Error("the Extend stay panel does not say it pushes the check-out later and adds nights (issue 13)");
  await page.getByRole("button", { name: "Close", exact: true }).last().click();
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Move dates" }).first().click();
  await page.waitForTimeout(400);
  if (!/whole stay/.test(await page.locator("body").innerText()))
    throw new Error("the Move dates panel does not say it shifts the whole stay (issue 13)");
  await page.getByRole("button", { name: "Close", exact: true }).last().click();
  await page.waitForTimeout(300);
}, 30000);

// ---- Check in on the real exe ----
// ---- Benedict's rack review, correction 5: a room reads RESERVED only
// when the arrival is today. A booking that starts tomorrow must leave the
// room Available with the next guest still named on the card, while a room
// whose guest arrives today reads Reserved. ----
await step("rooms: future booking does not reserve the room", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  const lagosTomorrow = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 86400000).toISOString().slice(0, 10);
  const lagosPlus3 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 3 * 86400000).toISOString().slice(0, 10);
  await page.getByText("Bookings", { exact: true }).first().click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("reservation");
  await fillField("Full name", "CI Future");
  await fillField("Phone", "08033334444");
  await fillField("Address", "1 CI Way, Gombe");
  await fillField("Check in", lagosTomorrow);
  await fillField("Check out", lagosPlus3);
  await page.getByRole("button", { name: /103 \u00b7/ }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.waitForTimeout(1500);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "Rooms", exact: true }).first().click();
  await page.waitForTimeout(900);
  const cardOf = (num) => page.locator("main .grid > div").filter({ has: page.getByText(num, { exact: true }) }).first();
  const t103 = (await cardOf("103").innerText()).replace(/\s+/g, " ");
  if (!/available/i.test(t103)) throw new Error(`room 103 reads "${t103.slice(0, 60)}" with a booking arriving tomorrow; it must stay Available until the day comes (screenshot rooms-future-booking)`);
  if (!/next: ci future/i.test(t103)) throw new Error(`room 103 lost its next-guest line: "${t103.slice(0, 80)}" (screenshot rooms-future-booking)`);
  const t101 = (await cardOf("101").innerText()).replace(/\s+/g, " ");
  if (!/available/i.test(t101)) throw new Error(`room 101 reads "${t101.slice(0, 60)}" with CI Guest arriving tomorrow; it must stay Available until the day comes`);
  if (!/next: ci guest/i.test(t101)) throw new Error(`room 101 lost its next-guest line: "${t101.slice(0, 80)}"`);
  await shot("rooms-future-booking");
  // Reopen the CI Guest card for the check-in step that follows: this
  // step's Escape closed it, and check-in needs the card's Check in
  // button (run 49885087649).
  await page.getByText("Reservations", { exact: true }).first().click();
  await page.waitForTimeout(800);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await page.getByText("CI Guest", { exact: true }).first().click();
  await page.waitForTimeout(1000);
  await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
});

await step("check in", async () => {
  // The step before can leave the app on any screen; check-in lives on the
  // stay card itself, so this step opens the card here and retries once if
  // the first click misses (runs 50224904835, 50245701215).
  const openCard = async () => {
    await page.keyboard.press("Escape");
    await page.waitForTimeout(400);
    await page.getByText("Reservations", { exact: true }).first().click();
    await page.waitForTimeout(800);
    await page.getByText("CI Guest", { exact: true }).first().click();
    await page.waitForTimeout(900);
    // The card opens while the arrival is still tomorrow, so the wait here
    // is the card itself; the move below brings the Check in button in.
    await page.getByRole("button", { name: "Edit details", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  };
  await openCard();
  // Date discipline (Benedict, Dec 19 2026): a reservation must sit ahead
  // of today, so the walk moves the stay onto today with the deliberate
  // move allowance before the check-in lands.
  await page.getByRole("button", { name: "Move dates" }).first().click();
  await page.waitForTimeout(400);
  await page.locator('input[type="date"]').first().fill(lagosToday);
  await page.getByRole("button", { name: "Save new dates" }).first().click();
  await page.waitForTimeout(1500);
  // With the arrival on today the room reads Reserved until the check-in
  // lands (rack rule, correction 5). Two escapes: the move dialog if it
  // stayed open, then the card.
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Rooms", exact: true }).first().click();
  await page.waitForTimeout(900);
  const cardOf101 = page.locator("main .grid > div").filter({ has: page.getByText("101", { exact: true }) }).first();
  const t101moved = (await cardOf101.innerText()).replace(/\s+/g, " ");
  if (!/reserved/i.test(t101moved)) throw new Error(`room 101 reads "${t101moved.slice(0, 60)}" after the move put the arrival on today; it must read Reserved until the guest checks in`);
  await shot("room-reserved-before-checkin");
  await openCard();
  await page.getByRole("button", { name: "Check in", exact: true }).first().click({ timeout: 6000 }).catch(async (err) => {
    console.log("CHECKIN-RETRY:", String(err).slice(0, 160), "PAGE:", (await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300));
    await openCard();
    await page.getByRole("button", { name: "Check in", exact: true }).first().click({ timeout: 6000 });
  });
  await page.waitForTimeout(1500);
  await shot("checked-in");
  const body = await page.locator("body").innerText();
  if (!/Checked in/i.test(body)) throw new Error("the stay did not move to Checked in");
  // Issue 11, other half: with the stay in-house the guest folio is the
  // right document again, so it comes back and the proforma goes away.
  if (!(await page.getByRole("button", { name: "Guest folio" }).count()))
    throw new Error("Guest folio did not return on the card after check-in (issue 11)");
  if (await page.getByRole("button", { name: "Proforma invoice" }).count())
    throw new Error("the Proforma invoice button is still on the card after check-in (issue 11)");
}, 60000);

// ---- Correction list #10 item 3 (Benedict, Dec 18 2026): the guest card
// carries the stay's dates as labeled fields, not only the small line in
// the drawer's header. ----
await step("bookings: the guest card carries labeled check-in and check-out", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.waitForTimeout(900);
  // The checked-in stay from the step before is today's activity, so the
  // list holds at least one row.
  await page.locator("tbody tr.cursor-pointer").first().click();
  await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
  const card = page.locator("[data-card-stay]");
  const n = await card.count();
  if (n !== 1)
    throw new Error(`the guest card does not carry the labeled stay block; found ${n} (screenshot guestcard-stay-fields)`);
  for (const label of ["Check-in", "Check-out", "Nights"]) {
    if (!(await card.getByText(label, { exact: true }).isVisible()))
      throw new Error(`the guest card is missing the ${label} field (screenshot guestcard-stay-fields)`);
  }
  await shot("guestcard-stay-fields");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

// ---- Correction list #7 item 10 (Benedict, Dec 18 2026): the rack's
// date strip glows orange on a future reservation's arrival date. Verified
// end to end: a reservation booked three days out (today + 3, Benedict's
// 21st example) marks its arrival column on the strip, and the dot sits
// under the label. ----
await step("rack: a future reservation's arrival glows orange", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  const lagosPlus3 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 3 * 86400000).toISOString().slice(0, 10);
  const lagosPlus4 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 4 * 86400000).toISOString().slice(0, 10);
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("reservation");
  await fillField("Full name", "Rack Arrival");
  await fillField("Phone", "08099990000");
  await fillField("Address", "1 CI Way, Gombe");
  await fillField("Check in", lagosPlus3);
  await fillField("Check out", lagosPlus4);
  await page.getByRole("button", { name: /103 \u00b7/ }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(600);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await page.getByText("Room rack", { exact: true }).first().click();
  await page.waitForTimeout(1200);
  // The strip labels each day as the short weekday plus the day number
  // ("Mon 21", RackView's dateLabel). The marked cell for the booked
  // arrival must carry the Reservation arrival title.
  const wk = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
  const d3 = new Date(`${lagosPlus3}T12:00:00Z`);
  const label = `${wk[d3.getUTCDay()]} ${d3.getUTCDate()}`;
  const marked = page.locator('th[title="Reservation arrival"]').filter({ hasText: label });
  const total = await page.locator('th[title="Reservation arrival"]').count();
  if ((await marked.count()) !== 1)
    throw new Error(`the rack date strip does not mark ${label} (${lagosPlus3}) as a reservation arrival; ${total} cells carry the arrival marker (screenshot rack-arrival-orange)`);
  // Correction list #8 item 1: the month calendar glows on the same day.
  const calCell = page.locator('button[title="Reservation arrival"]').filter({ hasText: String(d3.getUTCDate()) });
  const calTotal = await calCell.count();
  if (calTotal !== 1)
    throw new Error(`the rack's month calendar does not mark ${label} (${lagosPlus3}) as a reservation arrival; ${calTotal} calendar cells carry the marker (screenshot rack-arrival-orange)`);
  await shot("rack-arrival-orange");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

// ---- Correction list #10 item 2 (Benedict, Dec 18 2026): the rack bar
// covers the stay's nights, so its right edge reads like the last night.
// The checkout day itself carries a departure tick, so the rack reads
// exactly like the card (check-in 17, check-out 20). The Rack Arrival
// reservation from the step before sits on room 103, one night, so its
// tick must sit on the day-after column. ----
await step("rack: the departure tick marks the checkout day", async () => {
  const lagosPlus4 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 4 * 86400000).toISOString().slice(0, 10);
  const wk = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
  const d4 = new Date(`${lagosPlus4}T12:00:00Z`);
  const label = `${wk[d4.getUTCDay()]} ${d4.getUTCDate()}`;
  const row = page.locator('tr[data-room-number="103"]');
  if ((await row.count()) !== 1)
    throw new Error(`the rack does not show one row for room 103; found ${await row.count()} (screenshot rack-departure-tick)`);
  const ticks = row.locator("[data-departure-tick]");
  const count = await ticks.count();
  if (count < 1)
    throw new Error(`no departure tick anywhere in room 103's row (screenshot rack-departure-tick)`);
  // The tick carries its checkout date in its title ("<guest> departs
  // <date>"), which is the honest check. A td cellIndex counts the row's
  // collapsed cells, so any multi-night bar before the tick shifts every
  // later cellIndex away from the header's th index: run 50392123126
  // failed this way while the screenshot showed the tick exactly on the
  // checkout day.
  const titles = await ticks.evaluateAll((els) => els.map((el) => el.getAttribute("title") || ""));
  const headIdx = await page.evaluate((want) => {
    const head = Array.from(document.querySelectorAll("thead th"));
    return head.findIndex((th) => (th.textContent || "").includes(want));
  }, label);
  if (headIdx === -1 || !titles.some((t) => t.includes(`departs ${lagosPlus4}`)))
    throw new Error(`no departure tick on the checkout day (${label}, ${lagosPlus4}) in room 103's row; ticks: ${titles.join(" | ")} (screenshot rack-departure-tick)`);
  await shot("rack-departure-tick");
});

// ---- Post a charge by picking a menu item; the price fills itself ----
await step("post charge via item dropdown", async () => {
  // The rack step before this one navigates to the Room rack and its
  // closing Escape leaves the guest card shut, so the desk chain must
  // reopen the card itself (runs 50245701215, 50251922097: Add charge
  // timed out on the rack screen and every step after it fell over).
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByText("Reservations", { exact: true }).first().click();
  await page.waitForTimeout(800);
  await page.getByText("CI Guest", { exact: true }).first().click();
  await page.waitForTimeout(900);
  await page.getByRole("button", { name: "Make payment" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.getByRole("button", { name: "Add charge" }).first().click();
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "+ New item" }).first().click();
  await page.waitForTimeout(300);
  await page.getByPlaceholder(/Item name/).first().fill("Jollof rice");
  await page.getByPlaceholder(/Price/).first().fill("4000");
  await page.getByRole("button", { name: "Save item" }).first().click();
  await page.waitForTimeout(1500);
  await shot("menu-item-added");
  const amount = await page.locator('input[type="number"]').first().inputValue();
  if (amount !== "4000") throw new Error(`picking the item should fill the price as 4000, the amount shows "${amount}"`);
  const body = await page.locator("body").innerText();
  if (!/Jollof rice/.test(body)) throw new Error("the picked item's name did not fill the description");
  await page.getByRole("button", { name: "Post charge" }).first().click();
  await page.waitForTimeout(1500);
  await shot("charge-posted");
});

// ---- Issue 6: the posted charge must actually appear ----
// The review video showed a charge vanishing after Post: not on the card's
// charge list, not on the bill. These steps prove the exact opposite on the
// real exe, straight after posting.
await step("posted charge shows on the stay card", async () => {
  await page.waitForTimeout(800);
  const body = await page.locator("body").innerText();
  if (!/Jollof rice/.test(body)) throw new Error("the posted charge does not show in the stay's charge list");
  if (!/₦4,000\.00/.test(body)) throw new Error("the posted charge's amount does not show on the stay card");
  await shot("charge-on-card");
});

await step("posted charge lands on the guest bill", async () => {
  await page.getByRole("button", { name: "Guest bill", exact: true }).first().click();
  await page.waitForTimeout(1000);
  const body = await page.locator("body").innerText();
  if (!/Restaurant/.test(body)) throw new Error("the guest bill has no Restaurant line for the posted charge");
  if (!/₦4,000\.00/.test(body)) throw new Error("the posted charge amount is not on the guest bill");
  await shot("charge-on-bill");
  await page.getByRole("button", { name: "Close document" }).first().click();
  await page.waitForTimeout(500);
});

// ---- Record a payment ----
await step("record payment", async () => {
  await page.getByRole("button", { name: "Payments", exact: true }).first().click();
  await page.waitForTimeout(500);
  await fillField("Amount", "10000");
  await shot("payment-form");
  await page.getByRole("button", { name: "Save payment" }).first().click();
  await page.getByRole("button", { name: "Yes", exact: true }).first().click({ timeout: 5000 }).catch(() => {});
  await page.waitForTimeout(1500);
  await shot("payment-recorded");
});

// ---- The payment inbox: the demo feed's credit matches and posts ----
await step("payment inbox: demo feed matches and posts", async () => {
  await page.getByRole("button", { name: "Payments", exact: true }).first().click();
  await page.waitForTimeout(800);
  // Correction list #5 item 4: the inbox lives behind the switch on the
  // Payments screen, not as its own sidebar entry.
  await page.getByRole("button", { name: "Payment inbox", exact: true }).first().click();
  await page.waitForTimeout(800);
  await shot("inbox-open");
  // Point the feed at the demo provider from the inbox itself.
  await page.getByRole("button", { name: "Feed settings" }).first().click();
  await page.waitForTimeout(400);
  await page.locator("select").first().selectOption("mock");
  await page.waitForTimeout(200);
  await page.getByRole("button", { name: "Save", exact: true }).first().click();
  await page.waitForTimeout(600);
  // Poll: the demo credit arrives carrying the booking's code, so the
  // auto-suggest matches it before anyone touches it.
  await page.getByRole("button", { name: "Poll now" }).first().click();
  await page.waitForTimeout(1500);
  await shot("inbox-credit");
  let body = await page.locator("body").innerText();
  if (!/Demo credit/.test(body)) throw new Error("the demo feed's credit never arrived in the inbox");
  if (!/matched/.test(body)) throw new Error("the demo credit arrived without its auto-match suggestion");
  // A person still has to press the button: the suggestion posts nothing.
  await page.getByRole("button", { name: "Post", exact: true }).first().click();
  await page.waitForTimeout(400);
  await shot("inbox-match-panel");
  await page.getByRole("button", { name: "Post payment" }).first().click();
  await page.waitForTimeout(1500);
  await shot("inbox-posted");
  body = await page.locator("body").innerText();
  if (!/posted/i.test(body)) throw new Error("the credit never shows as posted after the person pressed Post payment");
});

// ---- The guest documents render from real data ----
for (const doc of ["Bill", "Folio", "Invoice"]) {
  await step(`document: ${doc}`, async () => {
    await page.getByRole("button", { name: doc, exact: true }).first().click();
    await page.waitForTimeout(1000);
    await shot(doc.replace(/\s+/g, "-").toLowerCase());
    const body = await page.locator("body").innerText();
    if (!/CI Guest/.test(body)) throw new Error(`${doc} does not show the guest`);
    await page.getByRole("button", { name: "Close document" }).first().click();
    await page.waitForTimeout(500);
  });
}

// ---- Guest-card payment: the guest profile records it and says so ----
await step("guest-card payment", async () => {
  // The document steps leave the booking card open; close it so the
  // sidebar is cleanly clickable.
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Guest chart" }).first().click();
  // The click must actually switch screens; assert the chart's own header
  // so a swallowed click is caught here, not by the step budget.
  await page.getByRole("heading", { name: "Guest chart" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(800);
  await page.getByText("CI Guest", { exact: true }).first().click();
  await page.waitForTimeout(800);
  // Issue 8: the stay actions sit at the top of the guest card, above
  // Guest details, and the open panel's button carries the highlight.
  await page.getByRole("button", { name: "Payments", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  const profileBody = await page.locator("body").innerText();
  // The headings render in capitals (STAY \u00b7, GUEST DETAILS), so match
  // case-insensitively (run 49558772652, FAIL guest-card payment).
  const lc = profileBody.toLowerCase();
  const stayAt = lc.indexOf("stay \u00b7");
  const detailsAt = lc.indexOf("guest details");
  if (stayAt < 0 || detailsAt < 0 || stayAt > detailsAt) throw new Error("the stay actions must sit at the top of the guest card, above Guest details");
  await page.getByRole("button", { name: "Payments", exact: true }).first().click();
  await page.getByRole("button", { name: "Close", exact: true }).first().waitFor({ state: "visible", timeout: 5000 });
  await fillField("Amount (\u20a6)", "5000");
  await shot("guest-card-payment-form");
  await page.getByRole("button", { name: "Save payment" }).first().click();
  await page.getByRole("button", { name: "Yes", exact: true }).first().click({ timeout: 5000 }).catch(() => {});
  // The save must say so and show the balance it left (issue 7, Dec 15 2026).
  await page.getByText(/Payment of .* recorded \u00b7 balance now/).first().waitFor({ state: "visible", timeout: 8000 });
  await shot("guest-card-payment");
}, 30000);

// ---- Guest-card document: the sheet opens beside the card like the
// booking card's documents, and Close document really closes it (issue 14,
// Dec 15 2026 video). ----
await step("guest-card document", async () => {
  await page.getByRole("button", { name: "Invoice", exact: true }).first().click();
  await page.waitForTimeout(1200);
  // Runs 49566463782 + 49567327763 both timed out waiting for Close document
  // while the fail screenshot shows it plainly on screen, and the identical
  // selector passes on the booking card every run: say outright whether the
  // window stops responding after the guest-card document opens.
  try {
    const t0 = Date.now();
    await page.locator("body").innerText({ timeout: 3000 });
    console.log("DOC-OPEN: page responsive,", Date.now() - t0, "ms");
  } catch {
    console.log("DOC-OPEN: page did NOT respond within 3s; window frozen after the document opened");
    throw new Error("the window froze after the guest-card document opened");
  }
  // DOC-CLOSE probe finding (run 49586451246, push 7245a8b): the button is
  // in the DOM, visible at a real box, but aria-hidden="yes" (the Radix
  // drawer marks content outside its portal), so the role selector matched
  // 0 buttons. The DOM-text locator below bypasses the a11y tree.
  {
    const closers = page.locator("button", { hasText: "Close document" });
    const n = await closers.count();
    console.log("DOC-CLOSE: buttons matching \"Close document\":" , n);
    for (let i = 0; i < Math.min(n, 4); i++) {
      const b = closers.nth(i);
      const vis = await b.isVisible().catch((e) => "err " + String(e).slice(0, 60));
      const box = await b.boundingBox().catch(() => null);
      console.log("DOC-CLOSE[" + i + "] visible=" + vis + " box=" + JSON.stringify(box));
    }
    const raw = await page.evaluate(() => {
      const els = [...document.querySelectorAll("button")].filter((b) => (b.textContent || "").trim().toLowerCase().includes("close"));
      return els.map((b) => {
        const r = b.getBoundingClientRect();
        const cs = getComputedStyle(b);
        const inHidden = b.closest("[aria-hidden=\"true\"]");
        return (b.textContent || "").trim().slice(0, 24) + " rect=" + Math.round(r.width) + "x" + Math.round(r.height) + "@" + Math.round(r.x) + "," + Math.round(r.y) + " vis=" + cs.visibility + " disp=" + cs.display + " ariaHidden=" + (inHidden ? "yes" : "no");
      }).join(" || ");
    });
    console.log("DOC-CLOSE raw:", raw);
  }
  const closeDoc = page.locator("button", { hasText: "Close document" }).first();
  await closeDoc.waitFor({ state: "visible", timeout: 10000 });
  await shot("guest-card-invoice-panel");
  // Run 49590298627 (3adbc96): the locator now finds the button (count 1,
  // visible, real box) and the panel shot takes, but the step still burned
  // its 15s budget with the invoice still open. Pin whether the click is
  // intercepted by something above the button or the app ignores it.
  const hit = await page.evaluate(() => {
    const b = [...document.querySelectorAll("button")].find((x) => (x.textContent || "").includes("Close document"));
    if (!b) return "no button";
    const r = b.getBoundingClientRect();
    const el = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
    return el === b ? "the button itself" : (el ? el.tagName + "." + String(el.className).slice(0, 60) + " text=" + (el.textContent || "").trim().slice(0, 24) : "nothing");
  });
  console.log("DOC-HIT at the button centre:", hit);
  await closeDoc.click({ timeout: 3000 }).catch((e) => console.log("DOC-CLICK error:", String(e).split("\n")[0].slice(0, 140)));
  await page.waitForTimeout(600);
  if (!(await closeDoc.count())) {
    console.log("DOC-AFTER-CLICK: pane closed on click");
  } else {
    console.log("DOC-AFTER-CLICK: close button still in DOM:", await closeDoc.count());
    await closeDoc.click({ timeout: 3000, force: true }).catch((e) => console.log("DOC-CLICK force error:", String(e).split("\n")[0].slice(0, 140)));
    await page.waitForTimeout(600);
    console.log("DOC-AFTER-FORCE: close buttons still in DOM:", await closeDoc.count());
  }
  await closeDoc.waitFor({ state: "detached", timeout: 4000 });
  await shot("guest-card-invoice-closed");
  // Closing the document must NOT close the guest card behind it: the
  // outside-dismiss guard (holdOpen) is what keeps the card alive.
  const cardOpen = await page.locator("button", { hasText: "Bill" }).count();
  console.log("DOC-CARD-OPEN after close:", cardOpen);
  if (!cardOpen) throw new Error("DOC-CARD-CLOSED: closing the document also closed the guest card");
});

await step("guest-card extend stay", async () => {
  // Issue 9 (Benedict, Dec 14): the guest card gains an Extend stay action
  // with a date picker. The booking form defaults the stay to check-out
  // tomorrow, so the target is read off the panel's own "Current check-out"
  // line and the save must say so (issue 7's feedback rule). Hardcoding a
  // date broke the day the calendar moved (the 200a710 runs of Dec 16): the
  // app's guard silently refuses a check-out not after the current one, so
  // the fill matched the current date and no message ever came.
  await page.locator("button", { hasText: "Extend" }).first().click();
  const panelLine = await page.getByText(/Current check-out \d{4}-\d{2}-\d{2}/).first().innerText();
  const currentOut = (panelLine.match(/(\d{4}-\d{2}-\d{2})/) || [])[1];
  if (!currentOut) throw new Error(`the extend panel did not name the current check-out ("${panelLine.slice(0, 80)}")`);
  const newOut = new Date(new Date(`${currentOut}T12:00:00Z`).getTime() + 86400000).toISOString().slice(0, 10);
  const dateIn = page.locator('input[type="date"]').first();
  await dateIn.fill(newOut);
  await page.locator("button", { hasText: "Save new check-out" }).first().click();
  await page.getByText(`Check-out moved to ${newOut}`).waitFor({ state: "visible", timeout: 10000 });
  await shot("guest-card-extend-stay");
  // Close the guest card before the rack step: its open overlay intercepts
  // sidebar clicks, which timed out the rack check on 3874dfe (run
  // 49642922129). A test artifact, not the app; the card is the extend
  // step's own state, so the step closes it (two Escapes in case the
  // extend dialog is stacked on the card).
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
});

// ---- Rack: due-out amber, the checkout-time auto-close, then red ----
// Benedict's rack rule (Dec 15 video): a guest due out today sits YELLOW on
// the rack and the Due out today tile counts them; the auto-close sweep
// (every minute once the hotel's checkout time has passed) checks them out,
// and the stay then sits RED for the day while the room waits for
// housekeeping. The bar must never just vanish.
async function readBar(room) {
  const bar = page.locator(`tr[data-room-number="${room}"]`).getByText("CI Dueout", { exact: true }).first();
  if (!(await bar.count())) return "missing";
  const cls = (await bar.getAttribute("class")) ?? "";
  if (cls.includes("bg-room-reserved")) return "amber";
  if (cls.includes("bg-room-ooo")) return "red";
  return "other:" + cls.slice(0, 60);
}

async function bookDueOutGuest(room) {
  // Date discipline (Benedict, Dec 19 2026): the desk can no longer
  // backdate an arrival, so the due-out guest books as a walk-in for today
  // with a same-day check-out: a day-use stay, checked in the moment it
  // saves, and due out today all the same.
  await page.getByText("Bookings", { exact: true }).first().click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("walk_in");
  await fillField("Full name", "CI Dueout");
  await fillField("Phone", "08022223333");
  await fillField("Address", "1 CI Way, Gombe");
  await fillField("Check in", lagosToday);
  await fillField("Check out", lagosToday);
  await page.getByRole("button", { name: new RegExp(`${room} \\u00b7`) }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.waitForTimeout(1500);
  const body = await page.locator("body").innerText();
  if (!/Checked in/i.test(body)) throw new Error("the due-out guest did not check in");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByText("Room rack", { exact: true }).first().click();
  await page.waitForTimeout(900);
}

// ---- Benedict's correction items 4 and 5: the Administrator, the Manager
// and the Developer manage the restaurant and bar menu and the laundry
// services on the Administrator screen. The CI desk login is a Manager, so
// these steps prove the widened gate on the real exe: before Dec 16 only an
// Administrator could add a menu item. ----
// ---- Correction list #5 item 3: the reservation status history. A fresh
// reservation opens its history with Booked; marking the guest a no-show
// appends "Did not turn up" and frees the room's nights like a cancellation.
await step("reservation history: booked then no-show", async () => {
  const lagosTomorrowNs = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 86400000).toISOString().slice(0, 10);
  const lagosPlus2Ns = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 2 * 86400000).toISOString().slice(0, 10);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByText("Bookings", { exact: true }).first().click();
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("reservation");
  await fillField("Full name", "No-show CI");
  await fillField("Phone", "08033334444");
  await fillField("Address", "1 CI Way, Gombe");
  // Room 102: 103's nights are held by CI Future and Rack Arrival by the
  // time this step runs.
  await fillField("Check in", lagosTomorrowNs);
  await fillField("Check out", lagosPlus2Ns);
  await page.getByRole("button", { name: /102 ·/ }).first().click();
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.waitForTimeout(2000);
  // The save opens the booking's card; the history already reads Booked.
  await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
  // Date discipline (Benedict, Dec 19 2026): the walk moves the stay onto
  // today with the deliberate move allowance, because a no-show needs an
  // arrival on or before today.
  await page.getByRole("button", { name: "Move dates" }).first().click();
  await page.waitForTimeout(400);
  await page.locator('input[type="date"]').first().fill(lagosToday);
  await page.getByRole("button", { name: "Save new dates" }).first().click();
  await page.waitForTimeout(1500);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  if (!(await page.getByRole("button", { name: "Edit details" }).count())) {
    await page.getByText("Reservations", { exact: true }).first().click();
    await page.waitForTimeout(800);
    await page.keyboard.press("Escape");
    await page.waitForTimeout(500);
    await page.getByText("No-show CI", { exact: true }).first().click();
    await page.waitForTimeout(900);
    await page.getByRole("button", { name: "Edit details" }).first().waitFor({ state: "visible", timeout: 8000 });
  }
  let body = await page.locator("body").innerText();
  if (!/Reservation history/i.test(body)) throw new Error("the booking card does not show the reservation history");
  if (!/Booked/.test(body)) throw new Error("the fresh booking's history does not read Booked");
  if (!(await page.getByRole("button", { name: "Mark no-show" }).count()))
    throw new Error("the reserved card does not offer the Mark no-show button");
  await page.getByRole("button", { name: "Mark no-show" }).first().click();
  await page.waitForTimeout(400);
  await shot("no-show-confirm");
  await page.getByRole("button", { name: "Yes, mark no-show" }).first().click();
  await page.waitForTimeout(1200);
  body = await page.locator("body").innerText();
  if (!/Did not turn up/i.test(body)) throw new Error("the history does not record the no-show");
  await shot("no-show-history");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
}, 60000);

await step("menu prices control", async () => {
  await page.keyboard.press("Escape");
  await page.getByText("Administrator", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Restaurant and bar menu" }).first().waitFor({ state: "visible", timeout: 8000 });
  await fillField("Item", "Jollof rice CI");
  // Correction list #7 item 6: the category is a dropdown selection from
  // the standard list now, not free text.
  await page.locator("label", { hasText: "Menu category" }).first().locator("select").selectOption("Rice");
  await fillField("Price (naira)", "4000");
  await shot("menu-prices");
  await page.getByRole("button", { name: "Add item" }).first().click();
  await page.waitForTimeout(1200);
  await shot("menu-prices-added");
  const body = await page.locator("body").innerText();
  if (!/Jollof rice CI/.test(body))
    throw new Error("the added menu item does not appear in the Restaurant and bar menu list");
});

await step("laundry services control", async () => {
  await page.keyboard.press("Escape");
  await fillField("Laundry item", "Shirt CI");
  await fillField("Price per service", "500");
  await shot("laundry-prices");
  await page.getByRole("button", { name: "Add service" }).first().click();
  await page.waitForTimeout(1200);
  await shot("laundry-prices-added");
  const body = await page.locator("body").innerText();
  if (!/Shirt CI/.test(body))
    throw new Error("the added laundry service does not appear in the Laundry services list");
});

// ---- Correction list #5 item 7 (Benedict, Dec 17 2026), extended by
// correction list #7 items 3 and 4 (Benedict, Dec 18 2026): menu items
// carry quantities derived from the stock ledger minus everything sold; the
// manager adds stock on the Administrator screen, and every outlet manages
// its own stock inside its tab, the standalone Stock tab gone, so the
// issue out happens on the Restaurant tab with the movement history
// underneath. ----
await step("stock: quantities, stock in and issue out", async () => {
  await page.keyboard.press("Escape");
  const row = page.locator("tr", { hasText: "Jollof rice CI" }).first();
  await row.getByRole("button", { name: "Stock in" }).first().click();
  await fillField("Quantity", "20");
  await page.getByRole("button", { name: "Save", exact: true }).last().click();
  await waitRowContains(row, /(^|\D)20(\D|$)/);
  await page.getByText("Restaurant", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Restaurant", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(900);
  await shot("stock-quantities");
  const menuSection = page.locator("section", { hasText: "Restaurant menu" }).first();
  const stockRow = menuSection.locator("tr", { hasText: "Jollof rice CI" }).first();
  const beforeText = await stockRow.innerText();
  if (!/\b20\b/.test(beforeText))
    throw new Error("the Restaurant tab does not show the 20 units the ledger holds");
  await stockRow.getByRole("button", { name: "Issue out" }).first().click();
  await fillField("Quantity", "5");
  await page.getByRole("button", { name: "Save", exact: true }).last().click();
  await waitRowContains(stockRow, /(^|\D)15(\D|$)/);
  const body = await page.locator("body").innerText();
  if (!body.includes("Issued out") || !body.includes("New stock"))
    throw new Error("the movement history does not show the stock in and the issue out");
  await shot("stock-issued");
  // Correction list #7 item 7: the item editor carries the quantity, and
  // saving it posts a correction movement so the ledger stays the count's
  // single source.
  await stockRow.getByRole("button", { name: "Edit" }).first().click();
  await fillField("Quantity in store", "30");
  await page.getByRole("button", { name: "Save changes" }).first().click();
  await waitRowContains(stockRow, /(^|\D)30(\D|$)/);
  const bodyEditor = await page.locator("body").innerText();
  if (!bodyEditor.includes("Correction"))
    throw new Error("the editor's quantity change did not post a correction movement");
  await shot("stock-editor-quantity");
});

// ---- Benedict's correction item 6: the Restaurant, Bar and Laundry
// dashboards open from their own sidebar section for the higher-privilege
// roles; the CI desk login is a Manager, so this proves the gate. ----
await step("service dashboards", async () => {
  await page.keyboard.press("Escape");
  await page.getByText("Restaurant", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Restaurant", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(900);
  await shot("restaurant-dashboard");
  let body = await page.locator("body").innerText();
  if (!/Charges today/.test(body) || !/Charges this month/.test(body))
    throw new Error("the Restaurant dashboard does not show its today and month cards");
  await page.getByText("Bar", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Bar", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(700);
  await shot("bar-dashboard");
  await page.getByText("Laundry", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Laundry", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(900);
  await shot("laundry-dashboard");
  body = await page.locator("body").innerText();
  if (!/Shirt CI/.test(body))
    throw new Error("the Laundry dashboard does not list the services added on the Administrator screen");
});

// ---- Correction list #10 item 5 (Benedict, Dec 18 2026): each outlet's
// list lives in its own tab. While a module is switched off the
// Administrator keeps the list (the fallback Benedict allowed); the moment
// the module is on, its tab owns the list and the Administrator stops
// carrying it. The CI hotel runs with the modules off, so the walk first
// adds the items through the fallback, then signs in as the
// administrator, turns the Restaurant and Laundry modules on, and proves
// the handover to the tabs. ----
await step("module home: the tab owns the list once its module is on", async () => {
  await page.keyboard.press("Escape");
  await page.locator('button[title="Exit"]').first().click();
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
  await page.locator('input[autocomplete="username"]').first().fill("admin");
  await page.locator('input[type="password"]').first().fill("admin-ci-pass-1");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(1200);
  await page.getByRole("button", { name: "Settings", exact: true }).first().click();
  await page.getByRole("heading", { name: "Modules" }).first().waitFor({ state: "visible", timeout: 15000 });
  await page.locator("label", { hasText: "Restaurant" }).first().locator("input").first().check();
  await page.locator("label", { hasText: "Laundry" }).first().locator("input").first().check();
  await shot("module-home-switches");
  await page.getByRole("button", { name: "Save modules" }).first().click();
  await page.waitForTimeout(1500);
  // The Administrator drops the lists whose module is on...
  await page.getByText("Administrator", { exact: true }).first().click();
  await page.waitForTimeout(1000);
  await shot("module-home-admin");
  const adminBody = await page.locator("body").innerText();
  if (/Jollof rice CI/.test(adminBody))
    throw new Error("the Administrator still carries the restaurant menu after the Restaurant module turned on");
  if (/Laundry services/.test(adminBody))
    throw new Error("the Administrator still carries the laundry services after the Laundry module turned on");
  // ...and the tabs hold them.
  await page.getByText("Restaurant", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Restaurant", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(900);
  let body = await page.locator("body").innerText();
  if (!/Jollof rice CI/.test(body))
    throw new Error("the Restaurant tab does not carry the menu item after the module turned on");
  await page.getByText("Laundry", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Laundry", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(900);
  body = await page.locator("body").innerText();
  if (!/Shirt CI/.test(body))
    throw new Error("the Laundry tab does not carry the services after the module turned on");
  await shot("module-home-tabs");
  // Back to the manager session for the rest of the walk.
  await page.locator('button[title="Exit"]').first().click();
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
  await page.locator('input[autocomplete="username"]').first().fill("manager");
  await page.locator('input[type="password"]').first().fill("ci-pass-1");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(1000);
}, 90000);

// ---- Benedict's correction item 7: per-module licensing. Only the

// ---- Accounting: post an expenditure on the real exe and read it back in
// the month's list and the profit-and-loss statement. ----
await step("accounting expenditure", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1000);
  // Correction list #2 item 1: the Accounting tab must land on Reports, not
  // Expenditures; the Daily report tile being visible proves the landing.
  await page.getByRole("button", { name: "Daily report" }).first().waitFor({ state: "visible", timeout: 8000 });
  await shot("accounting-landing");
  await page.getByRole("button", { name: "Expenditures" }).first().click();
  await page.waitForTimeout(1000);
  // Correction list #2 item 5: the month navigator and the New expenditure
  // button share the tabs' visual row at any window width; the tab strip
  // scrolls inside itself instead of wrapping them onto a band below.
  const tabsBox = await page.getByRole("button", { name: "Expenditures" }).first().boundingBox();
  const monthBox = await page.locator('[aria-label="Next month"]').boundingBox();
  const newExpBox = await page.getByRole("button", { name: "New expenditure" }).first().boundingBox();
  if (!tabsBox || !monthBox || !newExpBox) throw new Error("accounting tab row boxes not found");
  if (Math.abs(tabsBox.y - monthBox.y) > 6 || Math.abs(tabsBox.y - newExpBox.y) > 6)
    throw new Error(`the month navigator and New expenditure button must sit on the tabs' row (tabs y=${Math.round(tabsBox.y)}, month y=${Math.round(monthBox.y)}, button y=${Math.round(newExpBox.y)})`);
  await page.getByRole("button", { name: "New expenditure" }).first().click();
  await page.getByText("Line items").first().waitFor({ state: "visible", timeout: 8000 });
  await fillField("Item", "Detergent");
  await fillField("Qty", "2");
  await fillField("Unit cost", "3500");
  await fillField("Description", "Detergent");
  await shot("accounting-form");
  await page.getByRole("button", { name: "Save expenditure" }).first().click();
  await page.waitForTimeout(1500);
  await shot("accounting-expenditure");
  const body = await page.locator("body").innerText();
  if (!/Detergent/.test(body)) throw new Error("the posted expenditure must appear in the month's list");
  if (!/\u20a67,000\.00/.test(body)) throw new Error("the month total must show 2 buckets at \u20a63,500");
  if (!/Incurred/i.test(body)) throw new Error("the expenditure ledger must show the incurred date column (audit stage 5)");
  await page.getByRole("button", { name: "Profit & loss" }).first().click();
  await page.waitForTimeout(1200);
  await shot("accounting-pnl-year");
  const pnlYearBody = await page.locator("body").innerText();
  if (!/Cash received/i.test(pnlYearBody)) throw new Error("the P&L year must show a card per month with the money the desk received");
  if (!/\u20a67,000\.00/.test(pnlYearBody)) throw new Error("the P&L cards must carry the month's expenditure");
  // Correction list #2 item 6: the year navigation sits beside the month
  // navigator in the tab row; the 'PROFIT & LOSS - 2026' heading row is gone.
  if (/LOSS\s*\u00b7\s*\d{4}/.test(pnlYearBody)) throw new Error("the P&L heading row must be gone; the year navigation now sits beside the month navigator in the tab row");
  const yearNextBox = await page.locator('[aria-label="Next year"]').boundingBox();
  const monthNextBox = await page.locator('[aria-label="Next month"]').boundingBox();
  if (!yearNextBox || !monthNextBox) throw new Error("the P&L year navigator must be visible beside the month navigator in the tab row");
  if (Math.abs(yearNextBox.y - monthNextBox.y) > 6) throw new Error(`the year navigator must share the month navigator's row (year y=${Math.round(yearNextBox.y)}, month y=${Math.round(monthNextBox.y)})`);
  // v1's month card opens that month's statement; the current month's card
  // carries the expenditure just posted.
  const pnlMonthName = new Date().toLocaleString("en-GB", { month: "long" });
  await page.locator("button", { hasText: pnlMonthName }).first().click();
  await page.waitForTimeout(1200);
  await shot("accounting-pnl");
  const pnlBody = await page.locator("body").innerText();
  if (!/Net revenue/i.test(pnlBody) || !/Profit/i.test(pnlBody)) throw new Error("the P&L statement must show net revenue and profit");
  if (!/of which VAT/i.test(pnlBody)) throw new Error("the P&L statement must show the VAT taken out of the room revenue (audit stage 4)");
  if (!/\u20a67,000\.00/.test(pnlBody)) throw new Error("the P&L must carry the month's expenditure");
  await page.getByRole("button", { name: "Close" }).first().click();
  await page.waitForTimeout(500);
});

// ---- Credit sales: the Accounting tab's Credit sales sub-tab posts a
// sale on credit to an organisation, then records a collection against it
// and the outstanding balance must drop accordingly. ----
await step("credit sales", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.waitForTimeout(1200);
  await page.getByRole("button", { name: "Credit sales" }).first().click();
  await page.waitForTimeout(1000);
  await shot("credit-sales-tab");
  await page.getByRole("button", { name: "New credit sale" }).first().click();
  await page.waitForTimeout(800);
  await fillField("Organisation", "Sunny Motors");
  await fillField("Amount", "5000");
  await shot("credit-sale-form");
  await page.getByRole("button", { name: "Save credit sale" }).first().click();
  await page.waitForTimeout(1400);
  await shot("credit-sales");
  const body = await page.locator("body").innerText();
  if (!/Sunny Motors/.test(body)) throw new Error("the posted credit sale must appear in the month's ledger");
  if (!/\u20a65,000\.00/.test(body)) throw new Error("the credit sale must carry its amount");
  await page.getByRole("button", { name: "Record collection" }).first().click();
  await page.waitForTimeout(800);
  await fillField("Amount", "2000");
  await shot("credit-collection-form");
  await page.getByRole("button", { name: "Save collection" }).first().click();
  await page.waitForTimeout(1400);
  await shot("credit-collections");
  const body2 = await page.locator("body").innerText();
  if (!/\u20a63,000\.00/.test(body2)) throw new Error("the outstanding balance must drop to 3,000 after the 2,000 collection");
});

// ---- Sales analysis: the Accounting tab's Sales analysis sub-tab lists
// the month's days; the day's card opens the full Daily Sales Analysis
// document with the guest rows, occupancy, revenue and payments
// reconciliation the day's business produced. ----
await step("sales analysis", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1000);
  await page.getByRole("button", { name: "Sales analysis" }).first().click();
  await page.waitForTimeout(1200);
  await shot("sales-days");
  const body = await page.locator("body").innerText();
  if (!/Revenue/i.test(body)) throw new Error("the day list must carry each day's revenue");
  // The newest day's card opens the document overlay.
  const card = page.locator("button", { hasText: /Revenue/ }).first();
  await card.click();
  await page.waitForTimeout(1200);
  await shot("sales-document");
  const doc = await page.locator("body").innerText();
  if (!/Daily Sales Analysis/i.test(doc)) throw new Error("the document must open titled Daily Sales Analysis");
  if (!/Occupancy/i.test(doc)) throw new Error("the document must show the occupancy block");
  if (!/Payments reconciliation/i.test(doc)) throw new Error("the document must show the payments reconciliation");
  if (!/Net income/i.test(doc)) throw new Error("the document must net the day's takings against its expenditure");
  if (!/of which VAT/i.test(doc)) throw new Error("the day document must show the VAT taken out of the room revenue (audit stage 4)");
  // Correction item 4: the revenue line is the GROSS charge the guest pays
  // (CI Guest's 20,000 night), never the net of VAT; the VAT sits on the
  // totals as "of which VAT 7.5%" (20,000 x 3/43 = 1,395.35).
  if (!/Room revenue\s*\u20a620,000\.00/.test(doc)) throw new Error("the document's room revenue must show the gross charge the guest pays, not the net of VAT (item 4)");
  if (!/of which VAT 7\.5%\s*\u20a61,395\.35/.test(doc)) throw new Error("of which VAT 7.5% must show the VAT extracted by division (20,000 x 3/43 = 1,395.35)");
  // Correction item 3: the document prints A4 landscape; the rule rides in
  // with the open document.
  const landscape = await page.evaluate(() =>
    Array.from(document.querySelectorAll("style")).some((s) => (s.textContent || "").includes("size: A4 landscape")));
  if (!landscape) throw new Error("the sales document must print A4 landscape (item 3)");
  await page.getByRole("button", { name: "Close" }).first().click();
  await page.waitForTimeout(500);
});

// ---- Correction rule 4: a VAT-exempt booking pays the net, 40/43 of the
// VAT-inclusive rate, rounded half up, per night (billing rule 7). ----
await step("vat exempt booking pays the net", async () => {
  const lagosPlus2 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 2 * 86400000).toISOString().slice(0, 10);
  const lagosPlus3 = new Date(new Date(`${lagosToday}T12:00:00Z`).getTime() + 3 * 86400000).toISOString().slice(0, 10);
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.waitForTimeout(600);
  await page.locator("select").first().selectOption("reservation");
  await fillField("Full name", "Exempt Guest");
  await fillField("Phone", "08055556666");
  await fillField("Address", "1 CI Way, Gombe");
  await fillField("Check in", lagosPlus2);
  await fillField("Check out", lagosPlus3);
  await page.getByRole("button", { name: /102 \u00b7/ }).first().click();
  await page.getByLabel("VAT exempt").first().check();
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Save booking" }).first().click();
  await page.waitForTimeout(2000);
  await shot("vat-exempt-booking");
  const body = await page.locator("body").innerText();
  // 20,000 gross -> 40/43 -> 18,604.65 net for the night.
  if (!/\u20a618,604\.65/.test(body)) throw new Error("the exempt booking's folio must charge the net, 18,604.65 of the 20,000 rate (40/43, rounded half up)");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
});

// ---- Accounting reports: v1's Daily, Monthly and Yearly deposit cards
// read back the payments the earlier steps recorded, with their totals. ----
await step("accounting reports", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Reports", exact: true }).first().click();
  await page.getByRole("button", { name: "Daily report" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1200);
  await shot("accounting-reports-daily");
  const daily = await page.locator("body").innerText();
  if (!/CI Guest/.test(daily)) throw new Error("the daily report must list the day's deposit guest");
  if (!/\u20a610,000\.00/.test(daily)) throw new Error("the daily report must carry the recorded deposit amount");
  // The tile label renders uppercase (CSS text-transform), so match it
  // case-insensitively; the 200a710 runs failed this line only on case.
  if (!/Total deposits/i.test(daily)) throw new Error("the daily report must show the Deposit/Payout/Balance totals");
  await page.getByRole("button", { name: "Monthly report" }).first().click();
  await page.waitForTimeout(1200);
  await shot("accounting-reports-monthly");
  const monthly = await page.locator("body").innerText();
  if (!/CI Guest/.test(monthly) || !/\u20a610,000\.00/.test(monthly)) throw new Error("the monthly report must carry the month's deposits");
  await page.getByRole("button", { name: "Yearly report" }).first().click();
  await page.waitForTimeout(1200);
  await shot("accounting-reports-yearly");
  const yearly = await page.locator("body").innerText();
  if (!/CI Guest/.test(yearly) || !/\u20a610,000\.00/.test(yearly)) throw new Error("the yearly report must carry the year's deposits");
});

// ---- Profit & loss: v1's P&L screen reads the year as month cards; the
// current month's card opens the statement, carrying the recorded deposits
// and the money the desk received net of refunds. ----
await step("profit and loss", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1000);
  await page.getByRole("button", { name: "Profit & loss" }).first().click();
  await page.waitForTimeout(1200);
  await shot("pnl-year");
  const pnlCardsBody = await page.locator("body").innerText();
  if (!/Cash received/i.test(pnlCardsBody)) throw new Error("the year must read as month cards with the money the desk received");
  // The walk records two December deposits (the booking's \u20a610,000 and the
  // guest card's \u20a65,000); the month card shows the aggregate, not each payment.
  if (!/\u20a615,000\.00/.test(pnlCardsBody)) throw new Error("the cards must carry the recorded deposits");
  const pnlMonth = new Date().toLocaleString("en-GB", { month: "long" });
  await page.locator("button", { hasText: pnlMonth }).first().click();
  await page.waitForTimeout(1200);
  await shot("pnl-statement");
  const pnlStmt = await page.locator("body").innerText();
  if (!/Net revenue/i.test(pnlStmt) || !/Profit/i.test(pnlStmt)) throw new Error("the statement must show net revenue and profit");
  if (!/Cash received/i.test(pnlStmt)) throw new Error("the statement must carry the money the desk received");
  await page.getByRole("button", { name: "Close" }).first().click();
  await page.waitForTimeout(500);
});

// ---- Subscription gating (correction item 2): the accounting books open
// only for months the subscription covers. The license is accepted during
// this run, so last year's months are all uncovered; clicking one of
// those cards shows the warning instead of the statement. ----
await step("subscription gating", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1000);
  await page.getByRole("button", { name: "Profit & loss" }).first().click();
  await page.waitForTimeout(1200);
  const lastYear = String(new Date().getFullYear() - 1);
  await page.getByRole("button", { name: "Previous year" }).first().click();
  await page.waitForTimeout(1200);
  const pnlMonth = new Date().toLocaleString("en-GB", { month: "long" });
  await page.locator("button", { hasText: pnlMonth }).first().click();
  await page.waitForTimeout(1200);
  await shot("pnl-uncovered-month");
  const gatingBody = await page.locator("body").innerText();
  if (!/subscription does not cover that month/i.test(gatingBody))
    throw new Error("clicking an uncovered month's card did not show the subscription warning");
  // The statement overlay carries the unique "Profit & loss statement"
  // kicker; "net revenue" also appears in the cards view's explainer line,
  // so a /Net revenue/i check over the whole body false-positived there
  // (59-fail, run 49813960601) even though the overlay never opened.
  if (/Profit & loss statement/i.test(gatingBody))
    throw new Error("the uncovered month's statement opened; it must stay closed");
  // The Close button exists only while the statement overlay is open; on
  // a locked month it correctly never appears, so this click must not
  // wait out the step budget (59-fail timeout, run 49820869254).
  await page.getByRole("button", { name: "Close" }).first().click({ timeout: 800 }).catch(() => {});
  await page.waitForTimeout(500);
});

// ---- KPIs: v1's KPIs screen, read from the ledgers: the daily occupancy
// column chart (correction list #2 item 7) beside the room-status pie, the
// month's bookings donut, the stat figures, and the ADR line across the
// year. ----
await step("kpis", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1000);
  await page.getByRole("button", { name: "KPIs" }).first().click();
  await page.waitForTimeout(1200);
  await shot("kpis");
  const kpisBody = await page.locator("body").innerText();
  // Correction list #2 item 7: the horizontal occupancy bar became a vertical
  // column chart of the daily occupancy rate over the last 30 days.
  if (!/Daily occupancy/i.test(kpisBody)) throw new Error("the KPIs must show the daily occupancy column chart");
  if (/Occupancy bar/i.test(kpisBody)) throw new Error("the old horizontal occupancy bar must be gone (item 7)");
  const occCols = await page.locator('svg[aria-label="Daily occupancy rate, last 30 days"] rect').count();
  if (occCols !== 30) throw new Error(`the daily occupancy chart must draw 30 day columns, found ${occCols}`);
  if (!/Room status/i.test(kpisBody)) throw new Error("the KPIs must show the room-status pie");
  if (!/Bookings by source/i.test(kpisBody)) throw new Error("the KPIs must show the month's bookings donut");
  if (!/Transactions/i.test(kpisBody)) throw new Error("the KPIs must show the month's transactions");
  if (!/Average daily rate/i.test(kpisBody)) throw new Error("the KPIs must show the ADR line by month");
});


// ---- Reconciliation: the ledgers re-counted beside the reports, so a
// wrong posting cannot sail through the books. ----
await step("reconciliation", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Reconciliation" }).first().click();
  await page.waitForTimeout(1200);
  await shot("reconciliation");
  const reconBody = await page.locator("body").innerText();
  if (!/Expenditure ledger vs the profit card/i.test(reconBody)) throw new Error("the reconciliation must show the expenditure check");
  if (!/Match/i.test(reconBody)) throw new Error("the reconciliation checks must read as matching on consistent books");
  if (!/Earned against received/i.test(reconBody)) throw new Error("the reconciliation must show the earned-vs-received bridge");
});

// ---- Administrator: the manager creates a staff account on the real exe
// and reads it back in the list. ----
await step("administrator staff account", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Administrator", exact: true }).first().click();
  await page.getByRole("heading", { name: "Administrator" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Add staff" }).first().click();
  await fillField("Full name", "Test Receptionist");
  await fillField("Username", "auditor1");
  await fillField("Password", "testpass1");
  await page.locator("select").last().selectOption("Reception");
  await shot("administrator-form");
  await page.getByRole("button", { name: "Save account" }).first().click();
  // A fixed 1200ms raced a slow save on a loaded runner (run 49828622468:
  // the fail shot shows the modal still open); wait for the modal to close.
  await page.getByRole("heading", { name: "Add staff" }).first().waitFor({ state: "hidden", timeout: 8000 });
  await page.waitForTimeout(400);
  await shot("administrator-added");
  const body = await page.locator("body").innerText();
  if (!/auditor1/.test(body)) throw new Error("the new staff account must appear in the list");
});

// ---- Organisation: the manager creates a corporate account, the New
// booking drawer offers it, and the card shows it. ----
await step("organisation corporate account", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Organisation", exact: true }).first().click();
  await page.getByRole("heading", { name: "Organisation" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Add organisation" }).first().click();
  await fillField("Name", "Test Corp");
  await fillField("Discount rate (%)", "10");
  await shot("organisation-form");
  await page.getByRole("button", { name: "Save", exact: true }).first().click();
  await page.getByRole("heading", { name: "Add organisation" }).first().waitFor({ state: "hidden", timeout: 8000 });
  await page.waitForTimeout(400);
  await shot("organisation-added");
  const body = await page.locator("body").innerText();
  if (!/Test Corp/.test(body)) throw new Error("the new corporate account must appear in the list");
});

await step("organisation booking dropdown", async () => {
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.getByRole("button", { name: "New booking" }).first().click();
  await page.getByLabel("Organisation").first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(600);
  const opts = await page.getByLabel("Organisation").first().locator("option").allInnerTexts();
  if (!opts.some(o => o.includes("Test Corp"))) throw new Error("the organisation dropdown must list the corporate account");
  await shot("organisation-booking-dropdown");
  await page.keyboard.press("Escape");
});

// ---- The Payments tab: the ledger lists the recorded payments with the
// day's tiles (Deposit + Payout = Balance, as v1's Transactions showed). ----
await step("payments tab", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Payments", exact: true }).first().click();
  await page.getByRole("heading", { name: "Payments" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1200);
  await shot("payments-ledger");
  const body = await page.locator("body").innerText();
  if (!/CI Guest/.test(body)) throw new Error("the ledger must list the recorded payments with their guests");
  if (!/\u20a610,000\.00/.test(body) || !/\u20a65,000\.00/.test(body)) throw new Error("the ledger must show each recorded payment's amount");
  if (!/Received by/i.test(body)) throw new Error("the ledger must show who received each payment");
});


// ---- The rack's legend + drag-hint row: it must wrap, never slide the
// date selector under the right-hand cards (Benedict's Dec 16 rack
// review, correction 3). ----
await step("rack: legend row stays inside the rack column", async () => {
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.getByText("Room rack", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.waitForTimeout(800);
  const read = await page.evaluate(() => {
    const sel = document.querySelector("section select");
    if (!sel) return null;
    const row = sel.parentElement;
    const section = sel.closest("section");
    const r = sel.getBoundingClientRect();
    const sec = section.getBoundingClientRect();
    return {
      selectInside: r.right <= sec.right + 1 && r.left >= sec.left - 1,
      rowScrolls: row.scrollWidth > row.clientWidth + 1,
      sectionScrolls: section.scrollWidth > section.clientWidth + 1
    };
  });
  if (!read) throw new Error("the rack date selector was not found on the page");
  if (!read.selectInside) throw new Error("the date selector sits outside the rack column: the legend row still overflows (screenshot rack-legend-overflow)");
  if (read.rowScrolls) throw new Error("the legend row scrolls horizontally instead of wrapping (screenshot rack-legend-overflow)");
  await shot("rack-legend-row");
});

await step("rack: due-out amber, auto-close, then red", async () => {
  let amberRoom = null;
  for (const room of ["102", "103"]) {
    await bookDueOutGuest(room);
    for (let i = 0; i < 40; i++) {
      const state = await readBar(room);
      if (state === "amber") { amberRoom = room; break; }
      if (state === "red") break;
      await sleep(250);
    }
    if (amberRoom) break;
    console.log(`rack: the auto-close closed the room ${room} guest before the amber read; retrying on the next room`);
  }
  if (!amberRoom) throw new Error("the due-out bar was never seen amber: the auto-close sweep kept closing the guest first");
  const tile = (await page.getByText("Due out today").locator("xpath=preceding-sibling::div[1]").innerText()).trim();
  if (tile !== "1") throw new Error(`the Due out today tile reads "${tile}", expected 1`);
  await shot("due-out-amber");
  // The sweep checks the guest out within its next minute tick, but only
  // after the hotel's checkout time has passed in Lagos (addendum 4.2, the
  // 12:00 rule; the CI hotel keeps the default 12:00). Before that hour the
  // amber hold IS the correct end state, so an early-morning run asserts
  // exactly that and the red transition is verified on runs after 12:00
  // (the 200a710 runs of Dec 16 started ~05:00 WAT and failed here only on
  // the clock). After the cutoff the bar must turn red and stay, and the
  // mark-clean chip must sit inside the room label, not overlap the cells.
  const lagosNow = new Date().toLocaleTimeString("en-GB", { timeZone: "Africa/Lagos", hour12: false }).slice(0, 5);
  if (lagosNow >= "12:00") {
    let redSeen = false;
    for (let i = 0; i < 300; i++) {
      if ((await readBar(amberRoom)) === "red") { redSeen = true; break; }
      await sleep(250);
    }
    if (!redSeen) throw new Error(`the bar never turned red after the auto-close (room ${amberRoom})`);
    const row = page.locator(`tr[data-room-number="${amberRoom}"]`);
    const chip = row.getByRole("button", { name: "mark clean" });
    if (!(await chip.count())) throw new Error("the mark-clean chip is missing after check-out");
    const chipBox = await chip.boundingBox();
    const cellBox = await row.locator("td").first().boundingBox();
    if (chipBox && cellBox && chipBox.x + chipBox.width > cellBox.x + cellBox.width + 2)
      throw new Error(`the mark-clean chip overflows the room label column (chip right ${(chipBox.x + chipBox.width).toFixed(0)} vs cell right ${(cellBox.x + cellBox.width).toFixed(0)})`);
    await shot("checked-out-red");
  } else {
    console.log(`rack: Lagos ${lagosNow} is before the hotel's 12:00 checkout time, so the auto-close correctly holds room ${amberRoom} amber; the red transition is verified on runs after 12:00`);
    await shot("due-out-held-amber");
  }
}, 120000);


// ---- Benedict's Dec 16 evening review, correction list #3: the sidebar
// scrollbar, the rack box height, the red out-of-order chip, and the memo
// column without the rates card. ----
await step("sidebar: the nav scrolls but shows no scrollbar", async () => {
  const read = await page.evaluate(() => {
    const nav = document.querySelector("nav.overflow-y-auto");
    if (!nav) return null;
    return { hidden: getComputedStyle(nav).scrollbarWidth === "none" };
  });
  if (!read) throw new Error("the sidebar nav scroller was not found");
  if (!read.hidden) throw new Error("the sidebar still shows its scrollbar strip (screenshot sidebar-scrollbar)");
  await shot("sidebar-no-scrollbar");
});

await step("rack: the grid hugs the room rows", async () => {
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.getByText("Room rack", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.waitForTimeout(800);
  const read = await page.evaluate(() => {
    const box = document.querySelector("section [data-rack-grid]");
    const rows = [...document.querySelectorAll("tr[data-room-number]")];
    if (!box || rows.length === 0) return null;
    const b = box.getBoundingClientRect();
    const last = rows[rows.length - 1].getBoundingClientRect();
    const hscroll = box.offsetHeight - box.clientHeight; // the horizontal scrollbar strip
    return { gap: b.bottom - hscroll - last.bottom, noVScroll: box.scrollHeight <= box.clientHeight + 2 };
  });
  if (!read) throw new Error("the rack grid or its rows were not found");
  if (read.gap > 6) throw new Error(`the rack box still runs ${read.gap.toFixed(0)}px of empty band past the last room row (screenshot rack-box-height)`);
  if (!read.noVScroll) throw new Error("the rack box hides overflow instead of hugging the rows");
  await shot("rack-hugs-rows");
});

await step("rack: the out-of-order chip is red, in front, and the row keeps its height", async () => {
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Rooms", exact: true }).first().click();
  await page.waitForTimeout(700);
  const oooBtn = page.getByRole("button", { name: "Out of order", exact: true }).first();
  if (!(await oooBtn.count())) throw new Error("no room card offers the Out of order action");
  const roomNum = await oooBtn.evaluate((b) => {
    let el = b;
    for (let i = 0; i < 8 && el; i++) {
      el = el.parentElement;
      if (el && String(el.className).includes("radius-card")) {
        const m = el.textContent.match(/(^|[^0-9])(1\d{2})([^0-9]|$)/);
        return m ? m[2] : "";
      }
    }
    return "";
  });
  if (!roomNum) throw new Error("could not read the room number of the card being marked out of order");
  await oooBtn.click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.getByText("Room rack", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.waitForTimeout(800);
  const read = await page.evaluate((roomNum) => {
    const rows = [...document.querySelectorAll("tr[data-room-number]")];
    const row = rows.find((r) => r.dataset.roomNumber === roomNum);
    if (!row) return { missing: true };
    const chip = [...row.querySelectorAll("span")].find((s) => s.textContent.trim() === "OOO");
    if (!chip) return { noChip: true };
    const cs = getComputedStyle(chip);
    const rgb = (cs.backgroundColor.match(/\d+/g) || []).map(Number);
    const chipBox = chip.getBoundingClientRect();
    const rowBox = row.getBoundingClientRect();
    const label = row.querySelector("td").getBoundingClientRect();
    return {
      redness: (rgb[0] || 0) - Math.max(rgb[1] || 0, rgb[2] || 0),
      inFront: cs.position === "absolute",
      overCells: chipBox.left >= label.right - 2,
      heights: rows.map((r) => r.getBoundingClientRect().height)
    };
  }, roomNum);
  if (read.missing) throw new Error(`room ${roomNum} vanished from the rack`);
  if (read.noChip) throw new Error(`the OOO chip is missing on room ${roomNum} after marking it out of order`);
  if (read.redness < 40) throw new Error(`the OOO chip is not red (redness ${read.redness})`);
  if (!read.inFront) throw new Error("the OOO chip sits in the row's flow instead of in front of it");
  if (!read.overCells) throw new Error("the OOO chip does not sit in front of the date cells");
  const hs = read.heights;
  if (Math.max(...hs) - Math.min(...hs) > 2) throw new Error(`marking the room out of order changed the row height (${Math.min(...hs).toFixed(1)}px to ${Math.max(...hs).toFixed(1)}px)`);
  await shot("rack-ooo-red");
  // Bring the room back in service: the chip must go and no row may move.
  await page.getByRole("button", { name: "Rooms", exact: true }).first().click();
  await page.waitForTimeout(700);
  const backBtn = page.locator('[class*="radius-card"]', { hasText: new RegExp("^\\s*" + roomNum) }).getByRole("button", { name: "Back in service" }).first();
  if (!(await backBtn.count())) throw new Error(`room ${roomNum} does not offer Back in service after being marked out of order`);
  await backBtn.click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.waitForTimeout(800);
  const after = await page.evaluate((roomNum) => {
    const rows = [...document.querySelectorAll("tr[data-room-number]")];
    const row = rows.find((r) => r.dataset.roomNumber === roomNum);
    return {
      chipGone: !row || ![...row.querySelectorAll("span")].some((s) => s.textContent.trim() === "OOO"),
      heights: rows.map((r) => r.getBoundingClientRect().height)
    };
  }, roomNum);
  if (!after.chipGone) throw new Error("the OOO chip is still shown after Back in service");
  const hs2 = after.heights;
  if (Math.max(...hs2) - Math.min(...hs2) > 2) throw new Error("bringing the room back in service changed the row heights");
  await shot("rack-ooo-restored");
}, 90000);

await step("rack: no rates card, the desk memo is fully on screen", async () => {
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.getByText("Room rack", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.waitForTimeout(800);
  const read = await page.evaluate(() => {
    const rates = [...document.querySelectorAll("div")].some((d) => d.children.length === 0 && d.textContent.trim() === "Rates · incl. VAT");
    const h = [...document.querySelectorAll("div")].find((d) => d.children.length === 0 && d.textContent.trim() === "Desk memo");
    if (!h) return null;
    const card = h.parentElement.parentElement.getBoundingClientRect();
    const list = h.parentElement.nextElementSibling ? h.parentElement.nextElementSibling.getBoundingClientRect() : null;
    return { rates, cardBottom: card.bottom, vh: window.innerHeight, listH: list ? list.height : 0 };
  });
  if (!read) throw new Error("the desk memo card was not found");
  if (read.rates) throw new Error("the rates card is still on the rack page");
  if (read.cardBottom > read.vh + 1) throw new Error(`the desk memo card still runs ${Math.round(read.cardBottom - read.vh)}px past the window bottom`);
  if (read.listH < 60) throw new Error(`the desk memo list area is only ${Math.round(read.listH)}px tall; the memo is still squeezed out of view`);
  await shot("rack-memo-visible");
});

await step("desk memo: new memos publish to the list, newest first", async () => {
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.getByText("Room rack", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "New memo", exact: true }).first().click();
  const pad = page.getByPlaceholder("Type the memo; it publishes when you save").first();
  await pad.waitFor({ timeout: 8000 });
  await pad.fill("CI memo: handover check");
  await page.getByRole("button", { name: "Save", exact: true }).last().click();
  await page.getByText("CI memo: handover check").first().waitFor({ timeout: 10000 });
  // Off the rack and back: the published entry keeps its place.
  await page.getByRole("button", { name: "Bookings", exact: true }).first().click();
  await page.waitForTimeout(700);
  await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
  await page.waitForTimeout(800);
  let body = await page.locator("body").innerText();
  if (!/CI memo: handover check/.test(body)) throw new Error("the desk memo did not keep the published entry across pages");
  // A second memo lands on top: the list reads newest first.
  await page.getByRole("button", { name: "New memo", exact: true }).first().click();
  const pad2 = page.getByPlaceholder("Type the memo; it publishes when you save").first();
  await pad2.waitFor({ timeout: 8000 });
  await pad2.fill("CI memo: second entry");
  await page.getByRole("button", { name: "Save", exact: true }).last().click();
  await page.waitForTimeout(900);
  const order = await page.evaluate(() => {
    const lines = [...document.querySelectorAll("p")].filter((p) => /CI memo:/.test(p.textContent ?? ""));
    return lines.map((p) => (p.textContent ?? "").trim());
  });
  if (order.length < 2) throw new Error(`the memo list shows ${order.length} entries; expected both`);
  if (!order[0].includes("second entry")) throw new Error(`the memo list is not newest first: ${JSON.stringify(order)}`);
  await shot("rack-memo-list");
});


// ---- Benedict's privilege map, verified on the real exe: the
// receptionist sees the desk through Payments and nothing above it; the
// manager signs back in and sees everything. ----
await step("reception privileges", async () => {
  await page.keyboard.press("Escape");
  await page.locator('button[title="Exit"]').first().click();
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
  await page.locator('input[autocomplete="username"]').first().fill("auditor1");
  await page.locator('input[type="password"]').first().fill("testpass1");
  await shot("reception-login");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(1200);
  await shot("reception-nav");
  const nav = await page.locator("aside").first().innerText();
  for (const hidden of ["Accounting", "Administrator", "Organisation", "Diagnostics"]) {
    if (new RegExp(`^\\s*${hidden}\\s*$`, "m").test(nav))
      throw new Error(`a receptionist must not see the ${hidden} tab`);
  }
  for (const shown of ["Room rack", "Payments"]) {
    if (!nav.includes(shown)) throw new Error(`a receptionist must still see the ${shown} tab`);
  }
}, 90000);

await step("manager returns", async () => {
  await page.locator('button[title="Exit"]').first().click();
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
  await page.locator('input[autocomplete="username"]').first().fill("manager");
  await page.locator('input[type="password"]').first().fill("ci-pass-1");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(1000);
  const nav = await page.locator("aside").first().innerText();
  if (!/^\s*Administrator\s*$/m.test(nav)) throw new Error("the manager must see the Administrator tab again");
  if (!/^\s*Accounting\s*$/m.test(nav)) throw new Error("the manager must see the Accounting tab");
  await shot("manager-returns");
}, 90000);

// ---- Benedict's refined map on the real exe: the manager opens
// Administration and sees staff plus hotel details, but no Rooms-and-rates
// section, and the hotel-details gear no longer sits on the sidebar. ----
await step("administrator map: manager sees staff and hotel details, never rooms or rates", async () => {
  await page.getByRole("button", { name: "Administrator" }).first().click();
  await page.getByText("Hotel details").first().waitFor({ timeout: 15000 });
  await page.waitForTimeout(400);
  await shot("administrator-manager-view");
  const gear = await page.locator('button[title^="Hotel details"]').count();
  if (gear !== 0) throw new Error(`the hotel-details gear still sits on the sidebar (${gear} found); it belongs under Administration now`);
  const roomsSection = await page.getByText("Rooms and rates").count();
  if (roomsSection !== 0) throw new Error("the manager can see the Rooms and rates section, but only the Administrator may add rooms or set rates");
  // The strict privilege order, on the real exe: the manager's role
  // dropdown must not even offer a role above their own.
  await page.getByRole("button", { name: "Add staff" }).first().click();
  await page.waitForTimeout(400);
  const options = await page.locator("select").first().locator("option").allInnerTexts();
  for (const above of ["Administrator", "Developer"]) {
    if (options.includes(above)) throw new Error(`a manager can pick ${above} in the staff role dropdown, but nobody assigns a privilege higher than their own`);
  }
  await page.getByRole("button", { name: "Close" }).first().click();
  await shot("administrator-manager-dropdown");
}, 60000);

// ---- Correction list #4 item 1, on the real exe: the housekeeping role
// works the task list and the room status marks and nothing else. The
// manager mints the account, the housekeeper signs in, sees the desk
// view-only, works the housekeeping tab without the management controls,
// and the room marks stay live. ----
await step("housekeeping role: task list and room marks, everything else view-only", async () => {
  let completedRoom = null;
  let restored = false;
  try {
    // Mint the account from the Administrator screen the manager is on.
    await page.getByRole("button", { name: "Add staff" }).first().click();
    await fillField("Full name", "Test Housekeeper");
    await fillField("Username", "housekeeper1");
    await fillField("Password", "hk-pass-1");
    await page.locator("select").last().selectOption("Housekeeping");
    await page.getByRole("button", { name: "Save account" }).first().click();
    await page.getByRole("heading", { name: "Add staff" }).first().waitFor({ state: "hidden", timeout: 8000 });
    await page.waitForTimeout(300);
    const listed = await page.locator("body").innerText();
    if (!/housekeeper1/.test(listed)) throw new Error("the minted housekeeping account must appear in the staff list");
    // Sign in as the housekeeper.
    await page.locator('button[title="Exit"]').first().click();
    await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
    await page.locator('input[autocomplete="username"]').first().fill("housekeeper1");
    await page.locator('input[type="password"]').first().fill("hk-pass-1");
    await page.getByRole("button", { name: "Sign in" }).first().click();
    await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
    await page.waitForTimeout(1000);
    await shot("housekeeping-nav");
    const nav = await page.locator("aside").first().innerText();
    for (const hidden of ["Accounting", "Administrator", "Organisation", "Diagnostics"]) {
      if (new RegExp(`^\\s*${hidden}\\s*$`, "m").test(nav))
        throw new Error(`a housekeeper must not see the ${hidden} tab`);
    }
    for (const shown of ["Room rack", "Housekeeping", "Payments"]) {
      if (!nav.includes(shown)) throw new Error(`a housekeeper must still see the ${shown} tab`);
    }
    // The housekeeping tab itself: the task list works, the management
    // controls are gone.
    await page.getByRole("button", { name: "Housekeeping", exact: true }).first().click();
    await page.getByText("Housekeeping", { exact: true }).first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(800);
    await shot("housekeeping-tab");
    const newTask = await page.getByRole("button", { name: "New task", exact: true }).count();
    if (newTask !== 0) throw new Error("the New task control must not appear on a housekeeper's housekeeping tab");
    const selects = await page.locator("select").count();
    if (selects !== 0) throw new Error(`the assignee dropdown must not appear on a housekeeper's housekeeping tab (${selects} select found)`);
    // Item 9 (Benedict's call, Dec 17 08:01 WAT): the housekeeper works task
    // completion on their own housekeeping tab, never the rack grid. The
    // marks-liveness assert is no longer parked: completing a clean task here
    // must flip the room's mark live, read from the desk's rack once the
    // manager session restores in the finally below.
    const workRow = page.locator("tbody tr", { has: page.getByRole("button", { name: "Complete" }) }).filter({ hasText: "Clean" }).first();
    if ((await workRow.count()) === 0) throw new Error("the housekeeping tab shows no pending clean task the housekeeper can complete");
    const workRoom = (await workRow.locator("td").first().innerText()).trim().split("\n")[0];
    await workRow.getByRole("button", { name: "Complete" }).click();
    await page.getByText("Done", { exact: true }).first().waitFor({ timeout: 8000 });
    completedRoom = workRoom;
    // Everywhere else the gate renders the screen view-only: interactive
    // controls refuse the pointer, the room status marks stay live.
    await page.getByRole("button", { name: "Room rack", exact: true }).first().click();
    await page.getByText("Room rack", { exact: true }).first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(800);
    await shot("housekeeping-rack-gate");
    const gate = await page.evaluate(() => {
      const main = document.querySelector("main");
      if (!main || !main.classList.contains("ro-gate")) return { gated: false };
      const btns = [...main.querySelectorAll("button")];
      const dead = btns.filter((b) => getComputedStyle(b).pointerEvents === "none").length;
      const live = btns.filter((b) => b.classList.contains("ro-allow") && getComputedStyle(b).pointerEvents === "auto");
      return { gated: true, dead, live: live.length, liveLabel: live.length ? live[0].textContent.trim() : null };
    });
    if (!gate.gated) throw new Error("the rack page on a housekeeping sign-in must render inside the view-only gate");
    if (gate.dead < 1) throw new Error("the view-only gate must disable at least one control on the rack page");
    // The marks-liveness assert lives in the finally below, on the desk's
    // rack, once the manager session restores (item 9: the housekeeper works
    // the tab, the desk reads the mark).
  } finally {
    // The steps after this one read from the desk: restore the manager
    // session even when this step fails, so one failure does not cascade.
    try {
      await page.locator('button[title="Exit"]').first().click();
      await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
      await page.locator('input[autocomplete="username"]').first().fill("manager");
      await page.locator('input[type="password"]').first().fill("ci-pass-1");
      await page.getByRole("button", { name: "Sign in" }).first().click();
      await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
      await page.waitForTimeout(800);
      await shot("housekeeping-manager-back");
      restored = true;
    } catch { /* best effort: the step's own failure is the one to report */ }
    if (restored && completedRoom) {
      await page.waitForTimeout(600);
      await shot("housekeeping-mark-live");
      const card = await page.locator("main .grid > div").filter({ has: page.getByText(completedRoom, { exact: true }) }).first().innerText();
      const flat = card.replace(/\s+/g, " ");
      if (!/available|ready/i.test(flat))
        throw new Error(`completing the clean task on the housekeeping tab left room ${completedRoom} reading "${flat.slice(0, 60)}" on the desk rack; the mark must go live (item 9)`);
      // The assign pool is the housekeeping staff only (item 9): on the
      // manager's own tab the dropdown lists no reception or service staff.
      await page.getByRole("button", { name: "Housekeeping", exact: true }).first().click();
      await page.getByText("Housekeeping", { exact: true }).first().waitFor({ timeout: 15000 });
      await page.waitForTimeout(600);
      await shot("housekeeping-assign-pool");
      const pool = (await page.locator("select").first().locator("option").allInnerTexts()).slice(1);
      if (pool.some(t => /Test Receptionist|Test Waiter|Test Bartender/i.test(t)))
        throw new Error(`the assign pool lists staff outside housekeeping: ${pool.join(", ")} (item 9)`);
      if (!pool.some(t => /Test Housekeeper/i.test(t)))
        throw new Error(`the assign pool is missing the housekeeping staff (got ${pool.join(", ") || "nothing"})`);
    }
  }
}, 120000);

// ---- Correction list #4 item 2, on the real exe: the service roles.
// The manager mints a waiter and a bartender, the bartender signs in and
// lands straight on the POS with only the POS tab, scoped to the Bar. ----
await step("service roles: bartender signs in on the POS, bar outlet only", async () => {
  try {
    // The housekeeping step's restore leaves the manager on the room rack;
    // Add staff lives on the Administrator screen.
    await page.getByRole("button", { name: "Administrator" }).first().click();
    await page.getByRole("heading", { name: "Licensing" }).first().waitFor({ state: "visible", timeout: 10000 });
    await page.getByRole("button", { name: "Add staff" }).first().click();
    await fillField("Full name", "Test Waiter");
    await fillField("Username", "waiter1");
    await fillField("Password", "waiter-pass-1");
    await page.locator("select").last().selectOption("Waiter");
    await page.getByRole("button", { name: "Save account" }).first().click();
    await page.getByRole("heading", { name: "Add staff" }).first().waitFor({ state: "hidden", timeout: 8000 });
    await page.waitForTimeout(300);
    await page.getByRole("button", { name: "Add staff" }).first().click();
    await fillField("Full name", "Test Bartender");
    await fillField("Username", "bartender1");
    await fillField("Password", "bar-pass-1");
    await page.locator("select").last().selectOption("Bartender");
    await page.getByRole("button", { name: "Save account" }).first().click();
    await page.getByRole("heading", { name: "Add staff" }).first().waitFor({ state: "hidden", timeout: 8000 });
    await page.waitForTimeout(300);
    const listed = await page.locator("body").innerText();
    if (!/bartender1/.test(listed)) throw new Error("the minted bartender account must appear in the staff list");
    // Sign in as the bartender: the POS is the only tab and the opening
    // screen.
    await page.locator('button[title="Exit"]').first().click();
    await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
    await page.locator('input[autocomplete="username"]').first().fill("bartender1");
    await page.locator('input[type="password"]').first().fill("bar-pass-1");
    await page.getByRole("button", { name: "Sign in" }).first().click();
    await page.getByText("POS").first().waitFor({ timeout: 30000 });
    await page.waitForTimeout(1000);
    await shot("service-roles-landing");
    const nav = await page.locator("aside").first().innerText();
    // Correction list #5 item 5: Payments is no longer hidden from the
    // outlets; it opens on their own scoped view. The desk-only tabs stay
    // hidden.
    for (const hidden of ["Room rack", "Housekeeping", "Accounting", "Administrator"]) {
      if (nav.includes(hidden)) throw new Error(`a bartender must not see the ${hidden} tab`);
    }
    if (!nav.includes("POS")) throw new Error("a bartender must see the POS tab");
    if (!nav.includes("Payments")) throw new Error("a bartender must see the Payments tab (correction list #5 item 5)");
    // The payment segment is the outlet's own view: the collected tile for
    // its division and no inbox switch.
    await page.getByRole("button", { name: "Payments", exact: true }).first().click();
    await page.waitForTimeout(900);
    const paysBody = await page.locator("body").innerText();
    if (!/Collected \(bar\)/i.test(paysBody)) throw new Error("the bartender's payment segment must show the bar's collected tile");
    if (await page.getByRole("button", { name: "Payment inbox", exact: true }).count() !== 0)
      throw new Error("a bartender must not see the payment inbox switch");
    await page.getByRole("button", { name: "POS", exact: true }).first().click();
    await page.waitForTimeout(500);
    const body = await page.locator("body").innerText();
    // The Bar outlet is the fixed scope: the bar label stands alone, no
    // restaurant switch exists to press.
    if (!/\bbar\b/i.test(body)) throw new Error("the bartender's POS must show the Bar outlet label");
    const restaurantSwitch = await page.getByRole("button", { name: "restaurant" }).count();
    if (restaurantSwitch !== 0) throw new Error("a bartender must have no restaurant switch on the POS");
    // Item 3: the session is the station — no desk surfaces anywhere.
    if (await page.getByRole("button", { name: "New booking", exact: true }).count() !== 0)
      throw new Error("a bartender must not see the New booking button");
    if (await page.getByRole("button", { name: /Search/ }).count() !== 0)
      throw new Error("a bartender must not see the search button in the sidebar");
  } finally {
    // The steps after this one read from the desk: restore the manager
    // session even when this step fails, so one failure does not cascade.
    try {
      await page.locator('button[title="Exit"]').first().click();
      await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
      await page.locator('input[autocomplete="username"]').first().fill("manager");
      await page.locator('input[type="password"]').first().fill("ci-pass-1");
      await page.getByRole("button", { name: "Sign in" }).first().click();
      await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
      await page.waitForTimeout(800);
      await shot("service-roles-manager-back");
    } catch { /* best effort: the step's own failure is the one to report */ }
  }
}, 90000);

// ---- Correction list #9 item 3, on the real exe: the service roles view
// their own outlets' menus and touch nothing. The bartender reads the bar's
// list, the waiter the restaurant's; no edit, no remove, no stock moves,
// and each one sees only its own outlet's tab. ----
await step("outlet menus: the service roles view the menu and touch nothing", async () => {
  try {
    // The bartender signs back in: the Bar tab is now theirs to view.
    await page.locator('button[title="Exit"]').first().click();
    await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
    await page.locator('input[autocomplete="username"]').first().fill("bartender1");
    await page.locator('input[type="password"]').first().fill("bar-pass-1");
    await page.getByRole("button", { name: "Sign in" }).first().click();
    await page.getByText("POS").first().waitFor({ timeout: 30000 });
    await page.waitForTimeout(800);
    let nav = await page.locator("aside").first().innerText();
    if (!nav.includes("Bar")) throw new Error("the bartender must now see the Bar tab (correction list #9 item 3)");
    for (const hidden of ["Restaurant", "Laundry"]) {
      if (nav.includes(hidden)) throw new Error(`a bartender must not see the ${hidden} tab`);
    }
    await page.getByRole("button", { name: "Bar", exact: true }).first().click();
    await page.getByText("Bar menu").first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(600);
    await shot("outlet-menus-bartender-view");
    const barBody = await page.locator("body").innerText();
    for (const banned of ["Stock in", "Issue out", "Add item"]) {
      if (barBody.includes(banned)) throw new Error(`the bartender's bar view must not offer ${banned}`);
    }
    const barEdits = await page.getByRole("button", { name: "Edit", exact: true }).count();
    if (barEdits !== 0) throw new Error("the bartender must see no Edit buttons on the bar menu");
    const barRemoves = await page.getByRole("button", { name: "Remove", exact: true }).count();
    if (barRemoves !== 0) throw new Error("the bartender must see no Remove buttons on the bar menu");
    // The waiter signs in: the Restaurant tab, its menu visible, nothing to touch.
    await page.locator('button[title="Exit"]').first().click();
    await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
    await page.locator('input[autocomplete="username"]').first().fill("waiter1");
    await page.locator('input[type="password"]').first().fill("waiter-pass-1");
    await page.getByRole("button", { name: "Sign in" }).first().click();
    await page.getByText("POS").first().waitFor({ timeout: 30000 });
    await page.waitForTimeout(800);
    nav = await page.locator("aside").first().innerText();
    if (!nav.includes("Restaurant")) throw new Error("the waiter must now see the Restaurant tab (correction list #9 item 3)");
    for (const hidden of ["Bar", "Laundry"]) {
      if (nav.includes(hidden)) throw new Error(`a waiter must not see the ${hidden} tab`);
    }
    await page.getByRole("button", { name: "Restaurant", exact: true }).first().click();
    await page.getByText("Restaurant menu").first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(600);
    await shot("outlet-menus-waiter-view");
    const restBody = await page.locator("body").innerText();
    if (!restBody.includes("Jollof rice CI")) throw new Error("the waiter's restaurant menu view must list the real items");
    for (const banned of ["Stock in", "Issue out", "Add item"]) {
      if (restBody.includes(banned)) throw new Error(`the waiter's restaurant view must not offer ${banned}`);
    }
    const restEdits = await page.getByRole("button", { name: "Edit", exact: true }).count();
    if (restEdits !== 0) throw new Error("the waiter must see no Edit buttons on the restaurant menu");
    const restRemoves = await page.getByRole("button", { name: "Remove", exact: true }).count();
    if (restRemoves !== 0) throw new Error("the waiter must see no Remove buttons on the restaurant menu");
  } finally {
    // The steps after this one read from the desk: restore the manager
    // session even when this step fails, so one failure does not cascade.
    try {
      await page.locator('button[title="Exit"]').first().click();
      await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
      await page.locator('input[autocomplete="username"]').first().fill("manager");
      await page.locator('input[type="password"]').first().fill("ci-pass-1");
      await page.getByRole("button", { name: "Sign in" }).first().click();
      await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
      await page.waitForTimeout(800);
      await shot("outlet-menus-manager-back");
    } catch { /* best effort: the step's own failure is the one to report */ }
  }
}, 120000);

// ---- The last-day grace notice (correction item 2; v1's
// ShowGracePeriodNotice): a license expiring today pops the renewal
// warning on the Accounting section. ----
const graceCode = `MS2:accounting:${lagosToday}:${crypto.createHmac("sha256", "macsuite-v2-license-key-2026").update(`MS2:accounting:${lagosToday}`).digest("hex").slice(0, 32)}`;
await step("subscription grace notice", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Administrator" }).first().click();
  await page.getByRole("heading", { name: "Licensing" }).first().waitFor({ state: "visible", timeout: 10000 });
  await page.waitForTimeout(400);
  await fillField("License code", graceCode);
  await page.getByRole("button", { name: "Activate license" }).first().click();
  let activated = "";
  for (let i = 0; i < 16; i++) {
    await page.waitForTimeout(500);
    activated = await page.locator("body").innerText();
    if (/License activated/i.test(activated)) break;
  }
  if (!/License activated/i.test(activated))
    throw new Error("the last-day license code was not accepted");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByRole("heading", { name: "Accounting" }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(1200);
  await shot("subscription-grace-notice");
  const body = await page.locator("body").innerText();
  if (!/ends today/i.test(body) || !/Renew it/i.test(body))
    throw new Error("the last-day grace notice did not appear on the Accounting section");
}, 60000);


// ---- POS (stage 1, Benedict's go-ahead Dec 16 2026): the real exe opens a
// walk-in docket, merges items, discounts, saves, takes payment, prints the
// receipt, posts a room-service order to the checked-in guest's bill, and
// lists everything on Records. ----
let recordsDocketNo = "";

await step("POS: opens with the new-order form", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "POS", exact: true }).first().click();
  await page.getByText("New order").first().waitFor({ timeout: 8000 });
  await page.waitForTimeout(600);
  await shot("pos-screen");
});

await step("POS: walk-in docket opens with an automatic number", async () => {
  await page.getByRole("button", { name: "Open docket" }).first().click();
  let body = "";
  for (let i = 0; i < 16; i++) {
    await page.waitForTimeout(500);
    body = await page.locator("body").innerText();
    if (/POS-\d{4}-\d{3}/.test(body)) break;
  }
  if (!/POS-\d{4}-\d{3}/.test(body)) throw new Error("the automatic docket number POS-YYMM-NNN did not appear");
  await shot("pos-walkin-docket");
});

// ---- Correction list #5 item 6: the categorized order picker. Category
// chips filter the menu, the search box searches every item, and Products
// lists everything regardless of category. ----
await step("POS: the picker groups by menu category and searches", async () => {
  if (!(await page.getByRole("button", { name: "Products", exact: true }).count()))
    throw new Error("the POS picker does not show the Products chip");
  if (!(await page.getByRole("button", { name: "Rice", exact: true }).count()))
    throw new Error("the POS picker does not show the Rice category set on the menu");
  await page.getByRole("button", { name: "Rice", exact: true }).first().click();
  await page.waitForTimeout(300);
  if (!(await page.getByRole("button", { name: /Jollof rice/ }).count()))
    throw new Error("the Rice category does not list the Jollof rice item");
  await page.getByRole("button", { name: "Products", exact: true }).first().click();
  await page.waitForTimeout(300);
  const search = page.getByLabel("Search menu items");
  await search.fill("zzzz");
  await page.waitForTimeout(400);
  let body = await page.locator("body").innerText();
  if (!/No items match/.test(body)) throw new Error("a nonsense search did not empty the grid");
  await search.fill("Jollof");
  await page.waitForTimeout(400);
  if (!(await page.getByRole("button", { name: /Jollof rice/ }).count()))
    throw new Error("searching Jollof did not surface the item");
  await search.fill("");
  await page.waitForTimeout(300);
  await shot("pos-picker");
});

await step("POS: items merge, the discount derives, the save confirms", async () => {
  let chips = 0;
  for (let i = 0; i < 16; i++) {
    await page.waitForTimeout(500);
    chips = await page.getByRole("button", { name: /Jollof rice/ }).count();
    if (chips) break;
  }
  if (!chips) throw new Error("the POS menu does not show the Jollof rice item added earlier");
  const chip = page.getByRole("button", { name: /Jollof rice/ }).first();
  await chip.click();
  await page.waitForTimeout(500);
  await chip.click();
  await page.waitForTimeout(500);
  // Two taps of the same item merge into one line of qty 2: 2 x 4,000 = 8,000.
  let body = await page.locator("body").innerText();
  if (!/₦8,000\.00/.test(body)) throw new Error("two taps of the same item did not merge into ₦8,000");
  await page.locator('input[type="number"]').first().fill("10");
  await page.getByRole("button", { name: "Apply", exact: true }).first().click();
  await page.waitForTimeout(500);
  body = await page.locator("body").innerText();
  if (!/₦7,200\.00/.test(body)) throw new Error("a 10% discount on ₦8,000 did not give ₦7,200");
  await shot("pos-discount");
  await page.getByRole("button", { name: "Save", exact: true }).first().click();
  await page.waitForTimeout(1000);
  body = await page.locator("body").innerText();
  if (!/Docket POS-\d{4}-\d{3} saved/.test(body)) throw new Error("the save confirmation did not appear");
  await shot("pos-saved");
});

await step("POS: payment settles the docket", async () => {
  try {
    await page.getByRole("button", { name: "Payment", exact: true }).first().click();
    await page.waitForTimeout(600);
    const amt = await page.locator('input[type="number"]').last().inputValue();
    if (amt !== "7200.00") throw new Error(`the payment drawer should prefill the ₦7,200.00 due; it shows "${amt}"`);
    await page.locator("select").last().selectOption("pos"); // Method: Point of Sale
    await shot("pos-payment-drawer");
    await page.getByRole("button", { name: "Record payment" }).first().click();
    await page.waitForTimeout(1000);
    const body = await page.locator("body").innerText();
    if (!/fully paid/.test(body)) throw new Error("the docket did not report fully paid after the payment");
    await shot("pos-paid");
  } finally {
    // Leave the take-payment drawer closed even when the step fails, so one
    // failure does not block every later step's first click.
    try {
      const cancel = page.getByRole("button", { name: "Cancel", exact: true }).first();
      if (await cancel.count()) await cancel.click({ timeout: 2000 });
    } catch { /* best effort */ }
    await page.keyboard.press("Escape");
    await page.waitForTimeout(400);
  }
});

await step("POS: the receipt sheet carries the receipt number", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "Receipt", exact: true }).first().click();
  await page.waitForTimeout(800);
  const body = await page.locator("body").innerText();
  if (!/Sales Receipt/.test(body)) throw new Error("the receipt sheet did not open");
  if (!/RCP-\d{4}-\d{3}/.test(body)) throw new Error("the receipt number RCP-YYMM-NNN is not on the sheet");
  if (!/₦7,200\.00/.test(body)) throw new Error("the receipt total is not ₦7,200");
  await shot("pos-receipt");
  await page.getByRole("button", { name: "Close" }).first().click();
  await page.waitForTimeout(500);
});

await step("POS: a room-service docket posts to the guest's bill", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: "In-house guest" }).first().click();
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Room service" }).first().click();
  await page.waitForTimeout(300);
  await page.locator("select").first().selectOption({ index: 1 });
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "Open docket" }).first().click();
  await page.waitForTimeout(900);
  let body = await page.locator("body").innerText();
  if (!/CI Guest/.test(body)) throw new Error("the in-house docket does not name the checked-in guest");
  await page.getByRole("button", { name: /Jollof rice/ }).first().click();
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "Save", exact: true }).first().click();
  await page.waitForTimeout(1000);
  body = await page.locator("body").innerText();
  if (!/posts to CI Guest's bill/.test(body)) throw new Error("saving the room-service docket did not confirm the folio posting");
  await shot("pos-inhouse-posted");
});

await step("POS: records list the dockets and the payments", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  await page.getByRole("button", { name: /records/i }).first().click();
  await page.waitForTimeout(1000);
  const body = await page.locator("body").innerText();
  if (!/POS-\d{4}-\d{3}/.test(body)) throw new Error("the records tab lists no dockets");
  if (!/Point of Sale/.test(body)) throw new Error("the payments table does not show the recorded payment");
  recordsDocketNo = body.match(/POS-\d{4}-\d{3}/)[0];
  await shot("pos-records");
});

// ---- Correction list #7 item 9 (Benedict, Dec 18 2026): the point of sale
// cannot order past the available count. The stock step left Jollof rice CI
// at 30; the paid walk-in docket took two and the room service one took
// one, so 27 pieces remain here. The step orders the docket up to exactly
// those 27, hits Benedict's refusal on the 28th, then removes the line and
// orders again to prove the pieces came straight back. ----
// 60s budget (run 50238975476): the +1 loop needs 28 clicks and outran
// the default 15s step budget, timing the step out before the refusal.
await step("POS: ordering past the available count is refused, trimming gives it back", async () => {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  // The records step before this one leaves the POS records view; press
  // the order tab explicitly instead of trusting Escape to land back on
  // the new-order form (run 50251922097: the New order wait timed out).
  await page.getByRole("button", { name: "order", exact: true }).first().click();
  await page.waitForTimeout(600);
  await page.getByText("New order").first().waitFor({ timeout: 8000 });
  await page.getByRole("button", { name: "Open docket" }).first().click();
  let body = "";
  for (let i = 0; i < 16; i++) {
    await page.waitForTimeout(500);
    body = await page.locator("body").innerText();
    if (/POS-\d{4}-\d{3}/.test(body)) break;
  }
  const chip = page.getByRole("button", { name: /Jollof rice/ }).first();
  if (!(await chip.count())) throw new Error("the POS menu does not show the Jollof rice item for the quantity gate");
  await chip.click();
  await page.waitForTimeout(600);
  // Raise the line one piece at a time until the gate refuses the 28th.
  let refused = "";
  for (let i = 0; i < 40; i++) {
    await page.getByRole("button", { name: "+", exact: true }).first().click();
    await page.waitForTimeout(150);
    const banner = page.getByText(/This quantity is just \d+ pieces, so you cannot add up to this amount/);
    if (await banner.count()) {
      refused = (await banner.first().innerText()).trim();
      break;
    }
  }
  if (!refused) throw new Error("ordering past the available count never showed Benedict's refusal message");
  if (!/just 0 pieces/.test(refused)) throw new Error(`the refusal named the wrong remainder: "${refused}"`);
  await shot("pos-qty-blocked");
  // Removing the line releases the pieces; the same item orders again.
  await page.getByRole("button", { name: "Remove", exact: true }).first().click();
  await page.waitForTimeout(800);
  await chip.click();
  await page.waitForTimeout(800);
  const after = await page.locator("body").innerText();
  if (/This quantity is just/.test(after))
    throw new Error("the released stock did not let the item be ordered again");
  if (!/₦4,000\.00/.test(after))
    throw new Error("the re-added line did not land on the docket");
  await shot("pos-qty-release");
  // Leave the docket empty: the released pieces must read the same on the
  // next step's chip, and an unsaved line would hold stock on its own.
  await page.getByRole("button", { name: "Remove", exact: true }).first().click();
  await page.waitForTimeout(600);
}, 60000);


// ---- Correction list #8 items 3 and 4: the menu panel and the POS read
// ONE stock figure. A line the order dropped must give its pieces back on
// the Restaurant tab too, not only on the POS chip: the two screens must
// agree to the piece after every save, void and removal. ----
await step("stock: the menu panel agrees with the POS after a deletion", async () => {
  await page.getByText("Restaurant", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Restaurant", exact: true }).first().waitFor({ state: "visible", timeout: 8000 });
  await page.waitForTimeout(800);
  const row = page.locator("tr", { hasText: "Jollof rice" }).first();
  if (!(await row.count())) throw new Error("the Restaurant tab does not list the Jollof rice item");
  const cell = row.locator("td", { hasText: "Stock in" }).first();
  const menuQty = Number.parseInt((await cell.locator("span").first().innerText()).trim(), 10);
  if (!Number.isInteger(menuQty) || menuQty <= 0)
    throw new Error(`the Restaurant tab shows no usable Jollof rice count (${menuQty}); the released pieces never landed on the menu (screenshot stock-menu-pos-agree)`);
  await page.getByRole("button", { name: "POS", exact: true }).first().click();
  await page.waitForTimeout(800);
  // The item grid only renders inside an open docket (the records-separated
  // step proved that on the bar), and the pos-qty step leaves one open, so
  // reuse it when it is there and start a fresh one when it is not.
  let posBody = await page.locator("body").innerText();
  if (!/POS-\d{4}-\d{3}/.test(posBody)) {
    await page.getByText("New order").first().waitFor({ timeout: 8000 });
    await page.getByRole("button", { name: "Open docket" }).first().click();
    for (let i = 0; i < 16; i++) {
      await page.waitForTimeout(500);
      posBody = await page.locator("body").innerText();
      if (/POS-\d{4}-\d{3}/.test(posBody)) break;
    }
  }
  const chip = page.getByRole("button", { name: /Jollof rice/ }).first();
  if (!(await chip.count())) throw new Error(`the POS does not show the Jollof rice item (page: ${posBody.replace(/\s+/g, " ").slice(0, 200)})`);
  const chipText = await chip.innerText();
  const m = chipText.match(/(\d+)\s+in stock/);
  if (!m) throw new Error(`the POS chip shows no stock count for Jollof rice ("${chipText.trim()}")`);
  const posQty = Number.parseInt(m[1], 10);
  if (posQty !== menuQty)
    throw new Error(`the menu and the POS disagree on Jollof rice after the deletions: menu ${menuQty}, POS ${posQty} (screenshot stock-menu-pos-agree)`);
  await shot("stock-menu-pos-agree");
});


// ---- Correction list #4 item 4, on the real exe: the records stay inside
// the outlet. The manager seeds a bar item and a paid bar docket, then the
// bartender's Records list the bar's rows only: the restaurant docket and
// its payments never appear, and the items grid carries the bar's items
// only. ----
await step("records separated: the bartender sees only the bar's records", async () => {
  try {
    // The manager adds a bar item on the Bar tab's own menu panel. Since
    // the tab-owned lists push (df166d0, correction list #10 item 5), the
    // Administrator keeps a menu list only while its module is off, so the
    // item is added where the bar's menu now lives.
    await page.keyboard.press("Escape");
    await page.waitForTimeout(400);
    await page.getByRole("button", { name: "Bar", exact: true }).first().click();
    await page.getByRole("heading", { name: "Bar menu" }).first().waitFor({ state: "visible", timeout: 8000 });
    await fillField("Item", "Star lager");
    await fillField("Price (naira)", "1200");
    await page.getByRole("button", { name: "Add item" }).first().click();
    await page.waitForTimeout(1200);
    let body = await page.locator("body").innerText();
    if (!/Star lager/.test(body)) throw new Error("the bar item did not appear in the Bar tab's menu list");
    // The manager opens and pays a bar docket on the POS.
    await page.getByRole("button", { name: "POS", exact: true }).first().click();
    await page.getByText("New order").first().waitFor({ timeout: 8000 });
    await page.getByRole("button", { name: "bar", exact: true }).first().click();
    await page.waitForTimeout(600);
    await page.getByRole("button", { name: "Open docket" }).first().click();
    await page.waitForTimeout(900);
    const chip = page.getByRole("button", { name: /Star lager/ }).first();
    if (!(await chip.count())) throw new Error("the bar outlet's menu does not show the Star lager item");
    await chip.click();
    await page.waitForTimeout(500);
    await page.getByRole("button", { name: "Save", exact: true }).first().click();
    await page.waitForTimeout(1000);
    body = await page.locator("body").innerText();
    const saved = body.match(/Docket (POS-\d{4}-\d{3}) saved/);
    if (!saved) throw new Error("the bar docket did not save with its number");
    const barDocketNo = saved[1];
    await page.getByRole("button", { name: "Payment", exact: true }).first().click();
    await page.waitForTimeout(600);
    await page.locator("select").last().selectOption("pos");
    await page.getByRole("button", { name: "Record payment" }).first().click();
    await page.waitForTimeout(1000);
    body = await page.locator("body").innerText();
    if (!/fully paid/.test(body)) throw new Error("the bar docket did not report fully paid");
    // The bartender's records: the bar's rows only.
    await page.locator('button[title="Exit"]').first().click();
    await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
    await page.locator('input[autocomplete="username"]').first().fill("bartender1");
    await page.locator('input[type="password"]').first().fill("bar-pass-1");
    await page.getByRole("button", { name: "Sign in" }).first().click();
    await page.getByText("POS").first().waitFor({ timeout: 30000 });
    await page.waitForTimeout(1000);
    // The bartender's Records first, while only the manager's paid bar docket
    // exists: the bar's rows only.
    await page.getByRole("button", { name: /records/i }).first().click();
    await page.waitForTimeout(1000);
    body = await page.locator("body").innerText();
    if (!body.includes(barDocketNo)) throw new Error(`the bartender's records do not list the bar docket ${barDocketNo}`);
    if (recordsDocketNo && body.includes(recordsDocketNo)) throw new Error(`the bartender's records leak the restaurant docket ${recordsDocketNo}`);
    if (!/Point of Sale/.test(body)) throw new Error("the bartender's records do not show the bar's payment");
    const docketRows = await page.locator("table:visible").first().locator("tbody tr").count();
    if (docketRows !== 1) throw new Error(`the bartender's records should list exactly the bar's 1 docket, shows ${docketRows}`);
    await shot("records-separated-bartender-records");
    // The item grid only renders inside an open docket, so open one on the
    // bar outlet and check the menu carries the bar's item and not the
    // restaurant's.
    await page.getByRole("button", { name: "order", exact: true }).first().click();
    await page.waitForTimeout(600);
    await page.getByRole("button", { name: "Open docket" }).first().click();
    let grid = "";
    for (let i = 0; i < 16; i++) {
      await page.waitForTimeout(500);
      grid = await page.locator("body").innerText();
      if (/Star lager/.test(grid)) break;
    }
    if (!/Star lager/.test(grid)) throw new Error("the bartender's item grid does not show the bar item");
    if (/Jollof rice CI/.test(grid)) throw new Error("the bartender's item grid shows the restaurant's item");
    await shot("records-separated-bartender");
  } finally {
    // Leave the desk signed back in even when this step fails, so one
    // failure does not cascade.
    try {
      await page.locator('button[title="Exit"]').first().click();
      await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
      await page.locator('input[autocomplete="username"]').first().fill("manager");
      await page.locator('input[type="password"]').first().fill("ci-pass-1");
      await page.getByRole("button", { name: "Sign in" }).first().click();
      await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
      await page.waitForTimeout(800);
      await shot("records-separated-manager-back");
    } catch { /* best effort: the step's own failure is the one to report */ }
  }
}, 120000);

// ---- Item 11 stage 2: the daily sales analysis and the daily stock
// analysis open in Accounting and the stock entry writes through on the
// real exe. The screens are asserted on their structure, never on
// figures: this run's database has no receipts, so the sales analysis
// shows its empty state and the stock analysis reads the seeded menu.
await step("reports: daily sales and stock analysis open and the stock entry writes through", async () => {
  // Correction item 11 (test-side fix, delegated Dec 17): the service-role
  // steps restore the manager on a best-effort basis; this step signs back
  // in as the manager itself so it never rides on a bartender session.
  try { await page.locator('button[title="Exit"]').first().click({ timeout: 5000 }); } catch { /* may already be on the sign-in screen */ }
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
  await page.locator('input[autocomplete="username"]').first().fill("manager");
  await page.locator('input[type="password"]').first().fill("ci-pass-1");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(400);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Accounting", exact: true }).first().click();
  await page.getByText("POS sales", { exact: true }).first().click();
  await page.getByText("Receipt No", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.getByText("No receipts for this day.", { exact: true }).first().waitFor({ timeout: 5000 });
  await page.getByRole("button", { name: "Open document" }).first().click();
  await page.getByText("Daily Sales Analysis — Restaurant", { exact: true }).first().waitFor({ timeout: 8000 });
  await page.getByText("Payments reconciliation", { exact: true }).first().waitFor({ timeout: 5000 });
  await shot("daily-sales-analysis-doc");
  await page.getByRole("button", { name: "Close" }).first().click();
  await page.getByText("Stock analysis", { exact: true }).first().click();
  await page.getByText("Opening Stock", { exact: true }).first().waitFor({ timeout: 8000 });
  // Correction list #8 item 2: the analysis reads only. The stock entry
  // form left this screen; recording stock lives in the outlet tabs.
  const analysisBody = await page.locator("body").innerText();
  if (/Record a stock entry|Record entry/i.test(analysisBody))
    throw new Error("the stock analysis still carries a stock entry form; analysis must read only (screenshot daily-stock-analysis)");
  await page.getByText("Movements this day", { exact: true }).first().waitFor({ timeout: 8000 });
  await shot("daily-stock-analysis");
}, 60000);

// ---- LAN host mode, stage 1 (Benedict, Dec 18 2026): the Settings
// switch starts the host's HTTP service on the premises network, the
// switch survives a restart, and the same command surface the shell calls
// answers over HTTP under the same session and role gates. Runs last so
// the administrator sign-in cannot disturb any earlier step's session. ----
await step("lan host: the settings switch serves the hotel's data on the network", async () => {
  // The switch belongs to the Administrator; sign in as the one setup created.
  await page.keyboard.press("Escape");
  await page.locator('button[title="Exit"]').first().click();
  await page.getByRole("button", { name: "Sign in" }).first().waitFor({ timeout: 15000 });
  await page.locator('input[autocomplete="username"]').first().fill("admin");
  await page.locator('input[type="password"]').first().fill("admin-ci-pass-1");
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByText("Room rack").first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Settings", exact: true }).first().click();
  await page.getByRole("heading", { name: "Network (LAN)" }).first().waitFor({ state: "visible", timeout: 8000 });
  const settingsBody = await page.locator("body").innerText();
  if (!/Serving the hotel.s data on port/.test(settingsBody)) {
    // Standalone today: choose Host and save. Idempotent: a repeat of the
    // walk finds the switch already serving and skips the toggle.
    await page.locator('input[name="lan-mode"]').nth(1).check();
    await page.getByRole("button", { name: "Save network" }).first().click();
    await page.getByText(/Serving the hotel.s data on port/).first().waitFor({ timeout: 10000 });
  }
  await shot("lan-host-serving");
  // The network surface answers what the shell's own path answers: a real
  // login issues a real backend session, a read answers, and a forged
  // token is refused.
  const ask = (cmd, args) => fetch("http://127.0.0.1:5177/cmd", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ cmd, args }),
  }).then((r) => r.json());
  const login = await ask("login", { username: "admin", password: "admin-ci-pass-1" });
  if (!login.ok || !login.token) throw new Error(`the host did not issue a session over HTTP: ${JSON.stringify(login)}`);
  const rooms = await ask("rooms_list", { token: login.token });
  if (!rooms.ok) throw new Error(`rooms_list over HTTP failed: ${JSON.stringify(rooms)}`);
  const staff = await ask("staff_list", { token: login.token });
  if (!staff.ok) throw new Error(`staff_list over HTTP with the issued token failed: ${JSON.stringify(staff)}`);
  const forged = await ask("staff_list", { token: "not-a-token" });
  if (forged.ok) throw new Error(`a forged token must not pass over HTTP: ${JSON.stringify(forged)}`);
  await shot("lan-host-http");
}, 90000);

const failed = results.filter((r) => r.startsWith("FAIL"));
console.log("\n==== real-exe verification summary ====");
for (const r of results) console.log(r);
console.log(`=======================================`);
if (failed.length) {
  console.error(`${failed.length} step(s) failed; the feature is NOT done on the real exe.`);
  process.exit(1);
}
console.log("All steps passed on the real exe.");
// The CDP connection keeps node's event loop alive; exit explicitly so a
// green verification ends in seconds instead of hanging to the job cap
// (run 49520955662 sat 50 minutes after an all-PASS summary).
process.exit(0);
