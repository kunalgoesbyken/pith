use super::*;

fn control_names(layout: &layout::Layout) -> Vec<String> {
    layout
        .controls
        .iter()
        .map(|placed| placed.item.name.clone())
        .collect()
}

fn row_of<'a>(layout: &'a layout::Layout, title: &str) -> &'a layout::PlacedRow {
    list_rows(layout)
        .into_iter()
        .find(|row| row.title.as_ref().is_some_and(|(_, text)| text == title))
        .unwrap_or_else(|| panic!("no row titled {title}"))
}

const CATALOG_DOWNLOADED: [ModelPreset; 2] = [ModelPreset::Granite4, ModelPreset::Standard];

#[test]
fn the_model_page_shows_runtime_choices_and_reports_cpu_fallback() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        inference_runtime: InferenceRuntime::Gpu,
        ..Config::default()
    };
    let mut overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    overview.models.local_runtime = Some(InferenceRuntime::Cpu);
    let layout = built(Page::Model, &config, &overview);
    let row = row_of(&layout, "Run the model on");
    assert_eq!(row.status.as_ref().unwrap().1, "Using CPU fallback");
    for runtime in [InferenceRuntime::Cpu, InferenceRuntime::Gpu] {
        assert!(layout.controls.iter().any(|placed| {
            placed.item.action == action::Action::Apply(Setting::InferenceRuntime(runtime))
        }));
    }
}

#[test]
fn cpu_thread_choices_are_disabled_when_gpu_is_selected() {
    let _ui = ui::one_window_at_a_time();
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    for (runtime, enabled) in [
        (InferenceRuntime::Cpu, true),
        (InferenceRuntime::Gpu, false),
    ] {
        let config = Config {
            inference_runtime: runtime,
            ..Config::default()
        };
        let layout = built(Page::Model, &config, &overview);
        let threads: Vec<_> = layout
            .controls
            .iter()
            .filter(|placed| {
                matches!(
                    placed.item.action,
                    action::Action::Apply(Setting::Threads(_))
                )
            })
            .collect();
        assert!(!threads.is_empty());
        assert!(threads.iter().all(|placed| placed.item.enabled == enabled));
    }
}

#[test]
fn a_gpu_thread_click_cannot_apply_a_setting() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        inference_runtime: InferenceRuntime::Gpu,
        ..Config::default()
    };
    let window = open(&config);
    window.show_page(Page::Model);
    let id = read(|model| {
        model
            .layout
            .controls
            .iter()
            .find(|placed| placed.item.action == action::Action::Apply(Setting::Threads(1)))
            .map(|placed| placed.id)
    })
    .flatten()
    .unwrap();
    take_events();
    send(window.hwnd(), WM_CLICKED, id as usize, 0);
    assert!(take_events().is_empty());
}

#[test]
fn the_model_page_has_a_row_per_catalog_entry_with_the_buttons_its_state_allows() {
    let _ui = ui::one_window_at_a_time();
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    let layout = built(Page::Model, &Config::default(), &overview);
    let names = control_names(&layout);
    let has = |name: &str| names.iter().any(|known| known == name);
    for preset in ModelPreset::ALL {
        let label = preset.label();
        let row = row_of(&layout, label);
        let caption = &row.caption.as_ref().unwrap().1;
        let entry = preset.entry();
        assert!(caption.contains(entry.maker), "{label}: {caption}");
        assert!(caption.contains(entry.about), "{label}: {caption}");
        assert!(caption.contains("MB download"), "{label}: {caption}");
        assert!(caption.contains("of memory"), "{label}: {caption}");
        let in_use = preset == ModelPreset::Standard;
        let downloaded = CATALOG_DOWNLOADED.contains(&preset);
        assert_eq!(
            row.status.as_ref().map(|(_, text)| text.as_str()),
            in_use.then_some("\u{2713} In use"),
            "{label}"
        );
        assert_eq!(has(&format!("Use: {label} model")), downloaded && !in_use);
        assert_eq!(
            has(&format!("Delete: {label} model")),
            downloaded && !in_use
        );
        assert_eq!(
            has(&format!("Download and use: {label} model")),
            !downloaded
        );
    }
    let recommended = list_rows(&layout)
        .into_iter()
        .filter(|row| {
            row.caption
                .as_ref()
                .is_some_and(|(_, text, _)| text.ends_with("Recommended for this PC."))
        })
        .count();
    assert_eq!(recommended, 1);
}

#[test]
fn the_model_page_shows_a_download_a_load_and_a_failure_inside_the_selected_row() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        model: Some(ModelPreset::Qwen35Large),
        ..Config::default()
    };
    let transfer = Transfer::new(100_000_000, 730_894_528);
    let rows = [
        (
            ModelStage::Downloading(transfer),
            "Downloading: 100 of 731 MB",
        ),
        (ModelStage::Loading, "Getting the model ready."),
        (ModelStage::Failed("No internet.".into()), "No internet."),
    ];
    for (stage, caption) in rows {
        let layout = built(Page::Model, &config, &models_overview(&[], stage.clone()));
        let titles: Vec<&str> = list_rows(&layout)
            .iter()
            .filter_map(|row| row.title.as_ref().map(|(_, text)| text.as_str()))
            .collect();
        assert!(
            ModelPreset::ALL
                .iter()
                .all(|preset| titles.contains(&preset.label())),
            "{stage:?}"
        );
        assert!(
            !titles
                .iter()
                .any(|title| title.contains("Downloading") || title.contains("Loading")),
            "{stage:?}"
        );
        let selected = row_of(&layout, ModelPreset::Qwen35Large.label());
        assert!(
            selected.caption.as_ref().unwrap().1.starts_with(caption),
            "{stage:?}"
        );
        let failed = matches!(stage, ModelStage::Failed(_));
        assert_eq!(
            selected.status.as_ref().map(|(_, text)| text.as_str()),
            (!failed).then_some("Selected")
        );
        assert_eq!(
            control_names(&layout).contains(&"Retry".to_string()),
            failed
        );
    }
    let ready = built(
        Page::Model,
        &config,
        &models_overview(&[], ModelStage::Ready),
    );
    let selected = row_of(&ready, ModelPreset::Qwen35Large.label());
    assert_eq!(selected.status.as_ref().unwrap().1, "\u{2713} In use");
    assert!(
        selected
            .caption
            .as_ref()
            .unwrap()
            .1
            .starts_with(ModelPreset::Qwen35Large.entry().maker)
    );
}

#[test]
fn the_picker_gives_way_to_the_external_row_for_a_server_or_a_file() {
    let _ui = ui::one_window_at_a_time();
    let remote = Config {
        remote_url: Some("https://api.example.com/v1".into()),
        model: Some(ModelPreset::Granite4),
        ..Config::default()
    };
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    let layout = built(Page::Model, &remote, &overview);
    let titles: Vec<String> = list_rows(&layout)
        .iter()
        .filter_map(|row| row.title.as_ref().map(|(_, text)| text.clone()))
        .collect();
    for preset in ModelPreset::ALL {
        assert!(!titles.iter().any(|title| title == preset.label()));
    }
    assert!(control_names(&layout).contains(&"Open settings file".to_string()));
    assert!(!control_names(&layout).contains(&"Use the built-in models".to_string()));
}

#[test]
fn the_model_page_shows_the_models_folder_and_offers_an_own_file_while_the_built_in_models_are_used()
 {
    let _ui = ui::one_window_at_a_time();
    let folder = std::path::PathBuf::from(r"D:\Pith models");
    let mut overview = models_overview(&[], ModelStage::Ready);
    overview.models.folder = folder.clone();
    let layout = built(Page::Model, &Config::default(), &overview);
    let row = row_of(&layout, "Models folder");
    assert_eq!(
        row.caption.as_ref().unwrap().1,
        folder.display().to_string()
    );
    assert!(row_of(&layout, "Use your own model file").caption.is_some());
    let names = control_names(&layout);
    for name in [
        "Change models folder",
        "Open models folder",
        "Choose a model file",
    ] {
        assert!(names.contains(&name.to_string()), "{name}: {names:?}");
    }
}

#[test]
fn an_own_model_file_shows_its_name_and_can_be_swapped_for_the_built_in_models() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        model_path: Some(std::path::PathBuf::from(r"D:\models\own-model.gguf")),
        models_dir: Some(std::path::PathBuf::from("kept")),
        ..Config::default()
    };
    let layout = built(
        Page::Model,
        &config,
        &models_overview(&[], ModelStage::Ready),
    );
    let row = row_of(&layout, "Using your own model file");
    assert_eq!(row.caption.as_ref().unwrap().1, "own-model.gguf");
    let names = control_names(&layout);
    assert!(names.contains(&"Use the built-in models".to_string()));
    assert!(names.contains(&"Choose a model file".to_string()));
    assert!(!names.contains(&"Change models folder".to_string()));
    let failed = models_overview(&[], ModelStage::Failed("not a GGUF file".into()));
    let layout = built(Page::Model, &config, &failed);
    let row = row_of(&layout, "Using your own model file");
    assert_eq!(row.caption.as_ref().unwrap().1, "not a GGUF file");
    assert!(control_names(&layout).contains(&"Use the built-in models".to_string()));
}

#[test]
fn use_delete_and_download_send_the_events_the_app_acts_on() {
    let _ui = ui::one_window_at_a_time();
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    let window =
        SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Model);
    take_events();
    click(&window, "Delete: Granite 4.0 350M model");
    assert_eq!(take_events(), [UiEvent::DeleteModel(ModelPreset::Granite4)]);
    click(&window, "Use: Granite 4.0 350M model");
    assert_eq!(
        take_events(),
        [UiEvent::Apply(Setting::Model(ModelPreset::Granite4))]
    );
    assert!(!has_control("Use: Granite 4.0 350M model"));
    click(&window, "Download and use: Qwen3 1.7B model");
    assert_eq!(
        take_events(),
        [UiEvent::Apply(Setting::Model(ModelPreset::Large))]
    );
}

#[test]
fn a_progress_tick_or_a_new_stage_changes_only_the_selected_row_and_a_new_button_the_page() {
    let _ui = ui::one_window_at_a_time();
    let config = Config::default();
    let at = |overview: &Overview| built(Page::Model, &config, overview);
    let first = at(&downloading(10_000_000));
    let rows = list_rows(&first);
    let selected = rows
        .iter()
        .position(|row| row.status.is_some())
        .expect("a selected row");
    let (top, bottom) = (rows[selected].divider.top, rows[selected + 1].divider.top);
    let within_row = |area: Option<RECT>| {
        let area = area.expect("a row sized area");
        assert!(area.top >= top - 4 && area.bottom <= bottom + 4, "{area:?}");
    };
    let second = at(&downloading(20_000_000));
    assert_ne!(first, second);
    assert_eq!(first.controls, second.controls);
    within_row(first.repaint_area(&second));
    let ready = at(&models_overview(&[], ModelStage::Ready));
    within_row(first.repaint_area(&ready));
    within_row(ready.repaint_area(&first));
    let loading = at(&models_overview(&[], ModelStage::Loading));
    within_row(first.repaint_area(&loading));
    let failed = at(&models_overview(&[], ModelStage::Failed("x".into())));
    within_row(first.repaint_area(&failed));
    let deleted = at(&models_overview(
        &[ModelPreset::Granite4],
        ModelStage::Ready,
    ));
    let kept = at(&models_overview(&[], ModelStage::Ready));
    let small = row_of(&kept, ModelPreset::Granite4.label());
    let area = deleted.repaint_area(&kept).expect("the Small row");
    assert!(area.top >= small.divider.top - 4, "{area:?}");
    assert!(area.bottom <= small.divider.top + 100, "{area:?}");
    assert_eq!(first.repaint_area(&first), None);
}

#[test]
fn a_progress_tick_on_the_open_window_touches_no_control_and_asks_for_one_row_only() {
    let _ui = ui::one_window_at_a_time();
    let touches = Touches::default();
    let config = Config::default();
    let window =
        SettingsWindow::open(&config, ModelPreset::Standard, &downloading(10_000_000)).unwrap();
    window.show_page(Page::Model);
    show_parked(&window);
    watch_every_control(&window, &touches);
    window.refresh(&config, &downloading(20_000_000));
    assert_eq!(touches.total(), 0);
    let mut wanted = RECT::default();
    assert!(unsafe { GetUpdateRect(window.hwnd, Some(&mut wanted), false) }.as_bool());
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(window.hwnd, &mut client);
    }
    assert!(
        wanted.bottom - wanted.top < (client.bottom - client.top) / 4,
        "{wanted:?}"
    );
    assert!(
        wanted.right - wanted.left < client.right - client.left,
        "{wanted:?}"
    );
}

fn with_partial(mut overview: Overview, partial: &[ModelPreset]) -> Overview {
    overview.models.partial = partial.to_vec();
    overview
}

#[test]
fn a_model_that_was_only_partly_downloaded_can_be_resumed_or_deleted() {
    let _ui = ui::one_window_at_a_time();
    let partial = [
        ModelPreset::Large,
        ModelPreset::Qwen35Large,
        ModelPreset::Standard,
    ];
    let overview = with_partial(
        models_overview(&[ModelPreset::Qwen35Large], ModelStage::Ready),
        &partial,
    );
    let layout = built(Page::Model, &Config::default(), &overview);
    let names = control_names(&layout);
    let has = |name: &str| names.iter().any(|known| known == name);
    let caption = |preset: ModelPreset| row_of(&layout, preset.label()).caption.clone().unwrap().1;
    assert!(has("Download and use: Qwen3 1.7B model"));
    assert!(has("Delete: Qwen3 1.7B model"));
    assert!(caption(ModelPreset::Large).contains("Part of it is already downloaded."));
    assert!(has("Use: Qwen3.5 2B model"));
    assert!(has("Delete: Qwen3.5 2B model"));
    assert!(!has("Download and use: Qwen3.5 2B model"));
    assert!(!caption(ModelPreset::Qwen35Large).contains("Part of it"));
    assert!(!has("Delete: Qwen3 0.6B model"));
    assert!(!has("Use: Qwen3 0.6B model"));
    assert!(!has("Download and use: Qwen3 0.6B model"));
    assert!(!caption(ModelPreset::Standard).contains("Part of it"));
    assert!(has("Download and use: Granite 4.0 350M model"));
    assert!(!has("Delete: Granite 4.0 350M model"));
    assert!(!caption(ModelPreset::Granite4).contains("Part of it"));
}

#[test]
fn the_model_being_downloaded_has_no_delete_even_though_its_part_is_on_disk() {
    let _ui = ui::one_window_at_a_time();
    let transfer = Transfer::new(10_000_000, 397_000_000);
    let overview = with_partial(
        models_overview(&[], ModelStage::Downloading(transfer)),
        &[ModelPreset::Standard],
    );
    let layout = built(Page::Model, &Config::default(), &overview);
    let names = control_names(&layout);
    assert!(!names.iter().any(|name| name.contains("Qwen3 0.6B model")));
}

#[test]
fn deleting_a_partly_downloaded_model_sends_the_event_the_app_acts_on() {
    let _ui = ui::one_window_at_a_time();
    let overview = with_partial(
        models_overview(&[], ModelStage::Ready),
        &[ModelPreset::Large],
    );
    let window =
        SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Model);
    take_events();
    click(&window, "Delete: Qwen3 1.7B model");
    assert_eq!(take_events(), [UiEvent::DeleteModel(ModelPreset::Large)]);
}

fn state_grid() -> Vec<(&'static str, Config, Overview)> {
    let chosen = |preset: ModelPreset| Config {
        model: Some(preset),
        ..Config::default()
    };
    let transfer = Transfer::new(120_000_000, 397_000_000);
    let on_disk = [ModelPreset::Granite4, ModelPreset::Qwen35Large];
    let partial = |mut overview: Overview, parts: &[ModelPreset]| {
        overview.models.partial = parts.to_vec();
        overview
    };
    vec![
        (
            "ready",
            Config::default(),
            models_overview(&on_disk, ModelStage::Ready),
        ),
        (
            "nothing downloaded",
            Config::default(),
            models_overview(&[], ModelStage::Ready),
        ),
        (
            "loading",
            Config::default(),
            models_overview(&on_disk, ModelStage::Loading),
        ),
        (
            "downloading",
            chosen(ModelPreset::Large),
            models_overview(&on_disk, ModelStage::Downloading(transfer)),
        ),
        (
            "failed",
            chosen(ModelPreset::Large),
            models_overview(&on_disk, ModelStage::Failed("Offline.".into())),
        ),
        (
            "use another",
            chosen(ModelPreset::Granite4),
            models_overview(&on_disk, ModelStage::Ready),
        ),
        (
            "loading another",
            chosen(ModelPreset::Qwen35Large),
            models_overview(&on_disk, ModelStage::Loading),
        ),
        (
            "parts",
            Config::default(),
            partial(
                models_overview(&on_disk, ModelStage::Ready),
                &[ModelPreset::Large, ModelPreset::Granite4],
            ),
        ),
        (
            "recommended row downloading",
            chosen(ModelPreset::Standard),
            partial(
                models_overview(&[], ModelStage::Downloading(transfer)),
                &[ModelPreset::Large],
            ),
        ),
    ]
}

fn row_tops(layout: &layout::Layout) -> Vec<i32> {
    list_rows(layout)
        .iter()
        .map(|row| row.divider.top)
        .collect()
}

#[test]
fn a_model_action_never_moves_a_row_or_renumbers_the_controls_after_it() {
    let _ui = ui::one_window_at_a_time();
    for scale in [96, 144, 192] {
        let mut layouts = Vec::new();
        for (name, config, overview) in state_grid() {
            let mut model = Model::new(
                (&config, ModelPreset::Standard),
                &overview,
                (Theme::detect(), ui::Scale(scale)),
                layout::DEFAULT_CLIENT,
            );
            model.page = Page::Model;
            layouts.push((name, layout::build(&model)));
        }
        let (first_name, first) = &layouts[0];
        for (name, layout) in &layouts[1..] {
            assert_eq!(
                row_tops(layout),
                row_tops(first),
                "{name} against {first_name} at {scale} dpi"
            );
            assert_eq!(
                layout.content_height, first.content_height,
                "{name} against {first_name} at {scale} dpi"
            );
            for later in [
                "Free memory when idle: 1 min",
                "Free memory when idle: Never",
                "Pause on battery saver",
                "CPU threads: Auto",
                "CPU threads: 4",
            ] {
                assert_eq!(
                    id_in(layout, later),
                    id_in(first, later),
                    "{later} in {name} at {scale} dpi"
                );
            }
        }
    }
}

fn id_in(layout: &layout::Layout, name: &str) -> Option<i32> {
    layout
        .controls
        .iter()
        .find(|placed| placed.item.name == name)
        .map(|placed| placed.id)
}

#[test]
fn a_button_that_goes_away_hands_focus_to_its_neighbour_without_moving_the_page() {
    let _ui = ui::one_window_at_a_time();
    let downloaded = [ModelPreset::Granite4, ModelPreset::Standard];
    let overview = models_overview(&downloaded, ModelStage::Ready);
    let config = Config::default();
    let window = SettingsWindow::open(&config, ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Model);
    show_parked(&window);
    unsafe {
        let _ = SetWindowPos(
            window.hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    let last = "Download and use: Qwen3 1.7B model";
    unsafe {
        let _ = SetFocus(Some(control(&window, last)));
    }
    paint_everything(&window);
    let scrolled = read(|model| model.scroll).unwrap();
    assert!(scrolled > 0);
    let chosen = Config {
        model: Some(ModelPreset::Large),
        ..Config::default()
    };
    window.refresh(
        &chosen,
        &models_overview(&downloaded, ModelStage::Downloading(Transfer::new(1, 2))),
    );
    paint_everything(&window);
    assert!(!has_control(last));
    assert_eq!(read(|model| model.scroll), Some(scrolled));
    let focused = unsafe { GetFocus() };
    assert!(!focused.is_invalid());
    let id = unsafe { GetDlgCtrlID(focused) };
    assert!(id >= layout::PAGE_ID, "focus went to {id}");
}
