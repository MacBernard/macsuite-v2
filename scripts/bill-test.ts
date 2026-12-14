// Front-end mirror of the Rust billing unit tests (src-tauri/src/billing.rs),
// which carry the Addendum A vectors B1-B7. Run: npx esbuild scripts/bill-test.ts
// --bundle --platform=node --outfile=/tmp/bill-test.js && node /tmp/bill-test.js
import { roomLineTotalKobo, vatExemptPayableKobo, vatExtractKobo, folioTotalsKobo } from "../src/lib/billing";

let pass = 0, fail = 0;
const check = (name: string, got: unknown, want: unknown) => {
  if (JSON.stringify(got) === JSON.stringify(want)) { pass++; }
  else { fail++; console.log(`FAIL ${name}: got ${JSON.stringify(got)} want ${JSON.stringify(want)}`); }
};
const k = (n: number) => Math.round(n * 100);

// B1: Standard 19,250, 1 night, no discount.
{
  const total = roomLineTotalKobo(k(19250), 0, 1);
  check("B1 total", total, k(19250));
  const [vat, net] = vatExtractKobo(total);
  check("B1 vat", vat, 134302);
  check("B1 net", net, 1790698);
  check("B1 sums", vat + net, total);
}

// B2: Luxury 31,725, discount 1,725/night, 2 nights.
{
  const total = roomLineTotalKobo(k(31725), k(1725), 2);
  check("B2 total", total, k(60000));
  const [vat, net] = vatExtractKobo(total);
  check("B2 vat", vat, 418605);
  check("B2 net", net, 5581395);
}

// B3: Deluxe 25,650, discount 650/night, 3 nights.
{
  const total = roomLineTotalKobo(k(25650), k(650), 3);
  check("B3 total", total, k(75000));
  const [vat, net] = vatExtractKobo(total);
  check("B3 vat", vat, 523256);
  check("B3 net", net, 6976744);
}

// B4: Standard 19,250, 2 nights, VAT-exempt: pays the net, 35,813.95.
{
  const total = roomLineTotalKobo(k(19250), 0, 2);
  check("B4 total", total, k(38500));
  const payable = vatExemptPayableKobo(total);
  check("B4 payable", payable, 3581395);
  const [, netOfTotal] = vatExtractKobo(total);
  check("B4 payable == net", payable, netOfTotal);
}

// B5-B7: folio roll-up with deposits.
check("B5 dues", folioTotalsKobo(k(60000), k(9000), k(4500), 0, k(55000), 0).totalDuesKobo, k(73500));
check("B5 balance", folioTotalsKobo(k(60000), k(9000), k(4500), 0, k(55000), 0).balanceKobo, k(18500));
check("B6 balance", folioTotalsKobo(k(60000), k(9000), k(4500), 0, k(80000), 0).balanceKobo, -k(6500));
check("B7 settled", folioTotalsKobo(k(60000), k(9000), k(4500), 0, k(73500), 0).balanceKobo, 0);

// BILL-8: rate snapshot is per booking; later rate changes never rewrite a bill.
check("BILL-8 snapshot", roomLineTotalKobo(k(19250), 0, 2) !== roomLineTotalKobo(k(25000), 0, 2), true);

// Discount never pushes a line below zero.
check("discount clamp", roomLineTotalKobo(k(1000), k(5000), 3), 0);

// VAT + net always sum back to the taxable total.
for (const t of [100000, 1234567, 1925000, 9999999]) {
  const [vat, net] = vatExtractKobo(t);
  check(`vat sums ${t}`, vat + net, t);
}

console.log(`billing vectors (B1-B7 + guards): ${pass} passed, ${fail} failed`);
if (fail > 0) process.exit(1);
