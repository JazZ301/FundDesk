//! macOS 菜单栏报价：按设置顺序组合「上证」、点位数、涨跌点数、涨跌幅和当日持仓收益。
//!
//! 直接给 NSStatusBarButton 设置带颜色的 attributedTitle（系统原生文本渲染），
//! 不在菜单栏状态项里塞自定义 NSView 子控件——后者在 macOS 上会让系统反复
//! 快照渲染整个状态项，主线程持续高占用。

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSColor, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSStatusBarButton,
};
use objc2_foundation::{NSAttributedString, NSMutableAttributedString, NSRange, NSString};
use tauri::tray::TrayIcon;
use tauri::Wry;

const PAD_X: f64 = 4.0;

thread_local! {
    static LAST_ROWS: RefCell<Option<Rows>> = const { RefCell::new(None) };
    static LAST_VISIBLE: RefCell<Option<bool>> = const { RefCell::new(None) };
}

#[derive(Clone, PartialEq)]
pub struct Segment {
    pub text: String,
    /// 1 上涨、-1 下跌、0 平盘。
    pub tone: i8,
}

#[derive(Clone, PartialEq)]
pub struct Rows {
    pub prefix: Option<String>,
    pub segments: Vec<Segment>,
}

fn tone_color(tone: i8) -> Retained<NSColor> {
    match tone {
        1 => NSColor::systemRedColor(),
        -1 => NSColor::systemGreenColor(),
        _ => NSColor::labelColor(),
    }
}

fn build_title(rows: &Rows) -> Retained<NSMutableAttributedString> {
    let mut pieces: Vec<(&str, i8)> = Vec::new();
    if let Some(prefix) = rows.prefix.as_deref() {
        pieces.push((prefix, 0));
    }
    for segment in &rows.segments {
        pieces.push((segment.text.as_str(), segment.tone));
    }

    let title = NSMutableAttributedString::initWithString(
        NSMutableAttributedString::alloc(),
        &NSString::from_str(""),
    );
    let font = NSFont::menuBarFontOfSize(0.0);
    for (index, (text, tone)) in pieces.iter().enumerate() {
        let piece = if index == 0 && rows.prefix.is_some() {
            format!("{text} ")
        } else if index > 0 {
            format!(" {text}")
        } else {
            text.to_string()
        };
        let caption = NSString::from_str(&piece);
        let part = NSAttributedString::initWithString(NSAttributedString::alloc(), &caption);
        let attributed = NSMutableAttributedString::initWithAttributedString(
            NSMutableAttributedString::alloc(),
            &part,
        );
        let color = tone_color(*tone);
        unsafe {
            attributed.addAttribute_value_range(
                NSFontAttributeName,
                &font,
                NSRange::new(0, caption.length()),
            );
            attributed.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &color,
                NSRange::new(0, caption.length()),
            );
        }
        title.appendAttributedString(&attributed);
    }
    title
}

fn apply_on_button(
    button: &NSStatusBarButton,
    item: &objc2_app_kit::NSStatusItem,
    title: &NSAttributedString,
) {
    let size = NSAttributedStringNSStringDrawing::size(title);
    button.setAttributedTitle(title);
    item.setLength((size.width + PAD_X * 2.0).ceil());
}

pub fn set_visible(tray: &TrayIcon<Wry>, visible: bool) {
    let _ = tray.with_inner_tray_icon(move |icon| {
        if let Some(item) = icon.ns_status_item() {
            if LAST_VISIBLE.with(|last| *last.borrow() == Some(visible)) {
                return;
            }
            item.setVisible(visible);
            LAST_VISIBLE.with(|last| *last.borrow_mut() = Some(visible));
        }
    });
}

pub fn apply(tray: &TrayIcon<Wry>, rows: &Rows) {
    let rows = rows.clone();
    let _ = tray.with_inner_tray_icon(move |icon| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(item) = icon.ns_status_item() else {
            return;
        };
        let Some(button) = item.button(mtm) else {
            return;
        };
        // 内容没变就完全不碰 AppKit 控件，避免触发系统重绘菜单栏快照。
        if LAST_ROWS.with(|last| last.borrow().as_ref() == Some(&rows)) {
            return;
        }
        let title = build_title(&rows);
        apply_on_button(&button, &item, &title);
        LAST_ROWS.with(|last| *last.borrow_mut() = Some(rows));
    });
}
