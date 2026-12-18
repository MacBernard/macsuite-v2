// MailDocs (correction list #6 items 2, 3): the desk's printable documents and
// reservation confirmations travel by email through the hotel's own SMTP
// server. The email mirrors the printed sheet with inline styles only, so it
// survives every mail client; every figure comes from the booking's own bill
// and payment rows, computed exactly as the print documents compute them.
import { useEffect, useState } from "react";
import type { BookingDetail, Profile } from "../lib/types";
import { fmtDateTime, naira } from "../lib/utils";
import { mailSend } from "../api";
import { Button } from "./ui/button";
import { Field, Input } from "./ui/input";
import { emptyProfile } from "./PrintDocs";

export type MailDocKind = "folio" | "invoice" | "bill" | "receipt" | "proforma" | "confirmation";

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

const DOC_TITLES: Record<"folio" | "invoice" | "bill" | "receipt" | "proforma", string> = {
  folio: "Official Guest Folio",
  invoice: "Official Guest Invoice",
  bill: "Guest Bill",
  receipt: "Guest Receipt",
  proforma: "Proforma Invoice",
};

const DOC_NOS: Record<"folio" | "invoice" | "bill" | "receipt" | "proforma", (code: string) => string> = {
  folio: (c) => `FLO-${c}`,
  invoice: (c) => `INV-${c}`,
  bill: (c) => `BIL-${c}`,
  receipt: (c) => `RCP-${c}`,
  proforma: (c) => `PRF-${c}`,
};

// The emailed copy leads with the same letterhead design the printed sheet
// carries (Benedict, Dec 18 2026): the chosen template's arrangement, drawn
// in the client's accent colour. Email clients strip style sheets, so every
// rule here is inline; the watermark stays a print-only touch.
function shellHeader(profile: Profile): { html: string; footerBand: boolean; accent: string; contacts: string } {
  const accent = (profile.lhAccent && /^#[0-9a-fA-F]{3,8}$/.test(profile.lhAccent) ? profile.lhAccent : "") || profile.paletteAccent || "#B8892B";
  const contacts = [profile.address, profile.phone, profile.email].filter(Boolean).map(esc).join(" \u00b7 ");
  const name = esc(profile.hotelName || "");
  const rc = profile.rcNumber ? `<div style="font-size:10px;color:#444444;margin-top:2px">RC No: ${esc(profile.rcNumber)}</div>` : "";
  const logo = profile.logoDataUrl ? `<img src="${profile.logoDataUrl}" alt="" style="height:56px;width:56px;object-fit:contain;display:block"/>` : "";
  const contactsRows = [profile.address, profile.phone, profile.email].filter(Boolean).map(esc).map((c) => `<div>${c}</div>`).join("");
  const nameBlock = (align: string, size: number) =>
    `<div style="text-align:${align}"><div style="font-size:${size}px;font-weight:600">${name}</div>${rc}<div style="font-size:11px;color:#444444;margin-top:3px">${contacts}</div></div>`;
  const t = profile.lhTemplate || "classic";
  switch (t) {
    case "band-top":
      return { html: `<div style="background:${accent};color:#FFFFFF;padding:14px 20px;display:flex;align-items:center;gap:12px">${profile.logoDataUrl ? `<span style="background:#FFFFFF;border-radius:4px;padding:3px"><img src="${profile.logoDataUrl}" alt="" style="height:40px;width:40px;object-fit:contain;display:block"/></span>` : ""}<div style="flex:1"><div style="font-size:20px;font-weight:700">${name}</div>${profile.rcNumber ? `<div style="font-size:10px;opacity:.85">RC No: ${esc(profile.rcNumber)}</div>` : ""}</div><div style="font-size:10px;text-align:right;line-height:1.5">${contactsRows}</div></div>`, footerBand: false, accent, contacts };
    case "side-bar":
      return { html: `<div style="display:flex;align-items:flex-start;gap:14px;border-left:8px solid ${accent};padding-left:14px">${logo}<div style="flex:1">${nameBlock("left", 20)}</div></div>`, footerBand: false, accent, contacts };
    case "frame-box":
      return { html: `<div style="border:2px solid ${accent};padding:12px 16px"><div style="display:flex;align-items:flex-start;gap:14px">${logo}<div style="flex:1">${nameBlock("right", 20)}</div></div></div>`, footerBand: false, accent, contacts };
    case "footer-band":
      return { html: `<div style="display:flex;align-items:center;gap:12px">${logo}<div style="font-size:20px;font-weight:600">${name}</div><div style="flex:1;text-align:right;font-size:11px;color:#444444">${contacts}</div></div><div style="border-bottom:1px solid ${accent};margin-top:10px"></div>`, footerBand: true, accent, contacts };
    case "serif-double":
    case "stacked-centered":
      return { html: `<div style="text-align:center">${logo}<div style="font-size:22px;font-weight:600;margin-top:4px">${name}</div>${rc}<div style="font-size:11px;color:#444444;margin-top:3px">${contacts}</div><div style="border-bottom:4px solid ${accent};margin-top:10px"></div><div style="border-bottom:1px solid ${accent};margin-top:3px"></div></div>`, footerBand: false, accent, contacts };
    case "mirror-right":
    case "compact-left":
    case "centered-right-logo":
      return { html: `<div style="display:flex;align-items:flex-start;gap:14px;border-bottom:2px solid ${accent};padding-bottom:12px"><div style="flex:1">${nameBlock("center", 20)}</div>${logo}</div>`, footerBand: false, accent, contacts };
    default:
      // classic, badge-left-centered, split-block: logo left, text right.
      return { html: `<div style="display:flex;align-items:flex-start;gap:14px;border-bottom:2px solid ${accent};padding-bottom:12px">${logo}<div style="flex:1">${nameBlock("right", 20)}</div></div>`, footerBand: false, accent, contacts };
  }
}

function shell(profile: Profile, title: string, docNo: string, inner: string): string {
  const { html: header, footerBand, accent, contacts } = shellHeader(profile);
  const footBand = footerBand ? `<div style="background:${accent};color:#FFFFFF;font-size:10px;text-align:center;padding:8px 20px">${esc(contacts)}</div>` : "";
  return `<div style="font-family:Georgia,'Times New Roman',serif;background:#FFFFFF;max-width:720px;margin:0 auto;color:#111111;border:1px solid #DDDDDD">
  ${header}
  <div style="padding:24px 28px">
    <div style="font-size:13px;font-weight:600;color:#666666;text-transform:uppercase;letter-spacing:2px;margin-bottom:12px">${esc(title)} · ${esc(docNo)}</div>
    ${inner}
    <div style="margin-top:24px;border-top:1px solid #DDDDDD;padding-top:10px;font-size:10px;color:#666666">Generated by MacSuite on ${esc(fmtDateTime(new Date().toISOString()))}. All rates are VAT-inclusive; VAT is extracted once from the folio total.</div>
  </div>
  ${footBand}
</div>`;
}

const labelRow = (k: string, v: string, odd: boolean) =>
  `<tr style="background:${odd ? "#FAFAF7" : "transparent"}"><td style="padding:6px 0;font-size:11px;font-weight:600;text-transform:uppercase;letter-spacing:1px;color:#666666;width:180px">${esc(k)}</td><td style="padding:6px 0;font-size:14px">${esc(v)}</td></tr>`;

const numRow = (k: string, v: string, odd: boolean, strong = false) =>
  `<tr style="background:${odd ? "#FAFAF7" : "transparent"}"><td style="padding:6px 0;font-size:${strong ? "14px" : "13px"};color:${strong ? "#111111" : "#444444"};${strong ? "font-weight:600" : ""}">${esc(k)}</td><td style="padding:6px 0;text-align:right;font-size:${strong ? "16px" : "14px"};font-weight:${strong ? "700" : "500"}">${esc(v)}</td></tr>`;

const table = (rows: string) => `<table style="width:100%;border-collapse:collapse;font-size:14px">${rows}</table>`;

function guestBlock(b: BookingDetail): string {
  const rows: [string, string][] = [
    ["Guest name", b.guestName],
    ["Guest type", b.source === "walk_in" ? "Walk-in guest" : "Reservation"],
    ["Phone", b.guestPhone || "-"],
    ["Email", b.guestEmail || "-"],
    ["Address", b.guestAddress || "-"],
  ];
  return table(rows.map(([k, v], i) => labelRow(k, v, i % 2 === 0)).join(""));
}

function stayTotals(b: BookingDetail): string {
  const payments = b.payments ?? [];
  const deposits = payments.filter((p) => p.category === "deposit").reduce((s, p) => s + p.amountKobo, 0);
  const payouts = payments.filter((p) => p.category === "payout").reduce((s, p) => s + p.amountKobo, 0);
  const trc = b.bill?.trc ?? 0;
  const charges = b.charges ?? [];
  const sumCat = (c: string) => charges.filter((x) => x.category === c).reduce((s, x) => s + x.amountKobo, 0);
  const totalBills = b.bill?.totalBills ?? trc;
  const balance = totalBills - deposits + payouts;
  const rows: [string, string, boolean?][] = [
    ["Room charges (VAT-inclusive)", naira(trc)],
    ["Restaurant charges", naira(sumCat("restaurant"))],
    ["Bar charges", naira(sumCat("bar"))],
    ["Laundry/other services", naira(sumCat("laundry") + sumCat("other"))],
    ["Total bills", naira(totalBills), true],
    ["Payment made", naira(deposits)],
    ["Refund", naira(payouts)],
    [balance > 0 ? "Balance due" : balance < 0 ? "Credit" : "Balance", naira(Math.abs(balance)), true],
  ];
  return table(rows.map(([k, v, strong], i) => numRow(k, v, i % 2 === 0, strong)).join(""));
}

function stayFacts(b: BookingDetail): string {
  const rooms = (b.rooms ?? []).map((r) => r.room).join(", ");
  const rates = (b.rooms ?? []).map((r) => naira(r.rate)).join(", ");
  const discount = b.bill && b.bill.discountPerNight > 0 ? `${naira(b.bill.discountPerNight)} / night` : "₦0.00";
  return `<table style="width:100%;border-collapse:collapse;font-size:12px;color:#444444;margin-top:12px"><tr>
  <td style="padding:2px 0">Checked in: ${esc(b.checkIn)}</td><td style="padding:2px 0">Checked out: ${esc(b.checkOut)}</td></tr><tr>
  <td style="padding:2px 0">Room(s): ${esc(rooms)}</td><td style="padding:2px 0">Nights: ${esc(b.nights)}</td></tr><tr>
  <td style="padding:2px 0">Room rate: ${esc(rates)}</td><td style="padding:2px 0">Discount: ${esc(discount)}</td></tr></table>`;
}

function paymentsTable(b: BookingDetail, onlyId: string | null): string {
  const payments = b.payments ?? [];
  const receiptFor = onlyId ? payments.filter((p) => p.id === onlyId) : payments;
  if (receiptFor.length === 0) return "";
  const rows = receiptFor
    .map(
      (p) =>
        `<tr style="border-bottom:1px solid #EEEEEE"><td style="padding:8px 0">${esc(fmtDateTime(p.paidAt))}</td><td style="padding:8px 0;text-transform:capitalize">${esc(p.category)}</td><td style="padding:8px 0;text-transform:capitalize">${esc(p.method)}</td><td style="padding:8px 0">${esc(p.details || "-")}</td><td style="padding:8px 0;text-align:right;font-weight:500">${esc(naira(p.amountKobo))}</td></tr>`,
    )
    .join("");
  return `<h3 style="margin:18px 0 0;font-size:11px;font-weight:600;text-transform:uppercase;letter-spacing:2px;color:#666666">Payments breakdown</h3>
  <table style="width:100%;border-collapse:collapse;font-size:14px;margin-top:8px">
  <tr style="border-bottom:1px solid #CCCCCC;color:#666666;font-size:11px;text-transform:uppercase;letter-spacing:1px">
  <th style="text-align:left;padding:8px 0;font-weight:600">Date &amp; time</th><th style="text-align:left;padding:8px 0;font-weight:600">Category</th><th style="text-align:left;padding:8px 0;font-weight:600">Method</th><th style="text-align:left;padding:8px 0;font-weight:600">Other details</th><th style="text-align:right;padding:8px 0;font-weight:600">Amount</th></tr>
  ${rows}</table>`;
}

function bankBlock(profile: Profile, proforma: boolean): string {
  if (!profile.bankName && !profile.bankAccountNumber) return "";
  return `<div style="margin-top:12px;font-weight:600">${proforma ? "To confirm this reservation with a deposit, use the following bank details" : "Please use the following bank details"}</div>
  <ul style="margin:4px 0 0;padding-left:18px;line-height:1.6">
  ${profile.bankName ? `<li>Bank: ${esc(profile.bankName)}</li>` : ""}
  ${profile.bankAccountName ? `<li>Account name: ${esc(profile.bankAccountName)}</li>` : ""}
  ${profile.bankAccountNumber ? `<li>Account number: ${esc(profile.bankAccountNumber)}</li>` : ""}
  </ul>`;
}

function buildMail(
  b: BookingDetail,
  profile: Profile,
  kind: MailDocKind,
  paymentId: string | null,
): { subject: string; bodyHtml: string } {
  if (kind === "confirmation") {
    const rooms = (b.rooms ?? []).map((r) => `${r.room} (${r.type})`).join(", ");
    const rates = (b.rooms ?? []).map((r) => naira(r.rate)).join(", ");
    const inner = `
  <p style="margin:0 0 14px;font-size:15px;line-height:1.6">Dear ${esc(b.guestName)},</p>
  <p style="margin:0 0 14px;font-size:15px;line-height:1.6">Thank you for choosing ${esc(profile.hotelName || "us")}. We are pleased to confirm your reservation, and we look forward to welcoming you.</p>
  ${table(
    [
      ["Reservation code", b.code],
      ["Guest", b.guestName],
      ["Room(s)", rooms],
      ["Arriving", b.checkIn],
      ["Departing", b.checkOut],
      ["Nights", String(b.nights)],
      ["Room rate", rates],
    ]
      .map(([k, v], i) => labelRow(k, v, i % 2 === 0))
      .join(""),
  )}
  ${profile.bankName || profile.bankAccountNumber ? `<p style="margin:16px 0 0;font-size:13px;line-height:1.6;color:#444444">To confirm this reservation with a deposit, use the bank details below; your booking is held pending your deposit.</p>${bankBlock(profile, true)}` : ""}
  <p style="margin:16px 0 0;font-size:13px;line-height:1.6;color:#444444">If any detail is incorrect or your plans change, please reach us at ${esc(profile.phone || profile.email || "the front desk")}.</p>`;
    return {
      subject: `Reservation confirmed at ${profile.hotelName || "our hotel"} (${b.code})`,
      bodyHtml: shell(profile, "Reservation Confirmation", b.code, inner),
    };
  }
  const title = DOC_TITLES[kind];
  const docNo = DOC_NOS[kind](b.code);
  const body =
    kind === "receipt"
      ? `${guestBlock(b)}${stayFacts(b)}${paymentsTable(b, paymentId)}<p style="margin:16px 0 0;font-size:13px;color:#444444">This receipt records the payment(s) above. Thank you for staying with us.</p>`
      : `${guestBlock(b)}${stayTotals(b)}${stayFacts(b)}${paymentsTable(b, null)}${
          kind === "invoice" || kind === "proforma"
            ? `<div style="margin-top:18px;border-top:1px solid #DDDDDD;padding-top:10px;font-size:13px;line-height:1.6;color:#444444"><div style="font-weight:600;color:#111111">${
                kind === "proforma" ? "About this proforma invoice" : "Payment terms"
              }</div><p style="margin:4px 0 0">${
                kind === "proforma"
                  ? "This proforma invoice states the expected charges for the reserved stay at today's quoted rates. It is not a demand for payment; the official guest bill is raised at check-in and the balance is settled on or before check-out."
                  : "Payment is due on or before check-out unless otherwise agreed. Failure to settle this invoice may attract additional charges in accordance with hotel policy."
              }</p>${bankBlock(profile, kind === "proforma")}</div>`
            : ""
        }`;
  return { subject: `${title} ${docNo}`, bodyHtml: shell(profile, title, docNo, body) };
}

// The send dialog: the recipient and the subject are editable, the body is
// the document exactly as the sheet renders its figures.
export function SendMailDialog({ open, onClose, detail, profile, kind, paymentId = null }: {
  open: boolean; onClose: () => void; detail: BookingDetail; profile: Profile | null;
  kind: MailDocKind; paymentId?: string | null;
}) {
  const b = detail;
  const [to, setTo] = useState("");
  const [subject, setSubject] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [done, setDone] = useState("");
  useEffect(() => {
    if (!open) return;
    setTo(b.guestEmail || "");
    setSubject(buildMail(b, profile ?? emptyProfile, kind, paymentId).subject);
    setError("");
    setDone("");
  }, [open, kind, paymentId, b.id, b.guestEmail, b.guestName, profile]);
  if (!open) return null;
  const send = async () => {
    setError("");
    setBusy(true);
    try {
      await mailSend({ to: to.trim(), subject: subject.trim(), bodyHtml: buildMail(b, profile ?? emptyProfile, kind, paymentId).bodyHtml });
      setDone(`Sent to ${to.trim()}.`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const emailOk = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(to.trim());
  return (
    <div className="fixed inset-0 z-[90] grid place-items-center bg-black/40 p-4">
      <div className="w-full max-w-md rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-xl">
        <h3 className="text-sm font-semibold uppercase tracking-wider text-muted">
          {kind === "confirmation" ? "Send confirmation mail" : "Send document by mail"}
        </h3>
        <p className="mb-4 mt-1 text-xs text-muted">
          {kind === "confirmation"
            ? `A confirmation of ${b.guestName}'s booking ${b.code} through the hotel's mail server.`
            : `The ${DOC_TITLES[kind].toLowerCase()} for booking ${b.code} goes out as a styled email.`}
        </p>
        <div className="space-y-3">
          <Field label="To">
            <Input type="email" value={to} onChange={(e) => setTo(e.target.value)} placeholder="guest@email.com" />
          </Field>
          <Field label="Subject">
            <Input value={subject} onChange={(e) => setSubject(e.target.value)} />
          </Field>
        </div>
        {error && <p className="mt-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
        {done && <p className="mt-3 rounded-[var(--radius-control)] border border-ok/30 bg-ok/5 px-3 py-2 text-sm text-ok">{done}</p>}
        <div className="mt-5 flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>{done ? "Close" : "Cancel"}</Button>
          {!done && (
            <Button onClick={send} disabled={busy || !emailOk || !subject.trim()}>
              {busy ? "Sending…" : "Send"}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
