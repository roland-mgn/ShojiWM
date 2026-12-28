//! Shows the looks of liquid glass over colours, stripes, white and black, over plain
//! `shoji-liquid-glass-v1` without a toolkit:
//!
//! `cargo run -p shojiwm_lib --example liquid_glass`
//!
//! Each row is a look, in the order of the protocol. The window is see-through on the right, so the
//! last piece of a row has the desktop behind it. Pointing at the window has the glass follow.

use std::io::Write;
use std::os::fd::AsFd;
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_subcompositor, wl_subsurface, wl_surface,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop, globals::GlobalListContents,
    globals::registry_queue_init,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[allow(non_camel_case_types, unused_imports, dead_code, clippy::all)]
mod glass {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/shoji-liquid-glass-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/shoji-liquid-glass-v1.xml");
}
use glass::{
    shoji_liquid_glass_manager_v1::ShojiLiquidGlassManagerV1,
    shoji_liquid_glass_v1::ShojiLiquidGlassV1,
};

const W: i32 = 900;
const H: i32 = 8 * 72 + 24;
const LOOKS: [&str; 8] = [
    "regular",
    "clear",
    "tinted",
    "tinted-clear",
    "theme",
    "theme-clear",
    "frosted",
    "deep-frosted",
];

struct App {
    configured: bool,
    closed: bool,
    pointer: Option<(f64, f64)>,
    pressed: bool,
    dirty: bool,
}

fn below(x: i32, y: i32) -> u32 {
    let (r, g, b, a) = match x * 6 / W {
        0 => (0, 0, 0, 255),
        1 => (242, 242, 247, 255),
        2 => (64, 50, 31, 255),
        3 => (30 + y * 180 / H, 90, 220 - y * 150 / H, 255),
        4 => {
            if (x / 7 + y / 7) % 2 == 0 {
                (240, 120, 40, 255)
            } else {
                (30, 60, 140, 255)
            }
        }
        _ => (0, 0, 0, 0),
    };
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn buffer(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<App>,
    f: impl Fn(i32, i32) -> u32,
) -> wl_buffer::WlBuffer {
    let name = std::env::temp_dir().join(format!("liquid-glass-{}", std::process::id()));
    let mut file = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&name)
        .unwrap();
    let _ = std::fs::remove_file(&name);
    let pixels: Vec<u8> = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .flat_map(|(x, y)| f(x, y).to_le_bytes())
        .collect();
    file.write_all(&pixels).unwrap();
    let pool = shm.create_pool(file.as_fd(), W * H * 4, qh, ());
    pool.create_buffer(0, W, H, W * 4, wl_shm::Format::Argb8888, qh, ())
}

fn main() {
    let connection = Connection::connect_to_env().expect("no Wayland compositor");
    let (globals, mut queue) = registry_queue_init::<App>(&connection).unwrap();
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ()).unwrap();
    let subcompositor: wl_subcompositor::WlSubcompositor = globals.bind(&qh, 1..=1, ()).unwrap();
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=1, ()).unwrap();
    let _seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=5, ()).ok();
    let manager: ShojiLiquidGlassManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .expect("the compositor has no liquid glass");

    let window = compositor.create_surface(&qh, ());
    let shell = wm.get_xdg_surface(&window, &qh, ());
    let toplevel = shell.get_toplevel(&qh, ());
    toplevel.set_title("Liquid glass".into());
    toplevel.set_app_id("liquid-glass-example".into());
    window.commit();
    let mut app = App {
        configured: false,
        closed: false,
        pointer: None,
        pressed: false,
        dirty: true,
    };
    while !app.configured {
        queue.blocking_dispatch(&mut app).unwrap();
    }
    // What is on top of the glass is a surface of its own, here with a white square on each piece.
    let top = compositor.create_surface(&qh, ());
    let sub = subcompositor.get_subsurface(&top, &window, &qh, ());
    sub.set_sync();
    let through = compositor.create_region(&qh, ());
    top.set_input_region(Some(&through));
    let glass = manager.get_glass(&top, &qh, ());
    let words = buffer(&shm, &qh, |x, y| {
        let (x, y) = (x % (W / 6) - W / 12, (y - 12) % 72 - 36);
        if y > -36 && x.abs() < 5 && y.abs() < 5 {
            0xffffffff
        } else {
            0
        }
    });
    top.attach(Some(&words), 0, 0);
    top.damage_buffer(0, 0, W, H);
    window.attach(Some(&buffer(&shm, &qh, below)), 0, 0);
    window.damage_buffer(0, 0, W, H);

    while !app.closed {
        if std::mem::take(&mut app.dirty) {
            for (n, look) in LOOKS.iter().enumerate() {
                glass.group(look.to_string());
                for i in 0..6 {
                    let (x, y) = (f64::from(i * W / 6 + 15), 12.0 + n as f64 * 72.0 + 14.0);
                    glass.piece(x, y, 120.0, 44.0, 22.0);
                    if n == 2 || n == 3 {
                        glass.tint(0x30d158ff);
                    }
                    if app.pressed
                        && let Some((px, py)) = app.pointer
                    {
                        let inside = (x..x + 120.0).contains(&px) && (y..y + 44.0).contains(&py);
                        glass.press(px, py, if inside { 1.0 } else { 0.0 });
                    }
                }
            }
            if let Some((x, y)) = app.pointer {
                glass.group("clear".into());
                glass.piece(x - 45.0, y - 28.0, 90.0, 56.0, 28.0);
            }
            glass.set();
            top.commit();
            window.commit();
        }
        queue.blocking_dispatch(&mut app).unwrap();
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for App {
    fn event(
        app: &mut Self,
        s: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            s.ack_configure(serial);
            app.configured = true;
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for App {
    fn event(
        app: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        e: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        app.closed |= matches!(e, xdg_toplevel::Event::Close);
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for App {
    fn event(
        _: &mut Self,
        seat: &wl_seat::WlSeat,
        e: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = e
            && c.contains(wl_seat::Capability::Pointer)
        {
            seat.get_pointer(qh, ());
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            }
            | wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                app.pointer = Some((surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => app.pointer = None,
            wl_pointer::Event::Button { state, .. } => {
                app.pressed = state == WEnum::Value(wl_pointer::ButtonState::Pressed)
            }
            _ => return,
        }
        app.dirty = true;
    }
}
delegate_noop!(App: wl_compositor::WlCompositor);
delegate_noop!(App: wl_subcompositor::WlSubcompositor);
delegate_noop!(App: wl_subsurface::WlSubsurface);
delegate_noop!(App: wl_shm_pool::WlShmPool);
delegate_noop!(App: wl_region::WlRegion);
delegate_noop!(App: ShojiLiquidGlassManagerV1);
delegate_noop!(App: ShojiLiquidGlassV1);
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: ignore wl_surface::WlSurface);
delegate_noop!(App: ignore wl_buffer::WlBuffer);
