---
sidebar_position: 10.2
---

# Liquid glass

Liquid glass bends and frosts whatever is below it: the desktop, other windows and,
inside an app that uses it, the app itself. ShojiWM draws it, so its color is that of
what is really there.

There are eight looks. You say which one to use, and `glass.json` says how it looks.

| Look | What it is |
| --- | --- |
| `regular` | Lightly frosted, with bent edges |
| `clear` | No frost |
| `tinted` | `regular` in a color |
| `tinted-clear` | `clear` in a color |
| `theme` | `regular`, very dark or very light |
| `theme-clear` | `clear`, dark or light |
| `frosted` | A strong blur, very dark or light, with bent edges |
| `deep-frosted` | A large blur with a dark or light body, for windows |

## In your config

`<LiquidGlass/>` is a container like [`<ShaderEffect/>`](./components.md#shadereffect).
It covers its whole box, with the corners of its `borderRadius`.

```tsx
import {ClientWindow, LiquidGlass, WindowBorder} from 'shoji_wm';

<WindowBorder style={{borderRadius: 12}}>
  <LiquidGlass look="deep-frosted" style={{position: 'absolute', inset: 0, borderRadius: 12}} />
  <ClientWindow />
</WindowBorder>
```

| Prop | Type | Meaning |
| --- | --- | --- |
| `look` | one of the eight looks | `"regular"` when left out |
| `tint` | `string` (or a signal) | The color of the tinted looks, `#rrggbb` or `#rrggbbaa` |
| `dark` | `boolean` (or a signal) | Dark glass for light words (the default), or pale glass for dark words |
| `behind` | `"everything" \| "wallpaper"` | What is seen through it. The look decides when left out |
| `app` | `string` | Uses the looks that `glass.json` has for this app id |
| `values` | `LiquidGlassValues` | Single values over those of the look, such as `{blur: 20}` |
| `direction`, `style` | | As for `<ShaderEffect/>` |

In a Rust config, `liquid_glass("frosted")` is the shader stage of a `ShaderEffect`.

## `glass.json`

`~/.config/shojiwm/glass.json` is read again when it changes, without a reload. A value
that isn't there stays as it is built in. A file with a mistake is ignored, and the log
says what is wrong with it.

```json
{
  "default": "regular",
  "looks": {
    "regular": {"blur": 8, "bend": 0.4},
    "deep-frosted": {"behind": "wallpaper"}
  },
  "apps": {
    "shojiwm-clock": {"regular": {"shine": 0.2}}
  }
}
```

`default` is the look of whatever asks for `regular`. `apps` has looks for single app
ids. Lengths are logical pixels.

| Value | Range | Meaning |
| --- | --- | --- |
| `blur` | 0 to 80 | Standard deviation of the blur. The nearest of ten steps is used |
| `bend` | 0 to 1 | How far the edge bends, as a part of the thickness |
| `edge` | 1 to 64 | How wide that edge is |
| `split` | 0 to 10 | How far red and blue part at the edge |
| `softness` | 0 to 20 | How round the edge comes up |
| `enlarge` | 0.25 to 4 | How many times as big things look in it |
| `brightness` | -1 to 2 | How much brighter it is than what is behind it |
| `least` | 0 to 1 | The light it has at least, over black |
| `strength` | 0 to 4 | How strong the colors behind it are. 1 leaves them |
| `tint` | 0 to 1 | How much of the tint color it takes |
| `theme` | 0 to 1 | How far it is near black or near white |
| `shine`, `shadow`, `grain` | 0 to 1 | The light along the edge, the shadow and the grain |
| `border` | 0 to 2 | The fine line along the edge |
| `wobble` | 0 to 12 | How much it swells when it is pressed |
| `glow` | 0 to 2 | How much light spreads from where it is pressed |
| `behind` | `"everything"`, `"wallpaper"` | What is seen through it. Only for `<LiquidGlass/>` |

`wobble`, `glow` and `shadow` only show on the glass of apps.

## In apps

Apps use the Wayland protocol `shoji-liquid-glass-v1`. For each surface they say where
the pieces of glass are, their look, their color and where they are pressed. Pieces that
reach for each other flow together. The glass lies directly under its surface, over
everything below, and arrives in the same frame as the surface.

A window for setting up looks can use the control socket (`SHOJIWM_SOCKET`):

| Command | What it does |
| --- | --- |
| `glass-looks` | Answers with the eight looks as they are now, as JSON |
| `glass-show <json>` | Shows a `glass.json` without saving it. It has to be sent again within 4 seconds to stay |
| `glass-show` | Shows the saved one again |
