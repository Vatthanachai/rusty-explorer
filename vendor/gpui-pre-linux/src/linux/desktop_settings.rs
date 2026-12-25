//! Rusty Explorer's addition (see VENDORED.md): what else the desktop's settings say of how a program should look, through the
//! desktop portal: the accent colour, whether things move, whether scrollbars hide. GPUI follows light and dark only.

use ashpd::desktop::{Color, settings::Settings};
use smol::stream::StreamExt;

const GNOME: &str = "org.gnome.desktop.interface";

/// What the desktop asks for. `None`: it does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// 0xRRGGBB.
    pub accent: Option<u32>,
    pub animations: Option<bool>,
    /// The scrollbars are shown all the time.
    pub scrollbars_always: Option<bool>,
}

/// Tells `changed` what the desktop asks for, now and after each change, from a thread of its own. Nothing is told without a portal.
pub fn follow(changed: impl Fn(Look) + Send + 'static) {
    let started = std::thread::Builder::new().name("desktop-settings".into()).spawn(move || {
        if let Err(e) = smol::block_on(listen(changed)) {
            log::debug!("the desktop's settings are not followed: {e:#}");
        }
    });
    if let Err(e) = started {
        log::warn!("the desktop's settings are not followed: {e}");
    }
}

async fn listen(changed: impl Fn(Look)) -> anyhow::Result<()> {
    let settings = Settings::new().await?;
    // (asked for before the first reading, so that no change falls between the two)
    let mut changes = settings.receive_setting_changed().await?;
    let mut last = read(&settings).await;
    changed(last);
    while let Some(change) = changes.next().await {
        if !matches!(change.key(), "accent-color" | "gtk-theme" | "enable-animations" | "reduced-motion" | "overlay-scrolling") {
            continue;
        }
        let now = read(&settings).await;
        if now != last {
            last = now;
            changed(now);
        }
    }
    Ok(())
}

async fn read(settings: &Settings) -> Look {
    let accent = match settings.accent_color().await.ok().and_then(rgb) {
        Some(c) => Some(c),
        // (GNOME before 47, Ubuntu 24.04's among them, has no accent colour; Ubuntu's is its theme's name)
        None => settings.read::<String>(GNOME, "gtk-theme").await.ok().and_then(|t| yaru(&t)),
    };
    Look {
        accent,
        animations: settings.read::<bool>(GNOME, "enable-animations").await.ok(),
        scrollbars_always: settings.read::<bool>(GNOME, "overlay-scrolling").await.ok().map(|overlay| !overlay),
    }
}

/// The portal's colour as 0xRRGGBB; `None` for one out of range, which is how a desktop says it has none.
fn rgb(c: Color) -> Option<u32> {
    let mut out = 0;
    for part in [c.red(), c.green(), c.blue()] {
        if !(0.0..=1.0).contains(&part) {
            return None;
        }
        out = out << 8 | (part * 255.).round() as u32;
    }
    Some(out)
}

/// The accent of Ubuntu's themes ("Yaru", "Yaru-blue-dark"), as the Yaru project names them.
fn yaru(theme: &str) -> Option<u32> {
    let name = theme.strip_prefix("Yaru")?;
    let name = name.strip_suffix("-dark").unwrap_or(name);
    Some(match name {
        "" => 0xE95420,
        "-bark" => 0x787859,
        "-sage" => 0x657B69,
        "-olive" => 0x4B8501,
        "-viridian" => 0x03875B,
        "-prussiangreen" => 0x308280,
        "-blue" => 0x0073E5,
        "-purple" => 0x7764D8,
        "-magenta" => 0xB34CB3,
        "-red" => 0xDA3450,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ubuntus_themes_have_their_accent() {
        for (theme, color) in [("Yaru", Some(0xE95420)), ("Yaru-dark", Some(0xE95420)), ("Yaru-blue", Some(0x0073E5)), ("Yaru-blue-dark", Some(0x0073E5))] {
            assert_eq!(yaru(theme), color, "{theme}");
        }
        for other in ["", "Adwaita", "Yaru-", "Yaru-neon", "yaru"] {
            assert_eq!(yaru(other), None, "{other}");
        }
    }

    #[test]
    fn a_colour_out_of_range_is_none() {
        assert_eq!(rgb(Color::new(1., 0.5, 0.)), Some(0xFF8000));
        for (r, g, b) in [(-1., -1., -1.), (0., 0., 1.1), (f64::NAN, 0., 0.)] {
            assert_eq!(rgb(Color::new(r, g, b)), None);
        }
    }
}
