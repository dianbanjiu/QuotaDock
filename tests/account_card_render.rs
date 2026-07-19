use std::rc::Rc;

use quota_dock::app::{AccountCardData, MainWindow, Strings, TooltipState};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType, TargetPixel,
};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, ModelRc, PhysicalSize, VecModel};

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
fn account_card_renders_at_all_acceptance_widths_without_clipping_or_scrollbar() {
    slint::platform::set_platform(Box::new(TestPlatform)).expect("install software platform");
    let software_window = SOFTWARE_WINDOW.with(Rc::clone);
    software_window.set_size(PhysicalSize::new(760, HEIGHT));

    let window = MainWindow::new().expect("create main window");
    let sample = sample_account();
    window.set_overview_accounts(ModelRc::new(VecModel::from(vec![sample.clone()])));
    window.show().expect("show main window");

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
                    card_top + 126,
                    page_inset,
                    width - page_inset
                ) < 40
            );

            // With one card, the right edge remains card surface instead of scrollbar chrome.
            let right_edge = pixel(&pixels, width, width - page_inset - 7, card_top + 62);
            assert!(right_edge.red > 248 && right_edge.green > 248 && right_edge.blue > 248);

            // A colored progress segment and non-empty SVG refresh icon reach the renderer.
            assert!(
                non_surface_pixels(&pixels, width, page_inset + 18, 224, page_inset + 156, 233)
                    > 40
            );
            let refresh_left = width - page_inset - 141;
            assert!(dark_pixels(&pixels, width, refresh_left, 150, refresh_left + 41, 184) > 8);
        }
    }

    // Multiple cards stay top-aligned and enable the scrollbar only after content overflows.
    window.set_overview_accounts(ModelRc::new(VecModel::from(vec![sample; 4])));
    software_window.set_size(PhysicalSize::new(760, HEIGHT));
    window.window().set_size(PhysicalSize::new(760, HEIGHT));
    let pixels = render(&software_window, 760);
    assert!(light_pixels_in_row(&pixels, 760, 274, 24, 736) > 650);
    assert!(light_pixels_in_row(&pixels, 760, 412, 24, 736) > 650);
    let scrollbar_pixels = non_surface_pixels(&pixels, 760, 726, 150, 735, 345);
    assert!(
        scrollbar_pixels > 80,
        "scrollbar pixels: {scrollbar_pixels}"
    );

    // The window-level overlay clamps tooltips inside the right edge in both placements.
    let tooltip = window.global::<TooltipState>();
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
