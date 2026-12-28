import assert from "node:assert/strict";
import { test } from "node:test";
import { LiquidGlass, signal } from "../packages/shoji_wm/src/index";
import type { LiquidGlassProps } from "../packages/shoji_wm/src/index";
import { serializeCompositionTree } from "../packages/shoji_wm/src/serialize";

type Stage = { shader: { path: string }; uniforms: Record<string, unknown> };

function glass(props: LiquidGlassProps) {
  const node = serializeCompositionTree(LiquidGlass(props) as never) as unknown as {
    kind: string;
    props: { shader: { input: { kind: string }; pipeline: Stage[] }; look?: unknown; style?: unknown };
  };
  assert.equal(node.kind, "ShaderEffect");
  assert.equal(node.props.look, undefined);
  return { input: node.props.shader.input.kind, stage: node.props.shader.pipeline[0], style: node.props.style };
}

test("it is regular glass over everything unless told otherwise", () => {
  const { input, stage } = glass({ style: { borderRadius: 8 } });
  assert.equal(input, "backdrop-source");
  assert.equal(stage.shader.path, "builtin:liquid-glass/regular");
  assert.deepEqual(stage.uniforms, {});
});

test("the look, the app and what is behind it reach the compositor", () => {
  const { input, stage } = glass({ look: "deep-frosted", app: "clock", behind: "wallpaper", dark: false, values: { blur: 20 } });
  assert.equal(input, "xray-backdrop-source");
  assert.equal(stage.shader.path, "builtin:liquid-glass/deep-frosted/clock");
  assert.deepEqual(stage.uniforms, { blur: 20, ink: 0, wallpaper: 1 });
});

test("a tint is a color, also from a signal, and nothing when it isn't one", () => {
  const [color] = signal("#ff000080");
  for (const tint of [color, "#ff000080"]) {
    assert.deepEqual(glass({ look: "tinted", tint }).stage.uniforms.color, [1, 0, 0, 128 / 255]);
  }
  assert.deepEqual(glass({ tint: "red" }).stage.uniforms.color, [0, 0, 0, 0]);
});
