//! Definição de imagem como plano de fundo da área de trabalho (Linux Wayland/X11/Flatpak e Windows Win32).

use std::path::{Path, PathBuf};

use fm_core::{FsError, resolve_vault_subpath};

/// Extensões de imagem aceitas para definir como plano de fundo da área de trabalho.
const WALLPAPER_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp"];

/// Retorna `true` se o nome do arquivo possui extensão de imagem suportada para papel de parede.
///
/// Função pura (sem I/O de disco), segura para chamada na camada de renderização.
#[must_use]
pub fn is_supported_wallpaper_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            WALLPAPER_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

/// Define a imagem em `path` como plano de fundo da área de trabalho fora da thread de UI.
pub async fn set_desktop_wallpaper(path: PathBuf) -> Result<(), FsError> {
    tokio::task::spawn_blocking(move || set_desktop_wallpaper_blocking(&path))
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: format!("falha na tarefa de plano de fundo: {err}"),
        })?
}

fn set_desktop_wallpaper_blocking(path: &Path) -> Result<(), FsError> {
    if !is_supported_wallpaper_image(path) {
        return Err(FsError::Io {
            path: path.to_path_buf(),
            message: "formato de imagem não suportado para plano de fundo".to_owned(),
        });
    }
    if resolve_vault_subpath(path).is_some() {
        return Err(FsError::Io {
            path: path.to_path_buf(),
            message: "imagens dentro de cofres criptografados não podem ser definidas como plano de fundo".to_owned(),
        });
    }
    if crate::archive::is_inside_archive_path(path) {
        return Err(FsError::Io {
            path: path.to_path_buf(),
            message: "extraia a imagem antes de defini-la como plano de fundo".to_owned(),
        });
    }

    let canonical = std::fs::canonicalize(path).map_err(|e| crate::map_io_err(path, e))?;
    if !canonical.is_file() {
        return Err(FsError::NotFound(canonical));
    }

    apply_platform_wallpaper(&canonical)
}

#[cfg(target_os = "windows")]
fn apply_platform_wallpaper(canonical: &Path) -> Result<(), FsError> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    };

    let clean_path = strip_win_extended_prefix(canonical);
    let target_path = if clean_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("webp"))
    {
        convert_webp_to_png_for_windows(&clean_path)?
    } else {
        clean_path
    };

    let mut wide: Vec<u16> = target_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: `wide` é uma string UTF-16 terminada em NUL válida durante toda a chamada síncrona.
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_mut_ptr().cast::<c_void>()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|err| FsError::Io {
        path: target_path,
        message: format!("falha ao aplicar plano de fundo no Windows: {err}"),
    })
}

#[cfg(target_os = "windows")]
fn convert_webp_to_png_for_windows(src: &Path) -> Result<PathBuf, FsError> {
    let img = image::open(src).map_err(|err| FsError::Io {
        path: src.to_path_buf(),
        message: format!("falha ao decodificar imagem WebP: {err}"),
    })?;
    let dest = directories::ProjectDirs::from("dev", "vagnarok", "vagnarok-file-manager")
        .map(|proj| proj.data_local_dir().join("wallpaper.png"))
        .unwrap_or_else(|| std::env::temp_dir().join("vagnarok-wallpaper.png"));
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    img.save(&dest).map_err(|err| FsError::Io {
        path: dest.clone(),
        message: format!("falha ao converter WebP para PNG: {err}"),
    })?;
    Ok(dest)
}

#[cfg(target_os = "linux")]
fn apply_platform_wallpaper(canonical: &Path) -> Result<(), FsError> {
    use std::os::unix::ffi::OsStrExt;

    let uri = encode_file_uri_bytes(canonical.as_os_str().as_bytes());
    let in_flatpak = Path::new("/.flatpak-info").exists();

    if in_flatpak && try_xdg_wallpaper_portal(&uri) {
        return Ok(());
    }

    let desktop_env = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("DESKTOP_SESSION"))
        .unwrap_or_default()
        .to_ascii_lowercase();

    let parts: Vec<&str> = desktop_env.split(':').collect();
    let has_de = |needle: &str| parts.iter().any(|p| p.contains(needle));

    if has_de("kde") || has_de("plasma") {
        if try_kde_wallpaper(canonical, &uri) {
            return Ok(());
        }
    } else if has_de("cinnamon") {
        if try_run(
            "gsettings",
            &[
                "set",
                "org.cinnamon.desktop.background",
                "picture-uri",
                &uri,
            ],
        ) {
            return Ok(());
        }
    } else if has_de("mate") {
        if try_run_os(
            "gsettings",
            &[
                std::ffi::OsStr::new("set"),
                std::ffi::OsStr::new("org.mate.desktop.background"),
                std::ffi::OsStr::new("picture-filename"),
                canonical.as_os_str(),
            ],
        ) {
            return Ok(());
        }
    } else if has_de("xfce") {
        if try_xfce_wallpaper(canonical) {
            return Ok(());
        }
    } else if has_de("gnome")
        || has_de("ubuntu")
        || has_de("budgie")
        || has_de("unity")
        || has_de("zorin")
        || has_de("pantheon")
    {
        if try_gnome_wallpaper(&uri) {
            return Ok(());
        }
    } else if has_de("lxqt") {
        if try_run_os(
            "pcmanfm-qt",
            &[
                std::ffi::OsStr::new("--set-wallpaper"),
                canonical.as_os_str(),
            ],
        ) {
            return Ok(());
        }
    } else if has_de("lxde")
        && try_run_os(
            "pcmanfm",
            &[
                std::ffi::OsStr::new("--set-wallpaper"),
                canonical.as_os_str(),
            ],
        )
    {
        return Ok(());
    }

    // Fallbacks genéricos para compositors Wayland (Hyprland/Sway/COSMIC), X11 (i3/Openbox) ou portal XDG.
    if try_xdg_wallpaper_portal(&uri)
        || try_gnome_wallpaper(&uri)
        || try_kde_wallpaper(canonical, &uri)
        || try_xfce_wallpaper(canonical)
        || try_run_os(
            "swww",
            &[std::ffi::OsStr::new("img"), canonical.as_os_str()],
        )
        || try_run_os(
            "feh",
            &[std::ffi::OsStr::new("--bg-fill"), canonical.as_os_str()],
        )
        || try_run_os(
            "nitrogen",
            &[
                std::ffi::OsStr::new("--set-zoom-fill"),
                std::ffi::OsStr::new("--save"),
                canonical.as_os_str(),
            ],
        )
    {
        return Ok(());
    }

    Err(FsError::Io {
        path: canonical.to_path_buf(),
        message: "não foi possível detectar uma ferramenta compatível para definir o plano de fundo neste ambiente gráfico".to_owned(),
    })
}

#[cfg(target_os = "linux")]
fn try_gnome_wallpaper(uri: &str) -> bool {
    let light_ok = try_run(
        "gsettings",
        &["set", "org.gnome.desktop.background", "picture-uri", uri],
    );
    let dark_ok = try_run(
        "gsettings",
        &[
            "set",
            "org.gnome.desktop.background",
            "picture-uri-dark",
            uri,
        ],
    );
    light_ok || dark_ok
}

#[cfg(target_os = "linux")]
fn try_kde_wallpaper(canonical: &Path, uri: &str) -> bool {
    if try_run_os("plasma-apply-wallpaperimage", &[canonical.as_os_str()]) {
        return true;
    }
    let escaped_uri = uri.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "var allDesktops = desktops(); for (var i = 0; i < allDesktops.length; i++) {{ var d = allDesktops[i]; d.wallpaperPlugin = 'org.kde.image'; d.currentConfigGroup = Array('Wallpaper', 'org.kde.image', 'General'); d.writeConfig('Image', \"{escaped_uri}\"); }}"
    );
    for bin in ["qdbus6", "qdbus", "qdbus-qt5"] {
        if try_run(
            bin,
            &[
                "org.kde.plasmashell",
                "/PlasmaShell",
                "org.kde.PlasmaShell.evaluateScript",
                &script,
            ],
        ) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn try_xfce_wallpaper(canonical: &Path) -> bool {
    let Ok(output) = std::process::Command::new("xfconf-query")
        .args(["-c", "xfce4-desktop", "-l"])
        .output()
    else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    let mut props: Vec<&str> = listing
        .lines()
        .map(str::trim)
        .filter(|line| line.ends_with("/last-image"))
        .collect();
    if props.is_empty() {
        props = listing
            .lines()
            .map(str::trim)
            .filter(|line| line.ends_with("/image-path"))
            .collect();
    }
    let mut applied = false;
    for prop in props {
        if try_run_os(
            "xfconf-query",
            &[
                std::ffi::OsStr::new("-c"),
                std::ffi::OsStr::new("xfce4-desktop"),
                std::ffi::OsStr::new("-p"),
                std::ffi::OsStr::new(prop),
                std::ffi::OsStr::new("-s"),
                canonical.as_os_str(),
            ],
        ) {
            applied = true;
        }
    }
    applied
}

#[cfg(target_os = "linux")]
fn try_xdg_wallpaper_portal(uri: &str) -> bool {
    try_run(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Wallpaper.SetWallpaperURI",
            "",
            uri,
            "{}",
        ],
    )
}

#[cfg(target_os = "linux")]
fn try_run(bin: &str, args: &[&str]) -> bool {
    std::process::Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(target_os = "linux")]
fn try_run_os(bin: &str, args: &[&std::ffi::OsStr]) -> bool {
    std::process::Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn apply_platform_wallpaper(canonical: &Path) -> Result<(), FsError> {
    Err(FsError::Io {
        path: canonical.to_path_buf(),
        message: "definir plano de fundo não é suportado nesta plataforma".to_owned(),
    })
}

/// Codifica bytes de caminho absoluto POSIX em URI `file:///...` conforme RFC 3986.
#[cfg(any(target_os = "linux", test))]
fn encode_file_uri_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() + 16);
    out.push_str("file://");
    if !bytes.starts_with(b"/") {
        out.push('/');
    }
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Remove prefixo estendido `\\?\` retornado por `std::fs::canonicalize` no Windows,
/// preservando caminhos UNC (`\\?\UNC\server\share` → `\\server\share`).
#[cfg(any(target_os = "windows", test))]
fn strip_win_extended_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_wallpaper_extensions_case_insensitively() {
        assert!(is_supported_wallpaper_image(Path::new("/tmp/foto.png")));
        assert!(is_supported_wallpaper_image(Path::new("/tmp/foto.JPG")));
        assert!(is_supported_wallpaper_image(Path::new("C:\\wall.jpeg")));
        assert!(is_supported_wallpaper_image(Path::new("banner.WebP")));
        assert!(is_supported_wallpaper_image(Path::new("old.bmp")));

        assert!(!is_supported_wallpaper_image(Path::new("/tmp/doc.pdf")));
        assert!(!is_supported_wallpaper_image(Path::new("/tmp/icon.svg")));
        assert!(!is_supported_wallpaper_image(Path::new("/tmp/anim.gif")));
        assert!(!is_supported_wallpaper_image(Path::new("/tmp/sem_ext")));
    }

    #[test]
    fn encodes_file_uri_with_spaces_symbols_and_utf8() {
        let uri = encode_file_uri_bytes("/home/user/Área de Trabalho/foto #1 (50%).jpg".as_bytes());
        assert_eq!(
            uri,
            "file:///home/user/%C3%81rea%20de%20Trabalho/foto%20%231%20%2850%25%29.jpg"
        );
    }

    #[test]
    fn strips_windows_extended_length_prefixes_cleanly() {
        assert_eq!(
            strip_win_extended_prefix(Path::new(r"\\?\C:\Users\Vagnarok\wall.png")),
            PathBuf::from(r"C:\Users\Vagnarok\wall.png")
        );
        assert_eq!(
            strip_win_extended_prefix(Path::new(r"\\?\UNC\nas\share\wall.jpg")),
            PathBuf::from(r"\\nas\share\wall.jpg")
        );
        assert_eq!(
            strip_win_extended_prefix(Path::new(r"D:\Photos\bg.bmp")),
            PathBuf::from(r"D:\Photos\bg.bmp")
        );
    }
}
