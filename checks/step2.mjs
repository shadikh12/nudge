// Step 2: select, move, resize, edit text. Run: node checks/step2.mjs <folder for pictures>
import { join } from "node:path";
import { root, check, sleep, tab, LOADED, nudge, pick, run } from "./lib.mjs";

const ALT = 1, CTRL = 2, SHIFT = 8;
async function open(folder) {
  const t = await tab(nudge); await sleep(300);
  if (folder) { await pick(t, folder); await sleep(400); if (await t.js("document.querySelectorAll('#pages button').length>1")) await t.js("[...document.querySelectorAll('#pages button')].find(b=>b.textContent.endsWith('shop.html')).click()"); }
  else await t.js("document.getElementById('try-sample').click()");
  await t.until(LOADED, "frames"); await sleep(400);
  const prepare = () => t.js(`window.D=i=>document.querySelectorAll('.frame iframe')[i].contentDocument;
    window.Q=(s,i=0,n=0)=>D(i).querySelectorAll(s)[n];
    window.B=(s,i=0,n=0)=>{const f=document.querySelectorAll('.frame')[i].getBoundingClientRect(),z=f.width/[1280,390][i],r=Q(s,i,n).getBoundingClientRect();return{x:f.x+r.x*z,y:f.y+r.y*z,w:r.width*z,h:r.height*z,z,rw:r.width,rh:r.height}};
    window.P=()=>{const p=document.getElementById('pick');if(p.hidden)return null;const r=p.getBoundingClientRect();return{x:r.x,y:r.y,w:r.width,h:r.height}};
    window.CLEAN=i=>{const c=D(i).body.cloneNode(true);return c.outerHTML}; window.START=[CLEAN(0),CLEAN(1)]`);
  await prepare();
  const fresh = async () => { await t.js("D(0).old=1;document.getElementById('try-sample').click()"); await t.until("!document.querySelector('.frame iframe')?.contentDocument?.old && " + LOADED, "fresh page"); await sleep(60); await prepare(); };
  const json = async e => JSON.parse(await t.js(`JSON.stringify(${e})`));
  const mouse = (type, x, y, o = {}) => t.s("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" && !o.buttons ? "none" : "left", ...o });
  const click = async (x, y, modifiers = 0, clickCount = 1) => { await mouse("mouseMoved", x, y); for (let c = 1; c <= clickCount; c++) { await mouse("mousePressed", x, y, { clickCount: c, modifiers }); await mouse("mouseReleased", x, y, { clickCount: c, modifiers }); } };
  const box = (s, i = 0, n = 0) => json(`B(${JSON.stringify(s)},${i},${n})`);
  const mid = async (s, i, n) => { const b = await box(s, i, n); return [b.x + b.w / 2, b.y + b.h / 2]; };
  const drag = async (x, y, dx, dy, modifiers = 0, drop = true) => {
    await mouse("mouseMoved", x, y); await mouse("mousePressed", x, y, { clickCount: 1, modifiers });
    for (const k of [.3, .7, 1]) await mouse("mouseMoved", x + dx * k, y + dy * k, { buttons: 1, modifiers });
    if (drop) await mouse("mouseReleased", x + dx, y + dy, { modifiers });
  };
  const key = async (key, code = "", vk = 0, modifiers = 0, text) => { await t.s("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key, code, windowsVirtualKeyCode: vk, modifiers, text }); await t.s("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk, modifiers }); };
  const type = async s => { for (const c of s) c === "\n" ? await key("Enter", "Enter", 13, 0, "\r") : await key(c, c === " " ? "Space" : "", c === " " ? 32 : 0, 0, c); };
  const esc = () => key("Escape", "Escape", 27), all = () => t.s("Input.dispatchKeyEvent", { type: "keyDown", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: CTRL, commands: ["selectAll"] });
  const deep = async (s, i, n) => { await esc(); await click(...await mid(s, i, n), CTRL); };
  const picked = async (s, i, n) => { const b = await box(s, i, n), p = await json("P()"); return !!p && ["x", "y", "w", "h"].every(k => Math.abs(b[k] - p[k]) < 1); };
  const original = i => t.js(`CLEAN(${i})===START[${i}]`);
  const zoomTo = async (s, i = 0, n = 0) => { // Bring an item to the middle of the window at real size.
    await t.js("document.getElementById('zoom-real').click()"); await show(s, i, n);
  };
  const show = async (s, i = 0, n = 0) => { const b = await box(s, i, n);
    await mouse("mouseWheel", 700, 700, { deltaX: b.x + b.w / 2 - 700, deltaY: b.y + b.h / 2 - 420, button: "none" }); await sleep(60); };
  return { ...t, json, mouse, click, box, mid, drag, key, type, esc, all, deep, picked, original, zoomTo, show, fresh };
}
const near = (a, b, by = 1) => Math.abs(a - b) <= by;

async function resize(items) {
  const t = await open(), wrong = []; let tried = 0;
  for (const [s, n] of items) for (const h of ["e", "w", "s", "n", "se", "nw"]) {
    await t.fresh(); await t.zoomTo(s, 0, n);
    if (["main", ".hero", ".card", ".card img"].includes(s)) { for (let k = 0; k < 2; k++) await t.js("document.getElementById('zoom-out').click()"); await t.show(s, 0, n); }
    await t.deep(s, 0, n); for (let k = 0; k < 6 && !await t.picked(s, 0, n); k++) await t.js("document.getElementById('go-out').click()");
    const a = await t.box(s, 0, n), sx = h.includes("e") ? 1 : h.includes("w") ? -1 : 0, sy = h.includes("s") ? 1 : h.includes("n") ? -1 : 0;
    const dx = sx * 24, dy = sy * 18, g = await t.json(`(r=>({x:r.x+r.width/2,y:r.y+r.height/2}))(document.querySelector('[data-pull=${h}]').getBoundingClientRect())`);
    if (!await t.picked(s, 0, n) || !await t.js(`!!document.elementFromPoint(${g.x},${g.y})?.dataset.pull`)) { wrong.push(`${s} ${h}: could not reach the handle`); continue; }
    await t.drag(g.x, g.y, dx, dy, ALT); tried++; const b = await t.box(s, 0, n), pic = s === ".card img" && h.length === 2;
    const side = (r, d, p, l) => d > 0 ? r[p] + r[l] : r[p], went = (d, p, l) => side(b, d, p, l) - side(a, d, p, l), say = m => wrong.push(`${s} ${h}: ${m}`);
    if (pic) { if (!near(b.rw / b.rh, a.rw / a.rh, .02)) say("picture lost its shape"); continue; }
    if (sx && !near(went(sx, "x", "w"), dx, 1.5)) say(`side moved ${went(sx, "x", "w").toFixed(1)}, not ${dx}`);
    if (sy && !near(went(sy, "y", "h"), dy, 1.5)) say(`side moved ${went(sy, "y", "h").toFixed(1)} down, not ${dy}`);
    // Items the page keeps in the middle may grow on both sides; the others must stay put.
    if (sx && !["main", ".card img"].includes(s) && !near(went(-sx, "x", "w"), 0, 1.5)) say(`other side moved ${went(-sx, "x", "w").toFixed(1)}`);
  }
  const names = items.map(i => i[0]).join(", ");
  check(`every side follows the mouse: ${names} (${tried} tries)`, !wrong.length && tried === items.length * 6, "\n     " + wrong.join("\n     ")); check(`resize ${names}: no errors`, !t.log.length, t.log.join());
}

await run({
  async select() {
    const t = await open(); const h1 = await t.mid("h1");
    await t.mouse("mouseMoved", ...h1); check("the item under the mouse gets a thin outline", await t.js("!document.getElementById('hover').hidden && document.getElementById('pick').hidden"));
    await t.click(...h1); check("a click selects the whole group", await t.picked(".hero"));
    check("the size is shown", (await t.js("document.getElementById('size').textContent")) === await t.js("(r=>Math.round(r.width)+' × '+Math.round(r.height))(Q('.hero').getBoundingClientRect())"));
    await t.shot("s2-1-select");
    await t.click(...h1, 0, 2); check("double-click goes one level deeper", await t.picked(".hero-text"));
    await t.click(...h1, 0, 2); check("double-click again reaches the heading", await t.picked("h1"));
    await t.click(...await t.mid(".hero p")); check("a click then selects a neighbour on the same level", await t.picked(".hero p"));
    await t.js("document.getElementById('go-out').click()"); check("Go out selects the group around", await t.picked(".hero-text"));
    await t.js("document.getElementById('go-inside').click()"); check("Go inside selects the first part", await t.picked("h1"));
    await t.click(...await t.mid("h1", 1)); check("items on the phone can be selected", await t.picked(".hero", 1));
    await t.click(...await t.mid(".card img", 0, 1), CTRL); check("Ctrl + click selects the smallest part", await t.picked(".card img", 0, 1));
    await t.esc(); check("Esc clears the selection", await t.json("P()===null"));
    await t.click(...h1); const f = await t.json("document.querySelectorAll('.frame')[1].getBoundingClientRect()"); await t.click(f.right + 6, 450); check("a click on the empty canvas clears the selection", await t.json("P()===null"));
    check("selecting changes nothing on the page", await t.original(0) && await t.original(1)); check("select: no errors", !t.log.length, t.log.join());
  },
  async move() {
    const t = await open(); await t.zoomTo("h1"); await t.deep("h1");
    const a = await t.box("h1"), phone = await t.js("CLEAN(1)"), m = await t.mid("h1");
    await t.drag(...m, 37, 23, ALT); const b = await t.box("h1");
    check("dragging moves the item with the mouse", near(b.x - a.x, 37) && near(b.y - a.y, 23), JSON.stringify([a, b]));
    check("the outline follows", await t.picked("h1")); check("moving on the computer leaves the phone alone", (await t.js("CLEAN(1)")) === phone);
    await t.key("ArrowLeft", "ArrowLeft", 37); await t.key("ArrowUp", "ArrowUp", 38, SHIFT); const c = await t.box("h1");
    check("arrow keys move by 1 and with Shift by 10", near(c.x - b.x, -1, .1) && near(c.y - b.y, -10, .1), JSON.stringify([b, c]));
    await t.drag(...await t.mid("h1"), 50, 50, ALT, false); await t.esc(); const d = await t.box("h1"); await t.mouse("mouseReleased", 10, 890);
    check("Esc during a drag puts it back", near(d.x, c.x, .1) && near(d.y, c.y, .1), JSON.stringify([c, d]));
    await t.drag(...await t.mid("h1"), a.x - d.x, a.y - d.y, ALT); check("moving back to the start leaves no change", await t.original(0), await t.js("Q('h1').outerHTML"));
    // Guide lines: bring the paragraph's left side to 4 px from the button's right side.
    await t.deep(".button"); const p = await t.box("h1"), q = await t.box(".button"), want = p.x - q.x;
    await t.drag(...await t.mid(".button"), want + 4, 0, 0, false); const e = await t.box(".button"), lines = await t.json("[...document.querySelectorAll('#guides i')].map(i=>i.getBoundingClientRect())");
    check("items snap to line up with others", near(e.x, p.x, .3), JSON.stringify([p, e])); check("a guide line is drawn on that edge", lines.some(l => near(l.x, p.x) && l.height > 50), JSON.stringify(lines)); await t.shot("s2-2-guides");
    await t.mouse("mouseReleased", 700, 420); check("guide lines go away after the drag", await t.js("document.querySelectorAll('#guides i').length===0"));
    // Words inside a line.
    await t.zoomTo("nav a", 0, 1); await t.deep("nav a", 0, 1); const n1 = await t.box("nav a", 0, 1); await t.drag(...await t.mid("nav a", 0, 1), -20, 12, ALT); const n2 = await t.box("nav a", 0, 1);
    check("a link inside a line moves too", near(n2.x - n1.x, -20) && near(n2.y - n1.y, 12), JSON.stringify([n1, n2]));
    // Dragging elsewhere moves the canvas.
    await t.deep("nav a", 0, 1); const v1 = await t.box(".hero"); await t.drag(v1.x + 60, v1.y + 300, 40, 0); const v2 = await t.box(".hero"); check("dragging outside the selection moves the canvas", near(v2.x - v1.x, 40) && near(v2.rw, v1.rw));
    await t.zoomTo("h1"); await t.deep("h1"); const s1 = await t.box("h1"); await t.t; await t.s("Input.dispatchKeyEvent", { type: "keyDown", key: " ", code: "Space", windowsVirtualKeyCode: 32 }); await t.drag(...await t.mid("h1"), 30, 30); await t.s("Input.dispatchKeyEvent", { type: "keyUp", key: " ", code: "Space", windowsVirtualKeyCode: 32 });
    const s2 = await t.json("[Q('h1').getAttribute('style'),B('h1')]"); check("holding Space moves the canvas, not the item", s2[0] === null && near(s2[1].x - s1.x, 30), JSON.stringify([s1, s2]));
    // At another zoom the item must still follow the mouse.
    await t.js("document.getElementById('fit').click()"); await t.show(".card", 0, 1); await t.click(...await t.mid("h3", 0, 1), CTRL); await t.js("document.getElementById('go-out').click()"); const z1 = await t.box(".card", 0, 1); await t.drag(...await t.mid("h3", 0, 1), 60, 40, ALT); const z2 = await t.box(".card", 0, 1);
    check("moving works when zoomed out", near(z2.x - z1.x, 60) && near(z2.y - z1.y, 40), JSON.stringify([z1, z2])); for (let k = 0; k < 9; k++) await t.js("document.getElementById('zoom-out').click()"); await t.show(".card img", 0, 2); await t.deep(".card img", 0, 2); const y1 = await t.box(".card img", 0, 2); await t.drag(...await t.mid(".card img", 0, 2), 15, 10, ALT); const y2 = await t.box(".card img", 0, 2);
    check("tiny items can still be grabbed and moved", y1.w < 28 && near(y2.x - y1.x, 15) && near(y2.w, y1.w, .1), JSON.stringify([y1, y2])); check("move: no errors", !t.log.length, t.log.join());
    let asked = false; t.s("Page.reload").catch(() => {}); for (let i = 0; i < 20 && !asked; i++) { await sleep(60); asked = await Promise.race([t.js("1").then(() => false), sleep(200).then(() => true)]); }
    check("closing with changes asks first", asked); await t.s("Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
  },
  resize1: () => resize([[".button", 0], [".hero-text", 0], ["h1", 0], [".logo", 0]]),
  resize2: () => resize([[".card", 0], [".card img", 1], ["main", 0], ["h2", 0]]),
  resize3: () => resize([["nav", 0], ["nav a", 1], [".hero", 0], [".langs p", 1]]),
  async resizeBack() {
    const t = await open(); await t.zoomTo(".hero-text"); await t.deep("h1"); await t.js("document.getElementById('go-out').click()");
    const g = await t.json("(r=>({x:r.x+r.width/2,y:r.y+r.height/2}))(document.querySelector('[data-pull=w]').getBoundingClientRect())");
    await t.drag(g.x, g.y, -60, 0, ALT, false); const wide = await t.box(".hero-text"); check("a page's own size limit does not block resizing", near(wide.rw, 580), JSON.stringify(wide));
    await t.mouse("mouseMoved", g.x, g.y, { buttons: 1, modifiers: ALT }); await t.mouse("mouseReleased", g.x, g.y, { modifiers: ALT }); check("resizing back to the start leaves no change", await t.original(0), await t.js("Q('.hero-text').getAttribute('style')"));
    const h = await t.json("document.querySelector('.frame').offsetHeight"); await t.js("document.getElementById('fit').click()"); await t.show("footer"); await t.click(...await t.mid("footer")); const k = await t.json("(r=>({x:r.x+r.width/2,y:r.y+r.height/2}))(document.querySelector('[data-pull=s]').getBoundingClientRect())");
    await t.drag(k.x, k.y, 0, 50, ALT); check("the frame grows with its page", (await t.json("document.querySelector('.frame').offsetHeight")) > h + 40); check("resize back: no errors", !t.log.length, t.log.join());
  },
  async text() {
    const t = await open(); const first = await t.js("Q('.hero p').textContent"); await t.zoomTo(".hero p"); await t.deep(".hero p"); await t.click(...await t.mid(".hero p"), 0, 2);
    check("double-click on text starts typing", await t.js("Q('.hero p').isContentEditable && !document.getElementById('done').hidden")); await t.all(); await t.type("קפה חם\nבחיפה 24"); await t.click(...await t.mid(".hero p")); check("a click inside the text keeps typing", await t.js("Q('.hero p').isContentEditable")); await t.shot("s2-4-typing"); await t.esc();
    check("Hebrew text and a new line are kept", (await t.js("Q('.hero p').innerHTML")) === "קפה חם<br>בחיפה 24", await t.js("Q('.hero p').innerHTML"));
    check("the phone shows the new text too", (await t.js("Q('.hero p',1).innerHTML")) === "קפה חם<br>בחיפה 24"); check("the item stays selected after typing", await t.picked(".hero p"));
    check("no editing marks are left behind", await t.js("Q('.hero p').getAttributeNames().join()==='data-nudge'"), await t.js("Q('.hero p').outerHTML"));
    check("text still runs right to left", await t.js("getComputedStyle(Q('.hero p')).direction==='rtl'"));
    await t.click(...await t.mid(".hero p"), 0, 2); await t.all(); await t.type(first); await t.esc(); check("typing the old text again leaves no change", await t.original(0) && await t.original(1), await t.js("Q('.hero p').outerHTML"));
    await t.zoomTo("[lang=ar]"); await t.deep("[lang=ar]"); await t.key("Enter", "Enter", 13); await t.key("End", "End", 35, CTRL); await t.type(" مرحبا"); await t.esc();
    check("Arabic is added at the end", (await t.js("Q('[lang=ar]',1).textContent")).endsWith("قطعة. مرحبا"), await t.js("Q('[lang=ar]').textContent"));
    await t.zoomTo(".button"); await t.deep(".button"); await t.js("document.getElementById('edit-text').click()"); await t.all(); await t.type("קנו עכשיו"); await t.click(30, 450); check("spaces work in a link button, and a click outside finishes", (await t.js("Q('.button',1).textContent")) === "קנו עכשיו" && !await t.js("Q('.button').isContentEditable"), await t.js("Q('.button').outerHTML"));
    check("the link did not open", await t.js("D(0).location.href==='about:srcdoc' && !D(0).location.hash"));
    await t.zoomTo("h2"); await t.deep("h2"); await t.click(...await t.mid("h2"), 0, 2); await t.all(); const paste = "(()=>{const d=new DataTransfer();d.setData('text/html','<b onclick=x>שלום</b>');d.setData('text/plain','שלום');Q('h2').dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}))})()"; await t.js(paste); await t.s("Input.insertText", { text: "<b>שלום</b>" }); await t.esc();
    check("typed or pasted code stays plain text", await t.js("Q('h2').children.length===0 && Q('h2').textContent.includes('<b>שלום</b>')"), await t.js("Q('h2').outerHTML"));
    check("typing never moves the window", await t.js("document.getElementById('stage').scrollTop===0 && document.scrollingElement.scrollTop===0 && D(0).documentElement.scrollTop===0")); check("text: no errors", !t.log.length, t.log.join());
  },
  async mixed() {
    // A text with a bold part and spaces in the code, a real button, and a page from an older time.
    const t = await open(join(root, "checks/edit")); await t.zoomTo("#mix"); await t.deep("#mix"); if (!await t.picked("#mix")) await t.js("document.getElementById('go-out').click()");
    const w0 = await t.box("#mix"); await t.js("document.getElementById('edit-text').click()"); const w1 = await t.box("#mix"); check("starting to type does not make the text jump", near(w0.h, w1.h, .5) && near(w0.w, w1.w, .5), JSON.stringify([w0, w1])); await t.esc(); check("looking without typing changes nothing", await t.original(0) && await t.original(1), await t.js("Q('#mix').outerHTML"));
    await t.js("document.getElementById('edit-text').click()"); await t.key("End", "End", 35, CTRL); await t.type(" סוף"); await t.esc(); check("bold parts and links inside a text survive", await t.js("[0,1].every(i=>Q('#mix b',i)?.textContent==='מודגש' && Q('#mix a',i)?.getAttribute('href')==='x.html' && Q('#mix',i).textContent.trim().endsWith('סוף'))"), await t.js("Q('#mix').outerHTML"));
    await t.zoomTo("#btn"); await t.deep("#btn"); await t.key("Enter", "Enter", 13); await t.all(); await t.type("כן לא"); await t.esc(); check("spaces work in a real button", (await t.js("Q('#btn').textContent")) === "כן לא", await t.js("Q('#btn').outerHTML"));
    await t.zoomTo("#one"); await t.deep("#one"); await t.click(...await t.mid("#one"), 0, 2); await t.all(); await t.key("Backspace", "Backspace", 8); await t.esc(); check("text can be emptied", (await t.js("Q('#one',1).textContent")) === "", await t.js("Q('#one',1).outerHTML"));
    check("mixed: no errors", !t.log.length, t.log.join());
  },
});
