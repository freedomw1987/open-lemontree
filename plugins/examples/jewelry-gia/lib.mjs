import { createHmac, timingSafeEqual } from "node:crypto";

/** Verify the exact raw bytes, sha256 prefix and ±300s replay window. */
export function verifySignature({ secret, timestamp, signature, body, now = Math.floor(Date.now() / 1000), windowSeconds = 300 }) {
  if (!/^\d+$/.test(timestamp ?? "") || Math.abs(Number(timestamp) - now) > windowSeconds) return false;
  if (!/^sha256=[0-9a-f]{64}$/.test(signature ?? "")) return false;
  const expected = createHmac("sha256", secret).update(`${timestamp}.${body}`, "utf8").digest();
  const presented = Buffer.from(signature.slice(7), "hex");
  return expected.length === presented.length && timingSafeEqual(expected, presented);
}

/** The industry rule stays outside the Rust core: GIA- followed by exactly eight digits. */
export function assessGia(customFields) {
  const certificate = customFields?.gia_certificate;
  if (typeof certificate !== "string" || certificate.trim() === "") {
    return { status: "missing", reason: "certificate_required" };
  }
  return /^GIA-\d{8}$/.test(certificate)
    ? { status: "valid", reason: "format_ok" }
    : { status: "invalid", reason: "format_mismatch" };
}
