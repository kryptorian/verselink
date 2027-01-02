//! VerseLink backend. Everything runs on the player's PC; only text the player
//! types is ever sent anywhere (a squad session or Discord), never telemetry (SDK licence §5).
pub mod ai;
pub mod ai_usage;
pub mod approach;
pub mod blackbox;
pub mod boost;
pub mod boostpc;
pub mod clips;
pub mod command;
pub mod copilot;
pub mod discord_voice;
pub mod clip;
pub mod ears;
pub mod expressive;
pub mod flightcheck;
pub mod footage;
pub mod gallery;
pub mod hail;
pub mod hostcost;
pub mod json;
pub mod jumpheight;
pub mod kills;
pub mod limits;
pub mod listen;
pub mod farradio;
pub mod live;
pub mod landing;
pub mod lists;
pub mod mapper;
pub mod meaning;
pub mod messages;
pub mod mock;
pub mod mp4cut;
pub mod music;
pub mod nav;
pub mod org;
pub mod pcload;
pub mod shiplog;
pub mod shiplook;
pub mod portraits;
pub mod radio;
pub mod radiofx;
mod shipsound;
pub mod recap;
pub mod roleplay;
pub mod scenes;
pub mod secret;
pub mod server;
pub mod single;
pub mod source;
pub mod squad;
pub mod tablet;
pub mod trade;
pub mod uex;
pub mod update;
pub mod voice;

pub use server::{start, Heard, Mode, Options, RadioKey, Running, Spoken, VoiceAttempt};
pub use source::Event;

/// For starting other programs from the Linux AppImage: they need the system's libraries, not the
/// copies the AppImage brings for this app (AppRun sets these). Does nothing elsewhere.
pub fn system_libraries(c: &mut std::process::Command) {
    if std::env::var_os("VERSELINK_APPIMAGE").is_some() {
        for v in ["LD_LIBRARY_PATH", "GIO_EXTRA_MODULES", "GST_PLUGIN_SYSTEM_PATH_1_0", "GST_REGISTRY_1_0", "VERSELINK_APPIMAGE"] {
            c.env_remove(v);
        }
    }
}
