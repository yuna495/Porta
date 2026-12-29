//! Native regression coverage using an isolated configuration, never user registrations.
use super::*;

unsafe fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|s| f(s.borrow_mut().as_mut().unwrap()))
}
unsafe fn preview_point(a: &App, local: usize, after: bool) -> (i32, i32) {
    let g = a.draft_grid;
    preview_transform(a).screen(
        g.pad + (local % g.columns) as i32 * g.cell + if after { g.cell - 2 } else { g.cell / 2 },
        g.pad + (local / g.columns) as i32 * g.cell + g.cell / 2,
    )
}
#[test]
#[ignore = "Native windows and capture: run separately with one test thread"]
fn v012_manager_regression() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let folder = std::env::current_dir()
            .unwrap()
            .join(".verification/v012/flow");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("config.json");
        let mut c = Config {
            language: Language::Ja,
            ..Default::default()
        };
        c.entries = (0..8)
            .map(|i| Entry {
                name: format!("日本語アプリ{i}"),
                target: r"C:\Windows\System32\notepad.exe".into(),
                ..Default::default()
            })
            .collect();
        config::save(&path, &c).unwrap();
        let mut a = create_app(c, path.clone(), true, Some(96)).unwrap();
        show_manager(&mut a);
        let manager = a.manager;
        APP.with(|s| *s.borrow_mut() = Some(a));
        with_app(|a| {
            select(a, Some(3));
            SetWindowTextW(handle(a, 120), wide("未保存の表示名").as_ptr());
            change_language(a, Language::En);
            assert_eq!(text(handle(a, 103)), "Save");
            assert_eq!(text(handle(a, 120)), "未保存の表示名");
            assert_eq!(config::load(&path).unwrap().language, Language::En);
            assert_eq!(a.config.entries[3].name, "日本語アプリ3");
            change_language(a, Language::Ja);
            assert_eq!(text(handle(a, 103)), "保存");
            // A conflicting registration must preserve the previously working hotkey.
            assert!(register_hotkey(a, MOD_CONTROL | MOD_SHIFT, VK_F22 as u32));
            let competitor = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide("Porta test").as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!competitor.is_null());
            assert_ne!(
                RegisterHotKey(
                    competitor,
                    90,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_F23 as u32
                ),
                0
            );
            command(a, 107, 0);
            assert!(a.capturing);
            capture_key(a, MOD_CONTROL | MOD_ALT, VK_F23 as u32);
            assert_eq!(a.config.hotkey_key, VK_F22 as u32);
            assert_eq!(text(handle(a, 350)), tr(T::ShortcutBusy));
            UnregisterHotKey(competitor, 90);
            DestroyWindow(competitor);
            command(a, 107, 0);
            capture_key(a, MOD_CONTROL | MOD_ALT, VK_F23 as u32);
            assert_eq!(a.config.hotkey_key, VK_F23 as u32);
            command(a, 107, 0);
            capture_key(a, 0, VK_ESCAPE as u32);
            assert!(!a.capturing);
            assert_eq!(a.config.hotkey_key, VK_F23 as u32);
            let disk = std::fs::read(&path).unwrap();
            for (id, value) in [(140, "40"), (141, "4"), (142, "56"), (143, "60")] {
                SetWindowTextW(handle(a, id), wide(value).as_ptr());
            }
            edit_settings(a);
            assert_eq!(a.draft.icon_size, 40);
            assert_eq!(a.config.launcher.icon_size, 32);
            assert_eq!(std::fs::read(&path).unwrap(), disk);
            command(a, 150, 0);
            assert_eq!(config::load(&path).unwrap().launcher, a.draft);
            toggle(a);
            assert_eq!(
                (a.grid.width, a.grid.height),
                (a.draft_grid.width, a.draft_grid.height)
            );
            let live = crate::scene::render(
                a.grid,
                &a.icons,
                0,
                Some(2),
                a.config.launcher.opacity,
                a.dpi,
            );
            let preview = crate::scene::render(
                a.draft_grid,
                &a.draft_icons,
                0,
                Some(2),
                a.draft.opacity,
                a.dpi,
            );
            assert_eq!(live.bytes, preview.bytes);
            assert!(Rc::ptr_eq(
                a.icons[0].as_ref().unwrap(),
                a.draft_icons[0].as_ref().unwrap()
            ));
            hide_popup(a);
            let p = preview_point(a, 1, false);
            begin_drag(a, Source::Preview, p.0, p.1);
            end_drag(a, Source::Preview, p.0 + 1, p.1);
            assert_eq!(a.selected, Some(1)); // click selects; no execute path
            select(a, Some(3));
            SetWindowTextW(handle(a, 120), wide("編集中の名前").as_ptr());
            let p = preview_point(a, 1, false);
            let q = preview_point(a, 5, true); // insert after index 5, across a row
            begin_drag(a, Source::Preview, p.0, p.1);
            drag_move(a, Source::Preview, q.0, q.1);
            assert!(a.drag.unwrap().active);
            assert_eq!(a.insertion.unwrap().gap, 6);
            end_drag(a, Source::Preview, q.0, q.1);
            let order: Vec<_> = a.config.entries.iter().map(|e| e.name.clone()).collect();
            assert_eq!(
                order,
                [0, 2, 3, 4, 5, 1, 6, 7].map(|i| format!("日本語アプリ{i}"))
            );
            assert_eq!(a.selected, Some(2));
            assert_eq!(text(handle(a, 120)), "編集中の名前");
            assert_eq!(
                config::load(&path).unwrap().entries[5].name,
                "日本語アプリ1"
            );
            // Insertion through the left list restores the original order, including the selection.
            let row = SendMessageW(handle(a, 110), LB_GETITEMHEIGHT, 0, 0) as i32;
            SendMessageW(handle(a, 110), LB_SETTOPINDEX, 0, 0);
            begin_drag(a, Source::List, 30, row * 5 + row / 2);
            end_drag(a, Source::List, 30, row + 1);
            assert_eq!(a.config.entries[1].name, "日本語アプリ1");
            assert_eq!(a.selected, Some(3));
            assert_eq!(text(handle(a, 120)), "編集中の名前");
            // Out-of-bounds cancellation never writes a changed configuration.
            let disk = std::fs::read(&path).unwrap();
            let p = preview_point(a, 0, false);
            begin_drag(a, Source::Preview, p.0, p.1);
            end_drag(a, Source::Preview, -20, -20);
            assert!(a.drag.is_none());
            assert_eq!(std::fs::read(&path).unwrap(), disk);
            begin_drag(a, Source::Preview, p.0, p.1);
            drag_move(a, Source::Preview, p.0 + 20, p.1);
        });
        let preview = with_app(|a| handle(a, 160));
        SendMessageW(preview, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        with_app(|a| {
            assert!(a.drag.is_none());
            assert_ne!(GetCapture(), preview);
            // More than one page: a dragged item can be inserted at the final page's end.
            for i in 8..45 {
                a.config.entries.push(Entry {
                    name: format!("日本語アプリ{i}"),
                    target: r"C:\Windows\System32\notepad.exe".into(),
                    ..Default::default()
                });
            }
            a.cache_dirty = true;
            a.source_request = 0;
            refresh(a);
            a.preview_page = 0;
            update_preview(a);
            let p = preview_point(a, 0, false);
            begin_drag(a, Source::Preview, p.0, p.1);
            change_page(a, 100);
            let g = a.draft_grid;
            let q = preview_transform(a).screen(g.width - 2, g.height - 2);
            end_drag(a, Source::Preview, q.0, q.1);
            assert_eq!(a.config.entries.last().unwrap().name, "日本語アプリ0");
            let saved = config::load(&path).unwrap();
            assert_eq!(saved.entries.last().unwrap().name, "日本語アプリ0");
            assert_eq!(saved.launcher.opacity, 60);
            assert_eq!(saved.language, Language::Ja);
            let p = preview_point(a, 0, false);
            begin_drag(a, Source::Preview, p.0, p.1);
            drag_move(a, Source::Preview, p.0 + 20, p.1);
        });
        // External HDROP is a separate path and cancels any active internal drag.
        {
            use windows_sys::Win32::System::Memory::*;
            let mut names = wide(&folder.to_string_lossy());
            names.push(0);
            let allocation = GlobalAlloc(
                GMEM_MOVEABLE | GMEM_ZEROINIT,
                size_of::<DROPFILES>() + names.len() * 2,
            );
            let data = GlobalLock(allocation);
            assert!(!data.is_null());
            std::ptr::write(
                data as *mut DROPFILES,
                DROPFILES {
                    pFiles: size_of::<DROPFILES>() as u32,
                    pt: POINT { x: 0, y: 0 },
                    fNC: 0,
                    fWide: 1,
                },
            );
            std::ptr::copy_nonoverlapping(
                names.as_ptr(),
                (data as *mut u8).add(size_of::<DROPFILES>()) as *mut u16,
                names.len(),
            );
            GlobalUnlock(allocation);
            SendMessageW(manager, WM_DROPFILES, allocation as usize, 0);
        }
        with_app(|a| {
            assert!(a.drag.is_none());
            assert_eq!(a.config.entries.len(), 46);
            assert_eq!(a.config.entries[44].name, "日本語アプリ0");
            assert_eq!(a.config.entries[45].target, folder.to_string_lossy());
            let blocked = folder.join("blocked-destination");
            std::fs::create_dir_all(&blocked).unwrap();
            a.path = blocked;
            assert!(apply_reorder(a, 0, 2));
            VIEW.with(|v| assert_eq!(v.borrow().status_key, Some(T::SaveFailed)));
            a.path = path.clone();
            persist(a);
            hide_manager(a);
            assert_eq!(a.sources.capacity(), 0);
            assert_eq!(a.draft_icons.capacity(), 0);
            assert!(!a.icons.is_empty());
            assert!(a.manager_tooltip.is_null());
            VIEW.with(|v| {
                let v = v.borrow();
                assert!(v.theme.is_none());
                assert_eq!(v.draft_icons.capacity(), 0);
                assert_eq!(v.list_icons.capacity(), 0);
            });
        });
        let a = APP.with(|s| s.borrow_mut().take().unwrap());
        assert_eq!(a.manager, manager);
        destroy_app(a);
        CoUninitialize();
    }
}
