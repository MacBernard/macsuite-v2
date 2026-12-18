// The customized letterhead every client document carries: the hotel's own
// logo, name, address, phone, email, ruled off in the client's accent
// colour. Invoice, receipt, folio, report: anything this hotel prints,
// exports or emails starts from this block, drawn straight from the hotel
// profile, so each client's brand leads their paperwork with no per-client
// code.
//
// Benedict, Dec 18 2026: the design itself is now the client's choice. The
// admin picks one of the letterhead templates in Settings (the gallery
// grows past the six designs of his prototype PDF), a default is set
// already, and the chosen design leads every printable document: receipts,
// invoices, folios, guest bills, statements, reports and analyses. The
// accent line under the name and contacts takes its colour from the logo's
// primary colour (or a hand-picked one), and the full sheets carry the
// client's logo as a watermark. Receipts on the 80mm thermal width print a
// compact variant of the same design.
import type { Profile } from "../lib/types";
import { LETTERHEAD_TEMPLATES, DEFAULT_LETTERHEAD_TEMPLATE, letterheadTemplateKnown } from "../lib/letterheadTemplates";

export type LetterheadShape = "full" | "receipt";

export type LetterheadProfile = Pick<
  Profile,
  "hotelName" | "address" | "phone" | "email" | "logoDataUrl" | "paletteAccent" | "lhTemplate" | "lhAccent" | "lhWatermark"
> & { rcNumber?: string };

const hexOk = (v: string | undefined) => !!v && /^#[0-9a-fA-F]{3,8}$/.test(v);

const accentOf = (p: LetterheadProfile): string =>
  (hexOk(p.lhAccent) ? p.lhAccent! : "") || p.paletteAccent || "#B8892B";

const templateOf = (p: LetterheadProfile): string =>
  p.lhTemplate && letterheadTemplateKnown(p.lhTemplate) ? p.lhTemplate : DEFAULT_LETTERHEAD_TEMPLATE;

const contactsOf = (p: LetterheadProfile): string[] =>
  [p.address, p.phone ? `Tel: ${p.phone}` : "", p.email].filter(Boolean);

function Logo({ p, className }: { p: LetterheadProfile; className: string }) {
  return p.logoDataUrl
    ? <img src={p.logoDataUrl} alt={`${p.hotelName} logo`} className={`${className} object-contain`} />
    : <span className={className} />;
}

function NameBlock({ p, align, size }: { p: LetterheadProfile; align: "left" | "center" | "right"; size: "lg" | "md" }) {
  const alignCls = align === "left" ? "text-left" : align === "center" ? "text-center" : "text-right";
  return (
    <div className={alignCls}>
      <div className={`font-serif font-semibold text-[#111111] ${size === "lg" ? "text-2xl" : "text-xl"}`}>{p.hotelName}</div>
      {p.rcNumber && <div className="mt-0.5 text-[11px] font-medium tracking-wide text-[#444444]">RC No: {p.rcNumber}</div>}
      <div className="mt-1 text-xs leading-5 text-[#444444]">{contactsOf(p).join("  \u00b7  ")}</div>
    </div>
  );
}

// The document's own title and reference row, the same on every design, so
// the sheets stay comparable across clients.
function TitleBlock({ documentTitle, meta, compact }: { documentTitle: string; meta?: { label: string; value: string }[]; compact: boolean }) {
  return (
    <div className={`${compact ? "mt-3" : "mt-5"} flex flex-wrap items-end justify-between gap-3`}>
      <div className={`font-serif font-medium text-[#111111] ${compact ? "text-sm" : "text-xl"}`}>{documentTitle}</div>
      {meta && meta.length > 0 && (
        <div className={`text-right leading-5 text-[#444444] ${compact ? "text-[9px]" : "text-xs"}`}>
          {meta.map((m) => (
            <div key={m.label}><span className="font-medium">{m.label}:</span> {m.value}</div>
          ))}
        </div>
      )}
    </div>
  );
}

// The compact header the 80mm thermal width prints: every design folds to
// the same readable stack, with the design's own strips still drawn.
function ReceiptHeader({ p, accent }: { p: LetterheadProfile; accent: string }) {
  return (
    <header className="pb-2 text-center" style={{ borderBottom: `2px solid ${accent}` }}>
      {p.logoDataUrl && <img src={p.logoDataUrl} alt={`${p.hotelName} logo`} className="mx-auto h-10 w-10 object-contain" />}
      <div className="mt-1 text-sm font-bold text-[#111111]">{p.hotelName}</div>
      {p.rcNumber && <div className="text-[8px] text-[#444444]">RC No: {p.rcNumber}</div>}
      {p.address && <div className="text-[9px] leading-4 text-[#444444]">{p.address}</div>}
      {(p.phone || p.email) && <div className="text-[9px] text-[#444444]">{[p.phone, p.email].filter(Boolean).join(" \u00b7 ")}</div>}
    </header>
  );
}

// The twelve full-size designs. Each keeps to the client's own logo, name
// and accent colour; nothing here is a house style.
function FullHeader({ id, p, accent }: { id: string; p: LetterheadProfile; accent: string }) {
  const rule = (weight: number, extra = "") => (
    <div className={extra} style={{ borderBottom: `${weight}px solid ${accent}` }} />
  );
  switch (id) {
    case "mirror-right":
      return (
        <div className="flex items-start justify-between gap-6 border-b-2 pb-4" style={{ borderColor: accent }}>
          <div className="flex-1 pt-1"><NameBlock p={p} align="center" size="lg" /></div>
          <Logo p={p} className="h-20 w-20 shrink-0" />
        </div>
      );
    case "compact-left":
      return (
        <div className="flex items-start justify-between gap-6 border-b pb-3" style={{ borderColor: accent }}>
          <div className="min-w-0">
            <div className="font-serif text-xl font-bold text-[#111111]">{p.hotelName}</div>
            {p.rcNumber && <div className="mt-0.5 text-[10px] font-medium text-[#444444]">RC No: {p.rcNumber}</div>}
            <div className="mt-1 text-xs leading-5 text-[#444444]">
              <div>{p.address}</div>
              <div className="flex flex-wrap gap-x-4">{p.phone && <span>Tel: {p.phone}</span>}{p.email && <span>{p.email}</span>}</div>
            </div>
          </div>
          <Logo p={p} className="h-14 w-14 shrink-0" />
        </div>
      );
    case "centered-right-logo":
      return (
        <div className="relative border-b-2 pb-4" style={{ borderColor: accent }}>
          <Logo p={p} className="absolute right-0 top-0 h-16 w-16" />
          <div className="mx-auto w-20" />
          <NameBlock p={p} align="center" size="lg" />
        </div>
      );
    case "badge-left-centered":
      return (
        <div className="flex items-start gap-5 border-b-2 pb-4" style={{ borderColor: accent }}>
          <div className="w-20 shrink-0 text-center">
            <Logo p={p} className="mx-auto h-16 w-16" />
            {p.rcNumber && <div className="mt-1 text-[9px] font-medium text-[#444444]">{p.rcNumber}</div>}
          </div>
          <div className="flex-1 pt-1"><NameBlock p={p} align="center" size="lg" /></div>
        </div>
      );
    case "stacked-centered":
      return (
        <div className="border-b-2 pb-4 text-center" style={{ borderColor: accent }}>
          <Logo p={p} className="mx-auto h-16 w-16" />
          <div className="mt-2 font-serif text-2xl font-semibold text-[#111111]">{p.hotelName}</div>
          {p.rcNumber && <div className="mt-0.5 text-[11px] font-medium text-[#444444]">RC No: {p.rcNumber}</div>}
          <div className="mt-1 text-xs leading-5 text-[#444444]">{contactsOf(p).join("  \u00b7  ")}</div>
        </div>
      );
    case "band-top":
      return (
        <div className="-mx-2 flex items-center gap-4 px-4 py-3" style={{ background: accent }}>
          {p.logoDataUrl && (
            <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded bg-white p-1">
              <img src={p.logoDataUrl} alt={`${p.hotelName} logo`} className="h-10 w-10 object-contain" />
            </span>
          )}
          <div className="min-w-0 flex-1">
            <div className="truncate text-xl font-bold text-white">{p.hotelName}</div>
            {p.rcNumber && <div className="text-[10px] text-white/80">{p.rcNumber}</div>}
          </div>
          <div className="text-right text-[10px] leading-4 text-white/90">
            {contactsOf(p).map((c) => <div key={c}>{c}</div>)}
          </div>
        </div>
      );
    case "side-bar":
      return (
        <div className="flex items-start gap-5 pl-3">
          <div className="min-w-0 flex-1">
            <NameBlock p={p} align="left" size="lg" />
          </div>
          <Logo p={p} className="h-16 w-16 shrink-0" />
        </div>
      );
    case "frame-box":
      return (
        <div className="flex items-start justify-between gap-6 border-b-2 pb-4" style={{ borderColor: accent }}>
          <Logo p={p} className="h-16 w-16 shrink-0" />
          <NameBlock p={p} align="right" size="lg" />
        </div>
      );
    case "footer-band":
      return (
        <div className="flex items-start justify-between gap-6 border-b pb-3" style={{ borderColor: accent }}>
          <div className="flex items-center gap-3">
            <Logo p={p} className="h-12 w-12 shrink-0" />
            <div className="font-serif text-xl font-semibold text-[#111111]">{p.hotelName}</div>
          </div>
          <div className="text-right text-xs leading-5 text-[#444444]">{contactsOf(p).join("  \u00b7  ")}</div>
        </div>
      );
    case "serif-double":
      return (
        <div className="text-center">
          <Logo p={p} className="mx-auto h-12 w-12" />
          <div className="mt-2 font-serif text-3xl font-semibold tracking-wide text-[#111111]">{p.hotelName}</div>
          {p.rcNumber && <div className="mt-0.5 text-[11px] font-medium tracking-wide text-[#444444]">RC No: {p.rcNumber}</div>}
          <div className="mt-1 text-xs leading-5 text-[#444444]">{contactsOf(p).join("  \u00b7  ")}</div>
          <div className="mt-3" style={{ borderBottom: `4px solid ${accent}` }} />
          {rule(1, "mt-[3px]")}
        </div>
      );
    case "split-block":
      return (
        <div>
          <div className="flex items-end justify-between gap-6">
            <Logo p={p} className="h-16 w-16 shrink-0" />
            <div className="text-right">
              <div className="font-serif text-2xl font-semibold text-[#111111]">{p.hotelName}</div>
              <div className="ml-auto mt-1 h-2 w-24" style={{ background: accent }} />
            </div>
          </div>
          <div className="mt-2 flex flex-wrap justify-between gap-x-4 gap-y-1 border-b border-[#DDDDDD] pb-3 text-xs text-[#444444]">
            {p.rcNumber && <span className="font-medium">RC No: {p.rcNumber}</span>}
            {p.address && <span>{p.address}</span>}
            {p.phone && <span>Tel: {p.phone}</span>}
            {p.email && <span>{p.email}</span>}
          </div>
        </div>
      );
    default:
      // classic: the original look, the default design.
      return (
        <div className="flex items-start justify-between gap-6 border-b-2 pb-4" style={{ borderColor: accent }}>
          <Logo p={p} className="h-20 w-20 shrink-0" />
          <NameBlock p={p} align="right" size="lg" />
        </div>
      );
  }
}

// The design's own page furniture, drawn as siblings so the print CSS keeps
// them behind the sheet's content: the accent strips of the side bar, the
// frame and the footer band, and the client's logo watermark.
function pageFurniture(id: string, p: LetterheadProfile, accent: string, withWatermark: boolean) {
  const strips: React.ReactNode[] = [];
  if (id === "side-bar") strips.push(<div key="edge" className="lh-edge" style={{ background: accent }} />);
  if (id === "frame-box") strips.push(<div key="frame" className="lh-frame" style={{ borderColor: accent }} />);
  if (id === "footer-band") {
    strips.push(
      <div key="footer" className="lh-footer-band" style={{ background: accent }}>
        {contactsOf(p).join("  \u00b7  ")}
      </div>
    );
  }
  if (withWatermark && p.logoDataUrl) {
    strips.push(
      <div key="wm" className="lh-watermark" aria-hidden="true">
        <img src={p.logoDataUrl} alt="" />
      </div>
    );
  }
  return strips;
}

export default function Letterhead({ profile, documentTitle, meta, shape = "full" }: {
  profile: LetterheadProfile;
  documentTitle: string;
  meta?: { label: string; value: string }[];
  shape?: LetterheadShape;
}) {
  const accent = accentOf(profile);
  const id = templateOf(profile);
  const watermark = shape === "full" && (profile.lhWatermark ?? 1) === 1;
  if (shape === "receipt") {
    return (
      <>
        {id === "band-top" && <div className="mb-1 h-1.5" style={{ background: accent }} />}
        <header data-lh={id}>
          <ReceiptHeader p={profile} accent={accent} />
        </header>
        <TitleBlock documentTitle={documentTitle} meta={meta} compact />
      </>
    );
  }
  return (
    <>
      {pageFurniture(id, profile, accent, watermark)}
      <header data-lh={id} className="letterhead">
        <FullHeader id={id} p={profile} accent={accent} />
      </header>
      <TitleBlock documentTitle={documentTitle} meta={meta} compact={false} />
    </>
  );
}

export { LETTERHEAD_TEMPLATES, DEFAULT_LETTERHEAD_TEMPLATE };
