// node examples/login/server.mjs
// Serves the signature page at / and the sign-in example at /login/, on this computer only.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { createState, SESSION_SECONDS } from "./state.mjs";
import { createLogin, LoginError } from "./login.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const WEB = join(ROOT, "web");
const PAGES = join(ROOT, "examples/login/public");
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};
// A signed text is about 6.5 KB.
const MAX_BODY = 16 * 1024;

/** The signature check: the same WebAssembly file the page uses. */
export async function loadCheck() {
  const library = await import(pathToFileURL(join(WEB, "pkg/qoltanba_wasm.js")).href);
  await library.default({ module_or_path: await readFile(join(WEB, "pkg/qoltanba_wasm_bg.wasm")) });
  const checker = new library.Checker();
  return (text) => {
    const result = checker.check(text);
    try {
      const { address, network, message, unproven, hidden } = result;
      return { address, network, message, unproven, hidden };
    } finally {
      result.free();
    }
  };
}

async function body(request) {
  const chunks = [];
  let bytes = 0;
  for await (const chunk of request) {
    bytes += chunk.length;
    if (bytes > MAX_BODY) throw new LoginError("size", "The text is too long.");
    chunks.push(chunk);
  }
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(Buffer.concat(chunks));
  } catch {
    throw new LoginError("signature", "Expected UTF-8 text.");
  }
}

export function createApp({ domain, login, state = createState() }) {
  const origin = `http://${domain}`;
  // Both cookies hold 32 random bytes in base64url.
  const cookieOf = (request, name) => new RegExp(`(?:^|;\\s*)${name}=([\\w-]{43})(?:;|$)`).exec(request.headers.cookie ?? "")?.[1];
  const sessionOf = (request) => cookieOf(request, "session");
  // The browser that asked for the sign-in text. Only it may use the text (see login.challenge).
  const pendingOf = (request) => cookieOf(request, "pending");
  const pending = (value, seconds) => `pending=${value}; HttpOnly; SameSite=Strict; Path=/api; Max-Age=${seconds}`;

  const api = {
    "GET /api/me": (request) => ({ data: state.account(sessionOf(request)) }),
    "POST /api/challenge": () => {
      state.admit();
      const { text, expires, client } = login.challenge();
      // A new text replaces the browser's earlier one: only the latest text it was given can sign it in.
      return { data: { text, expires }, cookie: pending(client, Math.max(1, Math.ceil((expires - Date.now()) / 1000))) };
    },
    "POST /api/login": async (request) => {
      const text = await body(request);
      // Junk (another site, an unknown, used or expired nonce, or a text issued to another browser) is refused
      // before it costs any budget.
      login.screen(text, pendingOf(request));
      state.admit();
      const { id, data } = state.signIn(sessionOf(request), () => login.verify(text, pendingOf(request)));
      return { data, cookie: [`session=${id}; HttpOnly; SameSite=Strict; Path=/; Max-Age=${SESSION_SECONDS}`, pending("", 0)] };
    },
    "POST /api/logout": (request) => {
      state.logout(sessionOf(request));
      return { data: {}, cookie: "session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0" };
    },
  };

  const server = createServer(async (request, response) => {
    const answer = (status, type, content, headers = {}) =>
      response
        .writeHead(status, { "content-type": type, "x-content-type-options": "nosniff", "cache-control": "no-store", "x-frame-options": "DENY", "referrer-policy": "no-referrer", ...headers })
        .end(content);
    const json = (status, data, headers) => answer(status, "application/json", JSON.stringify(data), headers);
    try {
      // Another host name means another site, as far as the signed text is concerned.
      if (request.headers.host !== domain) return answer(421, "text/plain", `Open ${origin}/ instead.\n`);
      const path = decodeURIComponent(new URL(request.url, origin).pathname);
      // No file name has a NUL byte, and the file system refuses one with an error of its own.
      if (path.includes("\0")) return answer(404, "text/plain", "Not found\n");

      const action = api[`${request.method} ${path}`];
      if (action) {
        if (request.method === "POST" && request.headers.origin !== origin) return json(403, { code: "origin" });
        const { data, cookie } = await action(request);
        return json(200, data, cookie && { "set-cookie": cookie });
      }

      if (request.method !== "GET") return answer(405, "text/plain", "");
      const [folder, rest] = path.startsWith("/login/") ? [PAGES, path.slice("/login".length)] : [WEB, path];
      const file = join(folder, normalize(rest.endsWith("/") ? `${rest}index.html` : rest));
      if (!file.startsWith(folder + sep) || !TYPES[extname(file)]) return answer(404, "text/plain", "Not found\n");
      return answer(200, TYPES[extname(file)], await readFile(file));
    } catch (error) {
      if (error instanceof LoginError) return json(error.code === "busy" ? 429 : 400, { code: error.code, message: error.message });
      // A path that names no readable file (missing, a folder, or not a valid file name) is simply not found.
      if (["ENOENT", "EISDIR", "ERR_INVALID_ARG_VALUE"].includes(error.code) || error instanceof URIError)
        return answer(404, "text/plain", "Not found\n");
      console.error("Login server: request failed");
      return answer(500, "text/plain", "Server error\n");
    }
  });
  // Drop stale records even when the demo has been left idle.
  const timer = setInterval(() => { state.cleanup(); login.cleanup(); }, 60_000);
  timer.unref();
  server.once("close", () => clearInterval(timer));
  return server;
}

// The oldest Node.js this example and its tests run on; package.json "engines" says the same.
export const NODE_MAJOR = 22;

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  // Say so plainly, before an older Node.js fails later with a less clear error.
  if (Number(process.versions.node.split(".")[0]) < NODE_MAJOR) {
    console.error(`Qoltanba needs Node.js ${NODE_MAJOR} or newer, but this is Node.js ${process.versions.node}.\nInstall Node.js ${NODE_MAJOR} or a later LTS release and start it again.`);
    process.exit(1);
  }
  const port = Number(process.env.PORT ?? 8787);
  const domain = `127.0.0.1:${port}`;
  const login = createLogin({ domain, network: "test", check: await loadCheck() });
  createApp({ domain, login }).listen(port, "127.0.0.1", () => {
    console.log(`Signature page:  http://${domain}/\nSign-in example: http://${domain}/login/`);
  });
}
