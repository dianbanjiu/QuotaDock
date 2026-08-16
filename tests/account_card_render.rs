use std::rc::Rc;

use quota_dock::app::{AccountCardData, MainWindow, Strings, TooltipState};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType, TargetPixel,
};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, PhysicalSize, VecModel};

const HEIGHT: u32 = 500;

thread_local! {
    static SOFTWARE_WINDOW: Rc<MinimalSoftwareWindow> =
        MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
}

struct TestPlatform;

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(SOFTWARE_WINDOW.with(Rc::clone))
    }
}

#[derive(Clone, Copy, Default)]
struct RgbPixel {
    red: u8,
    green: u8,
    blue: u8,
}

impl TargetPixel for RgbPixel {
    fn blend(&mut self, color: PremultipliedRgbaColor) {
        let inverse_alpha = 255_u32 - u32::from(color.alpha);
        self.red =
            (u32::from(color.red) + u32::from(self.red) * inverse_alpha / 255).min(255) as u8;
        self.green =
            (u32::from(color.green) + u32::from(self.green) * inverse_alpha / 255).min(255) as u8;
        self.blue =
            (u32::from(color.blue) + u32::from(self.blue) * inverse_alpha / 255).min(255) as u8;
    }

    fn from_rgb(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

#[test]
fn overview_tooltips_and_settings_render_at_all_acceptance_widths() {
    slint::platform::set_platform(Box::new(TestPlatform)).expect("install software platform");
    let software_window = SOFTWARE_WINDOW.with(Rc::clone);
    software_window.set_size(PhysicalSize::new(760, HEIGHT));

    let window = MainWindow::new().expect("create main window");
    let sample = sample_account();
    let mut short_name_sample = sample.clone();
    short_name_sample.name = "Primary".into();
    window.set_overview_accounts(ModelRc::new(VecModel::from(vec![short_name_sample])));
    window.set_toolbar_has_enabled_accounts(true);
    window.show().expect("show main window");

    // A short title starts at the identity column's left edge instead of centering in it.
    window.window().set_size(PhysicalSize::new(760, HEIGHT));
    let pixels = render(&software_window, 760);
    let title_left_pixels = dark_pixels(&pixels, 760, 108, 155, 168, 178);
    assert!(
        title_left_pixels > 30,
        "left title pixels: {title_left_pixels}"
    );

    window.set_overview_accounts(ModelRc::new(VecModel::from(vec![sample.clone()])));

    for locale_index in 0..=2 {
        window.global::<Strings>().set_locale_index(locale_index);
        for width in [760, 950, 1200] {
            software_window.set_size(PhysicalSize::new(width, HEIGHT));
            window.window().set_size(PhysicalSize::new(width, HEIGHT));
            let pixels = render(&software_window, width);
            let page_inset = if width < 900 { 24 } else { 32 };

            // Toolbar (68px) + page top inset (18px) + heading (30px) + gap (18px).
            let card_top = 134;
            let minimum_light_pixels = width - 2 * page_inset - 65;
            assert!(
                light_pixels_in_row(&pixels, width, card_top + 2, page_inset, width - page_inset)
                    > minimum_light_pixels as usize
            );
            assert!(
                light_pixels_in_row(
                    &pixels,
                    width,
                    card_top + 94,
                    page_inset,
                    width - page_inset
                ) < 40
            );

            // With one card, the right edge remains card surface instead of scrollbar chrome.
            let right_edge = pixel(&pixels, width, width - page_inset - 7, card_top + 46);
            assert!(right_edge.red > 248 && right_edge.green > 248 && right_edge.blue > 248);

            // The 46px provider logo and a non-empty SVG refresh icon reach the renderer.
            assert!(
                non_surface_pixels(
                    &pixels,
                    width,
                    page_inset + 20,
                    card_top + 23,
                    page_inset + 66,
                    card_top + 69
                ) > 1_500
            );
            let refresh_left = width - page_inset - 141;
            assert!(
                dark_pixels(
                    &pixels,
                    width,
                    refresh_left,
                    card_top + 28,
                    refresh_left + 41,
                    card_top + 64
                ) > 8
            );

            // The former progress row is now empty card surface in the single-row layout.
            assert!(
                light_pixels_in_row(
                    &pixels,
                    width,
                    card_top + 76,
                    page_inset + 20,
                    width - page_inset - 20
                ) > (width - 2 * page_inset - 80) as usize
            );

            // Toolbar SVGs are centered in fixed containers, independent of text baselines.
            let refresh_button_left = width - page_inset - 190;
            let (toolbar_top, toolbar_bottom) = dark_vertical_bounds(
                &pixels,
                width,
                refresh_button_left,
                16,
                refresh_button_left + 142,
                52,
            )
            .expect("refresh-all icon and text should render");
            assert!(toolbar_top >= 24 && toolbar_bottom <= 44);
            assert!((33..=35).contains(&((toolbar_top + toolbar_bottom) / 2)));

            let add_center_x = width - page_inset - 18;
            assert!(
                bright_pixels_in_row(&pixels, width, 34, add_center_x - 9, add_center_x + 10) > 5
            );
            let plus_top =
                bright_pixels(&pixels, width, add_center_x - 3, 25, add_center_x + 4, 34);
            let plus_bottom =
                bright_pixels(&pixels, width, add_center_x - 3, 35, add_center_x + 4, 44);
            assert!(plus_top > 5 && plus_bottom > 5);
            assert!(plus_top.abs_diff(plus_bottom) <= 8);
        }
    }

    // A wider card gives the account identity area space before expanding traffic metrics.
    software_window.set_size(PhysicalSize::new(1_040, HEIGHT));
    window.window().set_size(PhysicalSize::new(1_040, HEIGHT));
    let pixels = render(&software_window, 1_040);
    assert!(dark_pixels(&pixels, 1_040, 306, 148, 410, 180) > 20);

    // Multiple cards stay top-aligned and enable the scrollbar only after content overflows.
    window.set_overview_accounts(ModelRc::new(VecModel::from(vec![sample; 4])));
    software_window.set_size(PhysicalSize::new(760, HEIGHT));
    window.window().set_size(PhysicalSize::new(760, HEIGHT));
    let pixels = render(&software_window, 760);
    assert!(light_pixels_in_row(&pixels, 760, 242, 24, 736) > 650);
    assert!(light_pixels_in_row(&pixels, 760, 348, 24, 736) > 650);
    let scrollbar_pixels = non_surface_pixels(&pixels, 760, 726, 150, 735, 410);
    assert!(
        scrollbar_pixels > 80,
        "scrollbar pixels: {scrollbar_pixels}"
    );

    // The empty state stays compact and becomes the only add-account call to action.
    window.set_overview_accounts(ModelRc::new(VecModel::<AccountCardData>::default()));
    let pixels = render(&software_window, 760);
    let empty_card_width = light_pixels_in_row(&pixels, 760, 150, 24, 736);
    assert!(
        (480..=530).contains(&empty_card_width),
        "empty state width: {empty_card_width}"
    );
    assert!(
        (220..300)
            .map(|y| green_pixels_in_row(&pixels, 760, y, 0, 760))
            .max()
            .unwrap_or_default()
            > 120
    );
    assert!(green_pixels_in_row(&pixels, 760, 34, 500, 736) < 5);

    // The window-level overlay clamps tooltips inside the right edge in both placements.
    let tooltip = window.global::<TooltipState>();
    for text in ["First tooltip", "Second tooltip"] {
        tooltip.invoke_request_show(text.into(), 720.0, 16.0, 36.0, 36.0, 0);
        assert!(tooltip.get_pending());
        assert!(!tooltip.get_visible());
        let _ = render(&software_window, 760);
        std::thread::sleep(std::time::Duration::from_millis(420));
        slint::platform::update_timers_and_animations();
        let _ = render(&software_window, 760);
        assert!(tooltip.get_visible(), "tooltip did not reappear for {text}");
        tooltip.invoke_hide();
    }
    tooltip.set_text("Add account tooltip".into());
    tooltip.set_anchor_x(720.0);
    tooltip.set_anchor_y(16.0);
    tooltip.set_anchor_width(36.0);
    tooltip.set_anchor_height(36.0);
    tooltip.set_placement(0);
    tooltip.set_pending(false);
    tooltip.set_visible(true);
    let pixels = render(&software_window, 760);
    assert!(dark_pixels(&pixels, 760, 560, 60, 748, 102) > 500);
    let below_right_margin = dark_pixels(&pixels, 760, 748, 70, 760, 96);
    assert!(
        below_right_margin < 10,
        "below right margin: {below_right_margin}"
    );

    tooltip.set_text("Refresh account tooltip".into());
    tooltip.set_anchor_y(150.0);
    tooltip.set_placement(1);
    let pixels = render(&software_window, 760);
    assert!(dark_pixels(&pixels, 760, 540, 108, 748, 142) > 500);
    let above_right_margin = dark_pixels(&pixels, 760, 748, 112, 760, 138);
    assert!(
        above_right_margin < 10,
        "above right margin: {above_right_margin}"
    );

    tooltip.invoke_hide();
    assert!(!tooltip.get_visible());
    assert!(!tooltip.get_pending());

    // Editor actions remain visible at the minimum height, even with test results and scrolling.
    window.set_current_page(3);
    window.set_editor_test_status("Connection succeeded".into());
    window.set_editor_test_total("100.00 GB".into());
    window.set_editor_test_used("27.35 GB".into());
    window.set_editor_test_remaining("72.65 GB".into());
    for locale_index in 0..=2 {
        window.global::<Strings>().set_locale_index(locale_index);
        for width in [760, 1_200] {
            software_window.set_size(PhysicalSize::new(width, HEIGHT));
            window.window().set_size(PhysicalSize::new(width, HEIGHT));
            let pixels = render(&software_window, width);
            let primary_button_row = (430..470)
                .map(|y| green_pixels_in_row(&pixels, width, y, 0, width))
                .max()
                .unwrap_or_default();
            assert!(
                primary_button_row > 80,
                "fixed editor save button width: {primary_button_row} at {width}px"
            );
        }
    }
    let pixels = render(&software_window, 1_200);
    // The URL field shares the form's 160px content edge at 1200px and keeps enough
    // vertical border to represent a 36px rounded control instead of a padded 20px row.
    let query_url_left_edge = non_surface_pixels(&pixels, 1_200, 160, 330, 161, 380);
    assert!(
        query_url_left_edge >= 18,
        "aligned query URL edge height: {query_url_left_edge}"
    );
    software_window
        .window()
        .dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(380.0, 280.0),
            delta_x: 0.0,
            delta_y: -2_000.0,
        });
    let pixels = render(&software_window, 1_200);
    assert!(
        (430..470)
            .map(|y| green_pixels_in_row(&pixels, 1_200, y, 0, 1_200))
            .max()
            .unwrap_or_default()
            > 80
    );

    // Details stay bounded on wide windows and the progress fill represents remaining traffic.
    window.set_details_account(sample_account());
    window.set_details_has_account(true);
    window.set_current_page(2);
    for locale_index in 0..=2 {
        window.global::<Strings>().set_locale_index(locale_index);
        for width in [760, 950, 1200, 1600] {
            software_window.set_size(PhysicalSize::new(width, HEIGHT));
            window.window().set_size(PhysicalSize::new(width, HEIGHT));
            let pixels = render(&software_window, width);
            let page_inset = if width < 900 { 24 } else { 32 };
            let content_width = (width - 2 * page_inset).min(1_240);
            let content_left = (width - content_width) / 2;

            let (surface_y, detail_surface) = (180..450)
                .map(|y| {
                    (
                        y,
                        light_pixels_in_row(
                            &pixels,
                            width,
                            y,
                            content_left,
                            content_left + content_width,
                        ),
                    )
                })
                .max_by_key(|(_, count)| *count)
                .unwrap_or_default();
            assert!(
                detail_surface > (content_width - 90) as usize,
                "details surface width: {detail_surface} at {width}px"
            );
            if width == 1_600 {
                let outside = pixel(&pixels, width, content_left - 12, surface_y);
                assert!(outside.red < 249 || outside.green < 249 || outside.blue < 249);
            }

            let widest_green_row = (180..450)
                .map(|y| {
                    green_pixels_in_row(
                        &pixels,
                        width,
                        y,
                        content_left + 20,
                        content_left + content_width - 20,
                    )
                })
                .max()
                .unwrap_or_default();
            assert!(
                widest_green_row > (content_width / 2) as usize,
                "remaining progress width: {widest_green_row} at {width}px"
            );
            assert!(
                widest_green_row < (content_width * 4 / 5) as usize,
                "remaining progress width: {widest_green_row} at {width}px"
            );
        }
    }

    // Settings controls stay compact and centered for every acceptance width and locale.
    window.set_current_page(1);
    window.set_status_message("Account updated".into());
    window.set_settings_error_message("".into());
    for locale_index in 0..=2 {
        window.global::<Strings>().set_locale_index(locale_index);
        for width in [760, 950, 1200] {
            software_window.set_size(PhysicalSize::new(width, HEIGHT));
            window.window().set_size(PhysicalSize::new(width, HEIGHT));
            let pixels = render(&software_window, width);
            let page_inset = if width < 900 { 24 } else { 32 };
            let section_right = width - page_inset;
            let input_left = section_right - 22 - 140;

            let section_rows: Vec<_> = (130..160)
                .map(|y| {
                    (
                        y,
                        light_pixels_in_row(&pixels, width, y, page_inset + 2, section_right - 2),
                    )
                })
                .collect();
            assert!(
                section_rows
                    .iter()
                    .any(|(_, count)| { *count > (section_right - page_inset - 20) as usize }),
                "section rows: {section_rows:?}"
            );
            let compact_control =
                non_surface_pixels(&pixels, width, input_left, 258, input_left + 84, 294);
            let row_padding =
                non_surface_pixels(&pixels, width, input_left, 242, input_left + 84, 256);
            assert!(
                compact_control > 200,
                "compact control: {compact_control}; row padding: {row_padding}"
            );
            assert!(row_padding < 20, "row padding: {row_padding}");
        }
    }

    // Save failures use the header feedback area; unrelated global status does not occupy a row.
    software_window.set_size(PhysicalSize::new(760, HEIGHT));
    window.window().set_size(PhysicalSize::new(760, HEIGHT));
    window.set_settings_error_message("Settings save failed".into());
    let pixels = render(&software_window, 760);
    assert!(red_pixels(&pixels, 760, 400, 86, 736, 124) > 10);

    // A large wheel delta reaches the final Startup card and leaves its bottom padding visible.
    window.set_settings_error_message("".into());
    software_window
        .window()
        .dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(380.0, 300.0),
            delta_x: 0.0,
            delta_y: -2_000.0,
        });
    let pixels = render(&software_window, 760);
    assert!(light_pixels_in_row(&pixels, 760, 450, 26, 734) > 650);
    assert!(light_pixels_in_row(&pixels, 760, 470, 26, 734) < 50);
}

fn sample_account() -> AccountCardData {
    AccountCardData {
        id: "12345678-1234-4234-8234-123456789abc".into(),
        name: "Just My Socks primary subscription".into(),
        provider_name: "Just My Socks".into(),
        status_text: "Available".into(),
        status_kind: 0,
        remaining_text: "72.65 GB".into(),
        total_text: "100.00 GB".into(),
        used_text: "27.35 GB".into(),
        usage_percent_text: "27.35%".into(),
        remaining_percent_text: "72.65%".into(),
        usage_ratio: 0.2735,
        remaining_ratio: 0.7265,
        estimated_reset_text: "2026-08-06".into(),
        last_updated_text: "3 minutes ago".into(),
        last_updated_full_text: "2026-07-20 10:00".into(),
        recent_error_text: "-".into(),
        has_snapshot: true,
        has_valid_usage: true,
        enabled: true,
        ..Default::default()
    }
}

fn render(window: &Rc<MinimalSoftwareWindow>, width: u32) -> Vec<RgbPixel> {
    let mut pixels = vec![RgbPixel::default(); (width * HEIGHT) as usize];
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        renderer.render(&mut pixels, width as usize);
    });
    pixels
}

fn pixel(pixels: &[RgbPixel], width: u32, x: u32, y: u32) -> RgbPixel {
    pixels[(y * width + x) as usize]
}

fn light_pixels_in_row(pixels: &[RgbPixel], width: u32, y: u32, start_x: u32, end_x: u32) -> usize {
    (start_x..end_x)
        .map(|x| pixel(pixels, width, x, y))
        .filter(|pixel| pixel.red > 248 && pixel.green > 248 && pixel.blue > 248)
        .count()
}

fn bright_pixels_in_row(
    pixels: &[RgbPixel],
    width: u32,
    y: u32,
    start_x: u32,
    end_x: u32,
) -> usize {
    (start_x..end_x)
        .map(|x| pixel(pixels, width, x, y))
        .filter(|pixel| pixel.red > 180 && pixel.green > 180 && pixel.blue > 180)
        .count()
}

fn green_pixels_in_row(pixels: &[RgbPixel], width: u32, y: u32, start_x: u32, end_x: u32) -> usize {
    (start_x..end_x)
        .map(|x| pixel(pixels, width, x, y))
        .filter(|pixel| {
            u16::from(pixel.green) > u16::from(pixel.red) + 30
                && u16::from(pixel.green) > u16::from(pixel.blue) + 10
        })
        .count()
}

fn bright_pixels(
    pixels: &[RgbPixel],
    width: u32,
    start_x: u32,
    start_y: u32,
    end_x: u32,
    end_y: u32,
) -> usize {
    region(pixels, width, start_x, start_y, end_x, end_y)
        .filter(|pixel| pixel.red > 180 && pixel.green > 180 && pixel.blue > 180)
        .count()
}

fn dark_vertical_bounds(
    pixels: &[RgbPixel],
    width: u32,
    start_x: u32,
    start_y: u32,
    end_x: u32,
    end_y: u32,
) -> Option<(u32, u32)> {
    let mut rows = (start_y..end_y).filter(|y| {
        (start_x..end_x)
            .map(|x| pixel(pixels, width, x, *y))
            .any(|pixel| pixel.red < 120 && pixel.green < 120 && pixel.blue < 120)
    });
    let first = rows.next()?;
    Some((first, rows.next_back().unwrap_or(first)))
}

fn non_surface_pixels(
    pixels: &[RgbPixel],
    width: u32,
    start_x: u32,
    start_y: u32,
    end_x: u32,
    end_y: u32,
) -> usize {
    region(pixels, width, start_x, start_y, end_x, end_y)
        .filter(|pixel| pixel.red < 245 || pixel.green < 245 || pixel.blue < 245)
        .count()
}

fn dark_pixels(
    pixels: &[RgbPixel],
    width: u32,
    start_x: u32,
    start_y: u32,
    end_x: u32,
    end_y: u32,
) -> usize {
    region(pixels, width, start_x, start_y, end_x, end_y)
        .filter(|pixel| pixel.red < 120 && pixel.green < 120 && pixel.blue < 120)
        .count()
}

fn red_pixels(
    pixels: &[RgbPixel],
    width: u32,
    start_x: u32,
    start_y: u32,
    end_x: u32,
    end_y: u32,
) -> usize {
    region(pixels, width, start_x, start_y, end_x, end_y)
        .filter(|pixel| {
            pixel.red > 120
                && u16::from(pixel.red) > u16::from(pixel.green) + 35
                && u16::from(pixel.red) > u16::from(pixel.blue) + 35
        })
        .count()
}

fn region(
    pixels: &[RgbPixel],
    width: u32,
    start_x: u32,
    start_y: u32,
    end_x: u32,
    end_y: u32,
) -> impl Iterator<Item = RgbPixel> + '_ {
    (start_y..end_y).flat_map(move |y| (start_x..end_x).map(move |x| pixel(pixels, width, x, y)))
}
