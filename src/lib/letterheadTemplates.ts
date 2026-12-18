// The letterhead template registry (Benedict, Dec 18 2026): every client
// document leads with the design the client chose in Settings, drawn from
// the client's own details, logo and colours, never a hard-coded house.
// The six designs from Benedict's prototype PDF came first; the gallery
// grows from there so each client finds the layout that fits them.
export type LetterheadTemplateMeta = { id: string; name: string; hint: string };

export const LETTERHEAD_TEMPLATES: LetterheadTemplateMeta[] = [
  { id: "classic", name: "Signature", hint: "Logo left, name and contacts to the right. The default." },
  { id: "mirror-right", name: "Mirrored", hint: "Name and contacts left, logo right." },
  { id: "compact-left", name: "Compact", hint: "Name and contacts left-aligned, small logo right." },
  { id: "centered-right-logo", name: "Centred", hint: "Centred name and contacts, logo at the right edge." },
  { id: "badge-left-centered", name: "Badge", hint: "Logo badge left with the RC under it, centred name." },
  { id: "stacked-centered", name: "Stacked", hint: "Logo centred on top, name and address under it." },
  { id: "band-top", name: "Colour band", hint: "Full-width band in the accent colour across the top." },
  { id: "side-bar", name: "Side bar", hint: "Accent bar down the page's left edge." },
  { id: "frame-box", name: "Framed", hint: "The whole sheet framed in the accent colour." },
  { id: "footer-band", name: "Footer band", hint: "Light header, accent band along the foot." },
  { id: "serif-double", name: "Serif double rule", hint: "Centred serif name over a double rule." },
  { id: "split-block", name: "Split block", hint: "Logo left, name right with an accent block under it." },
];

export const DEFAULT_LETTERHEAD_TEMPLATE = "classic";

export const letterheadTemplateKnown = (id: string): boolean =>
  LETTERHEAD_TEMPLATES.some((t) => t.id === id);
