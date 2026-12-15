---
name: The Squeeze (desktop window)
description: The juice stand's press. A Windows window where a Tang Gang member gives spare GPU time to the archive and watches each orange get squeezed.
colors:
  orange: "#ff7d1c"
  peel: "#e96c12"
  flesh: "#ffb45e"
  on-orange: "#111114"
  ink-bar: "#111114"
  ink-bar-text: "#f4f4f6"
  ink-bar-label: "#b4b4bd"
  ink-bar-rule: "#2a2a30"
  ink-bar-well: "#0b0b0d"
  page-dark: "#0e0e10"
  surface-dark: "#17171a"
  raised-dark: "#1f1f23"
  line-dark: "#2a2a30"
  dash-dark: "#45454e"
  ink-dark: "#f4f4f6"
  ink-soft-dark: "#d4d4da"
  muted-dark: "#a3a3ad"
  locked-dark: "#8d8d97"
  link-dark: "#ff8a3d"
  pill-dark: "#26262c"
  track-off-dark: "#3a3a42"
  stage-off-dark: "#3a3a42"
  page-light: "#f5f5f6"
  surface-light: "#ffffff"
  raised-light: "#f0f0f2"
  line-light: "#e4e4e8"
  dash-light: "#c4c4cc"
  ink-light: "#111114"
  ink-soft-light: "#2c2c32"
  muted-light: "#5c5c66"
  locked-light: "#6b6b75"
  pill-light: "#ececf0"
  track-off-light: "#d4d4da"
  stage-off-light: "#b9b9c0"
  juice-yellow: "#ffc23d"
  leaf-green: "#2fa24f"
typography:
  headline:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "64px"
    fontWeight: 800
    lineHeight: 0.92
    letterSpacing: "-0.04em"
  guide-headline:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "44px"
    fontWeight: 800
    lineHeight: 0.98
    letterSpacing: "-0.04em"
  page-title:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "34px"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.03em"
  wordmark:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "23px"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.03em"
  rail-title:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "26px"
    fontWeight: 800
    lineHeight: 1.05
    letterSpacing: "-0.025em"
  tally:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "30px"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.02em"
  action:
    fontFamily: "Bricolage, Source Sans, system-ui, sans-serif"
    fontSize: "19px"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.01em"
  detail:
    fontFamily: "Source Sans, system-ui, sans-serif"
    fontSize: "18px"
    fontWeight: 400
    lineHeight: 1.38
  body:
    fontFamily: "Source Sans, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.42
    fontFeature: "tnum"
  label-caps:
    fontFamily: "Source Sans, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 800
    letterSpacing: "0.08em"
  time-mono:
    fontFamily: "ui-monospace, Cascadia Mono, Consolas, monospace"
    fontSize: "13.5px"
    fontWeight: 600
    lineHeight: "21px"
rounded:
  hairline: "6px"
  control: "10px"
  tile: "12px"
  mark: "13px"
  action: "14px"
  card: "16px"
  counter: "20px"
  pill: "999px"
spacing:
  xs: "6px"
  sm: "8px"
  md: "10px"
  lg: "12px"
  xl: "16px"
  gutter: "24px"
  stage-x: "32px"
components:
  button-go:
    backgroundColor: "{colors.orange}"
    textColor: "{colors.on-orange}"
    typography: "{typography.action}"
    rounded: "{rounded.action}"
    padding: "0 24px"
    height: "60px"
  button-go-hover:
    backgroundColor: "{colors.flesh}"
  button-go-stop:
    backgroundColor: "{colors.ink-bar-text}"
    textColor: "{colors.on-orange}"
  button-go-disabled:
    backgroundColor: "{colors.ink-bar-rule}"
    textColor: "{colors.locked-dark}"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.ink-dark}"
    rounded: "{rounded.pill}"
    padding: "0 16px 0 14px"
    height: "40px"
  button-hot:
    backgroundColor: "{colors.orange}"
    textColor: "{colors.on-orange}"
    rounded: "{rounded.control}"
    padding: "0 16px"
    height: "40px"
  button-hot-hover:
    backgroundColor: "{colors.flesh}"
  button:
    backgroundColor: "{colors.raised-dark}"
    textColor: "{colors.ink-dark}"
    rounded: "{rounded.control}"
    padding: "0 16px"
    height: "40px"
  status-chip:
    backgroundColor: "{colors.surface-dark}"
    textColor: "{colors.ink-dark}"
    rounded: "{rounded.pill}"
    padding: "0 13px 0 11px"
    height: "32px"
  counter:
    backgroundColor: "{colors.ink-bar}"
    textColor: "{colors.ink-bar-text}"
    rounded: "{rounded.counter}"
    padding: "10px 10px 10px 22px"
  card:
    backgroundColor: "{colors.surface-dark}"
    rounded: "{rounded.card}"
  tier-mine:
    backgroundColor: "{colors.orange}"
    textColor: "{colors.on-orange}"
    rounded: "{rounded.control}"
    height: "32px"
  field:
    backgroundColor: "{colors.raised-dark}"
    textColor: "{colors.ink-dark}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "40px"
  join-code:
    backgroundColor: "{colors.ink-bar-well}"
    textColor: "{colors.ink-bar-text}"
    rounded: "{rounded.action}"
    padding: "0 16px"
    height: "60px"
  badge:
    backgroundColor: "{colors.ink-bar}"
    textColor: "{colors.ink-bar-text}"
    rounded: "{rounded.pill}"
    padding: "0 10px"
    height: "24px"
  theme-option-selected:
    backgroundColor: "{colors.orange}"
    textColor: "{colors.on-orange}"
    rounded: "{rounded.control}"
    padding: "0 13px"
    height: "34px"
  switch-on:
    backgroundColor: "{colors.orange}"
    rounded: "{rounded.pill}"
    width: "52px"
    height: "30px"
---

# Design System: The Squeeze (desktop window)

Scope: the Squeeze desktop window only (`ui/`, the press scene drawn as inline SVG in `ui/index.html` and animated in `ui/app.css`, and the shell in `src/gui.rs`). The hub site and the archive viewer keep their own systems.

## Overview

**Creative North Star: "The Juice Stand's Press"**

The window is a press at a juice stand, not a dashboard about one. The left 58% is a full-bleed orange stage where an animated citrus press does the work in plain sight: waiting rolls an orange onto the reamer, squeezing lowers the press and turns the halves, juice pours into a glass whose level is the session's oranges, and each finished orange fires a burst and a "+1 orange" pop. Below the press sit the state word in huge heavy italic, one plain detail line, and the counter: a solid ink bar holding three tallies and the one control that matters, Start or Stop.

The right rail is the stand's ledger, in true neutrals: this computer's GPU, its tier track with what it runs, and an Activity diary that fills to a footer reading "Powered by Cloudflare". Dark is the default; System, Light and Dark are offered in Settings, and the orange stays the same in both. The state of the press is the state of the colour field: orange while working or ready, the deeper peel when paused, grey with a desaturated press when stopped.

The words are the juicers' words. An orange is a job, a juicer is a member, the jug is the archive. Opening the window never starts work; the stage says so ("Nothing runs until you do"), and the footer says that closing the window stops squeezing.

**Key Characteristics:**
- One saturated orange field against true greys; no warm-tinted neutrals.
- Ink-outlined illustration (solid #111114 strokes, 2.5 to 4px) on the orange, drawn as inline SVG and moved with CSS, never a static hero image or a third-party animation runtime.
- Heavy italic Bricolage for the state word, page titles and the wordmark; Source Sans for everything you read; tabular numerals everywhere.
- A solid ink counter bar as the stage's anchor, identical in both themes.
- Status as pulp dots: small round dots that breathe while live.
- Flat surfaces separated by tone and 1px lines, not shadows.

## Colors

One orange in three cuts (orange, peel, flesh) on neutral greys with zero warm cast, plus a fixed ink #111114 that carries every mark on the orange.

### Primary
- **Tang Orange** (#ff7d1c): the stage field, Start buttons, the selected tier, selected theme option, switches when on, live pulp dots, focus rings, selection highlight, caret.
- **Peel** (#e96c12): the stage when paused; paused and in-line status dots; the guide's mini tiles; the stop icon on the Stop button.
- **Flesh** (#ffb45e): hover on orange buttons; standing-by and starting dots; links and errors on the ink bar (join hint, join error).

### Secondary (illustration only, inside the press scene)
- **Juice Yellow** (#ffc23d, with #ffd86b highlights): the juice drops, splash and glass level.
- **Leaf Green** (#2fa24f): the leaf on each orange. Never used in the CSS interface.
- The orange body is a radial run of #ffc070, #ffa23c, #f5891e with an #ee8420 rind; all outlines are #111114; highlights are white at 15 to 80% alpha.

### Neutral
- **Ink** (#111114): text and marks on orange (`--on-orange`), the counter bar, badges, the app mark tile, light-mode text and light-mode links.
- **Dark page / surface / raised** (#0e0e10, #17171a, #1f1f23): the dark default's three tonal steps. The WebView paints #0e0e10 (or #f5f5f6) before the page loads so there is no white flash.
- **Light page / surface / raised** (#f5f5f6, #ffffff, #f0f0f2).
- **Lines** (#2a2a30 dark, #e4e4e8 light) and **dashes** (#45454e dark, #c4c4cc light): dividers, card borders, locked-tier outlines, empty diary dots.
- **Text ramp, dark**: ink #f4f4f6, soft #d4d4da, muted #a3a3ad, locked #8d8d97. **Light**: ink #111114, soft #2c2c32, muted #5c5c66, locked #6b6b75.
- **Stopped stage** (#3a3a42 dark, #b9b9c0 light).
- **Ink bar** internals are fixed in both themes: text #f4f4f6, labels #b4b4bd, dividers #2a2a30, input well #0b0b0d.

### Named Rules
**The No Warm Neutrals Rule.** No brown, tan, beige, cream, burgundy, wine, maroon or blue anywhere: not in neutrals, not in illustration, not in states. Greys are true greys; the only warm colours are the orange family and the juice yellow.

**The Solid Ink Rule.** Text and marks on orange are solid #111114. Never put see-through black, grey or ink over orange: it reads brown. Low-alpha white highlights on the orange are fine; low-alpha dark is not.

**The Orange Link Rule.** On dark, links and live labels are #ff8a3d; on light, they turn to ink #111114 because orange text on white fails contrast. Orange fills stay orange in both themes.

## Typography

**Display Font:** Bricolage (Bricolage Grotesque, bundled at `ui/fonts/bricolage.woff2`, weights 200 to 800), falling back to Source Sans. Used at 800 for every heading and number; the italic is synthesized (`font-synthesis: style`) for the state word, the wordmark and page titles.
**Body Font:** Source Sans (Source Sans 3, bundled, 200 to 900), with `tabular-nums` set on the body so tallies and times never jitter.
**Mono:** the system UI monospace (Cascadia Mono, Consolas) only for Activity times and the folder-path field.

### Hierarchy
- **Headline** (800 italic, 64px, 0.92, -0.04em; 52px under 700px tall): the state word on the stage ("Squeezing", "Stopped", "GM, juicer.").
- **Guide headline** (800 italic, 44px, 0.98): the guide step title.
- **Page title** (800 italic, 34px, -0.03em): Settings.
- **Wordmark** (800 italic, 23px, -0.03em): "The Squeeze" in the header.
- **Rail title** (800 upright, 26px, 1.05, -0.025em; Activity 22px; Settings groups 19px): the rail and settings section heads.
- **Tally** (800, 30px, -0.02em): session, all-time, hours. The guide minis use 26px, the numbered list 28px in link colour.
- **Action** (800, 19px): the Start/Stop/Join button label.
- **Detail** (400, 18px, 1.38, max 50ch): the one line under the state word.
- **Body** (400, 15px, 1.42): rail rows, diary entries, settings hints at 14px.
- **Label caps** (800, 12px, 0.08em, uppercase): section labels inside cards ("What it runs", day headers in the diary, "Your join code" at 12.5px) and status badges at 11.5px, 0.06em.

**The Italic Is For Saying Where You Are Rule.** Heavy italic marks the state word, the wordmark and page titles. Rail and section heads stay upright.

## Layout

A fixed landscape window: 1060 x 760 by default, 900 x 640 minimum (set in `gui.rs`). The page never scrolls; only the Activity diary, the guide body and Settings do.

- **Frame:** a 72px header bar over the body. Header padding 0 24px 0 20px; the right side holds the status chip and two ghost buttons, 10px apart.
- **Body:** two columns, the stage at `minmax(470px, 58%)` and the rail taking the rest. Settings span both columns with a 1120px max width and a two-column grid (24px gutter).
- **Stage:** padding 26px 32px 18px. The press canvas fills the top and rises 110px past the stage edge (`--rise`) so the wheel crowns the window; the words, standing line, counter and fine print stack beneath it.
- **Rail:** padding 24px 28px 14px; this computer, the tier card, the Activity card (which flexes to fill) and a footer pinned to the bottom.
- **Rhythm:** small steps of 6, 8, 10, 12, 14 and 16px; 22 to 24px between rail blocks.
- **Smaller windows:** under 700px tall the headline drops to 52px, the Go button to 54px, tallies to 26px, and tier footnotes and the "next" line hide. Under 1000px wide the rail tightens to 22px.

## Elevation & Depth

Flat. Depth comes from tone (page, surface, raised) and 1px lines, and from the orange field against the greys. There are no card shadows.

**Shadow Vocabulary**
- Switch knob: `0 2px 4px rgba(0,0,0,.25)` on the white knob.
- Range thumb: `0 2px 5px rgba(0,0,0,.3)` with a 3px white border.
- App mark: `inset 0 0 0 1px rgba(255,255,255,.06)` hairline on the ink tile.
- Inset outlines stand in for borders on the orange: the progress meter and the streak badge use `inset 0 0 0 1.5px #111114`.

**The Ink Bar Anchors The Stage Rule.** The only heavy object on the stage is the solid ink counter. It never floats with a shadow; it sits.

## Shapes

Rounded, soft-cornered rectangles and true circles; no sharp corners and no squash.

- **Pills** (999px): status chip, ghost buttons, the GPU chip, pills, badges, the switch track, the "+1 orange" pop.
- **Controls** (10px): fields, buttons, theme options, tier segments, focus rings.
- **Tiles** (12px) and the **mark** (13px): guide icons, guide minis, the 46px app mark.
- **Actions** (14px): the Go button and the join code field.
- **Cards** (16px) and the **counter** (20px).
- **Pulp dots:** 7 to 9px circles for status and diary entries; filled orange when live, outlined in the dash grey when idle.
- **Locked tiers** use a 1.3px dashed outline, the system's one dashed line.

**The Round Orange Rule.** The orange is always a circle. In the press and in the header mark it only turns; it is never squashed, stretched or scaled on one axis.

## Components

### Go button (Start / Stop)
The one control that matters. Orange, ink label, 60px tall, 14px corners, Bricolage 800 at 19px, min 212px wide in the counter. Hover lightens to flesh; press nudges down 1px and to 99%. Stop turns the button near-white (#f4f4f6, hover #ffffff) with a peel stop icon. Disabled is #2a2a30 with #8d8d97 text. Labels: "Start squeezing", "Stop squeezing", "Start again", "Join the Squeeze".

### Counter (the ink bar)
Solid #111114, 20px corners, padding 10px 10px 10px 22px. Three tallies separated by #2a2a30 rules, numbers in Bricolage 800 that bump orange for 0.7s when they change, labels in #b4b4bd. The same bar hosts the join form and the guide's Back / step dots / Next.

### Ghost button
Header actions ("How it works", "Settings"). Transparent pill, 40px, 1.2px line border, 700 weight. Hover: orange border on the surface tone.

### Status chip and pulp dots
A 32px pill on the surface tone with an 8px dot: orange and breathing while squeezing, flesh and breathing while standing by or starting, peel and breathing in line, solid peel when paused, ink when stopped.

### Tier track
A row of 32px segments, 10px corners. Tiers below yours fill with the pill grey; yours fills orange with ink text and a "You" footnote in link colour; tiers above are dashed outlines in the locked grey.

### Cards and the Activity diary
Surface tone, 1px line border, 16px corners. Diary rows are a 44px mono time, a pulp dot and the text; orange events get link-coloured bold times. New rows slide in 10px from the left. The list fades out at its bottom 34px with a mask.

### Settings controls
Fields and selects are 40px, 10px corners, raised tone, line border that darkens on hover and turns orange on focus; the select chevron is an orange SVG. Switches are 52 x 30 pills, orange when on, white knob. Range sliders fill orange to the value. The "hot" button is orange with flesh hover. The theme picker is three 34px options (System, Light, Dark) with the selected one filled orange.

### Signature: the press
An inline SVG (`#scene` in `ui/index.html`, view box `38 160 530 272`, fitted xMidYMax meet) cropped to the drawing, so the press fills the top of the stage; the wheel and queued oranges spill past the view box and the stage clips them. All motion is CSS keyed off `data-mode` on the SVG (0 ready, 1 starting, 2 waiting, 3 squeezing, 4 paused, 5 in line, 6 stopped) plus a `.working` class that turns the wheel; `app.js` sets the glass level (`translateY(4 - 94*fill)`) and plays the burst (seven drops, a twist of the half, a splash in the glass) with the Web Animations API. The header mark is a small SVG slice on an ink tile that turns while working and rotates 45 degrees on each finished orange. No animation runtime, no watermark. Stopped greys the stage and runs the scene through `grayscale(1) contrast(.92)`. Reduced motion stops every loop and skips the burst.

## Do's and Don'ts

### Do:
- **Do** paint the working field in Tang Orange (#ff7d1c), the paused field in Peel (#e96c12), and the stopped field in the stopped grey (#3a3a42 dark, #b9b9c0 light).
- **Do** set every word and mark on orange in solid #111114.
- **Do** ship Dark as the default and offer System, Light and Dark; keep the orange identical across themes.
- **Do** keep the counter bar solid #111114 in both themes.
- **Do** keep the orange round: it turns, it never squashes.
- **Do** show "Powered by Cloudflare" in the rail footer on every view that has a rail.
- **Do** say orange for a job, juicer for a member, and the jug for the archive.
- **Do** make the window wait: opening it shows "Ready" and "Nothing runs until you do"; only Start (or an opted-in idle setting) begins work.
- **Do** honour `prefers-reduced-motion`; every animation and transition collapses to near zero.

### Don't:
- **Don't** use brown, tan, beige, cream, burgundy, wine, maroon or blue, anywhere.
- **Don't** put see-through ink, black or grey over orange; it reads brown.
- **Don't** squash, stretch or scale the orange on one axis.
- **Don't** start work when the window opens.
- **Don't** use orange text on white or light surfaces; light-mode links are ink.
- **Don't** add card shadows; separate with tone and 1px lines.
- **Don't** replace the press with a stats panel or a static image.
