---
name: AnimeciX Mobile
colors:
  primary: "#3584E4"
material:
  scheme: { seed: "{colors.primary}", variant: tonal-spot, contrast: 0 }
typography:
  display-large: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
  display-medium: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
  display-small: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
  headline-large: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
  headline-medium: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
  headline-small: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
  title-large: { fontFamily: Bricolage Grotesque, fontVariation: "'wght' 800" }
---

# AnimeciX Mobile — Cep Panosu

Approved design direction: **Cep Panosu** (compact bento pocket dashboard of the desktop app).

## Visual world

- **Seed:** `#3584E4` (AnimeciX blue), Material 3 `tonal-spot`, standard contrast.
- **Display voice:** Bricolage Grotesque on Display, Headline, and Title Large roles.
- **Body/UI voice:** Google Sans Flex; Google Sans Code for numbers, timecodes, and episode counters.
- **Surfaces:** tonal Material 3 surface container steps; one strong fill per screen (the primary Play CTA).
- **Shape:** pill search bar and floating pill navigation; rounded-square media (posters are vertical 2:3); expressive shape masks (`MaterialShapes`) only on selected hero artwork.
- **Motion:** `MotionScheme.expressive()` springs for spatial changes, effects springs for color/opacity, honor system reduced-motion.

## Themes

1. **Light** — Material 3 light scheme generated from the seed.
2. **Dark** — Material 3 dark scheme generated from the seed; a first-class theme, not an inverted afterthought.
3. **AMOLED** — true-black variant of the dark scheme: pure black `#000000` window/surface, near-black surface containers (`#0B0C10`, `#12141A`, `#1A1D25`, `#232732`), keeping the same primary/tonal accent roles, contrast pairs, and Material motion. Selectable as its own theme in Settings alongside Light and Dark.

## Layout

- **Compact / medium:** single pane, floating pill navigation pinned above the bottom inset, pill search bar at the top with a live placeholder.
- **Expanded / large:** collapsed 96dp navigation rail + main feed + 300dp supporting pane (Sıradaki, Bu akşam, Kısa bakış).
- **Home bento:** resume hero card with wavy progress, four quick tiles (Favoriler, Maraton, Takvim, İndirmeler), vertical-cover "Bu akşam" row, and compact "Son izlenenler" list. Poster rows fill the available width at every breakpoint (2 columns compact, 3 columns expanded, 4 columns medium/large) — never leave trailing empty space.
- **Covers:** all posters and episode cards use vertical 2:3 artwork sized to the TMDB poster ratio, with no inner cropping or zoom; the bento row fills the width at every breakpoint (2 columns compact, 3 columns expanded, 4 columns medium/large).

## Implementation

- Android-only; Jetpack Compose + Material 3 Expressive UI.
- Rust core (UniFFI) carries API client, playback resolution, downloads, local state, and VeilzonSubs logic; Compose only renders state.
- Theme selector exposes Light / Dark / AMOLED (optional dynamic color if added later).
