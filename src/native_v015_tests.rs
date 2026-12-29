//! Whole-controller tests, using only isolated registrations and configuration files.
use super::v013_tests::{preview_point, with_app};
use super::*;
#[test]
#[ignore = "Native UI integration: run separately with one test thread"]
fn v015_appearance_regression() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let folder = std::env::current_dir()
            .unwrap()
            .join(".verification/v015/flow");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("config.json");
        let mut cfg = Config {
            language: Language::Ja,
            ..Default::default()
        };
        cfg.entries = (0..9)
            .map(|i| Entry {
                name: format!("日本語アプリ{i}"),
                target: r"C:\Windows\System32\notepad.exe".into(),
                arguments: "--keep".into(),
                ..Default::default()
            })
            .collect();
        config::save(&path, &cfg).unwrap();
        let mut a = create_app(cfg, path.clone(), true, Some(96)).unwrap();
        show_manager(&mut a);
        APP.with(|s| *s.borrow_mut() = Some(a));
        with_app(|a| {
            assert!(!a.appearance_open);
            assert_eq!(IsWindowVisible(handle(a, 196)), 0);
            let original = a.config.launcher.clone();
            let disk = std::fs::read(&path).unwrap();
            command(a, 190, 0);
            assert!(a.appearance_open);
            assert!(!a.advanced);
            assert_ne!(IsWindowVisible(handle(a, 196)), 0);
            assert_eq!(IsWindowEnabled(handle(a, 198)), 0);
            let icon = a.draft_icons[0].as_ref().unwrap().clone();
            let source = a.sources.as_ptr();
            for (id, value) in [
                (196, "#12abEF"),
                (197, "#E07020"),
                (198, "#FEFEFE"),
                (210, "0"),
                (211, "0"),
                (212, "0"),
                (143, "40"),
            ] {
                SetWindowTextW(handle(a, id), wide(value).as_ptr());
            }
            edit_settings(a);
            command(a, 192, 0);
            assert!(a.draft.border_enabled);
            assert_eq!(a.draft.background_color, Rgb(0x12ABEF));
            assert_eq!(a.draft.padding, 0);
            assert!(Rc::ptr_eq(&icon, a.draft_icons[0].as_ref().unwrap()));
            assert_eq!(source, a.sources.as_ptr());
            assert_eq!(a.config.launcher, original);
            assert_eq!(std::fs::read(&path).unwrap(), disk);
            SetWindowTextW(handle(a, 196), wide("invalid HEX").as_ptr());
            edit_settings(a);
            assert_eq!(a.draft.background_color, Rgb(0x12ABEF));
            command(a, 150, 0);
            assert_eq!(a.config.launcher, original);
            select(a, Some(2));
            SetWindowTextW(handle(a, 120), wide("未保存の詳細入力").as_ptr());
            command(a, 109, 0);
            command(a, 190, 0);
            assert!(a.advanced && !a.appearance_open);
            assert_eq!(text(handle(a, 196)), "invalid HEX");
            command(a, 190, 0);
            change_language(a, Language::En);
            assert!(a.appearance_open && a.advanced);
            assert_eq!(a.selected, Some(2));
            assert_eq!(text(handle(a, 120)), "未保存の詳細入力");
            assert_eq!(text(handle(a, 196)), "invalid HEX");
            assert_eq!(text(handle(a, 190)), "Appearance details ▾");
            for (id, value) in [(196, "#12ABEF"), (210, "33")] {
                SetWindowTextW(handle(a, id), wide(value).as_ptr());
            }
            edit_settings(a);
            command(a, 150, 0);
            assert_eq!(a.config.launcher, original);
            for (id, value) in [
                (140, "40"),
                (141, "2"),
                (142, "64"),
                (210, "32"),
                (211, "32"),
                (212, "24"),
            ] {
                SetWindowTextW(handle(a, id), wide(value).as_ptr());
            }
            edit_settings(a);
            command(a, 150, 0);
            let custom = a.draft.clone();
            assert_eq!(config::load(&path).unwrap().launcher, custom);
            toggle(a);
            assert_eq!(a.grid.pad, 32);
            let actual =
                crate::scene::render(a.grid, &a.icons, 0, Some(0), &a.config.launcher, a.dpi);
            let preview =
                crate::scene::render(a.draft_grid, &a.draft_icons, 0, Some(0), &a.draft, a.dpi);
            assert_eq!(actual.bytes, preview.bytes);
            VIEW.with(|v| assert_eq!(v.borrow().popup_style, custom));
            hide_popup(a);
            // Pending padding changes affect hits/reordering, but reordering persists the committed style only.
            a.draft.padding = 0;
            a.draft.max_columns = 2;
            write_settings(a);
            update_preview(a);
            let p = preview_point(a, 0, false);
            let q = preview_point(a, 3, true);
            begin_drag(a, p.0, p.1);
            end_drag(a, q.0, q.1);
            assert_eq!(a.config.entries[3].name, "日本語アプリ0");
            assert_eq!(config::load(&path).unwrap().launcher, custom);
            a.draft.max_columns = 1;
            write_settings(a);
            update_preview(a);
            select(a, Some(8));
            let selected = a.config.entries[a.selected.unwrap()].name.clone();
            change_page(a, 1);
            let from = a.preview_page * a.draft_grid.capacity();
            let moving = a.config.entries[from].name.clone();
            let p = preview_point(a, 0, false);
            begin_drag(a, p.0, p.1);
            change_page(a, -1);
            let q = preview_point(a, 0, true);
            end_drag(a, q.0, q.1);
            assert_eq!(a.config.entries[1].name, moving);
            assert_eq!(a.config.entries[a.selected.unwrap()].name, selected);
            let order: Vec<_> = a.config.entries.iter().map(|e| e.name.clone()).collect();
            let hotkey = (a.config.hotkey_modifiers, a.config.hotkey_key);
            command(a, 191, 0);
            assert_eq!(a.draft, LauncherSettings::default());
            assert_eq!(a.config.launcher, custom);
            assert_eq!(a.config.language, Language::En);
            assert_eq!((a.config.hotkey_modifiers, a.config.hotkey_key), hotkey);
            assert_eq!(
                a.config
                    .entries
                    .iter()
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>(),
                order
            );
            hide_manager(a);
            show_manager(a);
            assert_eq!(a.draft, custom);
            assert_eq!(text(handle(a, 196)), "#12ABEF");
            command(a, 191, 0);
            command(a, 150, 0);
            let saved = config::load(&path).unwrap();
            assert_eq!(saved.launcher, LauncherSettings::default());
            assert_eq!(
                saved
                    .entries
                    .iter()
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>(),
                order
            );
            assert_eq!(saved.entries[0].arguments, "--keep");
            assert_eq!(saved.language, Language::En);
            hide_manager(a);
        });
        let a = APP.with(|s| s.borrow_mut().take().unwrap());
        destroy_app(a);
        CoUninitialize();
    }
}
