//! Interactive Open-Source Licenses page (`开源许可`), modeled after clean desktop
//! settings license browsers with search filtering, category pill tabs
//! (`随包组件` / `GPUI 依赖` / `Core 依赖`), virtualized `uniform_list` rows, and full
//! license detail inspection.
use super::*;
use crate::style::{
    ControlVariant, Layout, Palette, heading_lg, kit_icon, label, tabular, tactile_button,
};
use gpui_kit::component::input::Input;
use weather_schema::{OpenSourcePackage, core_packages, spdx_license_notice};

mod data {
    include!(concat!(env!("OUT_DIR"), "/licenses_data.rs"));
}

/// External Rust crates used specifically by `weather-gpui` / `weather-gui-core`
/// (excluding the independent `weather-core` / `weather-schema` inventory).
pub(crate) fn gpui_packages() -> &'static [OpenSourcePackage] {
    data::GPUI_PACKAGES
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LicenseTab {
    #[default]
    Bundled,
    Gpui,
    Core,
}

impl LicenseTab {
    pub const ALL: [Self; 3] = [Self::Bundled, Self::Gpui, Self::Core];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Bundled => "随包组件",
            Self::Gpui => "GPUI 依赖",
            Self::Core => "Core 依赖",
        }
    }

    pub const fn id_slug(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::Gpui => "gpui",
            Self::Core => "core",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BundledAssetLicense {
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub repository: &'static str,
    pub role: &'static str,
    pub notice_text: &'static str,
}

pub(crate) const BUNDLED_ASSETS: &[BundledAssetLicense] = &[
    BundledAssetLicense {
        name: "LXGW Neo XiHei (霞鹜新晰黑)",
        version: "1.309",
        license: "IPA Font 1.0",
        repository: "https://github.com/lxgw/LxgwNeoXiHei/releases/tag/v1.309",
        role: "界面正文、侧栏、图例说明字体（支持放置 ~/.weather/fonts/ipaexg.ttf 或设置 WEATHER_IPA_FONT_PATH 免重编译替换回原始 IPAexGothic 字体）",
        notice_text: include_str!("../3rdparty/assets/fonts/lxgw-neo-xihei/LICENSE.md"),
    },
    BundledAssetLicense {
        name: "Noto Sans SC",
        version: "2.004 (Subset)",
        license: "SIL OFL 1.1",
        repository: "https://github.com/google/fonts/tree/main/ofl/notosanssc",
        role: "中文标题与卡片分组字重（Medium 500 / SemiBold 600 子集化静态字体）",
        notice_text: include_str!("../3rdparty/assets/fonts/noto-sans-sc/OFL.txt"),
    },
    BundledAssetLicense {
        name: "Outfit",
        version: "2.0",
        license: "SIL OFL 1.1",
        repository: "https://github.com/Outfitio/Outfit-Fonts",
        role: "主视觉气温与等宽对齐（tnum）指标数字字体（Light 300 – Bold 700）",
        notice_text: include_str!("../3rdparty/assets/fonts/outfit/OFL.txt"),
    },
    BundledAssetLicense {
        name: "Lucide Icons",
        version: "gpui-kit 0.10.0",
        license: "ISC OR MIT",
        repository: "https://lucide.dev",
        role: "工具栏、观测指标与交互控件矢量图标集",
        notice_text: include_str!("../3rdparty/licenses/lucide/LICENSE-LUCIDE"),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LicenseEntry {
    Bundled(&'static BundledAssetLicense),
    Crate {
        tab: LicenseTab,
        pkg: &'static OpenSourcePackage,
    },
}

impl LicenseEntry {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bundled(item) => item.name,
            Self::Crate { pkg, .. } => pkg.name,
        }
    }

    pub fn version(self) -> &'static str {
        match self {
            Self::Bundled(item) => item.version,
            Self::Crate { pkg, .. } => pkg.version,
        }
    }

    pub fn license(self) -> &'static str {
        match self {
            Self::Bundled(item) => item.license,
            Self::Crate { pkg, .. } => pkg.license,
        }
    }

    pub fn repository(self) -> &'static str {
        match self {
            Self::Bundled(item) => item.repository,
            Self::Crate { pkg, .. } => pkg.repository,
        }
    }

    pub fn category_title(self) -> &'static str {
        match self {
            Self::Bundled(_) => LicenseTab::Bundled.title(),
            Self::Crate { tab, .. } => tab.title(),
        }
    }

    pub fn summary_role(self) -> Option<&'static str> {
        match self {
            Self::Bundled(item) => Some(item.role),
            Self::Crate { .. } => None,
        }
    }

    pub fn full_notice(self) -> String {
        match self {
            Self::Bundled(item) => format!(
                "{} v{}\nLicense: {}\nUpstream: {}\nRole: {}\n\n{}\n",
                item.name, item.version, item.license, item.repository, item.role, item.notice_text
            ),
            Self::Crate { tab, pkg } => format!(
                "{} v{} ({})\nUpstream: {}\ncrates.io: https://crates.io/crates/{}/{}\n\n{}\n",
                pkg.name,
                pkg.version,
                tab.title(),
                pkg.repository,
                pkg.name,
                pkg.version,
                spdx_license_notice(pkg.license)
            ),
        }
    }

    pub fn matches_query(self, trimmed_lower_query: &str) -> bool {
        if trimmed_lower_query.is_empty() {
            return true;
        }
        self.name().to_lowercase().contains(trimmed_lower_query)
            || self.license().to_lowercase().contains(trimmed_lower_query)
            || self.version().to_lowercase().contains(trimmed_lower_query)
    }
}

pub(crate) fn total_license_entry_count() -> usize {
    BUNDLED_ASSETS.len() + gpui_packages().len() + core_packages().len()
}

pub(crate) fn entries_for_tab(tab: LicenseTab, query: &str) -> Vec<LicenseEntry> {
    let needle = query.trim().to_lowercase();
    match tab {
        LicenseTab::Bundled => BUNDLED_ASSETS
            .iter()
            .map(LicenseEntry::Bundled)
            .filter(|e| e.matches_query(&needle))
            .collect(),
        LicenseTab::Gpui => gpui_packages()
            .iter()
            .map(|pkg| LicenseEntry::Crate {
                tab: LicenseTab::Gpui,
                pkg,
            })
            .filter(|e| e.matches_query(&needle))
            .collect(),
        LicenseTab::Core => core_packages()
            .iter()
            .map(|pkg| LicenseEntry::Crate {
                tab: LicenseTab::Core,
                pkg,
            })
            .filter(|e| e.matches_query(&needle))
            .collect(),
    }
}

pub(crate) fn filtered_count_for_tab(tab: LicenseTab, query: &str) -> usize {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return match tab {
            LicenseTab::Bundled => BUNDLED_ASSETS.len(),
            LicenseTab::Gpui => gpui_packages().len(),
            LicenseTab::Core => core_packages().len(),
        };
    }
    entries_for_tab(tab, query).len()
}

pub(crate) struct LicenseViewState {
    pub open: bool,
    pub tab: LicenseTab,
    pub query: String,
    pub selected: Option<LicenseEntry>,
    pub scroll: UniformListScrollHandle,
    pub filtered: Vec<LicenseEntry>,
}

impl Default for LicenseViewState {
    fn default() -> Self {
        Self {
            open: false,
            tab: LicenseTab::Bundled,
            query: String::new(),
            selected: None,
            scroll: UniformListScrollHandle::new(),
            filtered: entries_for_tab(LicenseTab::Bundled, ""),
        }
    }
}

impl LicenseViewState {
    pub fn refresh_filtered(&mut self) {
        self.filtered = entries_for_tab(self.tab, &self.query);
    }

    pub fn select_tab(&mut self, tab: LicenseTab) {
        if self.tab != tab || self.selected.is_some() {
            self.tab = tab;
            self.selected = None;
            self.refresh_filtered();
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }

    pub fn set_query(&mut self, query: String) {
        if self.query != query {
            self.query = query;
            self.selected = None;
            self.refresh_filtered();
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
}

impl Preview {
    pub(super) fn open_licenses(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.licenses.open = true;
        self.licenses.selected = None;
        self.licenses.refresh_filtered();
        cx.notify();
        cx.refresh_windows();
    }

    pub(super) fn navigate_back_from_licenses(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.licenses.selected.take().is_some() {
            cx.notify();
            return;
        }
        self.licenses.open = false;
        cx.notify();
        self.open_settings(window, cx);
    }

    pub(super) fn render_licenses_page(
        &mut self,
        layout: Layout,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_tab = self.licenses.tab;
        let selected = self.licenses.selected;
        let item_count = self.licenses.filtered.len();
        let counts =
            LicenseTab::ALL.map(|tab| (tab, filtered_count_for_tab(tab, &self.licenses.query)));

        div()
            .id("open-source-licenses-page")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .pt(px(if layout.narrow { 14. } else { 10. }))
            .px(px(layout.main_padding))
            .pb(px(if layout.narrow { 20. } else { 28. }))
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .max_w(px(980.))
                    .mx_auto()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    // 1. Circular back button (`<`)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .id("licenses-back-btn")
                                    .size(px(34.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.fill_subtle)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.fill_hover).border_color(p.border_strong))
                                    .active(move |s| s.bg(p.fill_active))
                                    .child(kit_icon("chevron-left", 16.).text_color(p.text))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.navigate_back_from_licenses(window, cx)
                                    })),
                            ),
                    )
                    // 2. Title & subtitle
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(heading_lg("开源许可", 26.).text_color(p.text))
                            .child(
                                label(
                                    "Weather 基于开源软件构建。以下是随桌面端分发的组件、GPUI 依赖和 Core 核心库及其许可证。",
                                    13.,
                                    420.,
                                )
                                .text_color(p.muted),
                            ),
                    )
                    // 3. Search input + Category filter pills (`随包组件` | `GPUI 依赖` | `Core 依赖`)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .w(px(if layout.narrow { 220. } else { 270. }))
                                    .h(px(35.))
                                    .px(px(12.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.fill_subtle)
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(kit_icon("search", 14.).text_color(p.muted))
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Input::new(&self.license_search_input)
                                                .appearance(false)
                                                .cleanable(true),
                                        ),
                                    ),
                            )
                            .children(counts.into_iter().map(|(tab, count)| {
                                let is_active = tab == active_tab && selected.is_none();
                                div()
                                    .id(SharedString::from(format!(
                                        "license-tab-{}",
                                        tab.id_slug()
                                    )))
                                    .h(px(34.))
                                    .px(px(13.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if is_active {
                                        p.border_strong
                                    } else {
                                        p.border
                                    })
                                    .bg(if is_active {
                                        p.card_elevated
                                    } else {
                                        Hsla::transparent_black()
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(if is_active {
                                            p.card_elevated
                                        } else {
                                            p.fill_subtle
                                        })
                                        .border_color(p.border_strong)
                                    })
                                    .child(
                                        label(
                                            tab.title(),
                                            12.5,
                                            if is_active { 600. } else { 450. },
                                        )
                                        .text_color(if is_active {
                                            p.text
                                        } else {
                                            p.text_secondary
                                        }),
                                    )
                                    .child(
                                        div()
                                            .px(px(7.))
                                            .py(px(1.5))
                                            .rounded_full()
                                            .bg(if is_active {
                                                p.accent_soft
                                            } else {
                                                p.fill_subtle
                                            })
                                            .child(
                                                tabular(count.to_string(), 11., 600.).text_color(
                                                    if is_active { p.accent } else { p.muted },
                                                ),
                                            ),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.licenses.select_tab(tab);
                                        cx.notify();
                                    }))
                            })),
                    )
                    // 4. Main Card: either Item Detail View or Virtualized Uniform List
                    .child(if let Some(entry) = selected {
                        self.render_license_detail_card(entry, p, window, cx)
                    } else {
                        self.render_license_list_card(active_tab, item_count, p, cx)
                    }),
            )
            .into_any_element()
    }

    fn render_license_list_card(
        &self,
        active_tab: LicenseTab,
        item_count: usize,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex_1()
            .min_h(px(260.))
            .rounded(px(16.))
            .border_1()
            .border_color(p.border)
            .bg(p.card_elevated)
            .shadow(p.card_shadows())
            .overflow_hidden()
            .flex()
            .flex_col()
            // Card section header (`随包组件 [4]` / `GPUI 依赖 [320]` / `Core 依赖 [214]`)
            .child(
                div()
                    .px(px(20.))
                    .pt(px(15.))
                    .pb(px(10.))
                    .border_b_1()
                    .border_color(p.border.opacity(0.65))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(label(active_tab.title(), 12.5, 600.).text_color(p.text_secondary))
                    .child(
                        div()
                            .px(px(7.))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(p.fill_subtle)
                            .child(tabular(item_count.to_string(), 11., 600.).text_color(p.muted)),
                    ),
            )
            .child(if item_count == 0 {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(32.))
                    .child(label("未找到匹配的组件或许可证", 13., 430.).text_color(p.muted))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .py(px(4.))
                    .child(
                        uniform_list(
                            "open-source-license-uniform-list",
                            item_count,
                            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .filter_map(|ix| {
                                        let entry = *this.licenses.filtered.get(ix)?;
                                        Some(
                                            div()
                                                .h(px(48.))
                                                .w_full()
                                                .px(px(8.))
                                                .flex()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .id(("license-row", ix))
                                                        .w_full()
                                                        .h(px(42.))
                                                        .px(px(14.))
                                                        .rounded(px(10.))
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(12.))
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(p.fill_hover))
                                                        .active(move |s| s.bg(p.fill_active))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_baseline()
                                                                .gap(px(8.))
                                                                .min_w_0()
                                                                .overflow_hidden()
                                                                .child(
                                                                    label(entry.name(), 13.5, 500.)
                                                                        .text_color(p.text)
                                                                        .truncate(),
                                                                )
                                                                .child(
                                                                    tabular(
                                                                        format!(
                                                                            "v{}",
                                                                            entry.version()
                                                                        ),
                                                                        11.5,
                                                                        420.,
                                                                    )
                                                                    .text_color(p.muted),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(10.))
                                                                .flex_shrink_0()
                                                                .child(
                                                                    div()
                                                                        .px(px(10.))
                                                                        .py(px(3.))
                                                                        .rounded_full()
                                                                        .border_1()
                                                                        .border_color(p.border)
                                                                        .bg(p.fill_subtle)
                                                                        .child(
                                                                            tabular(
                                                                                entry.license(),
                                                                                11.5,
                                                                                500.,
                                                                            )
                                                                            .text_color(
                                                                                p.text_secondary,
                                                                            ),
                                                                        ),
                                                                )
                                                                .child(
                                                                    kit_icon("chevron-right", 14.)
                                                                        .text_color(p.muted),
                                                                ),
                                                        )
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.licenses.selected =
                                                                    Some(entry);
                                                                cx.notify();
                                                            },
                                                        )),
                                                ),
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .track_scroll(&self.licenses.scroll),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_license_detail_card(
        &self,
        entry: LicenseEntry,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let repo = entry.repository();
        let notice = entry.full_notice();
        let copied_repo = self
            .copied_feedback
            .is_some_and(|(t, s)| t == "license-repo" && s.elapsed() < Duration::from_millis(1800));
        let copied_notice = self.copied_feedback.is_some_and(|(t, s)| {
            t == "license-notice" && s.elapsed() < Duration::from_millis(1800)
        });

        div()
            .flex_1()
            .min_h(px(260.))
            .rounded(px(16.))
            .border_1()
            .border_color(p.border)
            .bg(p.card_elevated)
            .shadow(p.card_shadows())
            .overflow_hidden()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(14.))
            // Header row: Name + Version + Category + License badge
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .min_w_0()
                            .child(heading_lg(entry.name(), 19.).text_color(p.text))
                            .child(
                                tabular(format!("v{}", entry.version()), 13., 450.)
                                    .text_color(p.muted),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .px(px(10.))
                                    .py(px(3.5))
                                    .rounded_full()
                                    .bg(p.accent_soft)
                                    .child(
                                        label(entry.category_title(), 11.5, 600.)
                                            .text_color(p.accent),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(10.))
                                    .py(px(3.5))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.fill_subtle)
                                    .child(
                                        tabular(entry.license(), 11.5, 500.)
                                            .text_color(p.text_secondary),
                                    ),
                            ),
                    ),
            )
            .when_some(entry.summary_role(), |d, role| {
                d.child(
                    label(role, 12.5, 430.)
                        .line_height(relative(1.5))
                        .text_color(p.text_secondary),
                )
            })
            // Upstream URL & Copy actions bar
            .child(
                div()
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.fill_subtle)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        tabular(repo, 12., 430.)
                            .min_w_0()
                            .truncate()
                            .text_color(p.text_secondary),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                tactile_button(
                                    "copy-license-repo",
                                    ControlVariant::Subtle,
                                    p,
                                    window,
                                    cx,
                                )
                                .h(px(26.))
                                .px(px(10.))
                                .child(
                                    label(
                                        if copied_repo {
                                            "已复制链接"
                                        } else {
                                            "复制链接"
                                        },
                                        11.5,
                                        550.,
                                    )
                                    .text_color(if copied_repo { p.success } else { p.text }),
                                )
                                .on_click({
                                    let repo_text = repo.to_string();
                                    cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            repo_text.clone(),
                                        ));
                                        this.record_copy_feedback("license-repo", cx);
                                    })
                                }),
                            )
                            .child(
                                tactile_button(
                                    "copy-license-notice",
                                    ControlVariant::Subtle,
                                    p,
                                    window,
                                    cx,
                                )
                                .h(px(26.))
                                .px(px(10.))
                                .child(
                                    label(
                                        if copied_notice {
                                            "已复制许可"
                                        } else {
                                            "复制许可文本"
                                        },
                                        11.5,
                                        550.,
                                    )
                                    .text_color(if copied_notice { p.success } else { p.text }),
                                )
                                .on_click({
                                    let full = notice.clone();
                                    cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            full.clone(),
                                        ));
                                        this.record_copy_feedback("license-notice", cx);
                                    })
                                }),
                            ),
                    ),
            )
            // Scrollable license body
            .child(
                div()
                    .id("license-detail-notice-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(16.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.fill_subtle)
                    .child(
                        label(notice, 12., 420.)
                            .line_height(relative(1.6))
                            .text_color(p.text_secondary),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{LicenseTab, entries_for_tab, total_license_entry_count};

    #[test]
    fn bundled_gpui_and_core_tabs_are_populated_and_disjoint() {
        let bundled = entries_for_tab(LicenseTab::Bundled, "");
        let gpui = entries_for_tab(LicenseTab::Gpui, "");
        let core = entries_for_tab(LicenseTab::Core, "");

        assert_eq!(bundled.len(), 4);
        assert!(!gpui.is_empty());
        assert!(!core.is_empty());
        assert_eq!(
            total_license_entry_count(),
            bundled.len() + gpui.len() + core.len()
        );

        assert!(gpui.iter().any(|e| e.name() == "gpui-kit"));
        assert!(gpui.iter().any(|e| e.name() == "gpui-pre"));
        assert!(core.iter().any(|e| e.name() == "tokio"));
        assert!(core.iter().any(|e| e.name() == "rusqlite"));

        for g in &gpui {
            assert!(
                !core
                    .iter()
                    .any(|c| c.name() == g.name() && c.version() == g.version()),
                "package `{}@{}` duplicated across GPUI and Core tabs",
                g.name(),
                g.version()
            );
        }
    }

    #[test]
    fn search_filters_by_name_version_and_license_and_renders_notices() {
        let ofl = entries_for_tab(LicenseTab::Bundled, "ofl");
        assert_eq!(ofl.len(), 2);

        let ipa = entries_for_tab(LicenseTab::Bundled, "ipa");
        assert_eq!(ipa.len(), 1);
        assert!(
            ipa[0]
                .full_notice()
                .contains("IPA Font License Agreement v1.0")
        );

        let kit = entries_for_tab(LicenseTab::Gpui, "gpui-kit");
        assert!(!kit.is_empty());
        assert!(kit[0].full_notice().contains("Apache License"));

        let mpl = entries_for_tab(LicenseTab::Core, "mpl-2.0");
        for entry in mpl {
            assert!(entry.license().to_lowercase().contains("mpl-2.0"));
        }
        assert!(entries_for_tab(LicenseTab::Gpui, "nonexistent-package-xyz").is_empty());
    }
}
