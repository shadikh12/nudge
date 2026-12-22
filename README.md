# Nudge

Change a page of your website by hand, then give the list of changes to Claude to build.

Nudge is one file that opens in Chrome. There is nothing to install and no account.

![Nudge with the sample page open: layers on the left, the page on a computer and a phone screen, and the settings of the selected heading on the right](docs/nudge.png)

## Start

1. Open [nudge.html](nudge.html) here on GitHub and press the **Download raw file** button.
2. Double-click the downloaded file. If it opens in another browser, open it with Chrome.
3. Press **Try a sample page** to look around, or open your own pages.

## Open your own pages

| Your website | What to do |
|---|---|
| Flask, with `templates` and `static` folders | Press **Choose your website's folder**, then open one page, some or all of them |
| Plain HTML and CSS | Press **Choose your website's folder**, then open one page, some or all of them |
| Anything else (React, Next.js, Vue, WordPress, Shopify…) | Open the page in Chrome, press **Ctrl + S**, choose **Webpage, Single File**, then open that file with **Choose saved pages**. You can choose several files at once |

Django templates may open too, but this has not been tested and some pages can look incomplete.

Chrome asks if you want to "upload" the folder. That is only its wording: the files stay on your computer.

## Work on several pages

- **Open all pages** opens everything. Or tick the pages you want and press **Open the ticked pages**. To add more later, press **Open pages**.
- All pages stand next to each other. Click one to work on it, or press its name in the **Pages** list on the left.
- **Show everything** shows all pages at once.
- Every page has its own undo. Closing a page keeps your changes saved.
- **Copy changes for Claude** makes one list for all open pages that you changed.

## Change it

- **Click** an item to select it. **Double-click** to go inside a group or edit a text.
- **Copy and paste** with Ctrl + C and Ctrl + V. The copy goes right after the selected item. To choose the spot yourself, press **Paste** at the bottom and click there. It also works from one page to another. Ctrl + X cuts.
- **Drag** to move it, or pull its corners to resize it.
- Use the panel on the right for text, colours, blur, borders, shadows, spacing and size.
- Use **Note for Claude** to write what you want in your own words.
- **Before / after** shows the original next to your version.

Your work is saved by itself in Chrome on your computer.

## Give it to Claude

Press **Copy changes for Claude** and paste the text into Claude, in your website's project. It lists only what you changed, with the old and new values. You can also save it as a JSON file, or save a picture of the page.

## Good to know

- Nudge never changes your original files. It works on a copy.
- Pages can't run their scripts or load anything from the internet, so sliders and menus stay still.
- Hebrew and Arabic pages display and edit from right to left.
- When Nudge opens a page from a website's folder, products and prices can be examples, because the real ones are in the website's database.
- After your website's files change, press **Read the folder again**.
- Tailwind works when the finished CSS file is in the website's folder.

## For developers

Nudge is written in Rust and packed into `nudge.html` as WebAssembly. To build it, install Rust and run:

```
rustup target add wasm32-unknown-unknown
cargo run -p pack
```

`cargo test -p nudge` runs the unit tests. The browser checks are in `checks`; they need Windows, Node.js and Chrome, for example `node checks/step1.mjs pictures`.
