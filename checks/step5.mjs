// Step 5: the list for Claude, and pictures of a screen. Run: node checks/step5.mjs <folder for pictures>
import { mkdtempSync, readFileSync, readdirSync, rmSync, existsSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { root, check, sleep, run, pick } from "./lib.mjs";
import { open, ALT } from "./editor.mjs";

async function result(t) { await t.press("export-open"); await t.until("document.getElementById('export-status').textContent", "copied"); return { text: await t.js("document.getElementById('export-text').textContent"), status: await t.js("document.getElementById('export-status').textContent") }; }
async function files(t) { const dir = mkdtempSync(join(tmpdir(), "nudge-out-")); await t.downloads(dir);
  const get = async end => { for (let i = 0; i < 120; i++) { const f = readdirSync(dir).find(f => f.endsWith(end)); if (f) { await sleep(80); return join(dir, f); } await sleep(80); } throw new Error("no file " + end + ": " + await t.js("document.getElementById('export-status').textContent") + t.log.join()); };
  return { get, clean: () => rmSync(dir, { recursive: true, force: true }) }; }

await run({
  async three() { // The brief: change a colour, a text and a spacing; the list shows exactly those three.
    const t = await open(), out = await files(t);
    await t.deep("h1"); await t.set("text-color", "#ff0000"); await t.press("edit-text"); await t.all(); await t.type("כלים חדשים"); await t.press("done"); await t.deep(".button"); await t.set("padding-all", 30);
    check("the button counts three changes", (await t.js("document.getElementById('count').textContent")) === "3", await t.js("document.getElementById('count').textContent"));
    const { text, status } = await result(t); await t.shot("s5-1-export"); check("the text is copied", status === "Copied. Paste it in Claude.", status); console.log(text.replace(/^/gm, "     | "));
    await t.press("export-json"); const j = JSON.parse(readFileSync(await out.get(".json"), "utf8")), c = j.changes;
    check("the list has exactly three changes", c.length === 3 && !j.notes.length, JSON.stringify(c.map(x => [x.type, x.property])));
    const of = p => c.find(x => x.property === p), col = of("color"), tx = of("text"), pad = of("padding");
    check("the colour with old and new value", col && col.new === "#ff0000" && /^#/.test(col.old) && col.item.tag === "h1" && col.screens.join() === "Computer" && col.screen_widths.join() === "1280", JSON.stringify(col));
    check("the text with old and new words, on all screens", tx && tx.new === "כלים חדשים" && tx.old.includes("כלים שנעשו ביד") && tx.screens.length === 2, JSON.stringify(tx));
    check("the spacing", pad && pad.new === "30px" && pad.item.classes.includes("button") && pad.item.text === "לקנייה", JSON.stringify(pad)); check("the page is named", c.every(x => x.page.endsWith("index.html")) && j.page.title === "סטודיו חרסית");
    check("each selector finds the right item in the original", await t.js(`(async()=>{return ${JSON.stringify(c.map(x => x.item.selector))}.every(s=>D(1).querySelectorAll(s).length===1)})()`)); check("no trace of Nudge's own marks", !text.includes("data-nudge") && !JSON.stringify(j).includes("data-nudge") && !JSON.stringify(j).includes("blob:"));
    await t.press("export-close"); await t.deep(".button"); await t.press("reset-item"); check("a change that is put back leaves the list", (await t.js("document.getElementById('count').textContent")) === "2"); check("three: no errors", !t.log.length, t.log.join()); check("three: no internet requests", !t.net.length); out.clean();
  },
  async many() {
    const t = await open(), out = await files(t), file = join(root, "checks/hard/shop_files/photo.svg");
    await t.press("both-screens"); await t.deep("h1"); await t.set("text-size", 44); await t.press("this-screen"); await t.drag(...await t.mid("h1"), -40, 10, ALT);
    await t.deep(".button"); await t.set("border-width", 2); await t.set("radius", 25); await t.press("layer-copy"); await t.set("fill-color", "#00ff00");
    await t.press("add-text"); const h = await t.box("h1"); await t.click(h.x + h.w / 2, h.y + h.h - 3); await t.type("Free <b>"); await t.press("done"); await t.set("text-color", "#0000ff");
    await t.show(".card", 0, 1); await t.deep(".card img", 0, 0); await pick(t, file, "picture"); await sleep(100); await t.press("prompt-cancel"); await t.js("HTMLInputElement.prototype.click=()=>{}"); await t.press("replace-picture"); await pick(t, file, "picture"); await sleep(500);
    await t.deep("h3", 0, 1); await t.press("layer-delete"); await t.deep(".card img", 0, 2); await t.press("go-out"); await t.press("layer-up"); await t.show("footer"); await t.click(...await t.mid("footer")); await t.press("layer-hide");
    await t.press("add-comment"); await t.show(".langs"); await t.click(...await t.mid(".langs")); await t.type("Make this bigger"); await t.press("note-save");
    const { text } = await result(t); await t.shot("s5-2-many"); console.log(text.replace(/^/gm, "     | ")); await t.press("export-json"); const j = JSON.parse(readFileSync(await out.get(".json"), "utf8")), types = j.changes.map(x => x.type + ":" + (x.property ?? x.what ?? "")).sort().join(" ");
    check("every kind of change is listed once", types === ["add:text", "delete:", "duplicate:", "hide:display", "order:order", "picture:picture", "style:background-color", "style:border", "style:border-radius", "style:color", "style:font-size", "style:translate"].sort().join(" "), types);
    const f = j.changes.find(x => x.property === "font-size"); check("the same change on both screens is one line", f.screens.length === 2 && f.new === "44px"); check("the note has its place", j.notes.length === 1 && j.notes[0].text === "Make this bigger" && j.notes[0].item.selector.includes("langs") && j.notes[0].place_on_item_percent.from_left === 50, JSON.stringify(j.notes)); check("changes to the copy and to the new item say so", text.includes('(the copy from change 2)') && text.includes('(the new item from change 1)')); check("new pictures are named", j.new_pictures.join() === "photo.svg");
    const add = j.changes.find(x => x.type === "add"); check("a new item comes as clean code", add.html === "<p>Free &lt;b&gt;</p>" && add.place.includes("h1"), JSON.stringify(add)); await t.press("export-pictures"); check("the new picture can be saved for the project", readFileSync(await out.get(".svg"), "utf8") === readFileSync(file, "utf8")); check("many: no errors", !t.log.length, t.log.join()); out.clean();
  },
  async nothing() { const t = await open(); await t.press("export-open"); check("with no changes it says so", (await t.js("document.getElementById('export-title').textContent")) === "You haven't changed anything yet" && !await t.visible("export-text")); await t.deep("h1").catch(() => {}); await t.key("Escape", "Escape", 27); check("Esc closes the window", !await t.visible("export")); },
  async png() {
    const t = await open(), out = await files(t); await t.deep(".hero-text"); await t.set("fill-color", "#ffff00"); await t.set("fill-clear", 0); await t.press("export-open"); const url = f => "data:image/png;base64," + readFileSync(f).toString("base64");
    // Compare the picture with a real screenshot of the same frame, point by point.
    for (const [i, name, w] of [[0, "computer", 1280], [1, "phone", 390]]) {
      await t.press("png-" + name); const f = await out.get(name + ".png"); if (process.argv[2]) copyFileSync(f, join(process.argv[2], `s5-3-${name}.png`));
      const size = await t.js(`(async()=>{const m=new Image;m.src=${JSON.stringify(url(f))};await m.decode();window['png${i}']=m;return[m.naturalWidth,m.naturalHeight,document.querySelectorAll('.frame.on')[${i}].offsetHeight]})()`); check(`${name} picture has the whole page at double size`, size[0] === w * 2 && size[1] === size[2] * 2, JSON.stringify(size));
    }
    await t.press("export-close"); await t.press("fit"); await t.esc(); const b = await t.json("(r=>({x:r.x,y:r.y,width:r.width,height:Math.min(r.height,700)}))(document.querySelectorAll('.frame.on')[0].getBoundingClientRect())"), s = await t.s("Page.captureScreenshot", { clip: { ...b, scale: 1 } });
    const diff = await t.js(`(async()=>{const m=new Image;m.src="data:image/png;base64,${s.data}";await m.decode();const c=(im,sw,sh)=>{const k=document.createElement('canvas');k.width=160;k.height=Math.round(160*${b.height / b.width});const g=k.getContext('2d');g.imageSmoothingQuality='high';g.drawImage(im,0,0,sw,sh,0,0,k.width,k.height);return g.getImageData(0,0,k.width,k.height).data};const a=c(m,m.naturalWidth,m.naturalHeight),z=c(png0,2560,2560*${b.height / b.width});let n=0;for(let i=0;i<a.length;i+=4)if(Math.abs(a[i]-z[i])+Math.abs(a[i+1]-z[i+1])+Math.abs(a[i+2]-z[i+2])>90)n++;return n/(a.length/4)})()`);
    check("the picture looks like the page", diff < .02, "different points: " + (diff * 100).toFixed(1) + "%"); check("png: no errors", !t.log.length, t.log.join()); check("png: no internet requests", !t.net.length); out.clean();
  },
  async pngHard() { const t = await open(join(root, "checks/hard")), out = await files(t); await t.press("export-open"); await t.press("png-computer"); const f = await out.get(".png"); if (process.argv[2]) copyFileSync(f, join(process.argv[2], "s5-4-hard.png")); check("a difficult page can be saved as a picture", existsSync(f)); check("png hard: no errors", !t.log.length, t.log.join()); check("png hard: no internet requests", !t.net.length); out.clean(); },
});
