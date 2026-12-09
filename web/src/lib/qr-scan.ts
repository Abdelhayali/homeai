/**
 * The phone's camera QR scanner (``tauri-plugin-barcode-scanner``), for the
 * `openagentd://connect` code the desktop's Network access card shows.
 * The Servers list fills its own add form from the code.
 */
import { softHapticFeedback } from '@/lib/haptics'
import { isMobileApp } from '@/lib/mobile-app'

/** The iOS and Android apps: the only shells with the scanner plugin. */
export function canScanQr(): boolean {
  return isMobileApp()
}

export type ScanOutcome =
  | { kind: 'scanned'; text: string }
  | { kind: 'denied' }
  | { kind: 'cancelled' }

/**
 * Ask for the camera (once), scan one QR code, and return its text.
 *
 * ``windowed``: the camera runs behind the webview instead of over the app,
 * so the app draws the viewfinder (``QrScanOverlay``: one square in an
 * opaque page, with Cancel). While it runs, ``html[data-qr-scanning]``
 * clears the page's background so the camera shows through the square.
 */
export async function scanQrCode(): Promise<ScanOutcome> {
  const scanner = await import('@tauri-apps/plugin-barcode-scanner')
  let permission = await scanner.checkPermissions()
  if (permission !== 'granted') permission = await scanner.requestPermissions()
  if (permission !== 'granted') return { kind: 'denied' }
  const root = document.documentElement
  root.setAttribute('data-qr-scanning', '')
  try {
    const result = await scanner.scan({ windowed: true, formats: [scanner.Format.QRCode] })
    if (!result?.content) return { kind: 'cancelled' }
    // The viewfinder closes by itself: the tap says the code was read.
    softHapticFeedback()
    return { kind: 'scanned', text: result.content }
  } catch {
    return { kind: 'cancelled' }
  } finally {
    root.removeAttribute('data-qr-scanning')
  }
}

/** Stop a scan in progress (the viewfinder's Cancel); ``scanQrCode`` resolves cancelled. */
export async function cancelQrScan(): Promise<void> {
  const scanner = await import('@tauri-apps/plugin-barcode-scanner')
  await scanner.cancel().catch(() => {})
}

/**
 * Fork: read a QR code from a picture (a screenshot or photo of the
 * computer's connect code), for when the camera is not handy.
 */
export async function scanQrFromImage(file: Blob): Promise<ScanOutcome> {
  const bitmap = await createImageBitmap(file)
  try {
    const Detector = (window as unknown as { BarcodeDetector?: new (o: { formats: string[] }) => { detect: (s: ImageBitmap) => Promise<Array<{ rawValue: string }>> } }).BarcodeDetector
    if (Detector) {
      try {
        const found = await new Detector({ formats: ['qr_code'] }).detect(bitmap)
        if (found[0]?.rawValue) return { kind: 'scanned', text: found[0].rawValue }
      } catch { /* fall back to jsQR */ }
    }
    const scale = Math.min(1, 1600 / Math.max(bitmap.width, bitmap.height))
    const w = Math.round(bitmap.width * scale)
    const h = Math.round(bitmap.height * scale)
    const canvas = document.createElement('canvas')
    canvas.width = w
    canvas.height = h
    const ctx = canvas.getContext('2d')
    if (!ctx) return { kind: 'cancelled' }
    ctx.drawImage(bitmap, 0, 0, w, h)
    const { default: jsQR } = await import('jsqr')
    const data = ctx.getImageData(0, 0, w, h)
    const code = jsQR(data.data, w, h, { inversionAttempts: 'attemptBoth' })
    return code?.data ? { kind: 'scanned', text: code.data } : { kind: 'cancelled' }
  } finally {
    bitmap.close()
  }
}
