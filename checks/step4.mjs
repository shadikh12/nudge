// Step 4: undo, saving, before / after, notes. Run: node checks/step4.mjs <folder for pictures>
import { createHash } from "node:crypto";
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { root, check, sleep, run, pick, fresh, LOADED } from "./lib.mjs";
import { open, ALT, CTRL, SHIFT } from "./editor.mjs";
const near = (a, b, by = 1) => Math.abs(a - b) <= by;
// Compare pages without the changing addresses of pictures and the order inside style="".
const LOOK = String.raw`[0,1].map(i=>document.querySelectorAll('.frame.on iframe')[i].contentDocument.body.outerHTML.replace(/blob:[^\s"')&]+/g,'')).join().replace(/style="([^"]*)"/g,(m,v)=>v.split(';').map(x=>x.trim()).sort().join(';'))`;
const undo = t => t.key("z", "KeyZ", 90, CTRL), redo = t => t.key("y", "KeyY", 89, CTRL);

await run({
  async undo() {
    const t = await open(), states = [await t.js(LOOK)], act = async (name, f) => { await f(); const now = await t.js(LOOK); check(`${name} really changed the page`, now !== states.at(-1)); states.push(now); };
    await t.deep("h1");
    await act("colour", () => t.set("text-color", "#ff0000"));
    await act("move", async () => t.drag(...await t.mid("h1"), 30, 20, ALT));
    await act("text", async () => { await t.press("edit-text"); await t.all(); await t.type("שלום"); await t.press("done"); });
    await act("size", () => t.set("width", 333));
    await act("duplicate", () => t.press("layer-copy"));
    await act("order", () => t.press("layer-up"));
    await act("delete", () => t.press("layer-delete"));
    await act("hide", async () => { await t.deep(".button"); await t.press("layer-hide"); });
    await act("delete a group", async () => { await t.esc(); await t.show(".card", 0, 1); await t.click(...await t.mid(".card", 0, 1)); await t.press("layer-delete"); });
    const wrong = []; for (let i = states.length - 2; i >= 0; i--) { await undo(t); if (await t.js(LOOK) !== states[i]) wrong.push("undo to " + i); }
    check("undo goes back through every step", !wrong.length, wrong.join()); check("at the start undo is off", await t.js("document.getElementById('undo').disabled") && await t.original(0) && await t.original(1));
    for (let i = 1; i < states.length; i++) { await redo(t); if (await t.js(LOOK) !== states[i]) wrong.push("redo to " + i); }
    check("redo goes forward through every step", !wrong.length, wrong.join()); check("at the end redo is off", await t.js("document.getElementById('redo').disabled"));
    for (let i = 0; i < 12; i++) await t.press("undo"); await t.show("h1"); await t.deep("h1"); for (let i = 0; i < 5; i++) await t.key("ArrowRight", "ArrowRight", 39); await undo(t); check("holding an arrow key is one step", await t.original(0));
    await t.set("text-size", 50); await undo(t); await t.set("text-size", 60); check("a new change after undo clears redo", await t.js("document.getElementById('redo').disabled")); check("undo: no errors", !t.log.length, t.log.join());
  },
  async save() {
    const c = await fresh(), t = await open(join(root, "checks/edit"), c); await t.deep("#btn"); await t.set("fill-color", "#ff0000"); await t.deep("#one"); await t.press("edit-text"); await t.all(); await t.type("نص عربي"); await t.press("done"); await t.press("layer-copy");
    await t.press("add-picture"); await t.press("prompt-cancel").catch(() => {}); await pick(t, join(root, "checks/hard/shop_files/photo.svg"), "picture"); await sleep(400); const m = await t.box("#one"); await t.click(m.x + m.w / 2, m.y + 2); await sleep(200);
    const mine = await t.js(LOOK); check("a new picture was added", await t.js("Q('img')?.naturalWidth===200")); await t.saved(); check("the header says it is saved", (await t.js("document.getElementById('saved').textContent")) === "Saved on this computer"); await t.close();
    const u = await (await import("./lib.mjs")).tab((await import("./lib.mjs")).nudge, 2000, 900, c); await u.until(LOADED, "page after closing"); await sleep(500);
    check("closing and opening Nudge brings everything back", (await u.js(LOOK)) === mine, await u.js("document.querySelector('.frame.on iframe').contentDocument.body.innerHTML")); check("the picture from the computer is back too", await u.js("document.querySelector('.frame.on iframe').contentDocument.querySelector('img').naturalWidth===200"));
    await u.js("document.getElementById('open').click()"); await u.until("document.querySelectorAll('#recent-list > div').length===1", "list of pages"); await u.shot("s4-1-recent"); check("the list shows the page and how many changes", (await u.js("document.getElementById('recent-list').innerText")).includes("4 changes"), await u.js("document.getElementById('recent-list').innerText"));
    await pick(u, join(root, "checks/edit")); await u.until("document.getElementById('start').hidden && !document.getElementById('toast').hidden && " + LOADED, "same folder again"); await sleep(500); check("choosing the same folder again keeps the changes", (await u.js(LOOK)) === mine);
    await u.js("document.getElementById('toast-again').click()"); check("Start again from the original", await u.js("document.getElementById('count').hidden && document.querySelector('.frame.on iframe').contentDocument.querySelector('#one').textContent==='למחיקה'")); await u.js("document.getElementById('undo').click()"); check("and that can be undone", (await u.js(LOOK)) === mine);
    await u.js("document.getElementById('open').click()"); await u.until("document.querySelector('#recent-list > div button:last-child')", "list"); await u.js("document.querySelector('#recent-list > div button:last-child').click()"); check("Remove asks before it deletes my changes", (await u.js("document.querySelector('#recent-list > div button:last-child').textContent")) === "Delete my changes?");
    await u.js("document.querySelector('#recent-list > div button:last-child').click()"); await u.until("document.getElementById('recent').hidden", "removed"); check("removed from the list", true); check("save: no internet requests", !t.net.length && !u.net.length); check("save: no errors", !t.log.length && !u.log.length, t.log.concat(u.log).join());
  },
  async originals() {
    // A page with its own scripts, missing files and pictures, edited and opened again. Its files must stay as they were.
    const dir = mkdtempSync(join(tmpdir(), "nudge-page-")); cpSync(join(root, "checks/hard"), dir, { recursive: true });
    const hash = () => { const h = createHash("sha1"); for (const f of readdirSync(dir, { recursive: true, withFileTypes: true }).filter(f => f.isFile()).map(f => join(f.parentPath, f.name)).sort()) h.update(f).update(readFileSync(f)); return h.digest("hex"); }, before = hash();
    const c = await fresh(), t = await open(dir, c); await t.deep(".full"); await t.set("fill-color", "#00ff00"); await t.deep("#pic"); await t.set("width", 77); await t.saved(); const mine = await t.js(LOOK); await t.s("Page.reload"); await sleep(400); await t.until(LOADED, "hard page again"); await sleep(600);
    check("a difficult page comes back the same after a reload", (await t.js(LOOK)) === mine && await t.js("document.querySelector('.frame.on iframe').contentDocument.querySelector('#pic').naturalWidth===200")); check("the original files never change", hash() === before); check("saved pages still run no scripts", await t.js("!window.hacked")); check("originals: no internet requests", !t.net.length); check("originals: no errors", !t.log.length, t.log.join()); rmSync(dir, { recursive: true, force: true });
  },
  async compare() {
    const t = await open(); await t.deep("h1"); await t.set("text-color", "#ff0000"); await t.press("compare"); await t.until("document.querySelectorAll('.frame.on iframe').length===4 && [...document.querySelectorAll('.frame.on iframe')].every(f=>f.contentDocument?.body?.childElementCount)", "originals"); await sleep(500); await t.shot("s4-2-compare");
    const f = await t.json("[...document.querySelectorAll('.frame.on')].map(f=>({x:f.getBoundingClientRect().x,r:f.getBoundingClientRect().right,h:f.offsetHeight,c:getComputedStyle(f.firstChild.contentDocument.querySelector('h1')).color}))");
    check("the original stands next to my version", f.length === 4 && f[2].r < f[0].x && f[0].r < f[3].x && f[3].r < f[1].x && f[2].c !== f[0].c && f[0].c === "rgb(255, 0, 0)", JSON.stringify(f)); check("all four fit in the window", f[2].x >= 264 && f[1].r <= 1704);
    const o = await t.json("(r=>[r.x+r.width/2,r.y+60])(document.querySelectorAll('.frame.on')[2].getBoundingClientRect())"); await t.esc(); await t.click(...o); check("the original can't be edited", !await t.json("P()")); await t.deep("h1"); check("my version can still be edited", await t.picked("h1"));
    await t.press("compare"); check("pressing again hides the original", await t.js("[...document.querySelectorAll('.frame.on')].filter(f=>f.offsetParent).length===2")); check("compare: no errors", !t.log.length, t.log.join());
  },
  async notes() {
    const t = await open(), b = await t.mid(".button"); await t.press("add-comment"); await t.click(...b); check("clicking a spot opens a note with its mark", await t.visible("note") && await t.js("document.querySelectorAll('.pin').length===1")); await t.type("להגדיל את זה"); await t.shot("s4-3-note"); await t.press("note-save");
    check("a numbered mark stays on the page", await t.js("document.querySelectorAll('.pin').length===1 && document.querySelector('.pin').textContent==='1'")); const p = await t.json("(r=>[r.x,r.bottom])(document.querySelector('.pin').getBoundingClientRect())"); check("at the place I clicked", near(p[0], b[0], 16) && near(p[1], b[1], 16), JSON.stringify([p, b])); check("a note doesn't change the page", await t.original(0) && await t.original(1));
    await t.press("add-comment"); await t.click(...await t.mid("h1", 1)); await t.type("Second"); await t.mouse("mouseMoved", 1300, 100); await t.click(1310, 780); check("clicking elsewhere keeps the note", await t.js("document.querySelectorAll('.pin').length===2 && document.getElementById('count').textContent==='2'"));
    const at = () => t.json("(r=>[r.x+10,r.y+10])(document.querySelector('.pin').getBoundingClientRect())"); await t.click(...await at()); check("a click on the mark opens the note again", await t.visible("note") && (await t.value("note-text")) === "להגדיל את זה");
    await t.key("Escape", "Escape", 27); await t.deep(".button"); const q = await at(); await t.drag(...[(await t.box(".button")).x + 12, (await t.mid(".button"))[1]], 50, 30, ALT); const r = await at(); check("the mark follows its item", near(r[0] - q[0], 50) && near(r[1] - q[1], 30), JSON.stringify([q, r]));
    await t.saved(); await t.s("Page.reload"); await sleep(300); await t.until(LOADED, "reload"); await sleep(500); check("notes are saved", await t.js("document.querySelectorAll('.pin').length===2"));
    await t.click(...await at()); await t.press("note-delete"); check("a note can be deleted", await t.js("document.querySelectorAll('.pin').length===1")); await t.press("undo"); check("and brought back", await t.js("document.querySelectorAll('.pin').length===2")); check("notes: no errors", !t.log.length, t.log.join());
  },
});
