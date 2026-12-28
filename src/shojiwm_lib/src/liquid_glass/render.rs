//! Draws the glass that clients ask for: under each of their surfaces that has some, an element for each
//! group, which copies what is drawn so far and runs the shader on it.

use super::protocol::{GlassCachedState, Group, PIECES};
use super::{Look, SHADER, look};
use crate::backend::shader_effect::{
    EffectFrame, ShaderEffectElementState, ShaderEffectSpec, StableBackdropFramebufferElement,
    framebuffer_capture_padding,
};
use crate::ssd::{
    BackdropBlur, CompiledEffect, EffectAlphaMode, EffectInput, EffectInvalidationPolicy,
    EffectOptimize, EffectStage, ShaderModule, ShaderStage, ShaderUniformValue,
};
use smithay::backend::renderer::element::{Element, Id};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Resource, Weak};
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Size};
use smithay::wayland::compositor::{TraversalAction, with_surface_tree_downward};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The shadow and the line around a piece, in logical pixels.
const AROUND: f32 = 34.0;

/// The standard deviation of `dualKawaseBlur` at radius 1 and 2 and each number of passes (1 to 5), in
/// the pixels that it works on, measured from its kernel. From radius 3 on lines show its samples.
/// shortcut: blurs in between take the nearest of these ten, until the stage takes a radius with a
/// fraction.
const BLURS: [[f32; 2]; 5] = [
    [1.8, 3.0],
    [3.8, 6.5],
    [7.7, 13.3],
    [15.5, 26.6],
    [31.0, 53.0],
];

/// The blur nearest to this one, in physical pixels.
pub fn blur_of(sigma: f32) -> Option<BackdropBlur> {
    if sigma < 0.8 {
        return None;
    }
    let mut best = (f32::INFINITY, 1, 1);
    for (pass, row) in BLURS.iter().enumerate() {
        for (i, width) in row.iter().enumerate() {
            let off = (width / sigma).ln().abs();
            if off < best.0 {
                best = (off, i as i32 + 1, pass as i32 + 1);
            }
        }
    }
    // A wide one looks the same at half the resolution.
    let scale = if sigma > 9.0 { 0.5 } else { 1.0 };
    Some(BackdropBlur {
        radius: best.1,
        passes: best.2,
        scale,
    })
}

/// A piece in physical pixels, from the top left of what its group covers.
pub struct Placed {
    pub middle: [f32; 2],
    pub half: [f32; 2],
    pub radius: f32,
    pub reach: f32,
    pub ink: f32,
    pub opacity: f32,
    pub tint: [f32; 4],
    pub press: [f32; 3],
    pub view: [f32; 3],
}

/// The effect that draws these pieces. `scale` is physical pixels for one logical one.
pub fn effect(
    look: &Look,
    pieces: &[Placed],
    clip: [f32; 4],
    fade: [f32; 2],
    scale: f32,
) -> CompiledEffect {
    compiled(
        look,
        pieces,
        pieces.len(),
        clip,
        fade,
        scale,
        EffectInput::Backdrop,
    )
}

/// The same with how many of the pieces there are: 0 is all of a node, which has the first for the rest.
fn compiled(
    look: &Look,
    pieces: &[Placed],
    count: usize,
    clip: [f32; 4],
    fade: [f32; 2],
    scale: f32,
    behind: EffectInput,
) -> CompiledEffect {
    let blur = blur_of(look.blur * scale);
    let filled = |f: &dyn Fn(&Placed) -> [f32; 4]| {
        let mut all: Vec<[f32; 4]> = pieces.iter().take(PIECES).map(f).collect();
        all.resize(PIECES, [0.0; 4]);
        ShaderUniformValue::Vec4Array(all)
    };
    let uniforms: BTreeMap<String, ShaderUniformValue> = [
        ("count", ShaderUniformValue::Float(count.min(PIECES) as f32)),
        (
            "pieces",
            filled(&|p| [p.middle[0], p.middle[1], p.half[0], p.half[1]]),
        ),
        ("shapes", filled(&|p| [p.radius, p.reach, p.ink, p.opacity])),
        ("tints", filled(&|p| p.tint)),
        (
            "press",
            filled(&|p| [p.press[0], p.press[1], p.press[2], 0.0]),
        ),
        (
            "views",
            filled(&|p| {
                [
                    p.view[0] * look.enlarge,
                    p.view[1] * look.enlarge,
                    p.view[2],
                    0.0,
                ]
            }),
        ),
        (
            "lens",
            ShaderUniformValue::Vec4([
                look.bend,
                look.edge * scale,
                look.split * scale,
                look.softness * scale,
            ]),
        ),
        (
            "light",
            ShaderUniformValue::Vec4([look.shine, look.border, look.shadow, look.glow]),
        ),
        (
            "colour",
            ShaderUniformValue::Vec4([look.brightness, look.least, look.strength, look.tint]),
        ),
        (
            "more",
            ShaderUniformValue::Vec4([
                if blur.is_some() {
                    (look.blur * scale / 2.0).min(1.0)
                } else {
                    0.0
                },
                look.grain,
                look.wobble * scale,
                look.theme,
            ]),
        ),
        ("clip_box", ShaderUniformValue::Vec4(clip)),
        ("clip_fade", ShaderUniformValue::Vec2(fade)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    // As far as the edge bends and the blur reaches.
    let thick = pieces
        .iter()
        .map(|p| p.half[0].min(p.half[1]) / scale)
        .fold(0.0, f32::max);
    let reads = (look.bend * (thick * 2.3).min(170.0) + look.split)
        .max(look.blur * 2.0)
        .ceil()
        .min(96.0) as i32;
    let mut pipeline = Vec::new();
    pipeline.extend(blur.map(EffectStage::DualKawaseBlur));
    pipeline.push(EffectStage::Shader(ShaderStage {
        shader: ShaderModule {
            path: SHADER.to_owned(),
        },
        uniforms,
        textures: [("sharp".to_owned(), behind.clone())].into(),
    }));
    CompiledEffect {
        input: behind.clone(),
        capture_padding: reads,
        invalidate: EffectInvalidationPolicy::OnSourceDamageBox {
            damage_padding: reads,
        },
        pipeline,
        alpha: EffectAlphaMode::Preserve,
        optimize: EffectOptimize::default(),
    }
}

/// The glass that a node of the config asks for: a shader stage with the path `builtin:liquid-glass/`,
/// a look and maybe `/` and an app id.
fn asked(effect: &CompiledEffect) -> Option<(&ShaderStage, &str, Option<&str>)> {
    effect.pipeline.iter().find_map(|stage| {
        let EffectStage::Shader(stage) = stage else {
            return None;
        };
        let look = stage.shader.path.strip_prefix(SHADER)?.strip_prefix('/')?;
        let (look, app) = look
            .split_once('/')
            .map_or((look, None), |(look, app)| (look, Some(app)));
        Some((stage, look, app))
    })
}

/// The effect to draw in place of one that asks for glass, with the looks as they are now. Its uniforms
/// are `color` (how much of it as the fourth), `ink` (1 for light words on it), `wallpaper` and
/// every value of a [`Look`] by its name.
pub fn resolved(effect: &CompiledEffect, scale: f32) -> Option<CompiledEffect> {
    let (stage, name, app) = asked(effect)?;
    let number = |name: &str| match stage.uniforms.get(name) {
        Some(ShaderUniformValue::Float(v)) => Some(*v),
        _ => None,
    };
    let own = stage.uniforms.iter().filter_map(|(k, v)| match v {
        ShaderUniformValue::Float(v) => Some((k.clone(), serde_json::json!(v))),
        _ => None,
    });
    let look = look(name, app);
    let look = super::changed(look, Some(&own.collect())).unwrap_or(look);
    let behind = match number("wallpaper")
        .map(|v| v > 0.5)
        .unwrap_or(look.behind == super::Behind::Wallpaper)
    {
        true => EffectInput::XrayBackdrop,
        false => EffectInput::Backdrop,
    };
    let whole = Placed {
        middle: [0.0; 2],
        // As thick as the bend can use, for how far it reads.
        half: [74.0 * scale; 2],
        radius: 0.0,
        reach: 0.0,
        ink: number("ink").unwrap_or(1.0).clamp(0.0, 1.0),
        opacity: 1.0,
        tint: match stage.uniforms.get("color") {
            Some(ShaderUniformValue::Vec4(v)) => *v,
            _ => [0.0; 4],
        },
        press: [0.0; 3],
        view: [1.0, 1.0, 0.0],
    };
    Some(compiled(
        &look,
        &[whole],
        0,
        [-1e6, -1e6, 1e6, 1e6],
        [0.0; 2],
        scale,
        behind,
    ))
}

type Key = (String, Id, usize);

thread_local! {
    static STATES: RefCell<HashMap<Key, (Weak<WlSurface>, ShaderEffectElementState)>> = RefCell::default();
    static CALLS: Cell<u32> = const { Cell::new(0) };
}

/// Glass of surfaces that are gone doesn't keep its textures.
fn tidy() {
    if CALLS.replace(CALLS.get().wrapping_add(1)) % 512 == 0 {
        STATES.with(|s| {
            s.borrow_mut()
                .retain(|_, (surface, _)| surface.upgrade().is_ok())
        });
    }
}

struct Under {
    surface: WlSurface,
    size: Size<i32, Logical>,
    groups: Arc<Vec<Group>>,
}

/// The surfaces of a tree that have glass under them, by the id of their element.
fn under(root: &WlSurface) -> HashMap<Id, Under> {
    let mut all = HashMap::new();
    with_surface_tree_downward(
        root,
        (),
        |_, _, _| TraversalAction::DoChildren(()),
        |surface, states, _| {
            let groups = states
                .cached_state
                .get::<GlassCachedState>()
                .current()
                .groups
                .clone();
            if !groups.is_empty() {
                all.insert(
                    Id::from_wayland_resource(surface),
                    (surface.clone(), groups),
                );
            }
        },
        |_, _, _| true,
    );
    all.into_iter()
        .filter_map(|(id, (surface, groups))| {
            let size = with_renderer_surface_state(&surface, |s| s.surface_size()).flatten()?;
            (size.w > 0 && size.h > 0).then_some((
                id,
                Under {
                    surface,
                    size,
                    groups,
                },
            ))
        })
        .collect()
}

pub fn has_glass(root: &WlSurface) -> bool {
    let mut has = false;
    with_surface_tree_downward(
        root,
        (),
        |_, _, _| TraversalAction::DoChildren(()),
        |_, states, _| {
            has |= !states
                .cached_state
                .get::<GlassCachedState>()
                .current()
                .groups
                .is_empty()
        },
        |_, _, _| true,
    );
    has
}

/// Puts the glass of the surfaces of `root` among their elements, which are in front to back: each under
/// its own surface. `app` is the app id, for looks of its own.
#[allow(clippy::too_many_arguments)]
pub fn with_glass<E: Element>(
    renderer: &mut GlesRenderer,
    root: &WlSurface,
    app: Option<&str>,
    elements: Vec<E>,
    output: &str,
    scale: Scale<f64>,
    alpha: f32,
    mut wrap: impl FnMut(StableBackdropFramebufferElement) -> E,
) -> Vec<E> {
    if !super::protocol::any() {
        return elements;
    }
    tidy();
    let mut under = under(root);
    if under.is_empty() {
        return elements;
    }
    let mut all = Vec::with_capacity(elements.len() + under.len());
    for element in elements {
        let (id, at) = (element.id().clone(), element.geometry(scale));
        all.push(element);
        let Some(u) = under.remove(&id) else { continue };
        // The last group is on top, as the last thing that was drawn.
        for (n, group) in u.groups.iter().enumerate().rev() {
            all.extend(
                element_of(renderer, &u, n, group, app, at, output, scale, alpha).map(&mut wrap),
            );
        }
    }
    all
}

#[allow(clippy::too_many_arguments)]
fn element_of(
    renderer: &mut GlesRenderer,
    u: &Under,
    n: usize,
    group: &Group,
    app: Option<&str>,
    at: Rectangle<i32, Physical>,
    output: &str,
    scale: Scale<f64>,
    alpha: f32,
) -> Option<StableBackdropFramebufferElement> {
    let look = look(&group.look, app);
    // A window that is zoomed has its glass zoomed with it.
    let k = at.size.w as f32 / u.size.w as f32;
    let area = covered(group, look.wobble)?;
    let full = Rectangle::<i32, Physical>::new(
        Point::from((
            at.loc.x + (area[0] * k).floor() as i32,
            at.loc.y + (area[1] * k).floor() as i32,
        )),
        Size::from((
            ((area[2] - area[0]) * k).ceil() as i32 + 1,
            ((area[3] - area[1]) * k).ceil() as i32 + 1,
        )),
    );
    // From the surface to what is drawn, both on whole pixels.
    let (dx, dy) = (
        (at.loc.x - full.loc.x) as f32,
        (at.loc.y - full.loc.y) as f32,
    );
    let pieces: Vec<Placed> = (group.pieces.iter())
        .map(|p| Placed {
            middle: [
                (p.rect[0] + p.rect[2] * 0.5) * k + dx,
                (p.rect[1] + p.rect[3] * 0.5) * k + dy,
            ],
            half: [p.rect[2] * 0.5 * k, p.rect[3] * 0.5 * k],
            radius: p.radius * k,
            reach: p.reach * k,
            ink: p.ink,
            opacity: p.opacity,
            tint: p.tint,
            press: [p.press[0] * k + dx, p.press[1] * k + dy, p.press[2]],
            view: [p.view[0], p.view[1], p.view[2] * k],
        })
        .collect();
    let (clip, fade) = match group.clip {
        Some(c) => {
            let [x, y, w, h] = c.rect;
            (
                [x * k + dx, y * k + dy, (x + w) * k + dx, (y + h) * k + dy],
                c.fade.map(|f| f * k),
            )
        }
        None => ([-1e6, -1e6, 1e6, 1e6], [0.0; 2]),
    };
    let shader = effect(&look, &pieces, clip, fade, k);
    let spec = ShaderEffectSpec {
        rect: Rectangle::from_size(Size::from((
            (full.size.w as f64 / scale.x).ceil() as i32,
            (full.size.h as f64 / scale.y).ceil() as i32,
        ))),
        geometry: full,
        framebuffer_regions: Vec::new(),
        framebuffer_capture_padding: framebuffer_capture_padding(&shader, k),
        shader,
        alpha_bits: alpha.to_bits(),
        render_scale: scale.x as f32,
        clip_rect: None,
        clip_radius: 0.0,
        frame: EffectFrame::plain(None, f64::from(k)),
    };
    let key = (output.to_owned(), Id::from_wayland_resource(&u.surface), n);
    STATES.with(|states| {
        let mut states = states.borrow_mut();
        let (_, state) = states
            .entry(key)
            .or_insert_with(|| (u.surface.downgrade(), ShaderEffectElementState::default()));
        state
            .backdrop_element(renderer, spec)
            .inspect_err(|error| tracing::warn!(?error, "could not draw liquid glass"))
            .ok()
    })
}

/// Left, top, right and bottom of what a group draws on, in logical pixels. Nothing where it can't be seen.
fn covered(group: &Group, wobble: f32) -> Option<[f32; 4]> {
    let mut area = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for p in group
        .pieces
        .iter()
        .filter(|p| p.opacity > 0.0 && p.rect[2] >= 1.0 && p.rect[3] >= 1.0)
    {
        let around = AROUND + wobble * 2.0;
        let [x, y, w, h] = p.rect;
        area[0] = area[0].min(x - around);
        area[1] = area[1].min(y - around);
        area[2] = area[2].max(x + w + around);
        area[3] = area[3].max(y + h + around);
    }
    if let Some(c) = group.clip {
        let [x, y, w, h] = c.rect;
        area = [
            area[0].max(x),
            area[1].max(y),
            area[2].min(x + w),
            area[3].min(y + h),
        ];
    }
    // What isn't a number isn't more than anything either.
    let real = area.iter().all(|v| v.is_finite() && v.abs() < 1e5);
    (real && area[2] - area[0] >= 1.0 && area[3] - area[1] >= 1.0).then_some(area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liquid_glass::protocol::{Clip, Piece};

    fn piece(rect: [f32; 4]) -> Piece {
        Piece {
            rect,
            radius: 8.0,
            ink: 1.0,
            opacity: 1.0,
            tint: [0.0; 4],
            reach: 0.0,
            press: [0.0; 3],
            view: [1.0, 1.0, 0.0],
        }
    }

    #[test]
    fn the_nearest_blur_is_picked() {
        assert!(blur_of(0.5).is_none());
        for (sigma, radius, passes) in [
            (1.8, 1, 1),
            (5.0, 2, 2),
            (14.0, 2, 3),
            (40.0, 1, 5),
            (500.0, 2, 5),
        ] {
            let b = blur_of(sigma).unwrap();
            assert_eq!((b.radius, b.passes), (radius, passes), "{sigma}");
        }
    }

    #[test]
    fn a_group_covers_its_pieces_and_no_more_than_its_clip() {
        let mut g = Group {
            pieces: vec![
                piece([100.0, 100.0, 50.0, 20.0]),
                piece([200.0, 100.0, 50.0, 20.0]),
            ],
            ..Group::default()
        };
        assert_eq!(covered(&g, 0.0), Some([66.0, 66.0, 284.0, 154.0]));
        g.clip = Some(Clip {
            rect: [0.0, 110.0, 220.0, 500.0],
            fade: [0.0; 2],
        });
        assert_eq!(covered(&g, 0.0), Some([66.0, 110.0, 220.0, 154.0]));
        g.clip = Some(Clip {
            rect: [0.0, 600.0, 220.0, 500.0],
            fade: [0.0; 2],
        });
        assert_eq!(covered(&g, 0.0), None);
        let gone = Group {
            pieces: vec![
                Piece {
                    opacity: 0.0,
                    ..piece([0.0, 0.0, 9.0, 9.0])
                },
                piece([f32::NAN; 4]),
            ],
            ..Group::default()
        };
        assert_eq!(covered(&gone, 0.0), None);
    }

    #[test]
    fn the_shader_gets_as_many_pieces_as_it_has_room_for() {
        let placed = || Placed {
            middle: [0.0; 2],
            half: [9.0; 2],
            radius: 9.0,
            reach: 0.0,
            ink: 1.0,
            opacity: 1.0,
            tint: [0.0; 4],
            press: [0.0; 3],
            view: [1.0, 1.0, 0.0],
        };
        for count in [1, PIECES, PIECES + 3] {
            let pieces: Vec<Placed> = (0..count).map(|_| placed()).collect();
            let e = effect(&Look::default(), &pieces, [0.0; 4], [0.0; 2], 1.3);
            let Some(EffectStage::Shader(stage)) = e.pipeline.last() else {
                panic!()
            };
            assert_eq!(
                stage.uniforms["count"],
                ShaderUniformValue::Float(count.min(PIECES) as f32)
            );
            let ShaderUniformValue::Vec4Array(all) = &stage.uniforms["pieces"] else {
                panic!()
            };
            assert_eq!(all.len(), PIECES);
        }
    }

    #[test]
    fn a_node_of_the_config_gets_its_look_with_its_own_values_over_it() {
        let ask = |path: &str, uniforms: &[(&str, ShaderUniformValue)]| CompiledEffect {
            pipeline: vec![EffectStage::Shader(ShaderStage {
                shader: ShaderModule {
                    path: path.to_owned(),
                },
                uniforms: uniforms
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect(),
                textures: Default::default(),
            })],
            ..effect(&Look::default(), &[], [0.0; 4], [0.0; 2], 1.0)
        };
        let float = |v| ShaderUniformValue::Float(v);
        let uniform = |e: &CompiledEffect, name: &str| match e.pipeline.last() {
            Some(EffectStage::Shader(s)) => s.uniforms[name].clone(),
            _ => panic!("the shader comes last"),
        };
        let clear = resolved(
            &ask(
                "builtin:liquid-glass/clear",
                &[("bend", float(0.5)), ("ink", float(0.0))],
            ),
            2.0,
        )
        .unwrap();
        // Without a blur there is only the shader.
        assert_eq!(
            (clear.pipeline.len(), &clear.input),
            (1, &EffectInput::Backdrop)
        );
        let ShaderUniformValue::Vec4(lens) = uniform(&clear, "lens") else {
            panic!()
        };
        assert_eq!((lens[0], lens[1]), (0.5, 2.0 * look("clear", None).edge));
        assert_eq!(uniform(&clear, "count"), float(0.0));
        let deep = resolved(
            &ask(
                "builtin:liquid-glass/deep-frosted/clock",
                &[("wallpaper", float(1.0))],
            ),
            1.0,
        )
        .unwrap();
        assert_eq!(
            (deep.pipeline.len(), &deep.input),
            (2, &EffectInput::XrayBackdrop)
        );
        assert!(resolved(&ask("/some/other.frag", &[]), 1.0).is_none());
    }
}
