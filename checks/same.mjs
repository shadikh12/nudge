// Compares a page in Nudge with the same page opened directly in Chrome.
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { root, check, sleep, tab } from "./lib.mjs";

// Position and look of every item, in page order.
const MEASURE = `(doc=>{const w=doc.defaultView;w.scrollTo(0,0);return [...doc.body.querySelectorAll('*')].map(e=>{const r=e.getBoundingClientRect(),c=w.getComputedStyle(e);
 return {t:e.localName,id:e.id,r:[r.x,r.y+w.scrollY,r.width,r.height].map(v=>Math.round(v*100)/100),c:[c.color,c.backgroundColor,c.fontSize,c.fontWeight,c.fontFamily,c.display,c.direction,c.letterSpacing,c.borderRadius,c.padding,c.margin].join('|')}})})`;

export async function same(name, t, file, before = "") {
  for (const [i, w, h] of [[0, 1280, 800], [1, 390, 844]]) {
    const o = await tab(pathToFileURL(resolve(root, file)).href, w, h);
    await sleep(250); if (before) await o.js(before);
    const [a, b] = [await o.js(MEASURE + "(document)"), await t.js(MEASURE + `(document.querySelectorAll('.frame.on iframe')[${i}].contentDocument)`)];
    const diff = a.map((x, k) => [x, b[k]]).filter(([x, y]) => x.t !== "noscript" && x.t !== "sticky" && JSON.stringify(x) !== JSON.stringify(y));
    check(`${name} at ${w}px: all ${a.length} items match the original`, a.length === b.length && !diff.length, `${a.length}/${b.length} ${diff.length} differ: ` + JSON.stringify(diff.slice(0, 4)));
  }
}
