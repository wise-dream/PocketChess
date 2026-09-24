//! First run: name + server, or restore a profile with its key.

use super::widgets::{self, Kind};
use crate::app::PocketApp;
use crate::i18n::{Lang, T};
use crate::theme::{FS_SMALL, R_CARD, SP_L, SP_M, SP_S, palette};
use egui::{Align2, CornerRadius, Ui, vec2};
use egui_phosphor::regular as ph;

pub fn show(app: &mut PocketApp, ui: &mut Ui) {
    let p = palette(ui.ctx());
    let full = ui.max_rect();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (full.width() - 2.0 * SP_M).min(380.0);
            let side = ((full.width() - w) / 2.0).max(SP_M);
            let top = ((full.height() - 470.0) / 2.0).clamp(SP_M, 120.0);
            ui.add_space(top);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    // Language switch in the corner of the form.
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(r, CornerRadius::same(R_CARD), p.accent);
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            ph::HORSE,
                            crate::theme::icon_font(24.0),
                            p.on_accent,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut l = app.settings.language;
                            if widgets::segmented(
                                ui,
                                &mut l,
                                &[(Lang::En, "EN"), (Lang::Ru, "RU")],
                                96.0,
                            ) {
                                app.settings.language = l;
                                app.mark_settings_dirty();
                            }
                        });
                    });
                    ui.add_space(SP_M);
                    widgets::heading(ui, app.t(T::WelcomeTitle));
                    ui.add_space(4.0);
                    widgets::muted(ui, app.t(T::WelcomeText));
                    ui.add_space(SP_L);

                    let restore = app.ui.onboarding.restore;
                    let mut submit = false;
                    if restore {
                        widgets::section(ui, app.t(T::ProfileKey));
                        let r = widgets::text_input(
                            ui,
                            &mut app.ui.onboarding.key,
                            "XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XX",
                            w,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.label(
                            egui::RichText::new(app.t(T::ProfileKeyHint))
                                .size(FS_SMALL)
                                .color(p.muted),
                        );
                    } else {
                        widgets::section(ui, app.t(T::YourName));
                        let hint = app.t(T::YourName);
                        let r = widgets::text_input(ui, &mut app.ui.onboarding.name, hint, w);
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    }
                    ui.add_space(SP_S);
                    widgets::section(ui, app.t(T::ServerAddress));
                    let hint = app.t(T::ServerHint);
                    let r = widgets::text_input(ui, &mut app.ui.onboarding.server, hint, w);
                    submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.label(
                        egui::RichText::new(app.t(T::ServerHint))
                            .size(FS_SMALL)
                            .color(p.muted),
                    );

                    if let Some(e) = app.ui.onboarding.error.clone() {
                        ui.add_space(SP_S);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(ph::WARNING_CIRCLE)
                                    .font(crate::theme::icon_font(15.0))
                                    .color(p.danger),
                            );
                            ui.label(egui::RichText::new(e).color(p.danger));
                        });
                    }
                    ui.add_space(SP_M);
                    if widgets::button_ex(
                        ui,
                        Kind::Primary,
                        None,
                        app.t(T::Continue),
                        Some(w),
                        true,
                    )
                    .clicked()
                        || submit
                    {
                        app.complete_onboarding();
                    }
                    ui.add_space(SP_S);
                    let alt = if restore {
                        app.t(T::NewProfile)
                    } else {
                        app.t(T::RestoreProfile)
                    };
                    if widgets::button_ex(
                        ui,
                        Kind::Ghost,
                        Some(if restore { ph::USER_PLUS } else { ph::KEY }),
                        alt,
                        Some(w),
                        true,
                    )
                    .clicked()
                    {
                        app.ui.onboarding.restore = !restore;
                        app.ui.onboarding.error = None;
                    }
                });
            });
        });
}
