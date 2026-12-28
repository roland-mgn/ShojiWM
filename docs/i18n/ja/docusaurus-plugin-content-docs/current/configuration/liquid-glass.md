---
sidebar_position: 10.2
---

# リキッドグラス

リキッドグラスは、その下にあるものを曲げてぼかします。デスクトップやほかのウィンドウに加え、
対応アプリではアプリ自身の内容も対象です。ShojiWM が描画するため、ガラスの色は実際に背後に
あるものの色になります。

見た目は 8 種類あります。どれを使うかを指定し、どう見えるかは `glass.json` で決めます。

| 見た目 | 説明 |
| --- | --- |
| `regular` | 軽くすりガラス状で、縁が曲がる |
| `clear` | すりガラスなし |
| `tinted` | 色付きの `regular` |
| `tinted-clear` | 色付きの `clear` |
| `theme` | とても暗い、またはとても明るい `regular` |
| `theme-clear` | 暗い、または明るい `clear` |
| `frosted` | 強いぼかしで、とても暗いか明るく、縁が曲がる |
| `deep-frosted` | 大きなぼかしに暗いか明るい色を重ねたもの。ウィンドウ用 |

## 設定で使う

`<LiquidGlass/>` は [`<ShaderEffect/>`](./components.md#shadereffect) と同じコンテナです。
ボックス全体を覆い、角は `borderRadius` に従います。

```tsx
import {ClientWindow, LiquidGlass, WindowBorder} from 'shoji_wm';

<WindowBorder style={{borderRadius: 12}}>
  <LiquidGlass look="deep-frosted" style={{position: 'absolute', inset: 0, borderRadius: 12}} />
  <ClientWindow />
</WindowBorder>
```

| Prop | 型 | 意味 |
| --- | --- | --- |
| `look` | 8 種類の見た目のいずれか | 省略すると `"regular"` |
| `tint` | `string`（またはシグナル） | 色付きの見た目の色。`#rrggbb` または `#rrggbbaa` |
| `dark` | `boolean`（またはシグナル） | 明るい文字のための暗いガラス（既定）か、暗い文字のための明るいガラスか |
| `behind` | `"everything" \| "wallpaper"` | 透けて見えるもの。省略すると見た目に従う |
| `app` | `string` | `glass.json` にあるこのアプリ ID 用の見た目を使う |
| `values` | `LiquidGlassValues` | 見た目の値の上書き。例: `{blur: 20}` |
| `direction`、`style` | | `<ShaderEffect/>` と同じ |

Rust の設定では、`liquid_glass("frosted")` が `ShaderEffect` のシェーダーステージになります。

## `glass.json`

`~/.config/shojiwm/glass.json` は変更されると、リロードなしで読み直されます。書かれていない値は
組み込みのままです。誤りのあるファイルは無視され、ログに理由が出ます。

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

`default` は `regular` を求めるものに使う見た目です。`apps` にはアプリ ID ごとの見た目を書きます。
長さは論理ピクセルです。

| 値 | 範囲 | 意味 |
| --- | --- | --- |
| `blur` | 0〜80 | ぼかしの標準偏差。10 段階のうち最も近いものを使う |
| `bend` | 0〜1 | 縁の曲がりの強さ（厚みに対する割合） |
| `edge` | 1〜64 | その縁の幅 |
| `split` | 0〜10 | 縁での赤と青のずれ |
| `softness` | 0〜20 | 縁の立ち上がりの丸み |
| `enlarge` | 0.25〜4 | 中のものの拡大率 |
| `brightness` | -1〜2 | 背後よりどれだけ明るいか |
| `least` | 0〜1 | 黒の上での最低の明るさ |
| `strength` | 0〜4 | 背後の色の強さ。1 でそのまま |
| `tint` | 0〜1 | `tint` の色の量 |
| `theme` | 0〜1 | 黒または白への近さ |
| `shine`、`shadow`、`grain` | 0〜1 | 縁の光、影、粒子 |
| `border` | 0〜2 | 縁の細い線 |
| `wobble` | 0〜12 | 押したときの膨らみ |
| `glow` | 0〜2 | 押した場所から広がる光の量 |
| `behind` | `"everything"`、`"wallpaper"` | 透けて見えるもの。`<LiquidGlass/>` のみ |

`wobble`、`glow`、`shadow` はアプリのガラスにだけ現れます。

## アプリで使う

アプリは Wayland プロトコル `shoji-liquid-glass-v1` を使います。サーフェスごとに、ガラスの位置、
見た目、色、押されている場所を伝えます。互いに近づいたガラスは一つにつながります。ガラスは
サーフェスのすぐ下、それより下にあるすべての上に描かれ、サーフェスと同じフレームで届きます。

見た目を調整するウィンドウは、制御ソケット（`SHOJIWM_SOCKET`）を使えます。

| コマンド | 動作 |
| --- | --- |
| `glass-looks` | 現在の 8 種類の見た目を JSON で返す |
| `glass-show <json>` | `glass.json` の内容を保存せずに表示する。表示を続けるには 4 秒以内に送り直す |
| `glass-show` | 保存済みの見た目に戻す |
