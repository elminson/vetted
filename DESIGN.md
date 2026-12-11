---
name: vetted
description: FastAPI's developer experience on axum, and the path from a FastAPI app to Rust.
colors:
  python-yellow: "#ffd43b"
  ink: "#111111"
  paper: "#ffffff"
  ink-lifted: "#333333"
  ghost-fill: "#b9b9b4"
  ghost-figure: "#6b6b66"
  quiet: "#5c5c58"
  hairline: "#d9d9d4"
  terminal-dim: "#9a9a95"
  terminal-output: "#c9c9c4"
typography:
  display:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "clamp(200px, 33vw, 500px)"
    fontWeight: 800
    lineHeight: 0.78
    letterSpacing: "-0.06em"
    fontVariation: "\"wdth\" 75"
  headline:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "clamp(44px, 5.3vw, 80px)"
    fontWeight: 700
    lineHeight: 0.96
    letterSpacing: "-0.035em"
    fontVariation: "\"wdth\" 88"
  section-title:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "clamp(32px, 3.6vw, 52px)"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-0.03em"
  numeral:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "88px"
    fontWeight: 800
    lineHeight: 0.8
    letterSpacing: "-0.05em"
    fontVariation: "\"wdth\" 75"
  title:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "28px"
    fontWeight: 700
    lineHeight: 1.1
    letterSpacing: "-0.03em"
  lead:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "clamp(20px, 1.8vw, 26px)"
    fontWeight: 500
    lineHeight: 1.35
  body:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "18px"
    fontWeight: 400
    lineHeight: 1.5
    fontFeature: "\"tnum\""
  label:
    fontFamily: "Archivo Variable, Helvetica Neue, Arial, sans-serif"
    fontSize: "14px"
    fontWeight: 700
    lineHeight: 1.5
  mono:
    fontFamily: "JetBrains Mono Variable, ui-monospace, Menlo, monospace"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.6
rounded:
  none: "0px"
spacing:
  xs: "8px"
  sm: "12px"
  md: "16px"
  lg: "24px"
  xl: "32px"
  2xl: "48px"
  3xl: "72px"
  gutter: "clamp(20px, 3.4vw, 48px)"
  section: "clamp(56px, 8vw, 112px)"
components:
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.label}"
    rounded: "{rounded.none}"
    padding: "16px 24px"
  button-primary-hover:
    backgroundColor: "{colors.ink-lifted}"
    textColor: "{colors.paper}"
  copy-field:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    typography: "{typography.mono}"
    rounded: "{rounded.none}"
    padding: "14px 18px"
  copy-button-hover:
    backgroundColor: "{colors.python-yellow}"
    textColor: "{colors.ink}"
  hero-field:
    backgroundColor: "{colors.python-yellow}"
    textColor: "{colors.ink}"
    typography: "{typography.display}"
    rounded: "{rounded.none}"
    padding: "clamp(24px, 3.4vw, 48px)"
  terminal:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.mono}"
    rounded: "{rounded.none}"
    padding: "20px 24px"
  bench-bar:
    backgroundColor: "{colors.ink}"
    height: "20px"
  bench-bar-ghost:
    backgroundColor: "{colors.ghost-fill}"
    height: "20px"
---

# Design System: vetted

## Overview

**Creative North Star: "The Proof Poster"**

vetted's site is set like an International Typographic Style conference poster: white paper, near-black ink, one grotesk on a hard 12-column grid, and numbers big enough to make the argument by themselves. Everything is flat. Structure comes from thick ink rules and the grid, not from boxes, shadows or radius.

All the colour on the page goes into one place. A flat Python-yellow field holds the hero's 10× figure and bleeds off the right edge. Nothing else on the page is coloured, apart from the text-selection highlight. Where vetted is compared with FastAPI, FastAPI's figures sit behind vetted's in grey. Code and terminal output are set in mono on solid ink slabs, so the commands read as exact input and the output as real output.

The density is editorial: long section padding, a left-hand title column (cols 1–4) and content in cols 5–12. Each section opens with a 3px ink rule across the full content width.

**Key Characteristics:**
- One colour (Python yellow), spent once, on the hero field.
- Ink rules (3px) for structure, hairlines (1px) for rows.
- No radius, no shadows, no cards, no icons.
- Variable-width grotesk: condensed (wdth 75) for numerals, normal width for running text.
- FastAPI shown in grey behind vetted in ink, on one shared scale.

## Colors

A monochrome poster palette with one saturated yellow.

### Primary
- **Python Yellow** (#ffd43b): the hero field behind the 10× figure, the hover fill on the Copy button, the underline colour on link hover, and the `::selection` background. Never used as a background anywhere else, never on text, never on panels or the footer.

### Neutral
- **Ink** (#111111): all text, the 3px rules, the primary button, the terminal and test-run slabs, and the vetted benchmark bars.
- **Paper** (#ffffff): the page ground. The 422 response panel and the footer sit on paper inside ink rules.
- **Ink Lifted** (#333333): primary button hover only.
- **Ghost Fill** (#b9b9b4): FastAPI's benchmark bars and the FastAPI legend key. It is a fill only and never used for text.
- **Ghost Figure** (#6b6b66): FastAPI's numbers in the benchmark rows and memory lines. Dark enough to read on paper and still clearly behind vetted's ink.
- **Quiet** (#5c5c58): secondary text such as benchmark setup lines and definition-list terms.
- **Hairline** (#d9d9d4): 1px row dividers in benchmark tables, step lists and fact lists.
- **Terminal Dim** (#9a9a95) and **Terminal Output** (#c9c9c4): prompts, file paths and program output on ink slabs. The command itself stays paper white.

### Named Rules
**The One Field Rule.** Python yellow appears as a surface exactly once per page: the hero field. Elsewhere it shows up only as a reaction to the user (hover fill, link-hover underline, selection).

**The Ghost Rule.** A FastAPI figure is always grey (#6b6b66 for numbers, #b9b9b4 for bars) and sits before or behind vetted's figure in ink. The comparison is shown by tone. No second hue is used for it.

## Typography

**Display Font:** Archivo Variable, using the wdth axis (with Helvetica Neue, Arial)
**Body Font:** Archivo Variable (same family)
**Label/Mono Font:** JetBrains Mono Variable (with ui-monospace, Menlo)

**Character:** One grotesk across a range of widths does all the work. Numerals and the wordmark are set condensed and very heavy, and running text is set at normal width. The mono is used only for things a developer types or reads from a machine.

### Hierarchy
- **Display** (800, clamp(200px, 33vw, 500px), 0.78, wdth 75): the hero ratio figure only. The × glyph drops to weight 400.
- **Headline** (700, clamp(44px, 5.3vw, 80px), 0.96, wdth 88): the one h1, balanced wrap, kept to cols 1–5.
- **Section title** (700, clamp(32px, 3.6vw, 52px), 1): one-word or two-word h2s in the left column.
- **Numeral** (800, 88px / 56px on mobile, 0.8, wdth 75): migration step indices. The footer wordmark uses the same treatment at clamp(64px, 9vw, 140px).
- **Title** (700, 28px, 1.1): h3s for steps and benchmark groups. Benchmark ratios use 800 at 24px.
- **Lead** (500, clamp(20px, 1.8vw, 26px), 1.35, max 40ch): an opening paragraph that carries a section.
- **Body** (400, 18px, 1.5, max 62ch): running text, with tabular numerals set on the body so every figure aligns.
- **Label** (600–700, 14–16px): nav links, benchmark legends, code captions, button text. Sentence case, no tracking, never uppercase.
- **Mono** (400, 14–15px, 1.6–1.7): commands, code, terminal output, route labels. Ligatures are off in `pre`.

### Named Rules
**The Width Axis Rule.** Heavier and bigger means narrower: numerals and the wordmark use wdth 75, the h1 uses wdth 88, and everything else stays at wdth 100.

**The Headings Lean In Rule.** Every heading uses negative tracking between −0.03em and −0.06em, and the tracking gets tighter as the size goes up.

## Layout

The page uses a 12-column grid (`repeat(12, minmax(0, 1fr))`) with a 24px column gap (16px at 860px and below). Side gutters are clamp(20px, 3.4vw, 48px). Each section is a band inset by the gutter, opened by a 3px ink top rule, with clamp(56px, 8vw, 112px) of vertical padding.

Section titles take cols 1–4 and content takes cols 5–12. The hero breaks this pattern: the pitch takes cols 1–5 and the yellow field takes cols 6–12, running to the viewport's right edge with no right padding. The hero is min(100svh − 72px, 900px) tall, under a 72px top bar.

At 860px and below everything stacks to full width. The yellow field takes a negative margin out to both viewport edges, and the third nav link is hidden. Benchmark rows reflow to label + ratio on top, the bar below, and the values below that.

Spacing values in use: 8, 12, 16, 20, 24, 32, 40, 48 and 72px. Larger gaps (40–72px) separate groups and smaller ones (8–24px) separate items within a group.

## Elevation & Depth

The system is completely flat. There are no shadows and no tonal surface layering. Depth comes from three things: the ink slab (terminals, test run, primary button), the yellow field, and rules. The only place one surface sits over another is the benchmark track, where the ghost bar is stacked over the ink bar.

### Named Rules
**The Rule-Not-Box Rule.** A section or group is separated by a 3px ink rule along its top edge, never by a filled card or a shadow. A full four-sided 3px border is used only on things you interact with or should read as exact output: the copy field and the 422 response panel.

## Shapes

Every corner is square (0px radius) on every element. Lines come in two weights: the 3px ink rule for structure and emphasis, and the 1px hairline (#d9d9d4) for rows. The focus outline uses the rule as well: 3px solid ink, offset 3px. The benchmark legend keys are 12px solid squares. The site has no circles, pills or icons.

## Components

### Buttons
- **Shape:** square (0px).
- **Primary ("Migrate an app"):** ink background, paper text, 700 weight, 16px × 24px padding. The page has only one.
- **Hover / Focus:** background eases to #333 over 0.2s with cubic-bezier(0.16, 1, 0.3, 1). Focus shows the global 3px ink outline.

### Copy Field
Shows the install command in mono at clamp(15px, 1.3vw, 19px) inside a 3px ink border. A "Copy" button (700, 15px, at least 88px wide) is attached and divided from the command by a 3px ink rule. On hover the button fills with Python yellow.

### Hero Field
A link that covers cols 6–12, coloured yellow. It holds the display ratio at the top and a 600-weight caption of up to 34ch at the bottom with the exact figures and setup. Hovering underlines the caption.

### Terminal Slab
An ink block with paper text in mono at 14–15px and 20px × 24px padding. Prompts and paths are set in #9a9a95 and output in #c9c9c4. The command or the result line (`58 passed`) stays paper white. Long lines scroll horizontally.

### Benchmark Table
Under a 3px ink top rule, each row has four columns: route (mono 14px), track, values, ratio. Rows are divided by hairlines. In the 20px track the FastAPI ghost bar is drawn over vetted's ink bar. **Every table on the page uses one shared scale**, with the largest vetted value across all tables as 100%, so the bars can be compared across tables. When the section scrolls into view, vetted's bars grow from FastAPI's length to their own over 1.1s with cubic-bezier(0.16, 1, 0.3, 1). The animation is skipped under reduced motion and when the section is already on screen at load. Ratios below 1.5 show as ≈.

### Numbered Steps
A 96px numeral column (56px on mobile) followed by an h3, body text and a terminal slab. Steps are divided by hairlines.

### Navigation
The 72px top bar has the wordmark (800, 24px, −0.04em) in cols 1–3 and four links (600, 16px) in cols 6–12. Links have no underline at rest and show an ink underline on hover. In running text, links are underlined (2px, offset 0.2em) and the underline turns yellow on hover.

### Footer
Sits on paper under a 3px ink rule. It has a condensed wordmark, a row of outbound links in 700 weight, and the license line aligned right.

## Do's and Don'ts

### Do:
- **Do** use Python yellow (#ffd43b) as a surface only for the single hero field. Anywhere else it is only a hover or selection response.
- **Do** separate sections with a 3px ink top rule and rows with 1px #d9d9d4 hairlines.
- **Do** set FastAPI figures in #6b6b66 (text) or #b9b9b4 (bars), placed before or behind vetted's figures in ink.
- **Do** draw every benchmark bar against one shared maximum across all tables.
- **Do** set numerals and the wordmark in Archivo at wdth 75 and weight 800, with tight negative tracking.
- **Do** put commands and real output in mono on an ink slab.
- **Do** keep every corner at 0px.

### Don't:
- **Don't** add a second hue, a gradient, or a yellow panel, band or footer.
- **Don't** use shadows, rounded corners, cards or icons.
- **Don't** set labels in uppercase with letter-spacing. Labels are sentence case, 600–700 weight.
- **Don't** give each benchmark table its own scale.
- **Don't** add a second filled ink action next to "Migrate an app".
