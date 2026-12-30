//! Resident paths tested without restarting Explorer or touching the actual Run value.
use super::v013_tests::with_app;
use super::*;
#[test]
#[ignore = "Native UI integration: run separately with one test thread"]
fn v016_resident_regression() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let folder = std::env::current_dir()
            .unwrap()
            .join(".verification/v016/native");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("config.json");
        let mut cfg = Config {
            language: Language::Ja,
            ..Default::default()
        };
        cfg.entries.push(Entry {
            name: "保持するアプリ".into(),
            target: r"C:\Windows\explorer.exe".into(),
            ..Default::default()
        });
        config::save(&path, &cfg).unwrap();
        let saved = std::fs::read(&path).unwrap();
        let a = create_app(cfg, path.clone(), true, Some(96)).unwrap();
        let host = a.manager;
        let instance = crate::resident::Instance::acquire().unwrap();
        assert!(
            instance.primary,
            "Stop the resident Porta before running this isolated test"
        );
        let duplicate = crate::resident::Instance::acquire().unwrap();
        assert!(!duplicate.primary);
        let start = std::time::Instant::now();
        assert!(!duplicate.notify(SHOW_MANAGER));
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
        assert!(GetParent(host).is_null());
        assert_eq!(GetWindowLongPtrW(host, GWL_STYLE) & WS_CHILD as isize, 0);
        APP.with(|s| *s.borrow_mut() = Some(a));
        instance.publish(host);
        assert!(duplicate.notify(SHOW_MANAGER));
        pump();
        with_app(|a| {
            assert_ne!(IsWindowVisible(a.manager), 0);
            for (registered, current, blocked) in [
                (false, false, false),
                (true, true, false),
                (true, true, true),
                (true, false, false),
            ] {
                let state = crate::startup::State {
                    registered,
                    current,
                    blocked,
                    unknown_approval: false,
                };
                let items = settings_items(a, &state, None);
                assert_eq!(items[0].checked, current && !blocked);
                assert_eq!(
                    items.iter().any(|i| i.id == 2),
                    registered && (!current || blocked)
                );
                assert!(items.iter().any(|i| i.id == 107));
                assert!(items.iter().any(|i| i.children.len() == 2));
            }
            let state = crate::startup::State {
                registered: false,
                current: false,
                blocked: false,
                unknown_approval: true,
            };
            let items = settings_items(a, &state, Some("simulated registry read failure"));
            assert!(!items[0].enabled);
            assert!(items.iter().any(|i| i.id == 107 && i.enabled));
            assert!(items.iter().any(|i| i.children.len() == 2 && i.enabled));
            hide_manager(a);
        });
        let registered_id = with_app(|a| {
            assert!(register_hotkey(
                a,
                a.config.hotkey_modifiers,
                a.config.hotkey_key
            ));
            a.hotkey_id
        });
        with_app(|a| {
            assert!(restore_tray(a, true));
            // Emulate Shell removing its icon, then broadcast the actual registered message.
            assert!(tray(host, NIM_DELETE));
        });
        let taskbar = with_app(|a| a.taskbar);
        assert_ne!(taskbar, 0);
        SendNotifyMessageW(HWND_BROADCAST, taskbar, 0, 0);
        pump();
        for _ in 0..10 {
            SendMessageW(host, taskbar, 0, 0);
        }
        with_app(|a| {
            assert_eq!(a.tray_attempts, 0);
            assert_eq!(IsWindowVisible(a.manager), 0);
            assert_eq!(IsWindowVisible(a.popup), 0);
            assert!(tray(host, NIM_MODIFY));
            unsafe fn fail(_: HWND) -> bool {
                false
            }
            for n in 1..=3 {
                assert!(!restore_tray_with(a, n == 1, fail));
                assert_eq!(a.tray_attempts, n);
            }
            assert!(!restore_tray_with(a, false, fail));
            assert_eq!(KillTimer(host, TRAY_RETRY), 0);
            assert!(restore_tray(a, true));
            assert!(a.hotkey_registered);
            assert_eq!(a.hotkey_id, registered_id);
        });
        // Exercise the restored v4 context-menu callback, then dismiss only this test menu.
        unsafe extern "system" fn dismiss(_: HWND, _: u32, id: usize, _: u32) {
            KillTimer(null_mut(), id);
            crate::menu::dismiss();
        }
        let timer = SetTimer(null_mut(), 0, 100, Some(dismiss));
        assert_ne!(timer, 0);
        SendMessageW(host, TRAY, 0, WM_CONTEXTMENU as isize | (1isize << 16));
        KillTimer(null_mut(), timer);
        SendMessageW(host, TRAY, 0, NIN_SELECT as isize | (1isize << 16));
        with_app(|a| {
            assert_ne!(IsWindowVisible(a.manager), 0);
            assert!(!handle(a, 157).is_null());
            assert_eq!(SendMessageW(a.manager_tooltip, TTM_GETTOOLCOUNT, 0, 0), 6);
            change_language(a, Language::En);
            assert_eq!(text(handle(a, 157)), "⚙");
            change_language(a, Language::Ja);
            hide_manager(a);
        });
        SendMessageW(host, WM_HOTKEY, 1, 0);
        with_app(|a| {
            assert_ne!(IsWindowVisible(a.popup), 0);
            hide_popup(a);
        });
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        pump();
        with_app(|a| command(a, 203, 0));
        let mut quit: MSG = zeroed();
        loop {
            let result = GetMessageW(&mut quit, null_mut(), 0, 0);
            assert!(result >= 0);
            if result == 0 {
                break;
            }
            TranslateMessage(&quit);
            DispatchMessageW(&quit);
        }
        assert_eq!(quit.message, WM_QUIT);
        let a = APP.with(|s| s.borrow_mut().take().unwrap());
        destroy_app(a);
        drop(duplicate);
        drop(instance);
        assert!(crate::resident::Instance::acquire().unwrap().primary);
        CoUninitialize();
    }
}
