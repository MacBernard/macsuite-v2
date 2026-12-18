// The primary colour of the client's logo, read off the image itself
// (Benedict, Dec 18 2026): the accent line under the letterhead's name and
// contacts takes its colour from the logo. Pixels are bucketed by hue after
// near-white, near-black and grey pixels are dropped, and the largest
// colour family wins. A logo with no real colour (grey scale) returns null
// so the caller falls back to the palette accent or a hand-picked colour.
export function extractFromCanvas(canvas: HTMLCanvasElement): string | null {
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  const w = canvas.width;
  const h = canvas.height;
  if (!w || !h) return null;
  let data: Uint8ClampedArray;
  try {
    data = ctx.getImageData(0, 0, w, h).data;
  } catch {
    return null;
  }
  const buckets = Array.from({ length: 12 }, () => ({ count: 0, r: 0, g: 0, b: 0 }));
  for (let i = 0; i < data.length; i += 4) {
    const a = data[i + 3];
    if (a < 128) continue;
    const r = data[i];
    const g = data[i + 1];
    const b = data[i + 2];
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    if (max > 235 && min > 215) continue; // paper white
    if (max < 35) continue; // ink black
    const sat = max === 0 ? 0 : (max - min) / max;
    if (sat < 0.25) continue; // greys
    let hue = 0;
    if (max === r) hue = 60 * (((g - b) / (max - min)) % 6);
    else if (max === g) hue = 60 * ((b - r) / (max - min) + 2);
    else hue = 60 * ((r - g) / (max - min) + 4);
    const bucket = buckets[Math.floor(((hue % 360) + 360) % 360 / 30) % 12];
    bucket.count++;
    bucket.r += r;
    bucket.g += g;
    bucket.b += b;
  }
  let pick: { count: number; r: number; g: number; b: number } | null = null;
  for (const bk of buckets) if (bk.count > 0 && (!pick || bk.count > pick.count)) pick = bk;
  if (!pick || pick.count < Math.max(12, (w * h) * 0.004)) return null;
  const hex = (n: number) => n.toString(16).padStart(2, "0");
  const avg = (s: number) => Math.min(255, Math.round(s / pick!.count));
  return `#${hex(avg(pick.r))}${hex(avg(pick.g))}${hex(avg(pick.b))}`;
}

export function extractPrimaryColor(dataUrl: string): Promise<string | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const canvas = document.createElement("canvas");
      canvas.width = img.width;
      canvas.height = img.height;
      const ctx = canvas.getContext("2d");
      if (!ctx) { resolve(null); return; }
      ctx.drawImage(img, 0, 0);
      resolve(extractFromCanvas(canvas));
    };
    img.onerror = () => resolve(null);
    img.src = dataUrl;
  });
}
