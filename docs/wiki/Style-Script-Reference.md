# Style Script Reference

Musicrobo's **Style Script** is a lightweight CSS-like rule language evaluated in real time on **Kinetic Lyrics**, **Desktop Clock**, and **Visualizer Bars**. You can author scripts inside **Musicrobo Studio -> Style Scripts** with live line-by-line syntax validation.

---

## 1. Rule Syntax & Evaluation

Each non-empty line defines one property assignment (either `=` or CSS-style `:`):

```txt
property = expression
property: value
```

You can chain conditional branches separated by semicolons `;`. Branches are evaluated **from left to right**; the first branch whose condition evaluates to truthy wins:

```txt
property = expr1 if condition1; expr2 if condition2; fallback_expr else
```

### Comments

- Full-line or inline comments: `// comment`
- Full-line comments: `# comment` *(note: `#rrggbb` is a hex color, so `#` comments must not be valid hex colors — leaving a space after `#` or using `//` is recommended).*

### Operators & Precedence (highest to lowest)

1. Unary: `-x`, `!cond` / `not cond`
2. Multiplicative: `*`, `/`, `%` *(Euclidean modulo `a.rem_euclid(|b|)`, safe-zero on `0`)*
3. Additive: `+`, `-`
4. Comparisons: `<`, `<=`, `>`, `>=`
5. Equality: `==`, `!=`
6. Logical AND: `and`, `&&` *(short-circuit)*
7. Logical OR: `or`, `||` *(short-circuit)*

---

## 2. Color Formats

Every color property (`color`, `border-color`, `background-color`, `glow-color`, `tip-color`, `outline-color`) accepts **all** of the following formats interchangeably:

| Format | Example | Range & Behavior |
| --- | --- | --- |
| **Hex (3 / 6 / 8 digits)** | `#fff`, `#38d6f5`, `#38d6f580` | Standard sRGB hex (`8`-digit includes alpha byte `00..ff`). |
| **`rgb(r, g, b)`** | `rgb(56, 214, 245)` or `rgb(0.22, 0.84, 0.96)` | Auto-scales: if any component `> 1.0`, treats inputs as `0..255`; otherwise `0.0..1.0`. Alpha = `1.0`. |
| **`rgba(r, g, b, a)`** | `rgba(10, 16, 28, 220)` or `rgba(1, 1, 1, 0.5)` | Auto-scales all 4 components together (`0..255` if any argument `> 1.0`, else `0.0..1.0`). |
| **`hsl(h, s, l)`** | `hsl(180, 100, 50)` or `hsl((bar_t) * 360, 95, 58)` | `h` in degrees (wraps seamlessly around `360`); `s` and `l` auto-scale (`0..100` if `> 1.0`, else `0.0..1.0`). |
| **`hsla(h, s, l, a)`** | `hsla(210, 90, 60, 0.8)` | Same as `hsl(...)`, plus alpha `a` (`0.0..1.0`, or `0..255` if `> 1.0`). |
| **`rainbow(t[, s, l])`** | `rainbow(bar_t + time * 0.2)` | Wraps `t` seamlessly modulo `1.0` across the full `0..360` hue wheel. Optional `s` (default `95`) and `l` (default `58`). |
| **`palette(t, c1, c2, ...)`** | `palette(bar_t, #ff0080, #7928ca, #00dfd8)` | Loops `t` modulo `1.0` smoothly across any number of color stops (hex, `rgb`, `hsl`, or named colors). |
| **Named CSS Colors** | `white`, `black`, `red`, `cyan` | Case-insensitive built-in palette (see full table below). |
| **Palette Variables** | `album_primary`, `album_secondary`, `wallpaper-primary` | Live colors from the current track's album art and active desktop wallpaper (`-` and `_` are interchangeable). |
| **`reverse(color)`** | `reverse(album-primary)`, `reverse(rainbow(bar_t))` | Inverts RGB channels (`1 - r, 1 - g, 1 - b`) while preserving alpha (`invert` alias supported). |

### Supported Named Colors

`white`, `black`, `transparent` (`alpha = 0`), `red`, `green`, `lime`, `blue`, `yellow`, `cyan` / `aqua`, `magenta` / `fuchsia`, `orange`, `purple`, `violet`, `pink`, `hotpink`, `gold`, `amber`, `coral`, `crimson`, `teal`, `indigo`, `navy`, `sky` / `skyblue`, `mint`, `lavender`, `silver`, `gray` / `grey`, `darkgray` / `darkgrey`, `lightgray` / `lightgrey`.

---

## 3. Built-in Functions

| Function | Arguments & Types | Returns | Notes |
| --- | --- | --- | --- |
| `randint(min, max)` | Two integers/numbers | Integer number | Deterministic per line/word/bar seed (flicker-free across frames). |
| `randfloat(min, max)` | Two numbers | Float number | Deterministic per line/word/bar seed. |
| `clamp(x, min, max)` | Numbers | Number | Clamps `x` into `[min, max]`. |
| `lerp(a, b, t)` | Numbers **or** Colors, plus `t` (`0.0..1.0`) | Number or Color | Linear interpolation between `a` and `b`. |
| `min(a, b)` / `max(a, b)` | Numbers | Number | Minimum / maximum. |
| `sin(rad)` / `cos(rad)` | Radians (number) | Number (`-1.0..1.0`) | Useful for waves along `bar_idx` or `word_idx` over `time`. |
| `abs(x)` | Number | Non-negative number | Absolute value. |
| `reverse(color)` / `invert(color)` | Any Color | Color | Inverts RGB channels (`1 - r, 1 - g, 1 - b`) while keeping alpha intact. |
| `hsl` / `hsla` / `rainbow` / `palette` / `rgb` / `rgba` | See Section 2 | Color | Color constructors & gradients. |

---

## 4. Context Variables

### Kinetic Lyrics Variables

| Variable | Type | Range / Values | Notes |
| --- | --- | --- | --- |
| `connector` | `bool` | `true` / `false` | True for short/stopword connector words (`if`, `the`, `my`, `ve`, `bir`, ...). |
| `emphasis` | `bool` | `true` / `false` | True for high-drama, punctuated, or long emphasized words. |
| `normal` | `bool` | `true` / `false` | True for standard content words. |
| `active` | `bool` | `true` / `false` | True while playback timestamp is inside this word's window. |
| `past` | `bool` | `true` / `false` | True after the word has finished singing. |
| `upcoming` | `bool` | `true` / `false` | True before the word's start timestamp. |
| `first` / `last` | `bool` | `true` / `false` | True on the first / last word of the active lyric line. |
| `word_idx` | `number` | `0 .. word_count - 1` | Zero-based word index in the active phrase. |
| `word_count` | `number` | `>= 1` | Total words in the active phrase. |
| `word_t` | `number` | `0.0 .. < 1.0` | Normalized word progress (`word_idx / word_count`), ideal for sequential word rainbows. |
| `char_idx` | `number` | `0 .. char_count - 1` | Zero-based character index across the phrase. |
| `char_count` | `number` | `>= 1` | Total characters in the phrase. |
| `char_t` | `number` | `0.0 .. < 1.0` | Normalized character progress (`char_idx / char_count`). **Using `char_idx`, `char_t`, or `char_count` (or hyphenated `char-idx`, `char-t`, `char-count`) automatically enables per-character evaluation!** |
| `line_idx` | `number` | `>= 0` | Zero-based line index in the song. |

### Visualizer Bar Variables

| Variable | Type | Range / Values | Notes |
| --- | --- | --- | --- |
| `bar_idx` | `number` | `0 .. bar_count - 1` | Zero-based index of the bar around the shape/wave. |
| `bar_count` | `number` | `16 .. 128` | Active bar count configured in Studio (`Flexible Bar & SVG Styling`). |
| `bar_t` | `number` | `0.0 .. < 1.0` | Normalized bar position (`bar_idx / bar_count`), ideal for `rainbow(bar_t)` and `palette(bar_t, ...)`. |
| `freq` | `number` | `0.0 .. ~1.0` | Instantaneous FFT spectrum energy for this bar. |

### Shared Audio, Time & Palette Variables

| Variable | Type | Range / Values | Notes |
| --- | --- | --- | --- |
| `rms` | `number` | `0.0 .. ~1.0` | Overall track RMS loudness. |
| `bass` / `mid` / `high` | `number` | `0.0 .. ~1.0` | Band-averaged energy (`0..7`, `8..27`, `28..63`). |
| `beat` | `number` | `0.0 .. 1.5` | Transient bass punch (`clamp(bass * 1.4 - rms * 0.6, 0, 1.5)`). |
| `time` | `number` | `>= 0.0` (seconds) | Current playback position in seconds on Lyrics & Bars, or continuous elapsed time on Desktop Clock (triggers smooth animation frames automatically when referenced). |
| `album_primary` | `color` | RGBA | Dominant album art accent color (`album-primary` also works). |
| `album_secondary` | `color` | RGBA | Secondary album art highlight color (`album-secondary` also works). |
| `wallpaper_primary` | `color` | RGBA | Dominant color sampled from the active desktop wallpaper (`wallpaper-primary` also works). |

---

## 5. Kinetic Lyrics & Desktop Clock Properties

*(Both **Kinetic Lyrics** and **Desktop Clock** render through the MSDF GPU pipeline and support all properties below, including per-character variables `char_idx`, `char_t`, and `char_count`. When a custom Style Script is active, hidden built-in `glow`, `shadow`, and tier dimming (`0.80`/`0.94`) are turned off by default so `color = #ffffff` renders pure `#FFFFFF` with no unexpected gray halo or outline.)*

| Property | Accepted Value & Range | Default (when script active) | Behavior Notes |
| --- | --- | --- | --- |
| `type` | `solid` \| `neon` \| `gradient` | `solid` | Render mode. `neon` uses `color` for the luminous core + outer bloom; `gradient` blends `color` (top) to `glow-color` (bottom, defaulting to `color * 0.45`, supporting `#000000`). *(Legacy `hollow` still maps to `transparency = 1` + `border = 1.6`, though using `transparency = 1` + `border` directly is recommended.)* |
| `color` | Any Color (Section 2) | Tier white/accent | Glyph fill color. If RGBA alpha `< 1.0`, multiplies with `transparency`/`opacity`. |
| `transparency` | Float `0.0` .. `1.0` | `0.0` | Glyph fill transparency: `0.0` = fully opaque, `1.0` = completely hollow/invisible fill (borders and backdrops stay visible!). |
| `opacity` | Float `0.0` .. `1.0` | `1.0` | Alternative to `transparency` (`1.0` = opaque, `0.0` = transparent). Ignored if `transparency` is also set. |
| `border` | Float `0.0` .. `12.0` (px) | `0.0` | Centered MSDF contour stroke thickness around every character edge (clamped cleanly inside the glyph's `MSDF_RANGE_PX = 12` distance field). Set `transparency = 1` + `border = 1.8` for crisp hollow characters. |
| `border-color` | Any Color | Matches `color` when `border > 0` | Color of the character contour border (`outline-color` is accepted as an alias). |
| `background-color` | Any Color | Transparent (`0,0,0,0`) | Optional rounded rectangle backdrop rendered **behind each individual character**. |
| `background-transparency` | Float `0.0` .. `1.0` | `1.0` (100% transparent) | Character backdrop transparency: `0.0` = opaque, `1.0` = invisible. If set without `background-color`, defaults to dark slate `#0f1421`. |
| `padding` | Float `0.0` .. `24.0` (px) | `2.0` | Padding applied to each character's optional backdrop box (within glyph tile bounds). |
| `border-radius` | Float `0.0` .. `32.0` (px) | `4.0` | Corner radius of each character's optional backdrop box. |
| `glow` | Float `0.0` .. `2.0` (or Color) | `0.0` (`1.0` in `neon` or when `glow-color` is set outside `gradient`) | Outer halo strength around each character (or color shorthand at intensity `1.0`). |
| `glow-color` | Any Color | Matches `color` when set, else album accent | Outer glow color (auto-enables `glow = 1.0` outside `gradient` mode); also used as the bottom stop in `type = gradient`. |
| `shadow` | Float `0.0` .. `2.0` | `0.0` (`1.0` if any `shadow-*` prop is set) | Drop shadow intensity (`0.0` = off; renders ring-only shadow automatically on hollow characters). |
| `shadow-blur` | Float `0.0` .. `32.0` (px) | `4.0` | Gaussian MSDF drop shadow blur radius in pixels without blurring the character fill. |
| `shadow-color` | Any Color (Section 2) | Black (`#000000`) | Drop shadow tint and alpha multiplier. |
| `shadow-offset-x` / `shadow-offset-y` | Float `-64.0` .. `64.0` (px) | `3.0` / `4.0` | Drop shadow pixel offset along X and Y axes. |
| `blur` | Float `0.0` .. `4.0` | `0.0` | Softens the MSDF glyph edge & border transition. |
| `size` | Float `0.1` .. `12.0` | Planner tier scale | Font size multiplier applied to the base font size (`Clock Font Size` or planner lyric tier). |
| `font-family` | String / Ident (e.g. `"Montserrat"`) | System sans-serif | Selects any installed system font family. |
| `weight` | `100`..`900` \| `thin`, `extralight`, `light`, `normal`, `regular`, `medium`, `semibold`, `bold`, `extrabold`, `black` | `700` (Normal/Emphasis) / `400` (Connector) | Font weight passed to `cosmic-text` shaper. |
| `italic` | `true` / `false` | `false` | Italic font style. |
| `letter-spacing` | Float `-0.5` .. `2.0` (em) | `0.0` | Extra horizontal tracking between glyphs in `em` units. |
| `text-case` | `none` \| `upper` \| `lower` \| `capitalize` | `none` | Word case transform. |
| `text-decoration` | `underline`, `overline`, `strike`, `italic`, or combinations | `none` | Renders transformed decoration lines that rotate/skew with the word and inherit `border-color` on hollow words. |
| `direction` | `auto` \| `ltr` \| `rtl` | `auto` | Line layout direction; `auto` detects Arabic/Hebrew Unicode blocks and mirrors row placement. |
| `rotation` | Float (degrees) | `0.0` | Rotates each word around its visual center pivot. |
| `skew` | Float `-1.5` .. `1.5` | `0.0` | Horizontal shear factor. |
| `mirrored` | `x` \| `horizontal` \| `y` \| `vertical` \| `xy` \| `both` \| `bool` | `none` | Mirrors each word horizontally and/or vertically. |
| `scale-x` / `scale-y` | Float `0.2` .. `4.0` | `1.0` | Stretches glyphs independently along the X or Y axis (`stretch-x` / `stretch-y` aliases supported). |
| `offset-x` / `offset-y` | Float (px) | `0.0` | Pixel offset (`position` is accepted as an alias for `offset-y`). |
| `start` | `top\|middle\|bottom, left\|middle\|right` | `middle, middle` | Sets the starting corner / anchor inside the widget box (supports CSS syntax `start: top, left` or `start = bottom, right`). |
| `anim` | `spring` \| `fade` \| `slide-up` \| `typewriter` \| `bounce` | `spring` | Per-word entrance motion preset. |

---

## 6. Visualizer Bar Properties

| Property | Accepted Value & Range | Default | Behavior Notes |
| --- | --- | --- | --- |
| `color` | Any Color (Section 2) | `album_primary` | Base color of the bar anchor. |
| `tip-color` | Any Color (Section 2) | Matches `color` when `color` is set, else `album_secondary` | Bar tip gradient stop (leaving `tip-color` unset when `color` is set keeps the bar a flat solid color). |
| `height` / `scale` | Float `0.05` .. `4.0` | `1.0` | Multiplier applied to FFT bar length. |
| `width` | Float `0.2` .. `4.0` | Studio `Bar Width` | Overrides Studio's `Bar Width` setting for matching bars. |
| `transparency` | Float `0.0` .. `1.0` | `0.0` | `0.0` = opaque, `1.0` = invisible. |
| `opacity` | Float `0.0` .. `1.0` | `1.0` | Alternative to `transparency`. |
| `glow` | Float `0.0` .. `3.0` (or Color) | `0.0` in script (`1.0` if `glow-color` set) | Outer glow intensity (`0..3`), or a color shorthand to set glow RGB at intensity `1.0`. Overrides Studio `Glow Intensity`. |
| `glow-color` | Any Color (Section 2) | Matches `tip-color` | Dedicated bar glow RGB color & alpha multiplier; auto-enables `glow = 1.0` when `glow` is omitted. |
| `shape` | `capsule` \| `sharp` \| `dots` \| `needle` \| `ribbon` \| `curve` | Studio `Bar Shape` | Overrides bar geometry per bar (`curve` connects consecutive tips into a continuous smooth spline). |
| `direction` | `outward` \| `inward` \| `mirror` | Studio `Growth Direction` | Overrides bar growth direction per bar. |

> [!NOTE]
> **Studio vs. Bar Script Precedence:** Any overlapping property set in the Bar Style Script (`color`, `tip-color`, `glow`, `glow-color`, `width`, `shape`, `direction`) **overrides** Studio's setting whenever present (`glow` defaults to `0.0` when a bar script is active unless `glow` or `glow-color` is specified). Non-overlapping Studio settings (`Bar Width`, `Bar Count`, `Bar Spacing`, `Audio Sensitivity`, and SVG/Shape geometry options) apply additively alongside the script (`height`/`scale` continues to scale FFT bar length).

---

## 7. Recipes

### Flowing Sequential Rainbow Bars (Alternating Thickness)
```txt
color = rainbow(bar_t + time * 0.18)
tip-color = white if freq > 0.55; rainbow(bar_t + time * 0.18 + 0.08, 100, 72) else
width = 1.25 if bar_idx % 2 == 0; 0.9 else
```

### Per-Character Sequential Rainbow Lyrics
```txt
color = rainbow(char_t + time * 0.2)
border = 1.2
border-color = black
glow = 0.7 if emphasis; 0.25 else
glow-color = rainbow(char_t + time * 0.2)
```

### Pure White Text with Zero Halo (Override Built-in Styling)
```txt
color = white
border = 0
```

### Crisp Hollow Letters (Contour Only)
```txt
transparency = 1
border = 2.0 if emphasis; 1.4 else
border-color = cyan if emphasis; white else
glow = 1.0 if active; 0.3 else
```

### Gradient Text + Per-Character Dark Pill Backdrop
```txt
type = gradient
color = #ffffff
glow-color = album_primary
border = 1.2
border-color = #0f172a
background-color = rgba(10, 16, 28, 220)
background-transparency = 0.45
border-radius = 6
padding = 3
```
