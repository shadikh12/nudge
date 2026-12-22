// Step 3: side panel, layers, new items, pictures. Run: node checks/step3.mjs <folder for pictures>
import { join } from "node:path";
import { root, check, sleep, run, pick } from "./lib.mjs";
import { open, ALT, CTRL } from "./editor.mjs";
const near = (a, b, by = 1) => Math.abs(a - b) <= by;

await run({
  async look() {
    const t = await open();
    check("with nothing selected the panel says what to do", await t.visible("panel-empty") && !await t.visible("panel-item"));
    await t.deep("h1"); check("the panel shows the real values", (await t.value("text-size")) == parseFloat(await t.css("h1", "font-size")) && (await t.value("text-weight")) === await t.css("h1", "font-weight"));
    await t.shot("s3-1-panel");
    await t.set("text-size", 40); await t.set("text-weight", 400); await t.set("text-color", "#ff0000");
    check("text size, weight and colour change", (await t.css("h1", "font-size")) === "40px" && (await t.css("h1", "font-weight")) === "400" && (await t.css("h1", "color")) === "rgb(255, 0, 0)");
    check("only this screen changes", await t.original(1)); check("the outline follows the new size", await t.picked("h1"));
    await t.press("reset-item"); check("Put back restores the item", await t.original(0));
    // Typing a number with real keys.
    const f = await t.json("(r=>[r.x+20,r.y+10])(document.getElementById('text-size').getBoundingClientRect())"); await t.click(...f, 0, 3); await t.type("32"); await t.key("Enter", "Enter", 13, 0, "\r");
    check("a number can be typed", (await t.css("h1", "font-size")) === "32px"); await t.key("ArrowUp", "ArrowUp", 38); check("arrow keys in a number field change the number, not the place", (await t.css("h1", "translate")) === "none" && (await t.css("h1", "font-size")) === "33px");
    await t.press("reset-item");
    await t.press("both-screens"); await t.set("text-color", "#00aa00"); check("Both screens changes both", (await t.css("h1", "color", 0)) === "rgb(0, 170, 0)" && (await t.css("h1", "color", 1)) === "rgb(0, 170, 0)"); await t.press("reset-item"); check("Put back restores both", await t.original(0) && await t.original(1)); await t.press("this-screen");
    await t.click(...await t.mid("h1")); await t.deep(".button");
    await t.set("fill-color", "#123456"); check("background colour", (await t.css(".button", "background-color")) === "rgb(18, 52, 86)");
    await t.set("fill-clear", 40); check("background see-through", (await t.css(".button", "background-color")) === "rgba(18, 52, 86, 0.6)");
    await t.set("gradient", true); await t.set("gradient-to", "#ffffff"); await t.set("gradient-angle", 90); const g = await t.css(".button", "background-image"); check("gradient", g === "linear-gradient(90deg, rgba(18, 52, 86, 0.6), rgba(255, 255, 255, 0.6))", g);
    await t.set("gradient", false); check("gradient off", (await t.css(".button", "background-image")) === "none");
    await t.set("blur", 12); check("glass blur", (await t.css(".button", "backdrop-filter")) === "blur(12px)"); await t.set("see-through", 25); check("whole item see-through", (await t.css(".button", "opacity")) === "0.75");
    await t.set("border-width", 3); await t.set("border-color", "#0000ff"); await t.set("border-style", "dashed"); check("border", (await t.css(".button", "border-left-width")) === "3px" && (await t.css(".button", "border-top-style")) === "dashed" && (await t.css(".button", "border-bottom-color")) === "rgb(0, 0, 255)");
    await t.set("radius", 20); check("round corners", (await t.css(".button", "border-top-left-radius")) === "20px");
    await t.set("shadow", true); await t.set("shadow-y", 10); const sh = await t.css(".button", "box-shadow"); check("shadow", sh === "rgba(0, 0, 0, 0.25) 0px 10px 18px 0px", sh);
    await t.set("padding-all", 22); await t.set("margin-top", 15); check("inside and outside spacing", (await t.css(".button", "padding-left")) === "22px" && (await t.css(".button", "margin-top")) === "15px");
    const pads = await t.value("padding-bottom"); check("All sides fills in the four sides", pads === "22", pads);
    await t.set("width", 300); await t.set("height", 90); const b = await t.box(".button"); check("width and height", near(b.rw, 300) && near(b.rh, 90), JSON.stringify(b));
    await t.shot("s3-2-changed");
    await t.set("border-width", 0); await t.set("shadow", false); await t.set("blur", 0); check("turning them off again", (await t.css(".button", "border-top-width")) === "0px" && (await t.css(".button", "box-shadow")) === "none" && (await t.css(".button", "backdrop-filter")) === "none");
    await t.press("reset-item"); check("Put back restores everything at once", await t.original(0), await t.js("Q('.button').outerHTML")); check("look: no errors", !t.log.length, t.log.join());
  },
  async layers() {
    const t = await open(); let r = await t.rows();
    check("the list starts with the whole page and its parts", r[0].name === "Whole page" && r.length >= 5 && r[1].level === 2, JSON.stringify(r.slice(0, 7)));
    await t.show(".card", 0, 1); await t.deep("h3", 0, 1); r = await t.rows(); check("selecting on the page shows it in the list", r.filter(x => x.on).length === 1 && r.find(x => x.on).name.startsWith("Heading"), JSON.stringify(r.find(x => x.on)));
    await t.shot("s3-3-layers");
    // Click a row; the canvas selects it.
    const foot = await t.row("Footer"); await t.click(foot.x - 40, foot.y); check("clicking a row selects it on the page", await t.picked("footer"));
    // Order
    const order = () => t.js("[...D(0).querySelectorAll('.card h3')].map(e=>e.textContent).join('|')"), o0 = await order(), words = (await t.js("Q('.card',0,0).textContent")).trim().split(/\s+/)[0];
    await t.deep(".card img", 0, 0); await t.press("go-out"); check("the card is selected", await t.picked(".card", 0, 0)); await t.press("layer-down"); const o1 = await order(), a = o0.split("|"); check("Move down changes the order", o1 === [a[1], a[0], a[2]].join("|"), o0 + " → " + o1);
    check("the order changes on both screens", o1 === await t.js("[...D(1).querySelectorAll('.card h3')].map(e=>e.textContent).join('|')")); await t.press("layer-up"); check("Move up puts it back exactly", await t.original(0) && await t.original(1) && await t.js("document.getElementById('count').hidden"));
    // Drag a row below the last card.
    const ids = await t.json("[...D(0).querySelectorAll('.card')].map(e=>e.dataset.nudge)"), at = i => t.json(`(r=>({x:r.x+90,y:r.y+r.height/2,h:r.height}))(document.querySelector('.layer[data-id="${i}"]').getBoundingClientRect())`);
    const from = await at(ids[0]), to = await at(ids[2]); await t.mouse("mouseMoved", from.x, from.y); await t.mouse("mousePressed", from.x, from.y, { clickCount: 1 }); for (const k of [.4, .8, 1]) await t.mouse("mouseMoved", from.x, from.y + (to.y + to.h / 2 - 2 - from.y) * k, { buttons: 1 });
    const line = await t.visible("row-line"); await t.shot("s3-4-drag-row"); await t.mouse("mouseReleased", from.x, to.y + to.h / 2 - 2); const o2 = await order(); check("dragging a row changes the order", line && o2 === [a[1], a[2], a[0]].join("|"), o2); await t.press("undo");
    // Hide, lock
    const foot2 = await t.row("Footer", "eye"); await t.click(foot2.x, foot2.y); check("the eye hides an item", (await t.css("footer", "display")) === "none" && (await t.rows()).find(x => x.name.includes("Footer")).off); check("hiding is for this screen only", (await t.css("footer", "display", 1)) !== "none");
    const foot3 = await t.row("Footer", "eye"); await t.click(foot3.x, foot3.y); check("the eye shows it again", await t.original(0));
    const top = await t.row("Top bar", "lock"); await t.click(top.x, top.y); await t.esc(); await t.click(...await t.mid(".logo")); check("a locked item can't be selected on the page", !await t.json("P()")); await t.click(top.x - 100, top.y); check("a locked item can be selected in the list, without handles", await t.js("document.getElementById('pick').classList.contains('still')") && await t.visible("locked-note") && !await t.visible("panel-fields"));
    await t.key("ArrowLeft", "ArrowLeft", 37); await t.key("Delete", "Delete", 46); check("a locked item can't be moved or deleted", await t.original(0)); await t.press("unlock"); check("unlock from the panel", await t.visible("panel-fields"));
    // Rename
    await t.press("layer-rename"); await t.all(); await t.type("My menu"); await t.key("Enter", "Enter", 13, 0, "\r"); check("a layer can be renamed", (await t.rows()).some(x => x.name === "My menu"), JSON.stringify((await t.rows())[1]));
    // Duplicate, delete
    await t.esc(); await t.show(".card", 0, 1); await t.deep("h3", 0, 1); await t.set("text-color", "#ff0000"); await t.key("d", "KeyD", 68, CTRL); check("duplicate puts a copy next to it with the same look", await t.js("Q('.card',0,1).querySelectorAll('h3').length===2 && getComputedStyle(Q('.card',0,1).querySelectorAll('h3')[1]).color==='rgb(255, 0, 0)' && getComputedStyle(Q('.card',1,1).querySelectorAll('h3')[1]).color!=='rgb(255, 0, 0)'"));
    check("the copy is selected", await t.picked("h3", 0, 2)); check("every item keeps its own number", await t.js("(l=>new Set(l).size===l.length)([...D(0).querySelectorAll('[data-nudge]')].map(e=>e.dataset.nudge))"));
    await t.set("text-color", "#0000ff"); check("changing the copy leaves the original alone", (await t.css("h3", "color", 0, 1)) === "rgb(255, 0, 0)"); await t.key("Delete", "Delete", 46); check("the Delete key deletes it", await t.js("Q('.card',0,1).querySelectorAll('h3').length===1 && Q('.card',1,1).querySelectorAll('h3').length===1"));
    await t.deep(".card img", 0, 1); await t.press("layer-delete"); check("Delete works on original items", await t.js("!Q('.card',0,1).querySelector('img') && !Q('.card',1,1).querySelector('img')")); check("the page can't be deleted", await (async () => { await t.js("document.querySelector('.layer .name').click()"); return t.js("document.getElementById('layer-delete').disabled && document.getElementById('layer-copy').disabled"); })());
    check("layers: no errors", !t.log.length, t.log.join());
  },
  async add() {
    const t = await open(); await t.zoomTo("h1");
    const h = await t.box("h1"); await t.press("add-text"); check("a tool tells what to do", await t.visible("prompt")); await t.mouse("mouseMoved", h.x + h.w - 40, h.y + h.h - 5); check("a line shows where it will go", await t.visible("spot")); await t.shot("s3-5-place");
    await t.click(h.x + h.w - 40, h.y + h.h - 5); check("new text comes right after the heading, on both screens", await t.js("Q('h1').nextElementSibling.localName==='p' && Q('h1',1).nextElementSibling.localName==='p'"), await t.js("Q('h1').parentElement.innerHTML")); check("new text is in the page's language", (await t.js("Q('h1').nextElementSibling.textContent")) === "טקסט חדש");
    await t.type("משלוח חינם"); await t.press("done"); check("it can be typed right away", (await t.js("Q('h1').nextElementSibling.textContent")) === "משלוח חינם" && (await t.js("Q('h1',1).nextElementSibling.textContent")) === "משלוח חינם", await t.js("Q('h1').nextElementSibling.outerHTML"));
    const b = await t.box(".button"); await t.press("add-button"); await t.click(b.x + b.w / 2, b.y + b.h - 4); await t.type("עוד"); await t.press("done"); check("a new button looks like the page's buttons", await t.js("(n=>D(0).querySelectorAll('.button').length===2&&n.textContent==='עוד')(D(0).querySelectorAll('.button')[1])"), await t.js("Q('.hero-text').innerHTML"));
    await t.show("footer"); const m = await t.box(".langs"); await t.press("add-box"); await t.click(m.x + m.w / 2, m.y + m.h - 6); check("a new box", await t.js("[...D(0).querySelectorAll('div')].some(d=>d.style.height==='140px')")); check("a new box can be coloured", (await t.set("fill-color", "#ff8800"), await t.js("[...D(0).querySelectorAll('div')].some(d=>getComputedStyle(d).backgroundColor==='rgb(255, 136, 0)')")));
    await t.press("add-comment"); await t.esc(); check("Esc puts the tool away", !await t.visible("prompt")); check("add: no errors", !t.log.length, t.log.join());
  },
  async pictures() {
    const t = await open(), file = join(root, "checks/hard/shop_files/photo.svg"); await t.deep(".card img", 0, 0);
    check("the panel offers to replace a picture", await t.visible("replace-picture") && (await t.js("document.getElementById('picture-name').textContent")).startsWith("images/"));
    const w = (await t.box(".card img", 0, 0)).rw; await t.js("HTMLInputElement.prototype.click=function(){window.asked=this.id}"); await t.press("replace-picture"); check("it asks for a file", await t.js("asked==='picture'")); await pick(t, file, "picture"); await sleep(500);
    check("the picture is replaced on both screens", await t.js("Q('.card img').naturalWidth===200 && Q('.card img',1).naturalWidth===200 && document.getElementById('picture-name').textContent==='photo.svg'")); check("it keeps its place and width", near((await t.box(".card img", 0, 0)).rw, w)); await t.shot("s3-6-picture");
    await t.press("undo"); check("undo brings the old picture back", await t.original(0) && await t.original(1));
    await t.click(...await t.mid("h1")); await t.press("replace-picture"); await pick(t, file, "picture"); await sleep(500); check("a background picture can be replaced", (await t.css(".hero", "background-image")).includes("blob:") && await t.js("getComputedStyle(Q('.hero',1)).backgroundImage===getComputedStyle(Q('.hero')).backgroundImage")); await t.press("undo");
    await t.esc(); await t.press("add-picture"); await pick(t, file, "picture"); await sleep(400); const h = await t.box("h1"); await t.click(h.x + h.w - 20, h.y + 4); await sleep(300); check("a new picture from the computer", await t.js("Q('h1').previousElementSibling?.localName==='img' && Q('h1').previousElementSibling.naturalWidth===200"));
    await pick(t, join(root, "checks/step1.mjs"), "picture"); await t.until("!document.getElementById('toast').hidden", "message"); check("a file that is not a picture gives a clear message", (await t.js("document.getElementById('toast').innerText")).includes("can't show this picture")); check("no internet requests", !t.net.length); check("pictures: no errors", !t.log.length, t.log.join());
  },
});
