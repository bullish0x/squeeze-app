---
version: 1
slug: "squeeze-client-src-gui-rs"
primary_target: "src/gui.rs"
related_targets: ["ui/index.html"]
---

# The Squeeze desktop app window (Windows)

Mode: Operate. Juicers (Tang Gang members, many non-technical) open it on their own PC to give spare GPU time. Tasks: join with a code, press Start/Stop, see what the computer is doing right now, its tier and what it runs, and a diary of what it did. Settings and a 4-step first-run guide.

Constraints: everything that works stays (engine child, check-ins, Ask answering, Ollama/model self-install, no auto-start on open, Settings, System/Light/Dark with Dark default, landscape window, tier track + Activity panel, single instance, kill-on-close). Never brown/tan/beige/cream/burgundy/blue. Rebuilt as a WebView2 window with the Rive web runtime bundled; Rust keeps all logic.

## Direction contract
THESIS: The window is the juice stand's press: a live Rive stage where the work is shown being done, not a dashboard describing it. Refuses the stats-card status panel.
OWN-WORLD: Tang Gang orange #ff7d1c (deep #e96c12, flesh #ffb45e) fields on ink #0e0e10/#17171a and true greys, light mode white/#f5f5f6 with the same orange. Bricolage Grotesque heavy italic display, Source Sans 3 body, tabular numerals. Rind-ring radii, segment wedges as the recurring mark, pulp-dot status dots.
STORY: The juicer sees at once whether the press is working, presses Start or Stop, watches each orange land in the glass, checks the tier track and Activity diary, and trusts that nothing runs until they say so.
FIRST VIEWPORT: Header (mark, name, status chip, How it works, Settings). Left 58%: orange stage, Rive citrus press filling most of it, state word in huge italic over the stage bottom, one detail line, three tallies, full-width Start/Stop. Right 42%: This computer (GPU chip), tier track, What it runs, Activity filling to the footer.
FORM: Full-bleed Rive stage with a fixed working rail (own grounded list, position 7, dealt lead). seed:a983f566d6b5569f
FINISH: "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"

Signature move: the press itself. Waiting rolls an orange onto the reamer; squeezing lowers the press, turns the halves and pours juice into the glass, whose level is the session's oranges; each finished orange fires a juice burst. Stopped desaturates the stage.
