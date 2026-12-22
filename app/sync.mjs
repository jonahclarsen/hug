const encoder = new TextEncoder();
const decoder = new TextDecoder();

export function toBase64Url(bytes) {
  let text = '';
  for (const byte of new Uint8Array(bytes)) text += String.fromCharCode(byte);
  return btoa(text).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}
function fromBase64Url(s) {
  return Uint8Array.from(atob(s.replaceAll('-', '+').replaceAll('_', '/')), char => char.charCodeAt(0));
}
export function generatePairingCode() {
  return toBase64Url(crypto.getRandomValues(new Uint8Array(32)));
}
export async function deriveKeys(code) {
  const raw = fromBase64Url(code);
  if (raw.length !== 32 || toBase64Url(raw) !== code) throw new Error('Use a Hug pairing key.');
  const material = await crypto.subtle.importKey('raw', raw, 'HKDF', false, ['deriveBits']);
  const derive = info => crypto.subtle.deriveBits({
    name: 'HKDF', hash: 'SHA-256', salt: encoder.encode('hug-sync-v1'), info: encoder.encode(info),
  }, material, 256);
  const [keyBytes, authBytes] = await Promise.all([derive('diary encryption'), derive('worker access')]);
  const key = await crypto.subtle.importKey('raw', keyBytes, 'AES-GCM', false, ['encrypt', 'decrypt']);
  const auth = Array.from(new Uint8Array(authBytes), b => b.toString(16).padStart(2, '0')).join('');
  return { key, auth };
}
const additionalData = encoder.encode('hug-diary-v1');
export async function encryptDiary(entries, key) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData }, key, encoder.encode(JSON.stringify(entries)));
  return 'v1.' + toBase64Url(iv) + '.' + toBase64Url(data);
}
export async function decryptDiary(envelope, key) {
  if (!envelope) return {};
  const [version, iv, data] = envelope.split('.');
  if (version !== 'v1' || !iv || !data) throw new Error('Unknown diary format.');
  const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: fromBase64Url(iv), additionalData }, key, fromBase64Url(data))
    .catch(() => { throw new Error('This pairing key does not open the synced diary.'); });
  return JSON.parse(decoder.decode(plain));
}
export function mergeDiaries(a, b) {
  const result = { ...a };
  for (const [id, entry] of Object.entries(b)) {
    const existing = Object.hasOwn(result, id) ? result[id] : null;
    if (!existing || entry.changedAt > existing.changedAt ||
        (entry.changedAt === existing.changedAt && entry.change > existing.change)) {
      Object.defineProperty(result, id, { value: entry, enumerable: true, configurable: true, writable: true });
    }
  }
  return result;
}
export function needsUpload(merged, remote) {
  return Object.keys(merged).some(id => !Object.hasOwn(remote, id) || merged[id].change !== remote[id].change);
}
