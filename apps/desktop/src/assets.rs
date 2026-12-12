//! The app's assets: GPUI Kit's default component icons plus the few extra Lucide icons
//! the app uses. Unlisted icons render blank, so add a name here when a view needs one.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{App, AssetSource, Result, SharedString};

icon_assets!(
    ExtraIcons,
    [
        Images,
        RotateCcw,
        Files,
        ListTree,
        ArchiveRestore,
        Clock,
        CircleStop,
        Trash,
        Settings,
        Columns3,
        Hourglass,
        Download,
        Glasses,
        Eye,
        ExternalLink,
        Sparkles
    ]
);

/// Monaspace (SIL OFL 1.1, `assets/fonts/OFL-Monaspace.txt`): Argon is the theme's
/// `font.family`, Radon sets headings and big figures, Krypton the Space Map and Neon
/// file paths. Static weights, because
/// GPUI picks a face per weight.
const FONTS: [&[u8]; 14] = [
    include_bytes!("../assets/fonts/MonaspaceArgon-Regular.otf"),
    include_bytes!("../assets/fonts/MonaspaceArgon-Medium.otf"),
    include_bytes!("../assets/fonts/MonaspaceArgon-SemiBold.otf"),
    include_bytes!("../assets/fonts/MonaspaceArgon-Bold.otf"),
    include_bytes!("../assets/fonts/MonaspaceRadon-Regular.otf"),
    include_bytes!("../assets/fonts/MonaspaceRadon-Medium.otf"),
    include_bytes!("../assets/fonts/MonaspaceRadon-SemiBold.otf"),
    include_bytes!("../assets/fonts/MonaspaceRadon-Bold.otf"),
    include_bytes!("../assets/fonts/MonaspaceKrypton-Regular.otf"),
    include_bytes!("../assets/fonts/MonaspaceKrypton-Medium.otf"),
    include_bytes!("../assets/fonts/MonaspaceKrypton-SemiBold.otf"),
    include_bytes!("../assets/fonts/MonaspaceKrypton-Bold.otf"),
    include_bytes!("../assets/fonts/MonaspaceNeon-Regular.otf"),
    include_bytes!("../assets/fonts/MonaspaceNeon-Medium.otf"),
];

/// Registers the bundled fonts; without them the theme falls back to the system font.
pub(crate) fn load_fonts(cx: &App) {
    let fonts = FONTS.into_iter().map(Cow::Borrowed).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        log::warn!("Could not load the bundled fonts: {error}");
    }
}

/// The Clinical theme's colour logo: an hourglass of blended colours.
pub(crate) const CLINICAL_LOGO: &str = "brand/clinical.svg";

pub(crate) struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == CLINICAL_LOGO {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/brand/clinical.svg"
            ))));
        }
        if let Some(bytes) = crate::file_icons::load(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.extend(
            crate::file_icons::paths()
                .filter(|icon| icon.starts_with(path))
                .map(SharedString::from),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
