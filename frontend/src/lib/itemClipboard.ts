// Copy and paste of items as SNBT: the system clipboard when the browser allows it, and a copy
// kept for this browser session as a fallback (reading the clipboard needs a permission some
// browsers never grant).

const KEY = 'mcm-item-clipboard';

function remembered(): string | null {
  try {
    return sessionStorage.getItem(KEY);
  } catch {
    return null;
  }
}

/** Looks like an item: `{id: "minecraft:…", …}` (the server checks it properly). */
export const looksLikeItem = (text: string) =>
  /^\{[\s\S]*\bid\s*:\s*"?[a-z0-9_.-]+:?[a-z0-9_./-]*"?/i.test(text.trim());

export async function copyItem(snbt: string) {
  try {
    sessionStorage.setItem(KEY, snbt);
  } catch {
    // private mode: the system clipboard still has it
  }
  try {
    await navigator.clipboard.writeText(snbt);
  } catch {
    // no clipboard access (http, permissions): the session copy is enough for pasting here
  }
}

/** The item to paste: the system clipboard if it holds one, else the last item copied here. */
export async function readItem(): Promise<string | null> {
  try {
    const text = (await navigator.clipboard.readText()).trim();
    if (looksLikeItem(text)) return text;
  } catch {
    // not allowed: fall back to the session copy
  }
  return remembered();
}
