#![windows_subsystem = "windows"]
#![expect(
    clippy::too_many_arguments,
    reason = "Win32 control helpers mirror the original dialog resource coordinates"
)]
#![expect(
    clippy::upper_case_acronyms,
    reason = "Win32 API type and function names are intentionally kept verbatim"
)]

mod cleanup;
mod config;
mod ids;
mod locale;
mod logging;
mod meminfo;
mod style;
mod system;
mod tray;
mod ui;
mod updates;
mod util;
mod win32;

use util::CleanupSource;

fn main() {
    unsafe {
        win32::SetProcessDpiAwarenessContext(win32::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    locale::init();
    cleanup::initialize(std::ptr::null_mut());

    let args = util::command_line_args();
    if args
        .iter()
        .any(|arg| arg.eq_ignore_ascii_case("-help") || arg.eq_ignore_ascii_case("/help"))
    {
        let text=win32::wide(&format!(
        "Mem Reduct Rust {}\r\n-clean    {}\r\n-clean:quick    {}\r\n-clean:full    {} (8/8)\r\n-minimized    {}\r\n-portable    .\\memreduct.ini",
        env!("CARGO_PKG_VERSION"),locale::get_string(ids::IDS_CLEAN),locale::messages()[4],locale::get_string(ids::IDS_CLEAN),locale::get_string(ids::IDS_STARTMINIMIZED_CHK)));
        let caption = win32::wide("Mem Reduct");
        unsafe {
            win32::MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                win32::MB_ICONINFORMATION,
            )
        };
        return;
    }

    let clean = args
        .iter()
        .find(|arg| {
            arg.eq_ignore_ascii_case("-clean")
                || arg.eq_ignore_ascii_case("-clean:full")
                || arg.eq_ignore_ascii_case("-clean:quick")
        })
        .cloned();
    if let Some(arg) = clean {
        let full = arg.to_lowercase().contains(":full");
        let quick = arg.eq_ignore_ascii_case("-clean:quick");
        let mask = if quick {
            ids::REDUCT_MASK_QUICK
        } else if full {
            ids::REDUCT_MASK_ALL
        } else {
            ids::REDUCT_MASK_DEFAULT
        };
        if !ui::is_elevated() {
            if ui::request_admin(
                std::ptr::null_mut(),
                if quick {
                    "-clean:quick"
                } else if full {
                    "-clean:full"
                } else {
                    "-clean"
                },
            ) {
                return;
            }
            let text = win32::wide(&locale::get_string(ids::IDS_STATUS_NOPRIVILEGES));
            let caption = win32::wide("Mem Reduct");
            unsafe {
                win32::MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    caption.as_ptr(),
                    win32::MB_ICONSTOP,
                )
            };
            return;
        }
        ui::set_privileges();
        cleanup::start(std::ptr::null_mut(), CleanupSource::CommandLine, mask);
        return;
    }

    if !ui::is_elevated()
        && config::get_bool("ElevateOnStart", false)
        && !args.iter().any(|a| a == "-elevated")
    {
        let option = if args.iter().any(|a| a.eq_ignore_ascii_case("-minimized")) {
            "-elevated -minimized"
        } else {
            "-elevated"
        };
        if ui::request_admin(std::ptr::null_mut(), option) {
            return;
        }
    }
    let code = ui::run();
    std::process::exit(code);
}
