//! Embedded-resource and native icon lifetime regression coverage.
use super::*;
unsafe fn resource(kind: usize, id: usize) -> &'static [u8] {
    let module = GetModuleHandleW(null());
    let r = FindResourceW(module, id as *const u16, kind as *const u16);
    assert!(!r.is_null(), "missing resource {kind}/{id}");
    let size = SizeofResource(module, r) as usize;
    let loaded = LoadResource(module, r);
    std::slice::from_raw_parts(LockResource(loaded).cast(), size)
}
fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
#[test]
fn embedded_icon_and_version_resources() {
    unsafe {
        let group = resource(14, 1);
        assert_eq!(
            (u16_at(group, 0), u16_at(group, 2), u16_at(group, 4)),
            (0, 1, 9)
        );
        let ico = include_bytes!("../assets/icons/porta.ico");
        for (i, size) in [16, 20, 24, 32, 40, 48, 64, 128, 256]
            .into_iter()
            .enumerate()
        {
            let p = 6 + i * 14;
            assert_eq!(
                if group[p] == 0 {
                    256
                } else {
                    group[p] as usize
                },
                size
            );
            assert_eq!(group[p], group[p + 1]);
            assert_eq!(u16_at(group, p + 6), 32);
            let image = resource(3, u16_at(group, p + 12) as usize);
            assert_eq!(&image[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(
                u32::from_be_bytes(image[16..20].try_into().unwrap()) as usize,
                size
            );
            assert_eq!(image[25], 6, "PNG must be RGBA");
            let offset = u32_at(ico, 6 + i * 16 + 12) as usize;
            let len = u32_at(ico, 6 + i * 16 + 8) as usize;
            assert_eq!(image, &ico[offset..offset + len]);
        }
        let version = resource(16, 1);
        let fixed = (6 + wide("VS_VERSION_INFO").len() * 2 + 3) & !3;
        assert_eq!(u32_at(version, fixed), 0xFEEF04BD);
        let major = env!("CARGO_PKG_VERSION_MAJOR").parse::<u32>().unwrap();
        let minor = env!("CARGO_PKG_VERSION_MINOR").parse::<u32>().unwrap();
        let patch = env!("CARGO_PKG_VERSION_PATCH").parse::<u32>().unwrap();
        assert_eq!(u32_at(version, fixed + 8), (major << 16) | minor);
        assert_eq!(u32_at(version, fixed + 12), patch << 16);
        for s in [
            "Porta",
            "Porta - Lightweight Application Launcher",
            "porta.exe",
            env!("CARGO_PKG_VERSION"),
        ] {
            let bytes: Vec<u8> = wide(s).into_iter().flat_map(u16::to_le_bytes).collect();
            assert!(version.windows(bytes.len()).any(|w| w == bytes));
        }
    }
}
unsafe fn icon_size(icon: HICON) -> (i32, i32) {
    let mut info: ICONINFO = zeroed();
    assert_ne!(GetIconInfo(icon, &mut info), 0);
    let mut bitmap: BITMAP = zeroed();
    assert_ne!(
        GetObjectW(
            info.hbmColor,
            size_of::<BITMAP>() as i32,
            &mut bitmap as *mut _ as *mut _
        ),
        0
    );
    DeleteObject(info.hbmColor);
    DeleteObject(info.hbmMask);
    (bitmap.bmWidth, bitmap.bmHeight)
}
#[test]
#[ignore = "Native icon/controller lifetime: run separately with one test thread"]
fn v020_icon_regression() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let folder = std::env::current_dir()
            .unwrap()
            .join(".verification/v020/native");
        std::fs::create_dir_all(&folder).unwrap();
        let mut a = create_app(
            Config::default(),
            folder.join("config.json"),
            true,
            Some(96),
        )
        .unwrap();
        let count = a.config.entries.len();
        for dpi in [96, 120, 144, 96] {
            a.test_dpi = Some(dpi);
            sync_dpi(&mut a, dpi);
            let small = GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16);
            let large = GetSystemMetricsForDpi(SM_CXICON, dpi).max(32);
            assert_eq!(icon_size(a.app_icons.small.handle), (small, small));
            assert_eq!(icon_size(a.app_icons.large.handle), (large, large));
            assert_eq!(
                SendMessageW(a.manager, WM_GETICON, ICON_SMALL as usize, 0),
                a.app_icons.small.handle as isize
            );
            assert_eq!(
                SendMessageW(a.manager, WM_GETICON, ICON_BIG as usize, 0),
                a.app_icons.large.handle as isize
            );
            assert_eq!(
                GetClassLongPtrW(a.manager, GCLP_HICON),
                crate::app_icon::class_icon(32) as usize
            );
            assert_eq!(
                GetClassLongPtrW(a.manager, GCLP_HICONSM),
                crate::app_icon::class_icon(16) as usize
            );
        }
        let tray_icon = a.app_icons.tray.handle;
        assert!(restore_tray(&mut a, true));
        for _ in 0..5 {
            show_manager(&mut a);
            hide_manager(&mut a);
        }
        let before = crate::metrics::current("icons_before");
        for _ in 0..100 {
            assert!(restore_tray(&mut a, true));
            assert_eq!(a.app_icons.tray.handle, tray_icon);
            assert_eq!(
                GetPropW(a.manager, wide(crate::app_icon::TRAY_PROPERTY).as_ptr()),
                tray_icon
            );
            show_manager(&mut a);
            hide_manager(&mut a);
        }
        let after = crate::metrics::current("icons_after");
        assert_eq!(after.gdi_objects, before.gdi_objects);
        assert_eq!(after.user_objects, before.user_objects);
        assert_eq!(
            a.config.entries.len(),
            count,
            "logo must not register itself in palette"
        );
        // Shell extraction uses only this executable's resources, without an external ICO.
        let exe = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(PCWSTR(wide(&exe).as_ptr())).unwrap();
        let shortcut = folder.join("Porta 日本語.lnk");
        let file: windows::Win32::System::Com::IPersistFile = link.cast().unwrap();
        file.Save(PCWSTR(wide(&shortcut.to_string_lossy()).as_ptr()), true)
            .unwrap();
        let shortcut_entry = import(&shortcut.to_string_lossy()).unwrap();
        let shortcut_image = icons::load(&shortcut_entry, 32).unwrap();
        assert_eq!((shortcut_image.width, shortcut_image.height), (32, 32));
        assert!(shortcut_entry.target.eq_ignore_ascii_case(&exe));
        for size in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
            let entry = Entry {
                target: exe.clone(),
                icon_path: exe.clone(),
                ..Default::default()
            };
            let image = icons::load(&entry, size).unwrap();
            assert_eq!((image.width, image.height), (size as usize, size as usize));
            assert_eq!(image.bytes[3], 0);
        }
        destroy_app(a);
        CoUninitialize();
    }
}
