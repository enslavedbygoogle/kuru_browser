//! Two-column categorized dark Settings (`about:settings`) with real backend bindings.

use crate::state::{AppState, Message, SettingsCategory};
use crate::styles::{self, color};
use iced::widget::{button, column, container, row, scrollable, space, text, text_input, toggler};
use iced::{Alignment, Element, Length};
use kuru_core::config::ScriptletKind;
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

fn category_btn<'a>(
    state: &'a AppState,
    label: &'static str,
    cat: SettingsCategory,
) -> Element<'a, Message> {
    let active = state.settings_category == cat;
    button(
        text(label).size(13).color(color(if active {
            COLOR_ACCENT_PRIMARY
        } else {
            COLOR_TEXT_SECONDARY
        })),
    )
    .on_press(Message::SelectSettingsCategory(cat))
    .style(styles::ghost_button)
    .padding([7, 12])
    .width(Length::Fill)
    .into()
}

fn toggle_row<'a>(
    title: &'static str,
    subtitle: &'static str,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    container(
        row![
            column![
                text(title).size(13).color(color(COLOR_TEXT_PRIMARY)),
                text(subtitle).size(11).color(color(COLOR_TEXT_MUTED)),
            ]
            .spacing(2)
            .width(Length::Fill),
            toggler(value).on_toggle(on_toggle).style(styles::dark_toggler),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(12)
    .style(styles::elevated_card)
    .into()
}

fn choice_btn<'a>(label: &'static str, selected: bool, msg: Message) -> Element<'a, Message> {
    button(text(label).size(12).color(color(if selected {
        COLOR_BG_BASE
    } else {
        COLOR_TEXT_SECONDARY
    })))
    .on_press(msg)
    .style(if selected {
        styles::primary_button
    } else {
        styles::ghost_button
    })
    .padding([6, 12])
    .into()
}

/// Render the two-column categorized Settings page.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let sidebar = container(
        scrollable(
            column![
                text("Settings").size(20).color(color(COLOR_ACCENT_PRIMARY)),
                category_btn(state, "Privacy and security", SettingsCategory::Privacy),
                category_btn(state, "Performance", SettingsCategory::Performance),
                category_btn(state, "Search engine", SettingsCategory::SearchEngine),
                category_btn(state, "Default browser", SettingsCategory::DefaultBrowser),
                category_btn(state, "On startup", SettingsCategory::Startup),
                category_btn(state, "Languages", SettingsCategory::Languages),
                category_btn(state, "Downloads", SettingsCategory::Downloads),
                category_btn(state, "System & Display", SettingsCategory::AccessibilitySystem),
                category_btn(state, "Reset settings", SettingsCategory::Reset),
                category_btn(state, "Content Scriptlets", SettingsCategory::Scriptlets),
            ]
            .spacing(4)
            .padding(16),
        )
        .style(styles::dark_scrollable),
    )
    .width(SETTINGS_SIDEBAR_WIDTH)
    .height(Length::Fill)
    .style(styles::surface_container);

    let p = &state.settings.privacy;
    let body: Element<'a, Message> = match state.settings_category {
        SettingsCategory::Privacy => column![
            text("Privacy and security").size(18).color(color(COLOR_TEXT_PRIMARY)),
            toggle_row(
                "Block trackers and ads",
                "Uses Kuru Shield network and DOM filtering on page requests.",
                p.block_trackers_and_ads,
                |v| Message::UpdatePrivacyFlag {
                    block_ads: Some(v),
                    strip_tracking: None,
                    https_only: None,
                    send_dnt: None,
                    prevent_dns_leaks: None,
                },
            ),
            toggle_row(
                "Strip tracking query parameters",
                "Removes utm_*, fbclid, gclid, and similar parameters before navigation.",
                p.strip_tracking_parameters,
                |v| Message::UpdatePrivacyFlag {
                    block_ads: None,
                    strip_tracking: Some(v),
                    https_only: None,
                    send_dnt: None,
                    prevent_dns_leaks: None,
                },
            ),
            toggle_row(
                "HTTPS-Only enforcement",
                "Enforces TLS upgrades across Kuru Engine connections.",
                p.https_only_mode,
                |v| Message::UpdatePrivacyFlag {
                    block_ads: None,
                    strip_tracking: None,
                    https_only: Some(v),
                    send_dnt: None,
                    prevent_dns_leaks: None,
                },
            ),
            toggle_row(
                "Send Do-Not-Track & GPC headers",
                "Advertises DoNotTrack and GlobalPrivacyControl via scriptlet.",
                p.send_dnt_header,
                |v| Message::UpdatePrivacyFlag {
                    block_ads: None,
                    strip_tracking: None,
                    https_only: None,
                    send_dnt: Some(v),
                    prevent_dns_leaks: None,
                },
            ),
            toggle_row(
                "Prevent proxy DNS leaks (SOCKS5 remote DNS + WebRTC block)",
                "Routes SOCKS5 hostnames remotely and keeps WebRTC hard-blocked.",
                p.prevent_proxy_dns_leaks,
                |v| Message::UpdatePrivacyFlag {
                    block_ads: None,
                    strip_tracking: None,
                    https_only: None,
                    send_dnt: None,
                    prevent_dns_leaks: Some(v),
                },
            ),
            container(
                column![
                    text("Default Proxy Server (for per-tab Shield)")
                        .size(13)
                        .color(color(COLOR_TEXT_PRIMARY)),
                    text("Used when a tab's left-side Shield is ON. Automatically falls back to Kuru DoH Shield if offline.")
                        .size(11)
                        .color(color(COLOR_TEXT_MUTED)),
                    text_input(
                        "http://127.0.0.1:8080 or socks5://127.0.0.1:9050",
                        &state.settings.default_proxy_rule
                    )
                    .on_input(Message::SetDefaultProxyRule)
                    .style(styles::omnibox_input)
                    .padding([6, 10])
                    .size(12),
                ]
                .spacing(6),
            )
            .padding(12)
            .style(styles::elevated_card),
            container(
                row![
                    column![
                        text("Delete browsing data").size(13).color(color(COLOR_TEXT_PRIMARY)),
                        text("Clears history, Kuru HTTP cache, and cookies.")
                            .size(11)
                            .color(color(COLOR_TEXT_MUTED)),
                    ]
                    .width(Length::Fill),
                    button(text("Delete now").size(12).color(color(COLOR_BG_BASE)))
                        .on_press(Message::DeleteAllBrowsingData)
                        .style(styles::primary_button)
                        .padding([6, 14]),
                ]
                .align_y(Alignment::Center),
            )
            .padding(12)
            .style(styles::elevated_card),
        ]
        .spacing(12)
        .into(),

        SettingsCategory::Performance => column![
            text("Performance").size(18).color(color(COLOR_TEXT_PRIMARY)),
            container(
                column![
                    text(format!("Open tabs: {} | Idle discard threshold: {} min", state.tabs.len(), state.settings.idle_discard_minutes))
                        .size(13)
                        .color(color(COLOR_TEXT_PRIMARY)),
                    row![
                        choice_btn("5 min", state.settings.idle_discard_minutes == 5, Message::SetIdleDiscardMinutes(5)),
                        choice_btn("15 min", state.settings.idle_discard_minutes == 15, Message::SetIdleDiscardMinutes(15)),
                        choice_btn("30 min", state.settings.idle_discard_minutes == 30, Message::SetIdleDiscardMinutes(30)),
                        space::horizontal(),
                        button(text("Discard idle tabs now").size(12).color(color(COLOR_BG_BASE)))
                            .on_press(Message::RunIdleDiscardPass(true))
                            .style(styles::primary_button)
                            .padding([6, 12]),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(10),
            )
            .padding(12)
            .style(styles::elevated_card),
        ]
        .spacing(12)
        .into(),

        SettingsCategory::SearchEngine => {
            let cur = state.settings.search_engine_url.as_str();
            column![
                text("Search engine").size(18).color(color(COLOR_TEXT_PRIMARY)),
                container(
                    column![
                        text("Omnibox default search engine").size(13).color(color(COLOR_TEXT_PRIMARY)),
                        row![
                            choice_btn("DuckDuckGo", cur.contains("duckduckgo"), Message::SetSearchEngine("https://duckduckgo.com/?q=%s".into())),
                            choice_btn("Brave Search", cur.contains("search.brave"), Message::SetSearchEngine("https://search.brave.com/search?q=%s".into())),
                            choice_btn("Startpage", cur.contains("startpage"), Message::SetSearchEngine("https://www.startpage.com/sp/search?query=%s".into())),
                            choice_btn("Google", cur.contains("google.com"), Message::SetSearchEngine("https://www.google.com/search?q=%s".into())),
                        ]
                        .spacing(8),
                        text(format!("Active template: {cur}")).size(11).color(color(COLOR_TEXT_MUTED)),
                    ]
                    .spacing(10),
                )
                .padding(12)
                .style(styles::elevated_card),
            ]
            .spacing(12)
            .into()
        }

        SettingsCategory::DefaultBrowser => column![
            text("Default browser").size(18).color(color(COLOR_TEXT_PRIMARY)),
            container(
                row![
                    column![
                        text("Windows Default Apps").size(13).color(color(COLOR_TEXT_PRIMARY)),
                        text("Opens Windows Settings to set Kuru as your default web browser.")
                            .size(11)
                            .color(color(COLOR_TEXT_MUTED)),
                    ]
                    .width(Length::Fill),
                    button(text("Open Windows Settings").size(12).color(color(COLOR_BG_BASE)))
                        .on_press(Message::OpenDefaultBrowserSettings)
                        .style(styles::primary_button)
                        .padding([6, 14]),
                ]
                .align_y(Alignment::Center),
            )
            .padding(12)
            .style(styles::elevated_card),
        ]
        .spacing(12)
        .into(),

        SettingsCategory::Startup => column![
            text("On startup").size(18).color(color(COLOR_TEXT_PRIMARY)),
            toggle_row(
                "Restore previous session tabs",
                "Reopens saved non-private tabs from redb on startup.",
                state.settings.restore_previous_session,
                Message::SetRestoreSession,
            ),
        ]
        .spacing(12)
        .into(),

        SettingsCategory::Languages => {
            let lang = state.settings.preferred_language.as_str();
            column![
                text("Languages").size(18).color(color(COLOR_TEXT_PRIMARY)),
                container(
                    column![
                        text("Preferred Engine Locale (intl_locale_override)").size(13).color(color(COLOR_TEXT_PRIMARY)),
                        row![
                            choice_btn("System Default", lang.is_empty(), Message::SetPreferredLanguage(String::new())),
                            choice_btn("en-US", lang == "en-US", Message::SetPreferredLanguage("en-US".into())),
                            choice_btn("en-GB", lang == "en-GB", Message::SetPreferredLanguage("en-GB".into())),
                            choice_btn("de-DE", lang == "de-DE", Message::SetPreferredLanguage("de-DE".into())),
                            choice_btn("ja-JP", lang == "ja-JP", Message::SetPreferredLanguage("ja-JP".into())),
                        ]
                        .spacing(8),
                    ]
                    .spacing(10),
                )
                .padding(12)
                .style(styles::elevated_card),
            ]
            .spacing(12)
            .into()
        }

        SettingsCategory::Downloads => {
            let dir_val = state.settings.download_dir.as_deref().unwrap_or("");
            column![
                text("Downloads").size(18).color(color(COLOR_TEXT_PRIMARY)),
                container(
                    column![
                        text("Download directory (leave empty for profile downloads/)").size(13).color(color(COLOR_TEXT_PRIMARY)),
                        text_input("Profile default downloads directory", dir_val)
                            .on_input(Message::SetDownloadDir)
                            .style(styles::omnibox_input)
                            .padding([6, 10])
                            .size(12),
                        row![
                            button(text("Select Folder...").size(12).color(color(COLOR_BG_BASE)))
                                .on_press(Message::BrowseDownloadDir)
                                .style(styles::primary_button)
                                .padding([6, 12]),
                            button(text("Open Downloads Folder").size(12).color(color(COLOR_TEXT_PRIMARY)))
                                .on_press(Message::OpenDownloadsFolder)
                                .style(styles::ghost_button)
                                .padding([6, 12]),
                        ]
                        .spacing(8),
                    ]
                    .spacing(10),
                )
                .padding(12)
                .style(styles::elevated_card),
            ]
            .spacing(12)
            .into()
        }

        SettingsCategory::AccessibilitySystem => column![
            text("System & Display").size(18).color(color(COLOR_TEXT_PRIMARY)),
            container(
                column![
                    text(format!("Default Page Zoom: {}%", (state.settings.default_zoom_factor * 100.0).round() as i32))
                        .size(13)
                        .color(color(COLOR_TEXT_PRIMARY)),
                    row![
                        choice_btn("90%", (state.settings.default_zoom_factor - 0.9).abs() < 0.02, Message::SetDefaultZoom(0.9)),
                        choice_btn("100%", (state.settings.default_zoom_factor - 1.0).abs() < 0.02, Message::SetDefaultZoom(1.0)),
                        choice_btn("110%", (state.settings.default_zoom_factor - 1.1).abs() < 0.02, Message::SetDefaultZoom(1.1)),
                        choice_btn("125%", (state.settings.default_zoom_factor - 1.25).abs() < 0.02, Message::SetDefaultZoom(1.25)),
                        choice_btn("150%", (state.settings.default_zoom_factor - 1.5).abs() < 0.02, Message::SetDefaultZoom(1.5)),
                    ]
                    .spacing(8),
                ]
                .spacing(8),
            )
            .padding(12)
            .style(styles::elevated_card),
            container(
                column![
                    text("Engine & Graphics").size(13).color(color(COLOR_TEXT_PRIMARY)),
                    text(format!(
                        "Compositor: Kuru WGPU (DX12) | Web Engine: Kuru Engine (SoftwareRenderingContext) | Scale: {:.2}x",
                        state.scale_factor
                    ))
                    .size(12)
                    .color(color(COLOR_TEXT_SECONDARY)),
                ]
                .spacing(8),
            )
            .padding(12)
            .style(styles::elevated_card),
        ]
        .spacing(12)
        .into(),

        SettingsCategory::Reset => column![
            text("Reset settings").size(18).color(color(COLOR_TEXT_PRIMARY)),
            container(
                row![
                    column![
                        text("Restore privacy-hardened defaults").size(13).color(color(COLOR_TEXT_PRIMARY)),
                        text("Resets search engine, zoom, downloads path, default proxy, and privacy toggles in redb.")
                            .size(11)
                            .color(color(COLOR_TEXT_MUTED)),
                    ]
                    .width(Length::Fill),
                    button(text("Reset Settings").size(12).color(color(COLOR_BG_BASE)))
                        .on_press(Message::ResetSettings)
                        .style(styles::primary_button)
                        .padding([6, 14]),
                ]
                .align_y(Alignment::Center),
            )
            .padding(12)
            .style(styles::elevated_card),
        ]
        .spacing(12)
        .into(),

        SettingsCategory::Scriptlets => column![
            text("Content Scriptlets").size(18).color(color(COLOR_TEXT_PRIMARY)),
            text("Note: Kuru Engine uses built-in document-start Content Scriptlets rather than legacy browser extensions (takes effect on page reload).")
                .size(12)
                .color(color(COLOR_TEXT_MUTED)),
            toggle_row(
                "Anti-Fingerprinting Scriptlet",
                "Salted Canvas/Audio noise + DNT/GPC properties (takes effect on reload).",
                state.settings.enable_anti_fp_scriptlet,
                |v| Message::SetScriptletEnabled(ScriptletKind::AntiFingerprint, v),
            ),
            toggle_row(
                "Adblock Nag / Modal Removal Scriptlet",
                "Removes non-login anti-adblock/paywall overlays at DOMContentLoaded (takes effect on reload).",
                state.settings.enable_modal_removal_scriptlet,
                |v| Message::SetScriptletEnabled(ScriptletKind::ModalRemoval, v),
            ),
            toggle_row(
                "SPA Compatibility Shims",
                "Non-destructive requestIdleCallback / cancelIdleCallback polyfill (takes effect on reload).",
                state.settings.enable_spa_compat_scriptlet,
                |v| Message::SetScriptletEnabled(ScriptletKind::SpaCompat, v),
            ),
        ]
        .spacing(12)
        .into(),
    };

    let main_pane = scrollable(
        column![body]
            .spacing(16)
            .padding(28)
            .max_width(760),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(styles::dark_scrollable);

    row![sidebar, main_pane]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
