/** A player's autoexec.cfg as one line that fits into a message. It is only text: it lands in the editor to be read first. */
const PREFIX = "kaecfg1:";
const MAX = 20_000;

export function toCode(text: string): string {
  let bin = "";
  for (const b of new TextEncoder().encode(text)) bin += String.fromCharCode(b);
  return PREFIX + btoa(bin);
}

export function fromCode(code: string): string | null {
  const body = code.trim();
  if (!body.startsWith(PREFIX) || body.length > MAX * 2) return null;
  try {
    const bin = atob(body.slice(PREFIX.length));
    const text = new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
    return text.length > MAX ? null : text;
  } catch {
    return null;
  }
}
