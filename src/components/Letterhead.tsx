// The customized letterhead every client document carries: the hotel's own
// logo, name, address, phone and email, ruled off in the hotel's accent
// colour. Invoice, receipt, folio, report: anything this hotel prints or
// exports starts from this block, drawn straight from the hotel profile, so
// each client's brand leads their paperwork with no per-client code.
import type { Profile } from "../lib/types";

export type LetterheadProfile = Pick<Profile, "hotelName" | "address" | "phone" | "email" | "logoDataUrl" | "paletteAccent"> & { rcNumber?: string };

export default function Letterhead({ profile, documentTitle, meta }: {
  profile: LetterheadProfile;
  documentTitle: string;
  meta?: { label: string; value: string }[];
}) {
  const contacts = [profile.address, profile.phone, profile.email].filter(Boolean);
  return (
    <header className="letterhead">
      <div className="flex items-start justify-between gap-6 border-b-2 pb-4" style={{ borderColor: profile.paletteAccent || "#B8892B" }}>
        {profile.logoDataUrl
          ? <img src={profile.logoDataUrl} alt={`${profile.hotelName} logo`} className="h-20 w-20 object-contain" />
          : <span className="block h-1 w-20" />}
        <div className="text-right">
          <div className="font-serif text-2xl font-semibold text-[#111111]">{profile.hotelName}</div>
          {profile.rcNumber && (
            <div className="mt-0.5 text-[11px] font-medium tracking-wide text-[#444444]">RC No: {profile.rcNumber}</div>
          )}
          {contacts.length > 0 && (
            <div className="mt-1 text-xs leading-5 text-[#444444]">{contacts.join("  \u00b7  ")}</div>
          )}
        </div>
      </div>
      <div className="mt-5 flex flex-wrap items-end justify-between gap-3">
        <div className="font-serif text-xl font-medium text-[#111111]">{documentTitle}</div>
        {meta && meta.length > 0 && (
          <div className="text-right text-xs leading-5 text-[#444444]">
            {meta.map((m) => (
              <div key={m.label}><span className="font-medium">{m.label}:</span> {m.value}</div>
            ))}
          </div>
        )}
      </div>
    </header>
  );
}
