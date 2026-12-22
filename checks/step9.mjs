// Several pages open at the same time. Run: node checks/step9.mjs <folder for pictures>
import { mkdtempSync, writeFileSync, readFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { check, sleep, tab, LOADED, nudge, pick, run, fresh } from "./lib.mjs";
import { open } from "./editor.mjs";

const dir = mkdtempSync(join(tmpdir(), "nudge-many-")), NAMES = ["Home", "About", "Contact", "מוצרים"];
NAMES.forEach((n, i) => writeFileSync(join(dir, `page${i + 1}.html`), `<!DOCTYPE html><html${i === 3 ? ' dir="rtl"' : ""}><head><meta charset="utf-8"><title>${n}</title><style>body{margin:0;font:20px Arial}h1{padding:20px;margin:0}p{height:${900 + i * 300}px;margin:0}</style></head><body><h1 id="t">${n} title</h1><p>Text ${i + 1}</p></body></html>`));
const list = t => t.js("[...document.querySelectorAll('#open-list .open-page')].map(r=>r.querySelector('b').textContent+(r.querySelector('[aria-current]')?'*':'')+r.querySelector('i').textContent).join()");
const done = (t, n) => t.until(`document.getElementById('loading').hidden && document.querySelectorAll('.frame').length===${n * 2} && document.getElementById('start').hidden`, n + " pages");
const go = (t, i) => t.js(`document.querySelectorAll('#open-list .open-page button:first-child')[${i}].click()`);
// The editor's helpers, with a page from the list open in it.
const four = async ctx => { const t = await open(null, ctx); await t.js("document.querySelector('#open').click()"); await pick(t, dir); await t.until("document.querySelectorAll('#pages button').length===4", "list"); await t.js("document.getElementById('open-all').click()"); await done(t, 5); await t.js("document.querySelectorAll('#open-list .close')[0].click()"); await done(t, 4); await go(t, 0); await sleep(150); await t.prepareAgain(); return t; };

await run({
  async choose() {
    const t = await tab(nudge); await sleep(300); await pick(t, dir); await t.until("document.querySelectorAll('#pages button').length===4", "list");
    check("a button opens all pages, and says how many", (await t.js("document.getElementById('open-all').textContent")) === "Open all 4 pages" && await t.js("document.getElementById('open-ticked').disabled"));
    await t.js("document.querySelectorAll('#pages input')[1].click();document.querySelectorAll('#pages input')[3].click()"); await t.shot("s9-1-choose");
    check("ticking pages", (await t.js("document.getElementById('open-ticked').textContent")) === "Open the 2 ticked pages", await t.js("document.getElementById('open-ticked').textContent"));
    await t.js("document.getElementById('open-ticked').click()"); await done(t, 2); check("only the ticked pages open", (await list(t)) === "About*,מוצרים", await list(t));
    await t.js("document.getElementById('open').click()"); await t.js("document.querySelectorAll('#pages button')[0].click()"); await done(t, 3); check("one more page opens next to them", (await list(t)) === "About,מוצרים,Home*", await list(t));
    await t.js("document.getElementById('open').click()"); await t.js("document.querySelectorAll('#pages button')[1].click()"); await sleep(700); check("a page that is open already is not opened twice", (await list(t)) === "About*,מוצרים,Home", await list(t));
    await t.js("document.getElementById('close-all').click()"); check("close all goes back to the start", await t.js("!document.getElementById('start').hidden && !document.querySelector('.frame') && document.getElementById('close-start').hidden && !document.body.classList.contains('working')"));
    await t.js("document.getElementById('try-sample').click()"); await t.until(LOADED, "sample"); check("and Nudge goes on normally", (await t.js("document.querySelectorAll('.frame').length")) === 2 && await t.js("document.getElementById('open-pages').hidden")); check("choose: no errors", !t.log.length && !t.net.length, t.log.join());
  },
  async work() {
    const ctx = await fresh(), t = await four(ctx); check("all pages are open", (await list(t)) === "Home*,About,Contact,מוצרים", await list(t));
    const over = await t.json("(f=>f.some((a,i)=>f.some((b,j)=>i!==j&&a.left<b.right&&b.left<a.right&&a.top<b.bottom&&b.top<a.bottom)))([...document.querySelectorAll('.frame')].map(f=>f.getBoundingClientRect()))"); check("no page covers another", over === false);
    await t.deep("h1"); await t.set("text-size", 50); await t.saved();
    await t.press("fit"); await sleep(100); await t.shot("s9-2-all");
    // Click straight on the second page, on the canvas.
    const at = await t.json("(r=>[r.x+r.width/2,r.y+r.height/2])(document.querySelectorAll('.frame')[2].getBoundingClientRect())"); await t.click(...at); await sleep(150);
    check("a click on another page starts working there", (await list(t)) === "Home1,About*,Contact,מוצרים" && !!await t.json("P()"), await list(t)); await go(t, 1); await sleep(100); await t.prepareAgain();
    check("undo belongs to each page", await t.js("document.getElementById('undo').disabled")); await t.deep("h1"); check("the outline is on the item", await t.picked("h1")); await t.set("text-color", "#ff0000"); await t.set("text-size", 60);
    // In the second row the outline must also be right.
    await go(t, 3); await sleep(100); await t.prepareAgain(); await t.deep("h1"); check("also in the second row, right to left", await t.picked("h1"));
    const box = await t.mid("h1"); await t.click(...box, 0, 2); await t.all(); await t.type("שלום"); await t.esc(); check("typing works there", (await t.js("Q('h1',1).textContent")) === "שלום", await t.js("Q('h1',1).textContent"));
    await t.press("add-comment"); const p = await t.box("p"); await t.click(p.x + p.w / 2, p.y + 60); await t.type("note four"); await go(t, 0); await sleep(150); await t.prepareAgain();
    check("a note is kept when you go to another page", (await list(t)) === "Home*1,About2,Contact,מוצרים2", await list(t)); await t.press("undo"); check("undo only changes this page", (await list(t)) === "Home*,About2,Contact,מוצרים2" && (await t.css("h1", "font-size")) === "40px", await list(t)); await t.press("redo");
    check("the button counts all pages", (await t.js("document.getElementById('count').textContent")) === "5");
    await t.press("export-open"); await sleep(200); const text = await t.js("document.getElementById('export-text').textContent"); await t.shot("s9-3-export"); console.log(text.split("\n").map(l => "     | " + l).join("\n"));
    check("the list has the three changed pages only", (await t.js("document.getElementById('export-title').textContent")) === "5 changes for Claude on 3 pages" && text.includes("Page 1 of 3: Home") && text.includes("Page 3 of 3: מוצרים") && !text.includes("Contact") && text.includes("50px") && text.includes("60px") && text.includes("שלום") && text.includes("note four"));
    await t.downloads(dir); await t.press("export-json"); for (let i = 0; i < 30 && !existsSync(join(dir, "website-changes.json")); i++) await sleep(100); await sleep(100);
    const j = JSON.parse(readFileSync(join(dir, "website-changes.json"), "utf8")); check("the JSON file has them too", j.pages.map(p => p.page.file.split("/").pop() + p.changes.length + p.notes.length).join() === "page1.html10,page2.html20,page4.html11", JSON.stringify(j.pages.map(p => [p.page.file, p.changes.length, p.notes.length])));
    await t.press("export-close"); await t.press("compare"); await sleep(400); check("before / after for one of the pages", (await t.js("[...document.querySelectorAll('.frame')].filter(f=>f.offsetParent).length")) === 10); await t.shot("s9-4-compare"); await go(t, 1); await sleep(300);
    check("going back and forth keeps it", (await t.js("document.getElementById('compare').ariaPressed")) === "false"); await sleep(400); await t.close();
    const u = await tab(nudge, 2000, 900, ctx); await done(u, 4); await sleep(300); check("after closing Nudge all pages come back", (await list(u)) === "Home1,About*2,Contact,מוצרים2", await list(u));
    await u.js("document.querySelectorAll('#open-list .close')[1].click()"); await sleep(200); check("closing one page keeps the others", (await list(u)) === "Home1,Contact*,מוצרים2", await list(u));
    await u.js("document.getElementById('open').click()"); await u.until("document.querySelectorAll('#recent-list > div').length===5", "recent"); check("its changes stay saved", /About\s*2 changes/.test(await u.js("document.getElementById('recent-list').innerText")), await u.js("document.getElementById('recent-list').innerText"));
    check("work: no errors", !t.log.length && !u.log.length && !t.net.length && !u.net.length, t.log.concat(u.log).join());
  },
});
