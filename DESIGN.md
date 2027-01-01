---
name: Curio
description: Calm, archival multi-museum collection discovery interface where artifacts lead and chrome recedes.
colors:
  venetian-terracotta: "#9a3412"
  terracotta-deep: "#7c2d12"
  terracotta-wash: "#fdf3ee"
  archival-ink: "#171614"
  verdigris-green: "#166534"
  raw-ochre: "#92400e"
  iron-oxide: "#991b1b"
  prussian-cobalt: "#1e40af"
  cerulean-slate: "#0369a1"
  crimson-rose: "#be185d"
  botanical-green: "#15803d"
  burgundy-lake: "#9f1239"
  indigo-mineral: "#4338ca"
  plum-aubergine: "#6b21a8"
  brass-ochre: "#a16207"
  verdigris-teal: "#0f766e"
  gallery-alabaster: "#faf9f6"
  vellum-white: "#ffffff"
  linen-wash: "#f2f0ea"
  warm-slate: "#57534e"
  graphite-faint: "#6b655f"
  hairline-stone: "#e6e2da"
  parchment-rule: "#8f887d"
  darkroom-obsidian: "#141311"
typography:
  display:
    fontFamily: "Instrument Serif, Georgia, serif"
    fontSize: "clamp(38px, 5.2vw, 56px)"
    fontWeight: 400
    lineHeight: 1.06
    letterSpacing: "-0.02em"
  headline:
    fontFamily: "Instrument Serif, Georgia, serif"
    fontSize: "clamp(30px, 3.8vw, 44px)"
    fontWeight: 400
    lineHeight: 1.1
    letterSpacing: "-0.015em"
  title:
    fontFamily: "Instrument Serif, Georgia, serif"
    fontSize: "26px"
    fontWeight: 400
    lineHeight: 1.2
    letterSpacing: "-0.01em"
  body:
    fontFamily: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.55
    letterSpacing: "0em"
  meta:
    fontFamily: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: "13.5px"
    fontWeight: 400
    lineHeight: 1.4
    letterSpacing: "0em"
  label:
    fontFamily: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: "12px"
    fontWeight: 500
    lineHeight: 1.35
    letterSpacing: "0em"
rounded:
  frame: "4px"
  control: "4px"
  popover: "12px"
spacing:
  xs: "6px"
  sm: "12px"
  md: "24px"
  lg: "32px"
  xl: "48px"
  xxl: "72px"
components:
  button-primary:
    backgroundColor: "{colors.venetian-terracotta}"
    textColor: "{colors.gallery-alabaster}"
    typography: "{typography.meta}"
    rounded: "{rounded.control}"
    padding: "9px 16px"
  button-primary-hover:
    backgroundColor: "{colors.terracotta-deep}"
    textColor: "{colors.gallery-alabaster}"
  button-secondary:
    backgroundColor: "transparent"
    textColor: "{colors.archival-ink}"
    typography: "{typography.meta}"
    rounded: "{rounded.control}"
    padding: "8px 15px"
  button-secondary-hover:
    backgroundColor: "{colors.linen-wash}"
    textColor: "{colors.archival-ink}"
  input-search:
    backgroundColor: "{colors.vellum-white}"
    textColor: "{colors.archival-ink}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "11px 16px"
  source-tab:
    backgroundColor: "transparent"
    textColor: "{colors.warm-slate}"
    typography: "{typography.meta}"
    rounded: "0px"
    padding: "6px 12px"
  source-tab-active:
    backgroundColor: "transparent"
    textColor: "{colors.archival-ink}"
  artifact-frame:
    backgroundColor: "{colors.linen-wash}"
    rounded: "{rounded.frame}"
  badge-3d:
    backgroundColor: "{colors.archival-ink}"
    textColor: "{colors.gallery-alabaster}"
    typography: "{typography.label}"
    rounded: "{rounded.frame}"
    padding: "2px 8px"
---

# Design System: Curio

## Overview

**Creative North Star: "The Quiet Gallery"**

Curio is designed like a sunlit museum wing: warm archival walls, crisp museum plaques, and generous negative space that let centuries-old ceramics, spacecraft, and paintings command full attention. Every interface element must earn its presence—when an artifact is on screen, the UI steps back into hairline rules, restrained ink, and quiet tonal shifts.

We deliberately reject SaaS dashboard clutter, glassmorphism, floating drop-shadow cards, decorative eyebrows, and pill-badge soup. Instead, structure comes from alignment, typographic contrast between editorial serif headings and crisp sans-serif metadata, and flat paper-tone layering.

**Key Characteristics:**
- Warm archival alabaster canvas paired with deep charcoal ink and a single semantic verdigris green for public-domain/open-access cues.
- Frameless, borderless 4:3 artifact plates that keep visual focus on the museum photography rather than card chrome.
- Editorial display serif (`Instrument Serif`) for titles and headlines paired with utilitarian sans-serif (`Inter`) and tabular numerals for dates, dimensions, and counts.
- Flat tonal elevation with zero drop shadows—separation is achieved through subtle paper steps and 1px hairline stone rules.
- Progressive disclosure for power filters so the browse gallery runs full-width by default.

## Colors

Curio's palette is a warm, sunlit archival neutral scale anchored by deep charcoal ink and a single restrained green reserved strictly for open-access and healthy-state signals.

### Primary
- **Venetian Terracotta** (`#9a3412`, hover `#7c2d12`, wash `#fdf3ee`): Primary interactive pigment (6.7:1 contrast on Gallery Alabaster)—used for primary CTA buttons (`Search`, `Copy attribution`), active navigation underlines, keyboard `:focus-visible` rings, active filter chips, text selection, and the `"Surprise me"` discovery link.
- **Archival Ink** (`#171614`): Primary typography, active museum filter tabs, and `3D` model badges.

### Secondary & Semantic
- **Verdigris Green** (`#166534`): Open-access and healthy-state semantic—used for Public Domain / CC0 marks, completed ingestion runs, and the `"Attribution copied"` confirmation state.
- **Raw Ochre** (`#92400e`) & **Iron Oxide** (`#991b1b`): Operational warning (non-zero broken media %) and error (failed sync run) semantics on `/status`, always paired with text labels.
- **Institutional Wayfinding Pigments** (7px dots paired with museum names): **Prussian Cobalt** (`#1e40af`, NASM), **Cerulean Slate** (`#0369a1`, NMAH), **Crimson Rose** (`#be185d`, CHNDM), **Botanical Green** (`#15803d`, NMNH), **Burgundy Lake** (`#9f1239`, The Met), **Indigo Mineral** (`#4338ca`, Mia), **Venetian Terracotta** (`#9a3412`, AIC), **Plum Aubergine** (`#6b21a8`, V&A), **Brass Ochre** (`#a16207`, SMG), and **Verdigris Teal** (`#0f766e`, CMA).

### Neutral
- **Gallery Alabaster** (`#faf9f6`): Global page background and sticky header surface.
- **Vellum White** (`#ffffff`): Crisp input fields, dropdowns, and autocomplete menus.
- **Linen Wash** (`#f2f0ea`): Artifact image frame mattes, typographic fallback plates, and subtle hover fills.
- **Warm Slate** (`#57534e`): Secondary text, artifact captions, summaries, and inactive navigation links.
- **Graphite Faint** (`#6b655f`): Metadata keys (`<dt>`), table headers, facet counts, and footer text (≥ 4.8:1 on Linen Wash and ≥ 5.2:1 on Gallery Alabaster).
- **Hairline Stone** (`#e6e2da`): Structural 1px horizontal rules, header/footer dividers, and metadata row separators.
- **Parchment Rule** (`#8f887d`): Interactive control borders (inputs, secondary buttons, select boxes) and metadata separators (`/`) — ≥ 3.3:1 on Gallery Alabaster for WCAG 1.4.11 non-text contrast.
- **Darkroom Obsidian** (`#141311`, tokenized via `--darkroom-bg` / `--darkroom-overlay` / `--darkroom-scrim` / `--darkroom-ink` / `--darkroom-border`): Dedicated dark viewing background for 3D viewers and the high-resolution image zoom overlay (`rgba(20, 19, 17, 0.94)`).

### Named Rules

**The One-Accent Rule.** Verdigris Green (`#166534`) is never used for decorative fills or primary CTAs; it exists solely to signal open-access rights (Public Domain / CC0) and completed sync health, preserving calm across photography-heavy grids.

**The Darkroom Exception Rule.** Dark surfaces (`#141311`) appear only where lighting serves specimen inspection—inside the 3D Voyager viewer and the full-screen zoom modal—never as general layout chrome.

## Typography

**Display & Headings:** `Instrument Serif, Georgia, serif` (weight 400). Expressive, high-contrast editorial serif that gives museum object titles and page headings gallery authority without heavy bold weights.

**Body, UI & Data:** `Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif` (weights 400, 500, 600). Neutral, legible sans-serif for search controls, captions, provenance tables, and telemetry. Use `font-variant-numeric: tabular-nums` (`.tabular`) on all dates, dimensions, facet counts, and status metrics.

### Hierarchy
- **Display** (`400`, `clamp(38px, 5.2vw, 56px)`, `1.06` line-height, `-0.02em` tracking, `text-wrap: balance`): Home hero headline only.
- **Headline** (`400`, `clamp(30px, 3.8vw, 44px)`, `1.1` line-height, `-0.015em` tracking): Object detail titles and `/status` page heading (`36px`).
- **Title** (`400`, `26px–27px`, `1.2` line-height, `-0.01em` tracking): Wordmark (`Curio`) and section headers (`Selected Works`).
- **Body** (`400`, `15px`, `1.55` line-height, `max-width: 68ch`): Object summaries, descriptions, and search input copy.
- **Meta & Controls** (`400–500`, `13.5px–14.5px`, `1.35–1.4` line-height): Artifact card titles (`14.5px`, weight `500`), provenance lines, buttons, and filter tabs.
- **Label** (`500`, `11px–12.5px`, `1.35` line-height): Metadata `<dt>` keys, table headers, facet counts, and the `3D` badge (`11px`, weight `600`, `0.04em` tracking).

## Layout

- **Container:** Centered `1320px` maximum width with `28px` horizontal padding on desktop and `16px` below `640px`.
- **Gallery Grid:** Responsive CSS Grid (`grid-template-columns: repeat(auto-fill, minmax(260px, 1fr))`) with generous `32px` row gap and `24px` column gap (`minmax(160px, 1fr)`, `24px 14px` gap below `640px`).
- **Browse Toolbar:** Full-width horizontal filter strip above the gallery (search input, museum tabs, progressive-disclosure `Filters` drawer toggle, and sort select) with no permanent sidebar.
- **Detail Split:** Asymmetric two-column layout (`minmax(0, 1.15fr) minmax(0, 1fr)`, `48px` gap) placing the specimen viewer on the left and the museum plaque metadata on the right; collapses to a single column below `900px`.
- **Spacing Rhythm:** Built on a 6/12/24/32/48/72px progression—tight `6px–12px` inside artifact captions and controls, generous `24px–48px` between sections, and `72px–80px` bottom page breathing room.

## Elevation & Depth

Curio uses **flat tonal layering** with **zero drop shadows**. Visual hierarchy is created through surface tone shifts (`Gallery Alabaster #faf9f6` → `Linen Wash #f2f0ea` → `Vellum White #ffffff`) and crisp `1px` rules (`Hairline Stone #e6e2da` for structural dividers, `Parchment Rule #c9c3b8` for interactive controls).

**Shadow Vocabulary:** None (`box-shadow: none` everywhere, including cards, headers, buttons, and popovers).

### Named Rules

**The Paper-Not-Plastic Rule.** Never lift cards or popovers with `box-shadow` or blur glass (`backdrop-filter`). Separate floating menus (such as search autocomplete) with a `1px solid #8f887d` border on a `Vellum White` surface.

## Shapes

Curio uses crisp, archival geometry throughout—avoiding decorative pill-badge soup:
- **Artifacts & Interactive Controls (`4px` radius):** Crisp, near-square corners (`--radius-sm: 4px`) for 4:3 photography plates, typographic fallback cards, detail stages, buttons, inputs, select boxes, and `3D` badges—echoing archival prints and exhibition mounts.
- **Archival Ledger Tabs (`0px` radius):** Borderless underline-accented wing tabs in the collections ledger bar (`2px` bottom rule on active state).
- **Floating Panels (`12px` radius):** Modest softening (`--radius-md: 12px`) for autocomplete dropdown containers and modal dialogs.

## Components

### Primary Button (`button-primary`)
Quiet, high-contrast action for search submission, active viewer mode, and primary attribution copy.
- **Shape & Padding:** `4px` radius (`--radius-sm`), `8px 15px`.
- **Colors:** `Venetian Terracotta` (`#9a3412`) fill, `Gallery Alabaster` (`#faf9f6`) text, `1px solid #9a3412` border.
- **States:** Hover deepens to `#7c2d12`; `:focus-visible` shows a `2px solid #9a3412` ring with `2px` offset; disabled drops to `0.45` opacity.

### Secondary Button (`button-secondary`)
Understated hairline control for secondary actions (`View original`, `Filters`, `Load more`).
- **Shape & Padding:** `4px` radius (`--radius-sm`), `8px 15px`.
- **Colors:** Transparent fill, `Archival Ink` text, `1px solid #8f887d` border.
- **States:** Hover fills with `Linen Wash` (`#f2f0ea`) and deepens border to `Archival Ink`.

### Search Input (`input-search`)
Calm, archival entry point for keyword and autocomplete queries.
- **Shape & Padding:** `4px` radius (`--radius-sm`), `11px 16px` on Home (`8px 14px` in the browse toolbar).
- **Colors:** `Vellum White` (`#ffffff`) fill, `Archival Ink` text, `1px solid #8f887d` border.
- **States:** Focus transitions border to `Archival Ink` (`#171614`).

### Museum Wing Tab (`source-tab`)
Archival ledger tab for switching between `All` and individual museums (all 10 institutions) with tabular object counts.
- **Shape & Padding:** Flat (`0px` radius) with `2px` active bottom rule, `6px 12px`.
- **Colors:** Transparent fill with `Warm Slate` (`#57534e`) text and `Graphite Faint` (`#6b655f`) count; active state highlights text in `Archival Ink` with a bottom rule.

### Artifact Plate (`artifact-frame`)
Curio's signature gallery unit—a borderless 4:3 specimen frame paired with a two-line caption beneath.
- **Shape & Structure:** `4px` radius frame on `Linen Wash` (`#f2f0ea`) with `object-fit: cover` photography (or a `1px solid #e6e2da` typographic fallback plate using `Instrument Serif` when no image exists).
- **Caption:** Title (`14.5px`, weight `500`, 2-line clamp) above a single `/` delimited provenance line (`Maker / Date / Museum / License`), keeping `Verdigris Green` strictly on public-domain labels.
- **Motion & Hover:** Image scales subtly to `1.02` over `280ms cubic-bezier(0.22, 1, 0.36, 1)`; title gains a subtle `#8f887d` underline.

### 3D Model Badge (`badge-3d`)
Minimal overlay indicator placed top-right (`10px`) inside an artifact frame only when `has_3d_model` is true.
- **Shape & Colors:** `4px` radius (`--radius-sm`), `2px 8px`, `Archival Ink` fill, `Gallery Alabaster` text, `11px` weight `600`.

### Site Header & Navigation
Single-row sticky bar (`58px` height) on solid `Gallery Alabaster` (`#faf9f6`) with a `1px solid #e6e2da` bottom rule, pairing the `Instrument Serif` `Curio` wordmark on the left with `Collections`, `Saved` / `Sign in`, and `Status` links on the right, plus a footer directory linking to `/attribution`.

### Museum Plaque Metadata Table
Borderless horizontal `<dl>` rows separated by `1px solid #e6e2da` hairlines, pairing `130px` `Graphite Faint` keys with `14.5px` values (and underlined links to filter by maker or tag).

## Do's and Don'ts

### Do:
- **Do** let museum photography occupy the full 4:3 `artifact-frame` (`4px` radius) with zero outer card borders or shadows.
- **Do** apply `font-variant-numeric: tabular-nums` (`.tabular`) to all years, dimensions, facet counts, and `/status` table columns.
- **Do** use `Verdigris Green` (`#166534`) exclusively for Public Domain / CC0 indicators and completed ingestion status.
- **Do** keep secondary browse filters (Public Domain, 3D, BCE–CE year range, license, object type) tucked inside the progressive-disclosure `Filters` drawer.
- **Do** draw all UI icons as minimal `1.5px`-stroke inline SVGs rather than Unicode symbols or emoji.

### Don't:
- **Don't** add `box-shadow`, `backdrop-filter` glass blur, or gradient backgrounds to headers, cards, or hero sections.
- **Don't** place eyebrows or kickers above headlines, or nest cards inside cards (use flat tables for operational data like `/status`).
- **Don't** render pill-badge clusters on every gallery card—reserve overlay badges strictly for `3D` models and express museum/license metadata as clean inline text.
- **Don't** reintroduce a permanent multi-group left sidebar on `/collections` that squeezes the gallery grid.
