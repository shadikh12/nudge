// A whole website project: templates, Tailwind, languages. Run: node checks/step7.mjs <folder for pictures>
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { check, sleep, tab, LOADED, nudge, pick, run, fresh } from "./lib.mjs";
import { open } from "./editor.mjs";

const dir = join(mkdtempSync(join(tmpdir(), "nudge-site-")), "My shop");
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");
const FILES = {
  "app.py": "import os\n# texts\nTRANSLATIONS = {\n    'en': {'home': 'Home', 'cart': \"It's your cart\"},\n    'he': {'home': 'בית', 'cart': 'עגלה'},\n}\nTRANSLATIONS['he'].update({\n    'more': 'עוד',\n})\n",
  ".env": "SECRET=must-not-be-read\n",
  "node_modules/x/templates/bad.html": "<h1>bad</h1>",
  "node_modules/x/output.css": "h1{color:red!important}",
  "old/css/output.css": "h1{color:red!important}",
  "static/css/output.css": ":root{--c:12 80 160}html[data-theme=\"light\"]{--c:200 100 0}h1{color:rgb(var(--c))}.p-4{padding:1rem}.md\\:flex{display:block}@media (min-width:768px){.md\\:flex{display:flex}}.bg{background:url(../images/bg.png)}",
  "static/images/bg.png": PNG, "static/images/products/1_a.png": PNG, "static/images/products/2_a.png": PNG,
  "templates/base.html": "<!DOCTYPE html>\n<html lang=\"{{ current_lang }}\" dir=\"{{ 'rtl' if current_lang in ('he', 'ar') else 'ltr' }}\"><head><meta charset=\"utf-8\"><title>{% block title %}Shop{% endblock %}</title><link rel=\"stylesheet\" href=\"{{ url_for('static', filename='css/output.css') }}?v={{ version }}\">{% block head %}{% endblock %}<script>window.top.hacked=1</script></head><body><nav class=\"md:flex\"><a href=\"/\">{{ _('home') }}</a><b>{{ _('cart') }}</b></nav>{% for c, m in get_flashed_messages(with_categories=true) %}<p>{{ m }}</p>{% endfor %}<main>{% block content %}{% endblock %}</main>{% include 'partials/foot.html' %}</body></html>",
  "templates/partials/foot.html": "<footer class=\"p-4\">{# hidden #}{{ _('more') }}</footer>",
  "templates/pages/about.html": "{% extends 'base.html' %}\n{% block title %}About{% endblock %}\n{% block content %}<h1 class=\"p-4\">About us</h1><p class=\"bg\">Text</p>{% endblock %}",
  "templates/he/pages/about.html": "{% extends 'base.html' %}\n{% block title %}אודות{% endblock %}\n{% block content %}<h1 class=\"p-4\">אודותינו</h1>{% endblock %}",
  "templates/shop/products.html": "{% extends 'base.html' %}{% macro card(p) %}<article><img src=\"{{ p.primary_image_path|thumb(600) }}\"><h2>{{ p.product_name }}</h2><i>{{ p.price|format_price }}</i></article>{% endmacro %}{% block content %}<h1>{{ _('home') }}</h1>{% if products %}{% for p in products %}{{ card(p) }}{% endfor %}{% else %}none{% endif %}{% endblock %}",
  "templates/pages/broken.html": "{% extends 'base.html' %}{% block content %}{% if x %}no end{% endblock %}",
};
for (const [f, d] of Object.entries(FILES)) { mkdirSync(dirname(join(dir, f)), { recursive: true }); writeFileSync(join(dir, f), d); }

const IN = (e, s = 0) => `(d=>${e})(document.querySelectorAll('.frame.on iframe')[${s}].contentDocument)`;
const css = (t, sel, p, s = 0) => t.js(IN(`d.defaultView.getComputedStyle(d.querySelector('${sel}')).${p}`, s));
const change = async (t, act) => { await t.js("window.F=document.querySelector('.frame.on iframe')"); await act(); await t.until(`document.querySelector('.frame.on iframe')!==window.F && ${LOADED}`, "page"); await sleep(300); };
const page = async (t, name) => change(t, () => t.js(`[...document.querySelectorAll('#pages button')].find(b=>b.lastElementChild.textContent==='${name}').click()`));
const press = (t, box, label) => t.js(`[...document.querySelectorAll('#${box} button')].find(b=>b.textContent==='${label}').click()`);
const site = async context => { const t = await tab(nudge, 2000, 900, context); await sleep(300); await pick(t, dir, "folder"); await t.until("document.querySelectorAll('#pages button').length===3", "page list"); return t; };

await run({
  async pages() {
    const t = await site(), list = await t.js("[...document.querySelectorAll('#pages button')].map(b=>b.textContent).join()");
    check("the list has the pages, without building blocks", list === "Aboutpages/about.html,Brokenpages/broken.html,Productsshop/products.html", list);
    await t.js("{const s=document.getElementById('page-search');s.value='prod';s.dispatchEvent(new Event('input'))}"); check("find a page", (await t.js("[...document.querySelectorAll('#pages button')].filter(b=>b.offsetHeight).length")) === 1);
    await page(t, "pages/about.html");
    check("the page has its base, header and footer", (await t.js(IN("d.body.innerText.replace(/\\s+/g,' ').trim()"))) === "Home It's your cart About us Text more", await t.js(IN("d.body.innerText")));
    check("Tailwind works on both screens", (await css(t, "h1", "color")) === "rgb(12, 80, 160)" && (await css(t, "h1", "paddingTop")) === "16px" && (await css(t, "nav", "display")) === "flex" && (await css(t, "nav", "display", 1)) === "block");
    check("pictures in the CSS are there", (await css(t, ".bg", "backgroundImage")).includes("blob:")); check("nothing is missing", await t.js("document.getElementById('missing-button').hidden"));
    await t.js("document.getElementById('open').click()"); await press(t, "page-lang", "עברית"); await press(t, "page-theme", "Light page"); await page(t, "pages/about.html");
    check("the Hebrew version, right to left", (await t.js(IN("d.documentElement.dir+d.querySelector('h1').textContent+d.querySelector('footer').textContent"))) === "rtlאודותינועוד"); check("light colours", (await css(t, "h1", "color")) === "rgb(200, 100, 0)");
    await t.js("document.getElementById('open').click()"); await page(t, "shop/products.html");
    check("example products with pictures and prices", (await t.js(IN("d.querySelectorAll('article').length+' '+d.querySelector('i').textContent+' '+[...d.images].every(i=>i.naturalWidth>0)"))) === "8 ₪189.00 true"); check("shared page in Hebrew", (await t.js(IN("d.querySelector('h1').textContent"))) === "בית");
    await t.js("document.getElementById('open').click()"); await press(t, "pages", "Brokenpages/broken.html"); await t.until("document.getElementById('message').textContent.includes(\"couldn't put this page together\")", "message"); check("a broken page is explained", true);
    check("no scripts, no internet, no errors", !(await t.js("!!window.hacked")) && !t.net.length && !t.log.length, t.log.join());
  },
  async one_file() {
    const ctx = await fresh(), t = await tab(nudge, 2000, 900, ctx); await sleep(300); await pick(t, join(dir, "templates/pages/about.html"), "files");
    await t.until("document.getElementById('message').textContent.includes('Choose your website')", "message"); await t.shot("s7-1-ask"); await change(t, () => pick(t, dir, "folder"));
    check("after choosing the folder the picked page opens by itself", (await t.js(IN("d.querySelector('h1').textContent"))) === "About us"); await sleep(1200);
    await t.s("Page.reload"); await sleep(500); await t.until(LOADED, "reload"); await sleep(400); check("the page is back after closing, with its CSS", (await css(t, "h1", "color")) === "rgb(12, 80, 160)");
    await change(t, () => pick(t, join(dir, "templates/shop/products.html"), "files")); check("later, one file opens directly with its CSS", (await css(t, "h1", "color")) === "rgb(12, 80, 160)" && (await t.js(IN("d.querySelectorAll('article').length"))) === 8);
    await change(t, () => pick(t, join(dir, "templates/he/pages/about.html"), "files")); check("the Hebrew file opens in Hebrew", (await t.js(IN("d.documentElement.dir+d.querySelector('h1').textContent"))) === "rtlאודותינו");
    const kept = await t.js("new Promise((a,b)=>{const r=indexedDB.open('nudge');r.onsuccess=()=>{const q=r.result.transaction('site').objectStore('site').get('site');q.onsuccess=()=>{r.result.close();a(q.result.paths.join())}}})");
    check("secret and tool files are left out", !/\.env|node_modules/.test(kept) && kept.includes("static/css/output.css"), kept); check("one file: no errors", !t.log.length, t.log.join());
  },
  async export() {
    const t = await open(null); await pick(t, dir, "folder"); await t.until("document.querySelectorAll('#pages button').length===3", "page list"); await page(t, "pages/about.html"); await t.prepareAgain();
    await t.deep("h1"); await t.set("text-size", 40); await t.deep("footer"); await t.press("layer-hide"); await sleep(200); await t.press("export-open"); await sleep(300);
    const text = await t.js("document.getElementById('export-text').textContent"); console.log(text.split("\n").map(l => "     | " + l).join("\n"));
    check("the list for Claude names the template files", text.includes("templates/pages/about.html") && text.includes("templates/base.html") && text.includes("templates/partials/foot.html") && !text.includes("saved copy"));
    check("and has both changes", text.includes("40px") && text.includes("About us") && text.includes("Hide footer.p-4") && !text.includes("saved file")); check("export: no errors", !t.log.length, t.log.join());
  },
});
