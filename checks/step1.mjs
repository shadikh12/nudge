// Step 1: import and canvas. Run: node checks/step1.mjs <folder for pictures>
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { createHash } from "node:crypto";
import { root, check, sleep, tab, LOADED, nudge, pick, run } from "./lib.mjs";

// Position and look of every item, in page order.
const MEASURE = `(doc=>{const w=doc.defaultView;w.scrollTo(0,0);return [...doc.body.querySelectorAll('*')].map(e=>{const r=e.getBoundingClientRect(),c=w.getComputedStyle(e);
 return {t:e.localName,id:e.id,r:[r.x,r.y+w.scrollY,r.width,r.height].map(v=>Math.round(v*100)/100),c:[c.color,c.backgroundColor,c.fontSize,c.fontWeight,c.fontFamily,c.display,c.direction,c.letterSpacing,c.borderRadius,c.padding,c.margin].join('|')}})})`;

async function same(name, t, file) {
  for (const [i, w, h] of [[0, 1280, 800], [1, 390, 844]]) {
    const o = await tab(pathToFileURL(join(root, file)).href, w, h);
    await sleep(250);
    const [a, b] = [await o.js(MEASURE + "(document)"), await t.js(MEASURE + `(document.querySelectorAll('.frame iframe')[${i}].contentDocument)`)];
    const diff = a.map((x, k) => [x, b[k]]).filter(([x, y]) => x.t !== "noscript" && x.t !== "sticky" && JSON.stringify(x) !== JSON.stringify(y));
    check(`${name} at ${w}px: all ${a.length} items match the original`, a.length === b.length && !diff.length, `${a.length}/${b.length} ${diff.length} differ: ` + JSON.stringify(diff.slice(0, 4)));
  }
}
const hash = d => readdirSync(d, { recursive: true }).map(f => join(d, f)).filter(f => statSync(f).isFile()).map(f => createHash("sha1").update(readFileSync(f)).digest("hex")).join();

const jobs = {
  async sample() {
    const t = await tab(nudge); await t.until("!document.getElementById('start').hidden", "start"); await t.shot("1-start");
    // The button only works once the Rust part is running.
    await t.until("document.getElementById('try-sample').click(),document.querySelectorAll('.frame').length===2", "sample"); await t.until(LOADED, "frames"); await sleep(300);
    await same("sample", t, "app/sample/index.html"); await t.shot("2-sample");
    check("sample: nothing reported missing", await t.js("document.getElementById('missing-button').hidden"));
    const T = "document.getElementById('world').style.transform", box = "JSON.stringify(document.querySelector('.frame').getBoundingClientRect())";
    const f0 = JSON.parse(await t.js(box));
    await t.s("Input.dispatchMouseEvent", { type: "mousePressed", x: 500, y: 400, button: "left", clickCount: 1 });
    await t.s("Input.dispatchMouseEvent", { type: "mouseMoved", x: 560, y: 430, button: "left", buttons: 1 });
    await t.s("Input.dispatchMouseEvent", { type: "mouseReleased", x: 560, y: 430, button: "left" });
    const f1 = JSON.parse(await t.js(box));
    check("drag moves the canvas", Math.abs(f1.x - f0.x - 60) < 1 && Math.abs(f1.y - f0.y - 30) < 1, JSON.stringify([f0, f1]));
    await t.s("Input.dispatchMouseEvent", { type: "mouseWheel", x: 300, y: 300, deltaX: 0, deltaY: -100, modifiers: 2 }); await sleep(120);
    const f2 = JSON.parse(await t.js(box)), at = (f, p, q) => [(p - f.x) / f.width, (q - f.y) / f.height];
    check("Ctrl + wheel zooms at the mouse", f2.width > f1.width * 1.1 && at(f1, 300, 300 ).every((v, i) => Math.abs(v - at(f2, 300, 300)[i]) < .002), JSON.stringify([f1, f2]));
    check("the browser window itself did not zoom", await t.js("visualViewport.scale===1"));
    await t.s("Input.dispatchMouseEvent", { type: "mouseWheel", x: 300, y: 300, deltaX: 0, deltaY: 200 }); await sleep(120);
    check("wheel scrolls", Math.abs(JSON.parse(await t.js(box)).y - f2.y + 200) < 1);
    for (let i = 0; i < 40; i++) await t.js("document.getElementById('zoom-in').click()"); const big = await t.js(T);
    for (let i = 0; i < 40; i++) await t.js("document.getElementById('zoom-out').click()"); const small = await t.js(T);
    check("zoom stops at 800% and 5%", big.includes("scale(8)") && small.includes("scale(0.05)"), big + small);
    await t.js("document.getElementById('fit').click()"); const r = JSON.parse(await t.js("JSON.stringify([...document.querySelectorAll('.frame')].map(f=>f.getBoundingClientRect()))"));
    check("both screens fit in the window", r[0].left >= 264 && r[1].right <= 1704, JSON.stringify(r));
    await t.s("Emulation.setDeviceMetricsOverride", { width: 800, height: 700, deviceScaleFactor: 1, mobile: false }); await sleep(200); await t.shot("4-small-window");
    check("no errors in the app", !t.log.length, t.log.join()); check("sample: no internet requests", !t.net.length, t.net.join());
  },
  async hard() {
    const dir = join(root, "checks/hard"), before = hash(dir), t = await tab(nudge); await sleep(400);
    await pick(t, dir); await t.until("document.querySelectorAll('#pages button').length===2", "page list"); await t.shot("5-choose");
    await t.js("[...document.querySelectorAll('#pages button')].find(b=>b.textContent.endsWith('shop.html')).click()"); await t.until(LOADED, "frames"); await sleep(600);
    const D = "document.querySelector('.frame iframe').contentDocument", P = "document.querySelectorAll('.frame iframe')[1].contentDocument";
    check("page scripts did not run", await t.js(`!window.hacked && !${D}.querySelector('[data-hacked]')`));
    check("no internet requests", !t.net.length, t.net.join());
    check("screen-height section is one screen tall", await t.js(`${D}.querySelector('.full').offsetHeight===800 && ${P}.querySelector('.full').offsetHeight===844`));
    check("landscape rule on computer only", await t.js(`getComputedStyle(${D}.querySelector('.orient')).fontSize==='30px' && getComputedStyle(${P}.querySelector('.orient')).fontSize==='16px'`));
    check("live link found its saved picture", await t.js(`${D}.querySelector('#pic').naturalWidth===200`));
    check("waiting picture is shown", await t.js(`${D}.querySelector('#lazy').naturalWidth===200`));
    check("picture choice per screen", await t.js(`${D}.querySelector('#art').currentSrc!==${D}.querySelector('#art').src && ${P}.querySelector('#art').currentSrc===${P}.querySelector('#art').src`));
    check("script inside a list still counts for last-child", await t.js(`getComputedStyle(${D}.querySelectorAll('li')[2]).color==='rgb(255, 0, 0)'`));
    check("frame is as tall as its page", await t.js(`[...document.querySelectorAll('.frame')].every(f=>{const r=f.firstChild.contentDocument.documentElement;return f.offsetHeight>2000&&r.scrollHeight<=f.offsetHeight})`));
    const m = await t.js("document.getElementById('missing-list').innerText||document.getElementById('missing-list').textContent"); 
    check("missing list names the right things", ["Rubik", "Shop", "lost.jpg", "x-missing.png", "youtube"].every(x => m.includes(x)) && !m.includes("photo.svg"), m);
    await same("hard page", t, "checks/hard/shop.html");
    await t.js("document.getElementById('missing-button').click()"); await t.shot("3-hard");
    check("original files are unchanged", hash(dir) === before); check("no errors in the app", !t.log.length, t.log.join());
  },
  async old() {
    const t = await tab(nudge); await sleep(400); await pick(t, join(root, "checks/hard/old")); await t.until(LOADED, "frames"); await sleep(300);
    check("old Hebrew encoding is readable", await t.js("document.querySelector('.frame iframe').contentDocument.body.innerText.includes('שלום עולם') && document.getElementById('page-name').textContent==='ישן'"));
    await same("old page", t, "checks/hard/old/old.html");
  },
  async drop() {
    const drop = async (t, files) => { for (const type of ["dragEnter", "dragOver", "dragOver", "drop"]) { await t.s("Input.dispatchDragEvent", { type, x: 700, y: 200, data: { items: [], files, dragOperationsMask: 1 } }); await sleep(120); } };
    const t = await tab(nudge); await sleep(400); const old = join(root, "checks/hard/old");
    await drop(t, [join(root, "app/sample/css")]); await t.until("document.getElementById('message').innerText.includes('no web page')", "message after dropping a wrong folder");
    await drop(t, [old]); await t.until(LOADED, "dropped folder");
    check("dropping a folder opens it", await t.js("document.getElementById('page-name').textContent==='ישן' && !document.body.classList.contains('dropping')"));
    const u = await tab(nudge); await sleep(400); await drop(u, [join(old, "old.html")]); await u.until(LOADED, "dropped file"); check("dropping a single file opens it", true);
    await drop(u, [join(root, "app"), old]); await u.until("document.getElementById('message').innerText.includes('one folder')", "message for several folders"); check("dropping several folders gives a clear message", true);
    check("drop: no errors in the app", !t.log.length && !u.log.length, t.log.concat(u.log).join());
  },
  async wrong() {
    const t = await tab(nudge); await sleep(400); await pick(t, join(root, "app/sample/css"));
    await t.until("document.getElementById('message').innerText.includes('no web page')", "message"); check("a folder without a page gives a clear message", true);
  },
};
await run(jobs);
