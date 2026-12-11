//! Sidebar navigation and account controls.

use egui::{Align, Align2, CornerRadius, Layout, Rect, Sense, UiBuilder, vec2};

use super::widgets;
use crate::app::App;
use crate::model::{Action, Availability, Section};
use crate::theme::{self, Icon};

pub fn show(app: &mut App, ui: &mut egui::Ui, header: Rect, tabs: [Rect; 4], footer: Rect) {
    let p = app.palette;
    widgets::window_drag(ui, header, "sidebar-drag");
    let mut bar = ui.new_child(
        UiBuilder::new()
            .max_rect(header.shrink2(vec2(12., 0.)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let inset = super::header_inset(ui.ctx(), bar.max_rect().left());
    bar.add_space(inset);
    bar.spacing_mut().item_spacing.x = 5.;
    if bar.available_width() > 152. {
        bar.add(
            egui::Image::new(egui::include_image!("../../packaging/icons/wren.svg"))
                .fit_to_exact_size(vec2(30., 30.))
                .alt_text("Wren"),
        );
    }
    if bar.available_width() > 120. {
        bar.label(
            egui::RichText::new("Wren")
                .font(theme::bold(18.))
                .color(p.text),
        );
    }
    bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if app.section == Section::Chats {
            let new = widgets::icon_button(ui, &p, Icon::Compose, "New chat (⌘N)");
            widgets::on_click(&new, &mut app.actions, Action::OpenNewChat);
        }
        let refresh = widgets::icon_button(ui, &p, Icon::Refresh, "Refresh (⌘R)");
        widgets::on_click(&refresh, &mut app.actions, Action::Refresh);
        if !app.loading.is_empty() && ui.available_width() > 18. {
            widgets::loading(ui, p.dim, 14.);
        }
    });
    for (index, (section, rect)) in Section::ALL.into_iter().zip(tabs).enumerate() {
        let response = ui.interact(rect, ui.id().with(("navigation", index)), Sense::click());
        let active = section == app.section;
        let icon = match section {
            Section::Chats => Icon::Chat,
            Section::Teams => Icon::Teams,
            Section::Calendar => Icon::Calendar,
            Section::Calls => Icon::Phone,
        };
        let tint = if active || response.hovered() {
            p.text
        } else {
            p.secondary
        };
        if active || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(
                rect.shrink2(vec2(2., 0.)),
                theme::RADIUS,
                if active {
                    p.surface_active
                } else {
                    p.surface_hover
                },
            );
        }
        let icon_rect = Rect::from_center_size(rect.center_top() + vec2(0., 15.), vec2(18., 18.));
        icon.image(tint, 18.).paint_at(ui, icon_rect);
        ui.painter().text(
            rect.center_bottom() - vec2(0., 12.),
            Align2::CENTER_CENTER,
            section.label(),
            theme::medium(11.),
            tint,
        );
        if section == Section::Chats {
            let count = app.unread_chats();
            if count > 0 {
                widgets::badge(ui, &p, icon_rect.right_top() + vec2(3., 1.), count);
            }
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                active,
                section.label(),
            )
        });
        widgets::on_click(&response, &mut app.actions, Action::Navigate(section));
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{} (⌘{})", section.label(), index + 1));
    }

    ui.painter().hline(
        footer.x_range(),
        footer.top(),
        egui::Stroke::new(1., p.outline),
    );
    let mut bottom = ui.new_child(
        UiBuilder::new()
            .max_rect(footer.shrink2(vec2(16., 0.)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let name = app
        .profile
        .as_ref()
        .map_or("You", |p| p.display_name.as_str());
    let me = app.me();
    let avatar = widgets::avatar(
        &mut bottom,
        app,
        (!me.is_empty()).then_some(me),
        name,
        32.,
        true,
    );
    if app.other_unread() > 0 {
        ui.painter()
            .circle_filled(avatar.rect.right_top() + vec2(-3., 3.), 4.5, p.accent);
    }
    let status = if app.demo {
        "Demo account".to_owned()
    } else {
        app.my_presence
            .as_ref()
            .or_else(|| app.presence.get(me))
            .map(|p| p.describe())
            .unwrap_or_else(|| "Accounts and status".into())
    };
    let width = bottom.available_width() - 42.;
    for (y, text, font, color) in [
        (-10., name, theme::semibold(13.), p.text),
        (8., &status, theme::regular(12.), p.secondary),
    ] {
        let galley = super::chat_list::elided(ui, text, font, color, width);
        ui.painter().galley(
            avatar.rect.right_center() + vec2(10., y - galley.size().y / 2.),
            galley,
            color,
        );
    }
    let info = Rect::from_min_size(avatar.rect.right_top(), vec2(width, 32.));
    let account = avatar
        .union(ui.interact(info, ui.id().with("account-name"), Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Accounts and status");
    if std::mem::take(&mut app.open_account_menu) {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&account));
    }
    account_menu(app, &account);
    bottom.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let settings = widgets::icon_button(ui, &p, Icon::Settings, "Settings (⌘,)");
        widgets::on_click(&settings, &mut app.actions, Action::OpenSettings);
    });
}

/// The avatar's menu: accounts, availability, status message, settings.
fn account_menu(app: &mut App, avatar: &egui::Response) {
    let palette = app.palette;
    let mut actions = Vec::new();
    egui::Popup::menu(avatar)
        .align(egui::RectAlign::TOP_START)
        .gap(8.0)
        .width(280.0)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // Accounts.
            for (index, account) in app.accounts.iter().enumerate() {
                let active = index == app.active;
                let (rect, response) = ui.allocate_exact_size(vec2(268.0, 46.0), Sense::click());
                if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(8), palette.surface_hover);
                }
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(vec2(8.0, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                let label = account.label();
                let me = account.me().to_owned();
                // Avatars draw from the shown account's photos; others use
                // initials.
                widgets::avatar(
                    &mut child,
                    app,
                    if active {
                        Some(me.as_str()).filter(|m| !m.is_empty())
                    } else {
                        None
                    },
                    &label,
                    30.0,
                    active,
                );
                child.add_space(8.0);
                child.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        egui::RichText::new(&label)
                            .font(theme::semibold(13.0))
                            .color(palette.text),
                    );
                    let detail = match &account.auth {
                        crate::backend::AuthStatus::SignedIn { username, .. } => username.clone(),
                        crate::backend::AuthStatus::Expired { .. } => "Sign in again".into(),
                        _ => "Signing in…".into(),
                    };
                    ui.label(
                        egui::RichText::new(detail)
                            .font(theme::regular(11.0))
                            .color(palette.dim),
                    );
                });
                child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if active {
                        theme::icon(ui, Icon::Check, 16.0, palette.accent);
                    } else if account.unread_chats() > 0 {
                        ui.label(
                            egui::RichText::new(account.unread_chats().to_string())
                                .font(theme::bold(11.0))
                                .color(palette.accent),
                        );
                    }
                });
                if response.clicked() && !active {
                    actions.push(Action::SwitchAccount(index));
                    ui.close();
                }
            }
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("+  Add account").color(palette.text))
                        .frame(false),
                )
                .clicked()
            {
                actions.push(Action::AddAccount);
                ui.close();
            }
            ui.separator();
            // Availability.
            let current = app.my_presence.as_ref().map(|p| p.availability);
            for (availability, label) in [
                (Some(Availability::Available), "Available"),
                (Some(Availability::Busy), "Busy"),
                (Some(Availability::DoNotDisturb), "Do not disturb"),
                (Some(Availability::BeRightBack), "Be right back"),
                (Some(Availability::Away), "Appear away"),
                (Some(Availability::Offline), "Appear offline"),
                (None, "Reset status"),
            ] {
                let (rect, response) = ui.allocate_exact_size(vec2(268.0, 28.0), Sense::click());
                if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), palette.surface_hover);
                }
                let dot = egui::pos2(rect.left() + 16.0, rect.center().y);
                match availability {
                    Some(availability) => {
                        ui.painter()
                            .circle_filled(dot, 5.0, palette.presence(availability));
                    }
                    None => {
                        Icon::Refresh.image(palette.dim, 12.0).paint_at(
                            ui,
                            egui::Rect::from_center_size(dot, egui::Vec2::splat(12.0)),
                        );
                    }
                }
                ui.painter().text(
                    egui::pos2(rect.left() + 32.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    theme::regular(13.0),
                    palette.text,
                );
                if availability.is_some() && availability == current {
                    Icon::Check.image(palette.accent, 14.0).paint_at(
                        ui,
                        egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            egui::Vec2::splat(14.0),
                        ),
                    );
                }
                if response.clicked() {
                    actions.push(Action::SetAvailability(availability));
                    ui.close();
                }
            }
            let message = app
                .my_presence
                .as_ref()
                .and_then(|p| p.status_message.clone())
                .unwrap_or_else(|| "Set a status message".into());
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(format!("✎  {}", crate::html::truncate(&message, 34)))
                            .color(palette.secondary),
                    )
                    .frame(false),
                )
                .clicked()
            {
                actions.push(Action::OpenStatusMessage);
                ui.close();
            }
            ui.separator();
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("Settings…").color(palette.text))
                        .frame(false),
                )
                .clicked()
            {
                actions.push(Action::OpenSettings);
                ui.close();
            }
        });
    app.actions.extend(actions);
}
