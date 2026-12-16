//! Startup splash overlay shown while the map and session initialize.

use std::time::Instant;

use egui::{
    Align2, Area, CornerRadius, FontId, Id, Order, Pos2, Rect, RichText, Sense, UiBuilder, vec2,
};

use crate::i18n::{self, Key};
use crate::theme::{self, ThemeColors};

pub const SPLASH_MIN_SECS: f32 = 1.2;
pub const SPLASH_REDUCED_MIN_SECS: f32 = 0.4;
pub const SPLASH_MAX_SECS: f32 = 3.0;
pub const SPLASH_LOGO_IN_SECS: f32 = 0.40;
pub const SPLASH_FADEOUT_SECS: f32 = 0.25;

const LUNAR_MARK_ASPECT: f32 = 1012.0 / 1043.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplashFrame {
    pub logo_scale: f32,
    pub logo_alpha: f32,
    pub splash_alpha: f32,
    pub elapsed_s: f32,
}

#[derive(Debug, Clone)]
pub struct SplashState {
    started_at: Instant,
    map_frame_drawn: bool,
    fade_out_started_at: Option<f32>,
    finished: bool,
    first_frame_seen: bool,
}

impl SplashState {
    pub fn new(skip: bool) -> Self {
        Self {
            started_at: Instant::now(),
            map_frame_drawn: false,
            fade_out_started_at: None,
            finished: skip,
            first_frame_seen: false,
        }
    }

    pub fn mark_map_frame_drawn(&mut self) {
        self.map_frame_drawn = true;
    }

    #[allow(dead_code)]
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Advances splash state for `elapsed_s` seconds since startup.
    /// Returns `None` once the splash has completed.
    pub fn advance(&mut self, elapsed_s: f32, reduce_motion: bool) -> Option<SplashFrame> {
        if self.finished {
            return None;
        }

        let elapsed = if elapsed_s.is_finite() && elapsed_s > 0.0 {
            elapsed_s
        } else {
            0.0
        };

        let min_secs = if reduce_motion {
            SPLASH_REDUCED_MIN_SECS
        } else {
            SPLASH_MIN_SECS
        };
        let fadeout_secs = if reduce_motion {
            0.0
        } else {
            SPLASH_FADEOUT_SECS
        };
        let max_fade_start = (SPLASH_MAX_SECS - fadeout_secs).max(min_secs);

        if self.fade_out_started_at.is_none()
            && ((self.map_frame_drawn && elapsed >= min_secs) || elapsed >= max_fade_start)
        {
            if reduce_motion {
                self.finished = true;
                return None;
            }
            let start_t = if elapsed >= max_fade_start {
                max_fade_start
            } else {
                elapsed
            };
            self.fade_out_started_at = Some(start_t);
        }

        let splash_alpha = if let Some(t0) = self.fade_out_started_at {
            let dt = (elapsed - t0).max(0.0);
            if dt >= fadeout_secs {
                self.finished = true;
                return None;
            }
            (1.0 - dt / fadeout_secs).clamp(0.0, 1.0)
        } else {
            1.0
        };

        let (logo_scale, logo_alpha) = if reduce_motion {
            (1.0, 1.0)
        } else {
            let t = (elapsed / SPLASH_LOGO_IN_SECS).clamp(0.0, 1.0);
            let eased = theme::ease_out_cubic(t);
            (0.9 + 0.1 * eased, eased)
        };

        Some(SplashFrame {
            logo_scale,
            logo_alpha,
            splash_alpha,
            elapsed_s: elapsed,
        })
    }

    pub fn status_text(&self, elapsed_s: f32, is_connecting: bool) -> &'static str {
        if elapsed_s < 0.40 && !self.map_frame_drawn {
            i18n::t(Key::SplashSettingsLoaded)
        } else if !self.map_frame_drawn {
            i18n::t(Key::SplashPreparingMap)
        } else if elapsed_s < 0.45 {
            i18n::t(Key::SplashSettingsLoaded)
        } else if elapsed_s < 0.90 {
            i18n::t(Key::SplashPreparingMap)
        } else if is_connecting {
            i18n::t(Key::SplashConnectingVehicle)
        } else {
            i18n::t(Key::SplashReady)
        }
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        colors: &ThemeColors,
        reduce_motion: bool,
        is_connecting: bool,
    ) {
        if self.finished {
            return;
        }

        // Count from the first frame actually shown: window creation can take a second and
        // would otherwise eat the whole splash.
        if !self.first_frame_seen {
            self.first_frame_seen = true;
            self.started_at = Instant::now();
        }
        let elapsed = self.started_at.elapsed().as_secs_f32();
        let Some(frame) = self.advance(elapsed, reduce_motion) else {
            return;
        };

        ctx.request_repaint();

        let screen_rect = ctx.content_rect();
        if !screen_rect.is_positive() {
            return;
        }

        let status = self.status_text(frame.elapsed_s, is_connecting);
        let is_dark = colors.bg.r() < 128;

        Area::new(Id::new("startup_splash_overlay"))
            .order(Order::Foreground)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen_rect);
                ui.allocate_rect(screen_rect, Sense::click_and_drag());
                ui.multiply_opacity(frame.splash_alpha);

                ui.painter()
                    .rect_filled(screen_rect, CornerRadius::ZERO, colors.bg);

                let block_w = 260.0_f32.min((screen_rect.width() - 32.0).max(140.0));
                let block_h = 190.0_f32;
                let block_rect =
                    Rect::from_center_size(screen_rect.center(), vec2(block_w, block_h));

                ui.scope_builder(UiBuilder::new().max_rect(block_rect), |ui| {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                        // Logo slot keeps vertical layout steady while logo scales 0.9 -> 1.0
                        let logo_slot_h = 72.0_f32;
                        let logo_slot_w = logo_slot_h * LUNAR_MARK_ASPECT;
                        let (slot_rect, _) =
                            ui.allocate_exact_size(vec2(logo_slot_w, logo_slot_h), Sense::hover());

                        let draw_h = logo_slot_h * frame.logo_scale;
                        let draw_w = logo_slot_w * frame.logo_scale;
                        let draw_rect =
                            Rect::from_center_size(slot_rect.center(), vec2(draw_w, draw_h));

                        ui.scope(|ui| {
                            ui.multiply_opacity(frame.logo_alpha);
                            let img = if is_dark {
                                egui::Image::new(egui::include_image!(
                                    "../../assets/brand/lunar-uav-ikon-beyaz.svg"
                                ))
                            } else {
                                egui::Image::new(egui::include_image!(
                                    "../../assets/brand/lunar-uav-ikon-siyah.svg"
                                ))
                            };
                            img.fit_to_exact_size(draw_rect.size())
                                .paint_at(ui, draw_rect);
                        });

                        ui.add_space(16.0);
                        ui.label(
                            RichText::new("Lunar GCS")
                                .font(FontId::new(22.0, theme::semibold()))
                                .color(colors.fg),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(i18n::splash_version(env!("CARGO_PKG_VERSION")))
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );

                        ui.add_space(20.0);
                        let track_w = 200.0_f32.min(block_w);
                        let (track_rect, _) =
                            ui.allocate_exact_size(vec2(track_w, 3.0), Sense::hover());
                        if ui.is_rect_visible(track_rect) {
                            let painter = ui.painter();
                            painter.rect_filled(track_rect, CornerRadius::same(2), colors.surface2);
                            if reduce_motion {
                                let bar_w = track_w * 0.45;
                                let bar_rect = Rect::from_center_size(
                                    track_rect.center(),
                                    vec2(bar_w, track_rect.height()),
                                );
                                painter.rect_filled(
                                    bar_rect,
                                    CornerRadius::same(2),
                                    colors.accent.gamma_multiply(0.75),
                                );
                            } else {
                                let bar_w = track_w * 0.35;
                                let travel = (track_w - bar_w).max(0.0);
                                let phase = 0.5
                                    - 0.5 * (frame.elapsed_s * std::f32::consts::TAU / 1.15).cos();
                                let bar_rect = Rect::from_min_size(
                                    Pos2::new(track_rect.min.x + travel * phase, track_rect.min.y),
                                    vec2(bar_w, track_rect.height()),
                                );
                                painter.rect_filled(bar_rect, CornerRadius::same(2), colors.accent);
                            }
                        }

                        ui.add_space(10.0);
                        ui.painter().text(
                            Pos2::new(ui.max_rect().center().x, ui.cursor().min.y + 8.0),
                            Align2::CENTER_CENTER,
                            status,
                            theme::font_meta(),
                            colors.fg_muted,
                        );
                    });
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_splash_skip_finishes_immediately() {
        let mut s = SplashState::new(true);
        assert!(s.is_finished());
        assert!(s.advance(0.0, false).is_none());
    }

    #[test]
    fn test_splash_waits_for_min_time_and_map_then_fades_out() {
        let mut s = SplashState::new(false);
        assert!(!s.is_finished());

        // Map ready early, but below minimum 1.2s
        s.mark_map_frame_drawn();
        let f0 = s.advance(0.0, false).expect("visible at t=0");
        assert!((f0.logo_scale - 0.9).abs() < 1e-4);
        assert!((f0.logo_alpha - 0.0).abs() < 1e-4);
        assert!((f0.splash_alpha - 1.0).abs() < 1e-4);

        let f_mid = s.advance(0.6, false).expect("still visible before 1.2s");
        assert!((f_mid.logo_scale - 1.0).abs() < 1e-4);
        assert!((f_mid.splash_alpha - 1.0).abs() < 1e-4);

        // At 1.2s with map ready, fade-out begins
        let f_fade_start = s.advance(1.2, false).expect("starts fading at 1.2s");
        assert!((f_fade_start.splash_alpha - 1.0).abs() < 1e-4);

        let f_fade_mid = s.advance(1.325, false).expect("halfway through 250ms fade");
        assert!((f_fade_mid.splash_alpha - 0.5).abs() < 1e-3);

        // After 250ms fade-out (1.45s), splash finishes
        assert!(s.advance(1.45, false).is_none());
        assert!(s.is_finished());
    }

    #[test]
    fn test_splash_max_duration_caps_at_3s_without_map() {
        let mut s = SplashState::new(false);
        assert!(s.advance(2.5, false).is_some());
        let f = s.advance(2.875, false).expect("fading out before 3s");
        assert!(f.splash_alpha > 0.0 && f.splash_alpha < 1.0);
        assert!(s.advance(3.0, false).is_none());
        assert!(s.is_finished());
    }

    #[test]
    fn test_splash_reduce_motion_has_no_scale_fade_and_0_4s_min() {
        let mut s = SplashState::new(false);
        s.mark_map_frame_drawn();

        let f = s.advance(0.1, true).expect("visible before 0.4s");
        assert_eq!(f.logo_scale, 1.0);
        assert_eq!(f.logo_alpha, 1.0);
        assert_eq!(f.splash_alpha, 1.0);

        assert!(s.advance(0.4, true).is_none());
        assert!(s.is_finished());
    }

    #[test]
    fn test_splash_status_steps_reflect_real_state() {
        let mut s = SplashState::new(false);
        assert_eq!(
            s.status_text(0.1, false),
            i18n::t(Key::SplashSettingsLoaded)
        );
        assert_eq!(s.status_text(0.6, false), i18n::t(Key::SplashPreparingMap));

        s.mark_map_frame_drawn();
        assert_eq!(
            s.status_text(1.0, true),
            i18n::t(Key::SplashConnectingVehicle)
        );
        assert_eq!(s.status_text(1.0, false), i18n::t(Key::SplashReady));
    }
}
