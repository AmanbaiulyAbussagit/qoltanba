// Shared by the main page and the sign-in example: the worker, the languages and a few page helpers.

const worker = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
const waiting = new Map();
let last = 0;
const settle = (id, finish) => {
  const promise = waiting.get(id);
  waiting.delete(id);
  if (promise) finish(promise);
};
worker.onmessage = ({ data }) =>
  settle(data.id, ({ resolve, reject }) => ("error" in data ? reject(new Error(data.error)) : resolve(data.result)));
worker.onerror = () => {
  for (const id of [...waiting.keys()]) settle(id, ({ reject }) => reject(new Error("library")));
};

/** Runs an action of worker.mjs. */
export const run = (action, input = {}) =>
  new Promise((resolve, reject) => {
    last += 1;
    waiting.set(last, { resolve, reject });
    worker.postMessage({ id: last, action, input });
  });

export const $ = (id) => document.getElementById(id);

/** The words for a key in the current language. Set by `translate`. */
let words = () => "";

const LANGUAGES = ["en", "kk", "ru"];
const known = (name) => LANGUAGES.find((l) => l === name?.toLowerCase().split("-")[0]);
// The visitor's choice, or the first of the browser's languages that the page speaks.
let language = known(localStorage.getItem("language")) ?? navigator.languages.map(known).find(Boolean) ?? "en";

/** Fills every element marked data-t, and again when a language button is pressed. Returns the lookup. */
export function translate(texts, changed = () => {}) {
  const t = (key) => texts[key][LANGUAGES.indexOf(language)];
  words = t;
  const show = () => {
    document.documentElement.lang = language;
    document.title = t("page-title");
    // A button that is working says so; `busy` gives it its words back.
    for (const element of document.querySelectorAll("[data-t]:not(:disabled)")) element.textContent = t(element.dataset.t);
    for (const button of document.querySelectorAll("[data-language]"))
      button.setAttribute("aria-pressed", String(button.dataset.language === language));
    changed();
  };
  for (const button of document.querySelectorAll("[data-language]"))
    button.onclick = () => {
      language = button.dataset.language;
      localStorage.setItem("language", language);
      show();
    };
  show();
  return t;
}

/** Says something to screen readers without moving the focus. Needs an element with id "announce" and role "status". */
export function announce(text) {
  const box = $("announce");
  if (!box) return;
  box.textContent = "";
  // A new text node after a pause, so that the same words are read again.
  setTimeout(() => (box.textContent = text), 50);
}

/**
 * Copies text and says so on the button for a moment. Without clipboard access (a page opened over plain
 * http from another computer, or a refused permission) `fallback` selects the text for the visitor to copy, and
 * the button tells how.
 */
export async function copy(button, text, done, fallback = () => {}, manually = done) {
  let said = done;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    fallback();
    said = manually;
  }
  button.textContent = said;
  announce(said);
  setTimeout(() => (button.textContent = words(button.dataset.t)), 2000);
}

/** Marks a button as working while `task` runs. */
export async function busy(button, label, task) {
  button.disabled = true;
  button.textContent = label;
  try {
    return await task();
  } finally {
    button.disabled = false;
    button.textContent = words(button.dataset.t);
  }
}
