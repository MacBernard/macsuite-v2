// MacSuite theming. Client palette = hotel-level setting (stored in the profile).
// Light/dark/system = per-user setting (store in a user_prefs table, not localStorage).

export type Mode = "light" | "dark" | "system";
export type Palette = { brand: string; accent: string };

export const PRESETS: Record<string, Palette> = {
  // The neutral MacSuite identity, sampled from the app's own mark. Every
  // fresh install starts here until the hotel picks their colours at
  // onboarding (Benedict, Dec 19 2026: a wiped install must not carry any
  // client's brand, Cactus included).
  macsuite: { brand: "#009898", accent: "#00D0C8" },
  cactus: { brand: "#1E5B3F", accent: "#B8892B" },
  harbor: { brand: "#0F766E", accent: "#C2410C" },
  gold:   { brand: "#C79A2E", accent: "#1F2937" },
  navy:   { brand: "#1D3A6B", accent: "#D97706" },
};

const lum = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(c => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
export const contrast = (a: string, b: string) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

export function applyTheme(palette: Palette, mode: Mode = "system") {
  const root = document.documentElement;
  const dark = mode === "dark" ||
    (mode === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
  root.dataset.mode = dark ? "dark" : "light";
  root.style.setProperty("--brand", palette.brand);
  root.style.setProperty("--accent", palette.accent);
  // pick white or near-black text for brand buttons, whichever reads better
  const ink = contrast(palette.brand, "#FFFFFF") >= contrast(palette.brand, "#111111")
    ? "#FFFFFF" : "#111111";
  root.style.setProperty("--brand-ink", ink);
  // accessibility guard for the client-colour picker (WCAG: 4.5 text, 3 UI)
  const buttonContrast = contrast(palette.brand, ink);
  return { buttonContrast, ok: buttonContrast >= 4.5 };
}
