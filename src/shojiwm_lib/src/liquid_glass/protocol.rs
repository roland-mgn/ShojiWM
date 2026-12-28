//! `shoji-liquid-glass-v1`: where a client wants glass under one of its surfaces.

use smithay::reexports::wayland_server::backend::{ClientId, GlobalId};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, Weak,
};
use smithay::wayland::compositor::{Cacheable, with_states};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub use self::generated::server::{
    shoji_liquid_glass_manager_v1::{self, ShojiLiquidGlassManagerV1},
    shoji_liquid_glass_v1::{self, ShojiLiquidGlassV1},
};

#[allow(
    missing_docs,
    dead_code,
    non_camel_case_types,
    unused_imports,
    clippy::all
)]
mod generated {
    pub mod server {
        use smithay::reexports::wayland_server;
        use smithay::reexports::wayland_server::protocol::*;

        pub mod __interfaces {
            use smithay::reexports::wayland_server::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/shoji-liquid-glass-v1.xml");
        }
        use self::__interfaces::*;

        wayland_scanner::generate_server_code!("protocols/shoji-liquid-glass-v1.xml");
    }
}

/// The most that is drawn of what a client asks for.
pub const PIECES: usize = 8;
pub const GROUPS: usize = 64;

/// A piece of glass. Lengths are logical pixels from the top left of the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Left, top, width and height.
    pub rect: [f32; 4],
    pub radius: f32,
    /// 1 where what is written on it is light, so that it is dark.
    pub ink: f32,
    pub opacity: f32,
    /// Red, green, blue and how much, not multiplied.
    pub tint: [f32; 4],
    /// Below 0 it does so in line.
    pub reach: f32,
    pub press: [f32; 3],
    /// How big things look in it across and down, and how far from its middle they stay as they are.
    pub view: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    pub rect: [f32; 4],
    pub fade: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Group {
    pub look: String,
    pub clip: Option<Clip>,
    pub pieces: Vec<Piece>,
}

/// The glass under a surface. It comes and goes with its commits.
#[derive(Debug, Clone, Default)]
pub struct GlassCachedState {
    pub groups: Arc<Vec<Group>>,
}

impl Cacheable for GlassCachedState {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        self.clone()
    }
    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        *into = self;
    }
}

/// How many surfaces have glass, so that nobody else pays for looking.
static LIVE: AtomicUsize = AtomicUsize::new(0);

pub fn any() -> bool {
    LIVE.load(Ordering::Relaxed) > 0
}

#[derive(Default)]
struct HasGlass(AtomicBool);

pub struct GlassData {
    surface: Weak<WlSurface>,
    /// It is the one that the surface has, and not a second one, which is an error.
    only: bool,
    list: Mutex<Vec<Group>>,
}

pub struct LiquidGlassState {
    global: GlobalId,
}

impl LiquidGlassState {
    pub fn new<D>(display: &DisplayHandle) -> Self
    where
        D: GlobalDispatch<ShojiLiquidGlassManagerV1, ()>
            + Dispatch<ShojiLiquidGlassManagerV1, ()>
            + Dispatch<ShojiLiquidGlassV1, GlassData>
            + 'static,
    {
        Self {
            global: display.create_global::<D, ShojiLiquidGlassManagerV1, _>(1, ()),
        }
    }

    pub fn global(&self) -> GlobalId {
        self.global.clone()
    }
}

impl<D> GlobalDispatch<ShojiLiquidGlassManagerV1, (), D> for LiquidGlassState
where
    D: GlobalDispatch<ShojiLiquidGlassManagerV1, ()>
        + Dispatch<ShojiLiquidGlassManagerV1, ()>
        + Dispatch<ShojiLiquidGlassV1, GlassData>
        + 'static,
{
    fn bind(
        _state: &mut D,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ShojiLiquidGlassManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, D>,
    ) {
        data_init.init(resource, ());
    }
}

impl<D> Dispatch<ShojiLiquidGlassManagerV1, (), D> for LiquidGlassState
where
    D: Dispatch<ShojiLiquidGlassManagerV1, ()> + Dispatch<ShojiLiquidGlassV1, GlassData> + 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        manager: &ShojiLiquidGlassManagerV1,
        request: shoji_liquid_glass_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        let shoji_liquid_glass_manager_v1::Request::GetGlass { id, surface } = request else {
            return;
        };
        let taken = with_states(&surface, |states| {
            states
                .data_map
                .insert_if_missing_threadsafe(HasGlass::default);
            let has = states
                .data_map
                .get::<HasGlass>()
                .map(|h| h.0.swap(true, Ordering::Relaxed));
            has.unwrap_or(false)
        });
        if !taken {
            LIVE.fetch_add(1, Ordering::Relaxed);
        }
        // It has to be initialized either way.
        data_init.init(
            id,
            GlassData {
                surface: surface.downgrade(),
                only: !taken,
                list: Mutex::default(),
            },
        );
        if taken {
            manager.post_error(
                shoji_liquid_glass_manager_v1::Error::AlreadyExists,
                "the surface has a glass object already",
            );
        }
    }
}

impl<D> Dispatch<ShojiLiquidGlassV1, GlassData, D> for LiquidGlassState
where
    D: Dispatch<ShojiLiquidGlassV1, GlassData> + 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        glass: &ShojiLiquidGlassV1,
        request: shoji_liquid_glass_v1::Request,
        data: &GlassData,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
        use shoji_liquid_glass_v1::{Error, Request};
        let mut list = data.list.lock().unwrap_or_else(|e| e.into_inner());
        match request {
            Request::Group { look } => {
                list.push(Group {
                    look,
                    ..Group::default()
                });
                return;
            }
            Request::Set => {
                let mut groups = std::mem::take(&mut *list);
                groups.truncate(GROUPS);
                groups.iter_mut().for_each(|g| g.pieces.truncate(PIECES));
                let Ok(surface) = data.surface.upgrade() else {
                    glass.post_error(Error::NoSurface, "the surface is gone");
                    return;
                };
                with_states(&surface, |states| {
                    let mut cached = states.cached_state.get::<GlassCachedState>();
                    // The same list again is no change.
                    if *cached.pending().groups != groups {
                        cached.pending().groups = Arc::new(groups);
                    }
                });
                return;
            }
            Request::Destroy => return,
            _ => {}
        }
        // A client that never sets its list doesn't get to fill the memory with it.
        if list.len() > 4 * GROUPS {
            list.truncate(4 * GROUPS);
        }
        let Some(group) = list.last_mut() else {
            glass.post_error(Error::NoGroup, "there is no group yet");
            return;
        };
        match request {
            Request::GroupClip {
                x,
                y,
                width,
                height,
                top,
                bottom,
            } => {
                group.clip = Some(Clip {
                    rect: [x, y, width, height].map(|v| v as f32),
                    fade: [top as f32, bottom as f32],
                });
                return;
            }
            Request::Piece {
                x,
                y,
                width,
                height,
                radius,
            } => {
                if group.pieces.len() > 4 * PIECES {
                    group.pieces.pop();
                }
                group.pieces.push(Piece {
                    rect: [x, y, width, height].map(|v| v as f32),
                    radius: radius as f32,
                    ink: 1.0,
                    opacity: 1.0,
                    tint: [0.0; 4],
                    reach: 0.0,
                    press: [0.0; 3],
                    view: [1.0, 1.0, 0.0],
                });
                return;
            }
            _ => {}
        }
        let Some(piece) = group.pieces.last_mut() else {
            glass.post_error(Error::NoPiece, "there is no piece yet");
            return;
        };
        match request {
            Request::Ink { light } => piece.ink = (light as f32).clamp(0.0, 1.0),
            Request::Opacity { opacity } => piece.opacity = (opacity as f32).clamp(0.0, 1.0),
            Request::Tint { colour } => {
                piece.tint = colour.to_be_bytes().map(|b| f32::from(b) / 255.0)
            }
            Request::Reach { distance, in_line } => {
                let far = (distance as f32).clamp(0.0, 200.0);
                piece.reach = if in_line != 0 { -far } else { far };
            }
            Request::Press { x, y, much } => {
                piece.press = [x as f32, y as f32, (much as f32).clamp(-1.0, 2.0)]
            }
            Request::View {
                across,
                down,
                still,
            } => {
                piece.view = [
                    (across as f32).clamp(0.1, 10.0),
                    (down as f32).clamp(0.1, 10.0),
                    (still as f32).max(0.0),
                ];
            }
            _ => {}
        }
    }

    fn destroyed(_state: &mut D, _client: ClientId, _glass: &ShojiLiquidGlassV1, data: &GlassData) {
        if !data.only {
            return;
        }
        LIVE.fetch_sub(1, Ordering::Relaxed);
        let Ok(surface) = data.surface.upgrade() else {
            return;
        };
        with_states(&surface, |states| {
            if let Some(has) = states.data_map.get::<HasGlass>() {
                has.0.store(false, Ordering::Relaxed);
            }
            states
                .cached_state
                .get::<GlassCachedState>()
                .pending()
                .groups = Arc::default();
        });
    }
}

#[macro_export]
macro_rules! delegate_liquid_glass {
    ($ty: ty) => {
        smithay::reexports::wayland_server::delegate_global_dispatch!($ty: [
            $crate::liquid_glass::protocol::ShojiLiquidGlassManagerV1: ()
        ] => $crate::liquid_glass::protocol::LiquidGlassState);
        smithay::reexports::wayland_server::delegate_dispatch!($ty: [
            $crate::liquid_glass::protocol::ShojiLiquidGlassManagerV1: ()
        ] => $crate::liquid_glass::protocol::LiquidGlassState);
        smithay::reexports::wayland_server::delegate_dispatch!($ty: [
            $crate::liquid_glass::protocol::ShojiLiquidGlassV1: $crate::liquid_glass::protocol::GlassData
        ] => $crate::liquid_glass::protocol::LiquidGlassState);
    };
}
