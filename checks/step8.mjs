// Nudge's own dark colours. Run: node checks/step8.mjs <folder for pictures>
import { check, sleep, tab, nudge, run, fresh } from "./lib.mjs";
import { open } from "./editor.mjs";

// Every visible text of Nudge itself, with the contrast between it and what is behind it.
const WEAK = `(()=>{const rgb=s=>{const m=s.match(/[\\d.]+/g).map(Number);return{c:m.slice(0,3),a:m[3]??1}},lum=c=>{const[r,g,b]=c.map(v=>(v/=255)<=.03928?v/12.92:((v+.055)/1.055)**2.4);return .2126*r+.7152*g+.0722*b},out=[];
  const behind=e=>{const l=[];for(let p=e;p;p=p.parentElement){const b=rgb(getComputedStyle(p).backgroundColor);if(b.a>0)l.push(b);if(b.a===1)break}let c=[255,255,255];for(const b of l.reverse())c=c.map((v,i)=>v*(1-b.a)+b.c[i]*b.a);return c};
  for(const e of document.querySelectorAll('body *')){if(!e.offsetParent&&getComputedStyle(e).position!=='fixed'||e.closest(':disabled,.off'))continue;const own=[...e.childNodes].some(n=>n.nodeType===3&&n.data.trim())||e.matches('input:not([type=range],[type=color],[type=checkbox]),select,textarea');if(!own||!e.getClientRects().length)continue;
  const a=lum(rgb(getComputedStyle(e).color).c),b=lum(behind(e)),k=(Math.max(a,b)+.05)/(Math.min(a,b)+.05);if(k<4.5)out.push((e.id||e.className||e.tagName)+' "'+(e.textContent||'').trim().slice(0,24)+'" '+k.toFixed(1))}return[...new Set(out)].join('; ')})()`;
const theme = t => t.js("document.documentElement.dataset.theme");
const swap = t => t.js("[...document.querySelectorAll('.theme')].find(b=>b.offsetParent).click()");
const readable = async (t, where) => { await sleep(150); const w = await t.js(WEAK); check(where + " is readable in " + await theme(t), !w, w); };

await run({
  async start() {
    const ctx = await fresh(), t = await tab(nudge, 2000, 900, ctx); await sleep(300);
    const first = await theme(t), own = await t.js("matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'"); check("at first it follows the computer", first === own, first);
    await t.s("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] }); await sleep(100); check("also when the computer changes", (await theme(t)) === "dark");
    await t.s("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] }); await sleep(100);
    await readable(t, "the first screen"); check("the button says Dark mode", (await t.js("document.querySelector('.card .theme').innerText.trim()")) === "Dark mode");
    await swap(t); check("the button makes it dark", (await theme(t)) === "dark" && (await t.js("getComputedStyle(document.querySelector('.card')).backgroundColor")) === "rgb(32, 36, 41)"); check("and then says Light mode", (await t.js("document.querySelector('.card .theme').innerText.trim()")) === "Light mode");
    await t.js("document.querySelector('details').open=true"); await readable(t, "the first screen"); await t.shot("s8-1-start");
    await t.s("Page.reload"); await sleep(700); check("it is remembered", (await theme(t)) === "dark"); check("no errors", !t.log.length, t.log.join());
  },
  async working() {
    const t = await open(null); if ((await theme(t)) === "dark") await swap(t);
    const look = () => t.js("(d=>JSON.stringify([d.defaultView.matchMedia('(prefers-color-scheme: dark)').matches,...[...d.querySelectorAll('*')].map(e=>{const c=d.defaultView.getComputedStyle(e);return c.color+c.backgroundColor+c.borderColor+c.colorScheme})]))(D(0))");
    const before = await look(); await t.deep("h1"); await readable(t, "the editor"); await swap(t); await sleep(200);
    check("the page itself does not change", (await look()) === before); await readable(t, "the editor"); await t.shot("s8-2-editor");
    await t.set("text-size", 40); await sleep(200); await t.press("export-open"); await sleep(300); await readable(t, "the list for Claude"); await t.shot("s8-3-export");
    const text = await t.js("document.getElementById('export-text').textContent"); check("the list has only the real change", text.includes("40px") && !/dark|theme/i.test(text)); check("editor: no errors", !t.log.length, t.log.join());
  },
});
