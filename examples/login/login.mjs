// "Sign in with Zcash" for a server: issue a text, check the signed text, name the account.
// Local example only. Verification is synchronous; multiple servers would need atomic shared state.
import { randomBytes, timingSafeEqual } from "node:crypto";

export class LoginError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

const MAX_WAITING = 10_000;
const line = (text, name) => new RegExp(`^${name}: (.+)$`, "m").exec(text)?.[1];
const same = (a, b) => typeof a === "string" && typeof b === "string" && a.length === b.length && timingSafeEqual(Buffer.from(a), Buffer.from(b));

/**
 * domain   what the visitor sees in the address bar, e.g. "forum.example"
 * network  "main" or "test"; addresses of other networks are refused
 * check    (signedText) => { address, network, message }, throws if the signature is not valid
 * minutes  how long a text can be used
 */
export function createLogin({ domain, network, check, minutes = 5, now = Date.now, capacity = MAX_WAITING }) {
  /** nonce -> { text, expires, used, client } */
  const issued = new Map();

  function cleanup() {
    const time = now();
    for (const [key, entry] of issued) if (entry.expires <= time) issued.delete(key);
  }

  // Cheap questions first, so that nonsense does not cost the server a proof check. Nothing here is
  // trusted yet: the comparison with the issued text in verify() is what counts.
  function screen(raw, client) {
    if (line(raw, "Domain") !== domain) throw new LoginError("domain", "This text was made for another site.");
    const entry = issued.get(line(raw, "Nonce"));
    if (!entry) throw new LoginError("unknown", "This site did not issue the text, or it is too old.");
    if (entry.used) throw new LoginError("used", "This text has been used already.");
    // A stranger who sees the text could sign it with an address of their own: a valid signature alone does
    // not show who asked for the text. Only the client it was issued to may use it, and to anyone else it is
    // as unknown as a text this site never issued.
    if (!same(client, entry.client)) throw new LoginError("unknown", "This site did not issue the text, or it is too old.");
    if (now() >= entry.expires) throw new LoginError("expired", "The text has expired.");
    return entry;
  }

  return {
    cleanup,
    /**
     * Only the cheap checks (site, nonce, not used, issued to this client, not expired), no proof check. A
     * server can run this before charging a request budget, so that junk does not use up the budget of
     * honest visitors.
     */
    screen: (signedText, client) => void screen(String(signedText).replaceAll("\r\n", "\n"), client),
    /**
     * A new text to sign. It works once, for this site, for a few minutes, and only for the client that asked
     * for it: keep `client` (a random secret) where only that client can send it back, such as an HttpOnly
     * cookie, and pass it to verify(). Never show it in the page.
     */
    challenge() {
      const start = now();
      if (issued.size >= capacity) {
        cleanup();
        // Never revoke a live challenge to make room for a new one.
        if (issued.size >= capacity) throw new LoginError("busy", "Challenge limit reached.");
      }
      const nonce = randomBytes(16).toString("base64url");
      const expires = start + minutes * 60_000;
      const text = [
        `${domain} wants you to sign in with your Zcash address.`,
        "",
        `Signing costs nothing and moves no money. Sign only if you opened ${domain} yourself.`,
        "",
        `Domain: ${domain}`,
        `Network: ${network}`,
        `Nonce: ${nonce}`,
        `Issued At: ${new Date(start).toISOString()}`,
        `Expires At: ${new Date(expires).toISOString()}`,
      ].join("\n");
      const client = randomBytes(32).toString("base64url");
      issued.set(nonce, { text, expires, used: false, client });
      return { text, expires, client };
    },

    /**
     * The address that signed in. `client` is the secret challenge() returned with the text. Throws a
     * LoginError with a `code` for everything else.
     */
    verify(signedText, client) {
      const raw = String(signedText).replaceAll("\r\n", "\n");
      const entry = screen(raw, client);

      let signed;
      try {
        signed = check(raw);
      } catch {
        throw new LoginError("signature", "The signature is not valid.");
      }
      if (signed.network !== network) throw new LoginError("network", "The address belongs to another network.");
      if (signed.message !== entry.text) throw new LoginError("changed", "This is not the text the site issued.");
      if (now() >= entry.expires) throw new LoginError("expired", "The text has expired.");
      entry.used = true;
      return { address: signed.address };
    },
  };
}
