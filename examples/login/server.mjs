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
  const sessionOf = (request) => /(?:^|;\s*)session=([\w-]{43})(?:;|$)/.exec(request.headers.cookie ?? "")?.[1];

  const api = {
    "GET /api/me": (request) => ({ data: state.account(sessionOf(request)) }),
    "POST /api/challenge": () => {
      state.admit();
      return { data: login.challenge() };
    },
    "POST /api/login": async (request) => {
      const text = await body(request);
      // Junk (another site, an unknown, used or expired nonce) is refused before it costs any budget.
      login.screen(text);
      state.admit();
      const { id, data } = state.signIn(sessionOf(request), () => login.verify(text));
      return { data, cookie: `session=${id}; HttpOnly; SameSite=Strict; Path=/; Max-Age=${SESSION_SECONDS}` };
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

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const port = Number(process.env.PORT ?? 8787);
  const domain = `127.0.0.1:${port}`;
  const login = createLogin({ domain, network: "test", check: await loadCheck() });
  createApp({ domain, login }).listen(port, "127.0.0.1", () => {
    console.log(`Signature page:  http://${domain}/\nSign-in example: http://${domain}/login/`);
  });
}
