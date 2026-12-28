//! Liquid glass: pieces of glass that bend and frost whatever is below them, the desktop as well as the
//! app they belong to.
//!
//! Apps say where their glass is over `shoji-liquid-glass-v1` ([`protocol`]) and name one of the
//! looks. How a look looks is up to the user: [`Looks`] are the ones in `glass.json` next to the
//! config, over the built-in ones, and are read again when that file changes. A window that sets
//! them up can show values before it saves them, over the control socket.
//!
//! [`render`] draws it: an element under the surface that copies what is drawn so far and runs
//! `liquid-glass.frag` on it.

pub mod protocol;
pub mod render;

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// The shader of all looks, by the name it has as the path of a shader stage.
pub const SHADER: &str = "builtin:liquid-glass";
pub const SHADER_SOURCE: &str = include_str!("liquid-glass.frag");

pub const NAMES: [&str; 8] = [
    "regular",
    "clear",
    "tinted",
    "tinted-clear",
    "theme",
    "theme-clear",
    "frosted",
    "deep-frosted",
];

/// What glass is seen through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Behind {
    #[default]
    Everything,
    /// Without other windows. Only for the background of a window (`<LiquidGlass>`).
    Wallpaper,
}

/// How one kind of glass looks. Lengths are logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Look {
    /// The blur, as a standard deviation.
    pub blur: f32,
    /// How far the edge bends, as a part of how thick a piece is, and how wide that edge is.
    pub bend: f32,
    pub edge: f32,
    /// How far red and blue part at the edge.
    pub split: f32,
    /// How round the edge comes up.
    pub softness: f32,
    /// How many times as big things look in it.
    pub enlarge: f32,
    /// How much brighter it is than what is behind it, and what it has at least, over black.
    pub brightness: f32,
    pub least: f32,
    /// How strong the colours of what is behind it are. 1 leaves them.
    pub strength: f32,
    /// How much of the colour of a piece it takes, and how far it is near black or near white.
    pub tint: f32,
    pub theme: f32,
    pub shine: f32,
    pub border: f32,
    pub shadow: f32,
    pub grain: f32,
    /// How much it swells when it is pressed, in pixels, and how much light that spreads in it.
    pub wobble: f32,
    pub glow: f32,
    pub behind: Behind,
}

impl Default for Look {
    /// "regular".
    fn default() -> Self {
        Self {
            blur: 5.0,
            bend: 0.28,
            edge: 12.0,
            split: 1.0,
            softness: 2.0,
            enlarge: 1.0,
            brightness: 0.22,
            least: 0.125,
            strength: 1.25,
            tint: 0.0,
            theme: 0.0,
            shine: 0.10,
            border: 1.0,
            shadow: 0.20,
            grain: 0.0,
            wobble: 1.5,
            glow: 0.55,
            behind: Behind::Everything,
        }
    }
}

impl Look {
    fn built_in(name: &str) -> Self {
        let regular = Self::default();
        let clear = Self {
            blur: 0.0,
            brightness: 0.12,
            least: 0.07,
            strength: 1.1,
            ..regular
        };
        match name {
            "clear" => clear,
            "tinted" => Self {
                tint: 0.85,
                ..regular
            },
            "tinted-clear" => Self {
                tint: 0.45,
                ..clear
            },
            "theme" => Self {
                theme: 0.72,
                ..regular
            },
            "theme-clear" => Self {
                theme: 0.45,
                ..clear
            },
            "frosted" => Self {
                blur: 14.0,
                theme: 0.55,
                shadow: 0.34,
                ..regular
            },
            "deep-frosted" => Self {
                blur: 40.0,
                bend: 0.02,
                edge: 32.0,
                split: 0.0,
                brightness: -0.1,
                least: 0.0,
                strength: 1.4,
                theme: 0.62,
                shine: 0.06,
                shadow: 0.0,
                grain: 0.04,
                wobble: 0.0,
                glow: 0.0,
                ..regular
            },
            _ => regular,
        }
    }

    /// Within what can be drawn, whatever a file or a socket says.
    fn sane(self) -> Self {
        let n = |v: f32, low: f32, high: f32| {
            if v.is_finite() {
                v.clamp(low, high)
            } else {
                low
            }
        };
        Self {
            blur: n(self.blur, 0.0, 80.0),
            bend: n(self.bend, 0.0, 1.0),
            edge: n(self.edge, 1.0, 64.0),
            split: n(self.split, 0.0, 10.0),
            softness: n(self.softness, 0.0, 20.0),
            enlarge: n(self.enlarge, 0.25, 4.0),
            brightness: n(self.brightness, -1.0, 2.0),
            least: n(self.least, 0.0, 1.0),
            strength: n(self.strength, 0.0, 4.0),
            tint: n(self.tint, 0.0, 1.0),
            theme: n(self.theme, 0.0, 1.0),
            shine: n(self.shine, 0.0, 1.0),
            border: n(self.border, 0.0, 2.0),
            shadow: n(self.shadow, 0.0, 1.0),
            grain: n(self.grain, 0.0, 1.0),
            wobble: n(self.wobble, 0.0, 12.0),
            glow: n(self.glow, 0.0, 2.0),
            behind: self.behind,
        }
    }
}

/// What is different from a look, as `glass.json` has it: only the values that are named.
type Changes = serde_json::Map<String, serde_json::Value>;

/// The file `glass.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct File {
    /// The look of apps that ask for "regular".
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<String>,
    looks: BTreeMap<String, Changes>,
    /// By app id, the looks that are different in that app.
    apps: BTreeMap<String, BTreeMap<String, Changes>>,
}

/// The looks as they are now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Looks {
    file: File,
}

fn changed(look: Look, by: Option<&Changes>) -> Result<Look, serde_json::Error> {
    let Some(by) = by else {
        return Ok(look);
    };
    let mut all = serde_json::to_value(look)?;
    if let Some(all) = all.as_object_mut() {
        all.extend(by.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    Ok(serde_json::from_value::<Look>(all)?.sane())
}

impl Looks {
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        // All of it has to be right, so that a slip doesn't change half of the glass.
        let looks = file.looks.iter().chain(file.apps.values().flatten());
        for (name, by) in looks {
            if !NAMES.contains(&name.as_str()) {
                return Err(format!("there is no look \"{name}\""));
            }
            changed(Look::built_in(name), Some(by)).map_err(|e| format!("{name}: {e}"))?;
        }
        if let Some(name) = file.default.as_deref().filter(|n| !NAMES.contains(n)) {
            return Err(format!("there is no look \"{name}\""));
        }
        Ok(Self { file })
    }

    /// The look that an app gets when it asks for this one.
    pub fn get(&self, name: &str, app: Option<&str>) -> Look {
        let name = match name {
            "regular" => self.file.default.as_deref().unwrap_or(name),
            _ => name,
        };
        let look = Look::built_in(name);
        let look = changed(look, self.file.looks.get(name)).unwrap_or(look);
        let own = app.and_then(|app| self.file.apps.get(app)?.get(name));
        changed(look, own).unwrap_or(look)
    }
}

/// Where the looks are kept.
pub fn path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(config.join("shojiwm/glass.json"))
}

struct Current {
    looks: Looks,
    /// Goes up whenever the looks are others.
    version: u64,
    /// What a window that sets them up shows, and when it last said so.
    shown: Option<(Looks, Instant)>,
    stamp: Option<(SystemTime, u64)>,
    checked: Option<Instant>,
}

thread_local! {
    static CURRENT: RefCell<Current> = const {
        RefCell::new(Current { looks: Looks { file: File { default: None, looks: BTreeMap::new(), apps: BTreeMap::new() } }, version: 1, shown: None, stamp: None, checked: None })
    };
}

/// How long what a window shows stays without a word from it.
const SHOWN: Duration = Duration::from_secs(4);

/// How often the file is looked at while something is drawn.
const EVERY: Duration = Duration::from_millis(500);

/// The look that `app` gets for `name`, as it is now.
pub fn look(name: &str, app: Option<&str>) -> Look {
    now(|c| {
        c.shown
            .as_ref()
            .map_or(&c.looks, |(looks, _)| looks)
            .get(name, app)
    })
}

/// Another number whenever the looks have changed.
pub fn version() -> u64 {
    now(|c| c.version)
}

fn now<T>(f: impl FnOnce(&Current) -> T) -> T {
    CURRENT.with(|c| {
        let c = &mut *c.borrow_mut();
        if c.checked.is_none_or(|at| at.elapsed() > EVERY) {
            c.checked = Some(Instant::now());
            c.reload();
        }
        if c.shown.as_ref().is_some_and(|(_, at)| at.elapsed() > SHOWN) {
            c.shown = None;
            c.version += 1;
        }
        f(c)
    })
}

impl Current {
    fn reload(&mut self) {
        let Some(path) = path() else { return };
        let stamp = std::fs::metadata(&path)
            .and_then(|m| Ok((m.modified()?, m.len())))
            .ok();
        if stamp == self.stamp {
            return;
        }
        self.stamp = stamp;
        self.version += 1;
        if stamp.is_none() {
            self.looks = Looks::default();
            return;
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Looks::parse(&t))
        {
            Ok(looks) => self.looks = looks,
            // Those before it stay.
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "glass.json has a mistake; keeping the last looks")
            }
        }
    }
}

/// Shows these looks without saving them, or with `None` those of the file again.
pub fn show(json: Option<&str>) -> Result<(), String> {
    let looks = json.map(Looks::parse).transpose()?;
    CURRENT.with(|c| {
        let c = &mut *c.borrow_mut();
        if c.shown.as_ref().map(|(l, _)| l) != looks.as_ref() {
            c.version += 1;
        }
        c.shown = looks.map(|l| (l, Instant::now()));
        c.checked = None;
    });
    Ok(())
}

/// All looks as they are now, without those of apps, for a window that sets them up.
pub fn all() -> String {
    let looks: BTreeMap<&str, Look> = NAMES.iter().map(|n| (*n, look(n, None))).collect();
    serde_json::to_string(&looks).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changes_only_what_it_names() {
        let looks = Looks::parse(
            r#"{"looks":{"clear":{"bend":0.5}},"apps":{"clock":{"clear":{"shine":0.4}}}}"#,
        )
        .unwrap();
        let (all, clock) = (looks.get("clear", None), looks.get("clear", Some("clock")));
        assert_eq!((all.bend, all.shine), (0.5, Look::built_in("clear").shine));
        assert_eq!((clock.bend, clock.shine), (0.5, 0.4));
        assert_eq!(
            looks.get("frosted", Some("clock")),
            Look::built_in("frosted")
        );
    }

    #[test]
    fn a_file_with_a_mistake_is_no_file() {
        for text in [
            "",
            "{",
            r#"{"looks":{"clera":{}}}"#,
            r#"{"looks":{"clear":{"bend":"lots"}}}"#,
            r#"{"default":"nice"}"#,
        ] {
            assert!(Looks::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn values_stay_within_what_can_be_drawn() {
        let looks =
            Looks::parse(r#"{"looks":{"regular":{"blur":1e9,"edge":-4,"behind":"wallpaper"}}}"#)
                .unwrap();
        let look = looks.get("regular", None);
        assert_eq!(
            (look.blur, look.edge, look.behind),
            (80.0, 1.0, Behind::Wallpaper)
        );
    }

    #[test]
    fn another_look_can_be_the_default_and_an_unknown_one_is_regular() {
        let looks = Looks::parse(r#"{"default":"clear"}"#).unwrap();
        assert_eq!(looks.get("regular", None), Look::built_in("clear"));
        assert_eq!(Looks::default().get("what", None), Look::default());
    }
}
