// Opens a page in Nudge and works with it like a person: real mouse and keys.
import { sleep, tab, LOADED, nudge, pick } from "./lib.mjs";

export const ALT = 1, CTRL = 2, SHIFT = 8;
export async function open(folder, context) {
  const t = await tab(nudge, 2000, 900, context); await sleep(300);
  if (folder) { await pick(t, folder); await sleep(400); if (await t.js("document.querySelectorAll('#pages button').length>1")) await t.js("[...document.querySelectorAll('#pages button')].find(b=>b.textContent.endsWith('shop.html')).click()"); }
  else await t.js("document.getElementById('try-sample').click()");
  await t.until(LOADED, "frames"); await sleep(400);
  const prepare = () => t.js(`window.D=i=>document.querySelectorAll('.frame.on iframe')[i].contentDocument;
    window.Q=(s,i=0,n=0)=>D(i).querySelectorAll(s)[n];
    window.B=(s,i=0,n=0)=>{const f=document.querySelectorAll('.frame.on')[i].getBoundingClientRect(),z=f.width/[1280,390][i],r=Q(s,i,n).getBoundingClientRect();return{x:f.x+r.x*z,y:f.y+r.y*z,w:r.width*z,h:r.height*z,z,rw:r.width,rh:r.height}};
    window.P=()=>{const p=document.getElementById('pick');if(p.hidden)return null;const r=p.getBoundingClientRect();return{x:r.x,y:r.y,w:r.width,h:r.height}};
    window.CLEAN=i=>{const c=D(i).body.cloneNode(true);return c.outerHTML}; window.START=[CLEAN(0),CLEAN(1)]`);
  await prepare();
  const fresh = async () => { await t.js("D(0).old=1;document.getElementById('try-sample').click()"); await t.until("!document.querySelector('.frame.on iframe')?.contentDocument?.old && " + LOADED, "fresh page"); await sleep(60); await prepare(); };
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
    await mouse("mouseWheel", 984, 700, { deltaX: b.x + b.w / 2 - 984, deltaY: b.y + b.h / 2 - 420, button: "none" }); await sleep(60); };
  const $ = id => `document.getElementById('${id}')`;
  const press = id => t.js(`${$(id)}.click()`);
  // Like moving a slider or choosing a colour: "input" while moving, "change" at the end.
  const set = (id, v) => t.js(`(e=>{if(e.type==='checkbox')e.checked=${JSON.stringify(v)};else e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})(${$(id)})`);
  const value = id => t.js(`${$(id)}.type==='checkbox'?${$(id)}.checked:${$(id)}.value`);
  const css = (s, name, i = 0, n = 0) => t.js(`getComputedStyle(Q(${JSON.stringify(s)},${i},${n})).getPropertyValue('${name}')`);
  const saved = async () => { await sleep(200); await t.until(`${$("saved")}.textContent.startsWith('Saved')`, "saving"); };
  const visible = id => t.js(`!!${$(id)}.offsetParent`);
  const rows = () => json("[...document.querySelectorAll('.layer')].map(r=>({id:r.dataset.id,name:r.querySelector('.name').innerText.replace(/\\s+/g,' ').trim(),level:+r.ariaLevel,on:r.ariaSelected==='true',off:r.classList.contains('off')}))");
  const row = async (find, what) => { const i = (await rows()).findIndex(r => r.name.includes(find)); if (i < 0) throw new Error("no layer called " + find); const b = await json(`(r=>({x:r.x+r.width/2,y:r.y+r.height/2,h:r.height}))(document.querySelectorAll('.layer')[${i}]${what ? `.querySelector('[data-do=${what}]')` : ""}.getBoundingClientRect())`); return b; };
  const prepareAgain = prepare;
  return { ...t, $, press, set, value, css, saved, visible, rows, row, prepareAgain, json, mouse, click, box, mid, drag, key, type, esc, all, deep, picked, original, zoomTo, show, fresh };
}
