#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, Layout, Margin, RichText, Stroke, Vec2,
};
use ssdp_device_search::details::{fetch_device_names, DeviceNames};
use ssdp_device_search::model::{sanitize_text, Device, DeviceStore};
use ssdp_device_search::ssdp::{self, DiscoveryEvent, SsdpResponse, SEARCH_WINDOW};
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const BG: Color32 = Color32::from_rgb(243, 245, 248);
const CARD: Color32 = Color32::WHITE;
const BORDER: Color32 = Color32::from_rgb(220, 226, 234);
const TEXT: Color32 = Color32::from_rgb(28, 36, 48);
const MUTED: Color32 = Color32::from_rgb(96, 108, 124);
const ACCENT: Color32 = Color32::from_rgb(22, 104, 220);
const ERROR: Color32 = Color32::from_rgb(190, 45, 42);
const WARN: Color32 = Color32::from_rgb(166, 96, 0);
const TOAST_DURATION: Duration = Duration::from_millis(1800);

enum ScanEvent {
    Started {
        scan_id: u64,
        interface_count: usize,
        fallback: bool,
    },
    Response {
        scan_id: u64,
        ip: IpAddr,
        response: SsdpResponse,
    },
    Details {
        scan_id: u64,
        device_id: u64,
        names: DeviceNames,
    },
    Finished {
        scan_id: u64,
        error: Option<String>,
    },
}

struct SearchApp {
    store: DeviceStore,
    scan_id: u64,
    cancel: Arc<AtomicU64>,
    tx: Sender<ScanEvent>,
    rx: Receiver<ScanEvent>,
    scanning: bool,
    ever_searched: bool,
    search_started: Option<Instant>,
    error: Option<String>,
    warning: Option<String>,
    fetching: HashSet<u64>,
    toast: Option<(String, Instant)>,
}

impl SearchApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        Self {
            store: DeviceStore::new(),
            scan_id: 0,
            cancel: Arc::new(AtomicU64::new(0)),
            tx,
            rx,
            scanning: false,
            ever_searched: false,
            search_started: None,
            error: None,
            warning: None,
            fetching: HashSet::new(),
            toast: None,
        }
    }

    fn start_search(&mut self, ctx: &egui::Context) {
        self.scan_id = self.scan_id.wrapping_add(1);
        if self.scan_id == 0 {
            self.scan_id = 1;
        }
        let scan_id = self.scan_id;
        self.cancel.store(scan_id, Ordering::Relaxed);

        self.store.clear();
        self.fetching.clear();
        self.scanning = true;
        self.ever_searched = true;
        self.search_started = Some(Instant::now());
        self.error = None;
        self.warning = None;
        self.toast = None;

        let tx = self.tx.clone();
        let cancel = Arc::clone(&self.cancel);
        let ctx = ctx.clone();
        let spawn_result = thread::Builder::new()
            .name("ssdp-scan".to_string())
            .spawn(move || {
                let result = ssdp::scan(scan_id, &cancel, |event| {
                    let event = match event {
                        DiscoveryEvent::Started {
                            interface_count,
                            fallback,
                        } => ScanEvent::Started {
                            scan_id,
                            interface_count,
                            fallback,
                        },
                        DiscoveryEvent::Response { ip, response } => ScanEvent::Response {
                            scan_id,
                            ip,
                            response,
                        },
                    };
                    let _ = tx.send(event);
                    ctx.request_repaint();
                });
                if cancel.load(Ordering::Relaxed) == scan_id {
                    let _ = tx.send(ScanEvent::Finished {
                        scan_id,
                        error: result.err(),
                    });
                    ctx.request_repaint();
                }
            });

        if let Err(err) = spawn_result {
            self.scanning = false;
            self.search_started = None;
            self.error = Some(format!("无法启动后台搜索线程：{err}"));
        }
    }

    fn spawn_details(&self, device_id: u64, location: String, ctx: egui::Context) {
        let tx = self.tx.clone();
        let scan_id = self.scan_id;
        let cancel = Arc::clone(&self.cancel);
        let _ = thread::Builder::new()
            .name("ssdp-details".to_string())
            .spawn(move || {
                if cancel.load(Ordering::Relaxed) != scan_id {
                    return;
                }
                let Some(names) = fetch_device_names(&location) else {
                    return;
                };
                if cancel.load(Ordering::Relaxed) != scan_id {
                    return;
                }
                let _ = tx.send(ScanEvent::Details {
                    scan_id,
                    device_id,
                    names,
                });
                ctx.request_repaint();
            });
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                ScanEvent::Started {
                    scan_id,
                    interface_count,
                    fallback,
                } if scan_id == self.scan_id => {
                    self.warning = if fallback {
                        Some("未找到可用 IPv4 网卡，已尝试通过默认路由发送搜索请求。".to_string())
                    } else if interface_count == 0 {
                        Some("未找到可用 IPv4 网卡。".to_string())
                    } else {
                        None
                    };
                }
                ScanEvent::Response {
                    scan_id,
                    ip,
                    response,
                } if scan_id == self.scan_id => {
                    let outcome = self.store.upsert(ip, response);
                    if let Some(location) = outcome.details_location {
                        if self.fetching.insert(outcome.id) {
                            self.spawn_details(outcome.id, location, ctx.clone());
                        }
                    }
                }
                ScanEvent::Details {
                    scan_id,
                    device_id,
                    names,
                } if scan_id == self.scan_id => {
                    self.fetching.remove(&device_id);
                    self.store.set_names(
                        device_id,
                        names.friendly_name,
                        names.model_name,
                        names.serial_number,
                    );
                }
                ScanEvent::Finished { scan_id, error } if scan_id == self.scan_id => {
                    self.scanning = false;
                    self.search_started = None;
                    self.error = error;
                }
                _ => {}
            }
        }
    }

    fn active_toast(&mut self) -> Option<(String, Duration)> {
        let (message, shown_at) = self.toast.as_ref()?;
        let elapsed = shown_at.elapsed();
        if elapsed < TOAST_DURATION {
            Some((message.clone(), TOAST_DURATION - elapsed))
        } else {
            self.toast = None;
            None
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) -> bool {
        let mut start_requested = false;

        ui.horizontal(|ui| {
            let label = if self.ever_searched {
                "重新搜索"
            } else {
                "搜索设备"
            };
            let button = egui::Button::new(
                RichText::new(label)
                    .strong()
                    .size(15.0)
                    .color(Color32::WHITE),
            )
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(122.0, 38.0));
            if ui
                .add(button)
                .on_hover_text("向局域网发送 SSDP 搜索请求（UDP 1900）")
                .clicked()
            {
                start_requested = true;
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("设备 {} 台", self.store.len()))
                    .strong()
                    .size(16.0)
                    .color(TEXT),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("SSDP 设备搜索")
                        .size(12.5)
                        .color(MUTED),
                );
            });
        });

        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui| {
            if self.scanning {
                ui.spinner();
                let remaining = self
                    .search_started
                    .map(|started| SEARCH_WINDOW.saturating_sub(started.elapsed()))
                    .unwrap_or_default();
                let countdown = if remaining.is_zero() {
                    "即将完成".to_string()
                } else {
                    format!("剩余约 {} 秒", remaining.as_secs_f64().ceil() as u64)
                };
                let status = if self.store.is_empty() {
                    format!("正在搜索局域网内的设备… {countdown}")
                } else {
                    format!(
                        "正在搜索，已发现 {} 台设备… {countdown}",
                        self.store.len()
                    )
                };
                ui.label(RichText::new(status).size(13.0).color(TEXT));
            } else if let Some(error) = &self.error {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("搜索失败：{error}"))
                            .size(13.0)
                            .color(ERROR),
                    )
                    .wrap(),
                );
            } else if self.ever_searched {
                let status = if self.store.is_empty() {
                    "搜索完成，未发现设备".to_string()
                } else {
                    format!("搜索完成，共发现 {} 台设备", self.store.len())
                };
                ui.label(RichText::new(status).size(13.0).color(MUTED));
            } else {
                ui.label(
                    RichText::new("点击“搜索设备”查找同一局域网内应答 SSDP 的设备")
                        .size(13.0)
                        .color(MUTED),
                );
            }
        });

        if let Some(warning) = &self.warning {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(RichText::new(warning).size(12.0).color(WARN)).wrap(),
            );
        }

        start_requested
    }

    fn device_list(&mut self, ui: &mut egui::Ui) {
        if self.store.is_empty() {
            empty_state(ui, self.scanning, self.ever_searched, self.error.is_some());
            return;
        }

        let mut order: Vec<usize> = (0..self.store.devices().len()).collect();
        order.sort_by(|&a, &b| {
            let left = &self.store.devices()[a];
            let right = &self.store.devices()[b];
            left.ip
                .cmp(&right.ip)
                .then_with(|| left.home_url.cmp(&right.home_url))
        });

        let mut copied: Option<String> = None;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for index in order {
                    let device = &self.store.devices()[index];
                    if let Some(value) = device_card(ui, device) {
                        copied = Some(value);
                    }
                    ui.add_space(10.0);
                }
            });

        if let Some(value) = copied {
            ui.ctx().copy_text(value.clone());
            self.toast = Some((format!("已复制：{value}"), Instant::now()));
        }
    }
}

impl eframe::App for SearchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_events(&ctx);
        if self.scanning {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .fill(CARD)
                    .inner_margin(Margin::symmetric(20, 14))
                    .stroke(Stroke::new(1.0, BORDER))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if self.top_bar(ui) {
                            self.start_search(&ctx);
                        }
                    });

                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.device_list(ui);
                    });
            });

        if let Some((message, remaining)) = self.active_toast() {
            ctx.request_repaint_after(remaining);
            egui::Area::new(egui::Id::unique("copy_toast"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, [0.0, -18.0])
                .interactable(false)
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(31, 41, 55))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(message).size(13.0).color(Color32::WHITE));
                        });
                });
        }
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto_sans_sc".to_string(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/NotoSansSC-Regular.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "noto_sans_sc".to_string());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("noto_sans_sc".to_string());
    ctx.set_fonts(fonts);
}

fn configure_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.faint_bg_color = CARD;
    visuals.extreme_bg_color = CARD;
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(22, 104, 220, 56);
    visuals.widgets.inactive.bg_fill = CARD;
    visuals.widgets.inactive.weak_bg_fill = CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.0);
    });
}

fn empty_state(ui: &mut egui::Ui, scanning: bool, ever_searched: bool, has_error: bool) {
    ui.add_space(64.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(540.0);
        if scanning {
            ui.spinner();
            ui.add_space(10.0);
            ui.label(
                RichText::new("正在搜索局域网内的 SSDP 设备…")
                    .strong()
                    .size(18.0)
                    .color(TEXT),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("设备应答后会自动出现在这里，请稍候。")
                    .size(13.0)
                    .color(MUTED),
            );
        } else if has_error {
            ui.label(
                RichText::new("搜索请求没有发出去")
                    .strong()
                    .size(18.0)
                    .color(TEXT),
            );
            ui.add_space(6.0);
            let hint = if cfg!(target_os = "macos") {
                "请确认网线或 Wi-Fi 已连接；并到“系统设置 → 隐私与安全性 → 本地网络”允许本应用，然后点击“重新搜索”。"
            } else {
                "请确认网线或 Wi-Fi 已连接，并允许本程序通过防火墙，然后点击“重新搜索”。"
            };
            ui.add(
                egui::Label::new(RichText::new(hint).size(13.0).color(MUTED)).wrap(),
            );
        } else if ever_searched {
            ui.label(
                RichText::new("未发现 SSDP 设备，请检查是否在同一网段")
                    .strong()
                    .size(18.0)
                    .color(TEXT),
            );
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "可以尝试：确认设备已通电并插好网线；确认电脑和设备在同一网段 / VLAN；\n允许程序通过防火墙（UDP 1900 入站响应）。",
                    )
                    .size(13.0)
                    .color(MUTED),
                )
                .wrap(),
            );
        } else {
            ui.label(
                RichText::new("点击上方“搜索设备”开始")
                    .strong()
                    .size(18.0)
                    .color(TEXT),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "会显示同一局域网内所有应答 SSDP 的设备，包括摄像机、路由器、打印机、电视盒子等。",
                    )
                    .size(13.0)
                    .color(MUTED),
                )
                .wrap(),
            );
        }
    });
}

fn device_card(ui: &mut egui::Ui, device: &Device) -> Option<String> {
    let mut copied = None;
    let frame = egui::Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 13));

    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("IP").size(12.0).color(MUTED));
            ui.label(
                RichText::new(device.ip.to_string())
                    .strong()
                    .monospace()
                    .size(17.0)
                    .color(TEXT),
            );
            if small_button(ui, "复制 IP", "复制设备 IP 地址") {
                copied = Some(device.ip.to_string());
            }

            ui.add_space(8.0);
            ui.label(RichText::new("主页").size(12.0).color(MUTED));
            ui.hyperlink_to(
                RichText::new(&device.home_url)
                    .strong()
                    .size(15.0)
                    .color(ACCENT),
                &device.home_url,
            )
            .on_hover_text("用系统默认浏览器打开设备主页");
            if small_button(ui, "复制链接", "复制设备主页链接") {
                copied = Some(device.home_url.clone());
            }
        });

        let has_name = device.friendly_name.is_some() || device.model_name.is_some();
        let serial_number = device
            .serial_number
            .as_deref()
            .map(|serial| sanitize_text(serial, 64))
            .filter(|serial| !serial.is_empty());
        if has_name || serial_number.is_some() {
            ui.add_space(3.0);
        }
        if has_name {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("名称").size(12.0).color(MUTED));
                if let Some(name) = &device.friendly_name {
                    let name = sanitize_text(name, 80);
                    if !name.is_empty() {
                        ui.label(
                            RichText::new(name)
                                .strong()
                                .size(14.5)
                                .color(TEXT),
                        );
                    }
                }
                if let Some(model) = &device.model_name {
                    let model = sanitize_text(model, 60);
                    if !model.is_empty() {
                        if device.friendly_name.is_some() {
                            ui.label(RichText::new("·").color(MUTED));
                        }
                        ui.label(RichText::new(model).size(13.5).color(MUTED));
                    }
                }
            });
        }
        if let Some(serial) = serial_number {
            if has_name {
                ui.add_space(2.0);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("序列号").size(12.0).color(MUTED));
                ui.add(
                    egui::Label::new(RichText::new(serial).size(13.0).monospace().color(TEXT))
                        .wrap()
                        .selectable(true),
                );
            });
        }

        ui.add_space(5.0);
        meta_line(ui, "LOCATION", device.location.as_deref(), 240);
        meta_line(ui, "USN", device.usn.as_deref(), 240);
        meta_line(ui, "ST", device.st.as_deref(), 180);
        meta_line(ui, "SERVER", device.server.as_deref(), 180);
        meta_line(ui, "CACHE-CONTROL", device.cache_control.as_deref(), 120);
    });

    copied
}

fn meta_line(ui: &mut egui::Ui, label: &str, value: Option<&str>, max_chars: usize) {
    let Some(value) = value else {
        return;
    };
    let value = sanitize_text(value, max_chars);
    if value.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{label}:"))
                .size(11.0)
                .monospace()
                .color(MUTED),
        );
        ui.add(
            egui::Label::new(RichText::new(value).size(12.0).monospace().color(TEXT))
                .wrap()
                .selectable(true),
        );
    });
}

fn small_button(ui: &mut egui::Ui, label: &str, tooltip: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(TEXT))
            .fill(CARD)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(0.0, 26.0)),
    )
    .on_hover_text(tooltip)
    .clicked()
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1020.0, 700.0])
            .with_min_inner_size([760.0, 500.0])
            .with_title("SSDP 设备搜索"),
        ..Default::default()
    };
    eframe::run_native(
        "SSDP 设备搜索",
        options,
        Box::new(|cc| Ok(Box::new(SearchApp::new(cc)))),
    )
}
