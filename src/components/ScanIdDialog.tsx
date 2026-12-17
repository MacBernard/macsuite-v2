import { useEffect, useRef, useState } from "react";
import { guestIdImageSet, scanIdScannerCapture, scanIdScannerList } from "../api";
import { Button } from "./ui/button";
import { Drawer } from "./ui/dialog";

// Scan ID stage A (Benedict, Dec 17 2026): one dialog, three capture
// sources. The desk attaches the guest's ID document from a webcam, a file
// (PDF or image) or a scanner device. Stage A stores and shows the
// document; reading details off it arrives with the recognition stages.
export type IdDoc = { mime: string; b64: string };

async function fileToIdDoc(file: File): Promise<IdDoc> {
  if (file.type === "application/pdf") {
    const bytes = new Uint8Array(await file.arrayBuffer());
    let bin = "";
    const chunk = 0x8000;
    for (let i = 0; i < bytes.length; i += chunk) {
      bin += String.fromCharCode.apply(null, Array.from(bytes.subarray(i, i + chunk)) as unknown as number[]);
    }
    return { mime: "application/pdf", b64: btoa(bin) };
  }
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    await new Promise((res, rej) => { img.onload = res; img.onerror = () => rej(new Error("that file is not a readable image")); img.src = url; });
    const maxW = 1600;
    const scale = Math.min(1, maxW / img.naturalWidth);
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.round(img.naturalWidth * scale));
    c.height = Math.max(1, Math.round(img.naturalHeight * scale));
    c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
    const dataUrl = c.toDataURL("image/jpeg", 0.85);
    return { mime: "image/jpeg", b64: dataUrl.split(",")[1] ?? "" };
  } finally {
    URL.revokeObjectURL(url);
  }
}

function cameraMessage(e: unknown): string {
  const name = (e as { name?: string })?.name ?? "";
  if (name === "NotAllowedError") return "Windows blocked the camera for MacSuite. Allow it in Windows Settings > Privacy > Camera, then try again.";
  if (name === "NotFoundError" || name === "OverconstrainedError") return "No camera was found.";
  return "The camera could not start. Use a file or a scanner instead.";
}

export default function ScanIdDialog({ open, onClose, guestId, onSaved }: {
  open: boolean;
  onClose: () => void;
  guestId: string;
  onSaved: () => void;
}) {
  const [source, setSource] = useState<null | "webcam" | "file" | "scanner">(null);
  const [preview, setPreview] = useState<IdDoc | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [devices, setDevices] = useState<{ index: number; name: string }[]>([]);
  const [deviceIndex, setDeviceIndex] = useState(1);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);

  const reset = () => {
    setSource(null); setPreview(null); setError(""); setDevices([]); setBusy(false);
    streamRef.current?.getTracks().forEach(t => t.stop());
    streamRef.current = null;
  };

  useEffect(() => {
    if (!open) reset();
    return () => { streamRef.current?.getTracks().forEach(t => t.stop()); streamRef.current = null; };
  }, [open]);

  // The webcam starts when its source is chosen and stops the moment the
  // source changes or the dialog closes: the camera light must never outlive
  // the capture.
  useEffect(() => {
    if (source !== "webcam" || !open) return;
    let cancelled = false;
    navigator.mediaDevices?.getUserMedia({ video: { width: 1280, height: 720 } })
      .then(s => {
        if (cancelled) { s.getTracks().forEach(t => t.stop()); return; }
        streamRef.current = s;
        if (videoRef.current) { videoRef.current.srcObject = s; videoRef.current.play().catch(() => {}); }
      })
      .catch(e => setError(cameraMessage(e)));
    return () => { cancelled = true; streamRef.current?.getTracks().forEach(t => t.stop()); streamRef.current = null; };
  }, [source, open]);

  // The scanner list loads when its source is chosen; an empty list is a
  // normal result (no scanner attached) and says so in plain words.
  useEffect(() => {
    if (source !== "scanner" || !open) return;
    setBusy(true); setError("");
    scanIdScannerList()
      .then(r => {
        const list = (r as { devices?: { index: number; name: string }[] }).devices ?? [];
        setDevices(list);
        if (list.length === 0) setError("No scanner was found. Connect the scanner and try again, or use the camera or a file.");
        else setDeviceIndex(list[0].index);
      })
      .catch(e => setError(String(e)))
      .finally(() => setBusy(false));
  }, [source, open]);

  const captureWebcam = () => {
    const v = videoRef.current;
    if (!v || !v.videoWidth) { setError("The camera has not started yet."); return; }
    const c = document.createElement("canvas");
    c.width = v.videoWidth; c.height = v.videoHeight;
    c.getContext("2d")!.drawImage(v, 0, 0);
    const dataUrl = c.toDataURL("image/jpeg", 0.85);
    setPreview({ mime: "image/jpeg", b64: dataUrl.split(",")[1] ?? "" });
    streamRef.current?.getTracks().forEach(t => t.stop());
    streamRef.current = null;
  };

  const onFile = async (f: File | undefined) => {
    if (!f) return;
    setError(""); setBusy(true);
    try { setPreview(await fileToIdDoc(f)); } catch (e) { setError(String(e instanceof Error ? e.message : e)); }
    setBusy(false);
  };

  const scanDevice = async () => {
    setError(""); setBusy(true);
    try { setPreview((await scanIdScannerCapture(deviceIndex)) as unknown as IdDoc); }
    catch (e) { setError(String(e)); }
    setBusy(false);
  };

  const save = async () => {
    if (!preview || !guestId) return;
    setBusy(true); setError("");
    try {
      await guestIdImageSet(guestId, preview.mime, preview.b64);
      onSaved();
      onClose();
    } catch (e) { setError(String(e)); setBusy(false); }
  };

  return (
    <Drawer open={open} onOpenChange={(o) => { if (!o) onClose(); }} title="Scan ID" subtitle="Capture the guest's ID document: webcam, file or scanner." width="max-w-lg">
      <div className="space-y-4">
        {error && <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div>}

        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant={source === "webcam" ? "primary" : "ghost"} onClick={() => { reset(); setSource("webcam"); }}>Webcam</Button>
          <Button size="sm" variant={source === "file" ? "primary" : "ghost"} onClick={() => { reset(); setSource("file"); }}>File (PDF or image)</Button>
          <Button size="sm" variant={source === "scanner" ? "primary" : "ghost"} onClick={() => { reset(); setSource("scanner"); }}>Scanner</Button>
        </div>

        {source === "webcam" && (
          <div className="space-y-3">
            <video ref={videoRef} className="w-full rounded-[var(--radius-card)] border border-border bg-black" style={{ aspectRatio: "4 / 3" }} muted playsInline />
            <Button size="sm" onClick={captureWebcam}>Capture</Button>
          </div>
        )}

        {source === "file" && (
          <div className="space-y-2">
            <input data-testid="scan-id-file" type="file" accept="image/*,application/pdf"
              onChange={e => onFile(e.target.files?.[0])}
              className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-3 py-2 text-sm text-text" />
            <p className="text-xs text-muted">Pictures are resized before they save; PDFs keep their pages as scanned.</p>
          </div>
        )}

        {source === "scanner" && (
          <div className="space-y-3">
            {devices.length > 0 && (
              <select value={deviceIndex} onChange={e => setDeviceIndex(Number(e.target.value))}
                className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-3 py-2 text-sm text-text">
                {devices.map(d => <option key={d.index} value={d.index}>{d.name}</option>)}
              </select>
            )}
            <Button size="sm" onClick={scanDevice} disabled={busy || devices.length === 0}>{busy ? "Scanning…" : "Scan page"}</Button>
          </div>
        )}

        {preview && (
          <div className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-3">
            <div className="text-xs font-semibold uppercase tracking-wider text-muted">Preview</div>
            {preview.mime === "application/pdf" ? (
              <div className="flex h-32 items-center justify-center rounded-[var(--radius-card)] border border-border bg-surface text-sm text-muted">PDF document, {(preview.b64.length * 0.75 / 1024).toFixed(0)} KB</div>
            ) : (
              <img src={`data:${preview.mime};base64,${preview.b64}`} alt="ID document preview" className="max-h-64 rounded-[var(--radius-card)] border border-border object-contain" />
            )}
            <div className="flex justify-end gap-2">
              <Button size="sm" variant="ghost" onClick={() => setPreview(null)}>Retake</Button>
              <Button size="sm" onClick={save} disabled={busy}>{busy ? "Saving…" : "Use this"}</Button>
            </div>
          </div>
        )}
      </div>
    </Drawer>
  );
}
