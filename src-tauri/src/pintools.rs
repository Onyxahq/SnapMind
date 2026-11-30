//! 贴图工具条（需求第 6 节）：所有贴图共用一个工具条窗口 `pintools`，悬停在哪张贴图上就摆到它下方。
//!
//! 做成独立窗口而不是放进贴图窗口：贴图窗口不必为工具条预留一条透明区域，
//! 工具条隐藏时贴图下方的桌面照常可以点。
//!
//! 防丢失：工具条窗口顶部带 8px 透明连接区；贴图和工具条任意一个处于悬停、或「更多」菜单打开时
//! 一直显示；都离开后延迟约 0.45 秒才隐藏。工具条窗口不抢焦点，贴图里的快捷键照常可用。

use snapmind_core::i18n::{tr};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewUrl, WebviewWindowBuilder};

use crate::pin;

pub const LABEL: &str = "pintools";
/// 都离开后多久隐藏。
const HIDE_DELAY: Duration = Duration::from_millis(450);
/// 贴图和工具条之间的透明连接区（CSS 像素）。页面里有同一个常量。
pub const BRIDGE_CSS: f64 = 8.0;

#[derive(Default)]
pub struct ToolsState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// 当前跟随的贴图
    pin: Option<u32>,
    pin_hover: bool,
    tools_hover: bool,
    menu: bool,
    /// 贴图在标注模式：工具条一直显示（换成标注工具）
    keep: bool,
    /// 每次状态变化加一；延迟隐藏的线程醒来时对比，过期就不隐藏
    gen: u64,
    /// 工具条内容尺寸（CSS 像素，不含连接区），由页面报告
    size: (f64, f64),
    /// 贴图的不透明度和穿透状态，转给工具条显示
    opacity: f64,
    /// 工具条窗口外框（物理像素），macOS 的悬停检测用
    rect: (i32, i32, u32, u32),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Target {
    id: u32,
    /// below：工具条在贴图下方（连接区在上）；above：放不下时在上方（连接区在下，菜单朝上开）
    placement: &'static str,
    opacity: f64,
    /// 「更多」菜单是否打开（右键贴图时由这里打开）
    menu: bool,
}

/// 启动时预先建好（隐藏）。
pub fn prewarm<R: Runtime>(app: &AppHandle<R>) {
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("pintools/index.html".into()))
        .title(tr("SnapMind 贴图工具条"))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focusable(false)
        .visible(false)
        .accept_first_mouse(true) // macOS：SnapMind 在后台时，第一下点击也直接交给页面（默认只用来激活程序）
        .inner_size(300.0, 60.0)
        .additional_browser_args(crate::overlay::BROWSER_ARGS)
        .build();
    match built {
        Ok(w) => {
            if let Some(h) = crate::wm::native_handle(&w) {
                snapmind_platform::window::disable_transitions(h);
                snapmind_platform::window::make_tool_window(h);
            }
        }
        Err(e) => crate::log_warn!("创建贴图工具条窗口失败：{e}"),
    }
}

/// 鼠标进入 / 离开某张贴图。
pub fn pin_hover<R: Runtime>(app: &AppHandle<R>, id: u32, on: bool, opacity: f64) {
    let state = app.state::<ToolsState>();
    {
        let mut s = state.inner.lock().expect("工具条锁");
        if on {
            if s.pin != Some(id) {
                s.menu = false;
            }
            s.pin = Some(id);
            s.pin_hover = true;
            s.opacity = opacity;
        } else if s.pin == Some(id) {
            s.pin_hover = false;
        }
    }
    update(app);
}

/// 鼠标进入 / 离开工具条。
pub fn tools_hover<R: Runtime>(app: &AppHandle<R>, on: bool) {
    app.state::<ToolsState>().inner.lock().expect("工具条锁").tools_hover = on;
    update(app);
}

/// 贴图进入 / 退出标注模式：期间工具条跟随这张贴图且一直显示。
pub fn keep<R: Runtime>(app: &AppHandle<R>, id: u32, on: bool) {
    {
        let state = app.state::<ToolsState>();
        let mut s = state.inner.lock().expect("工具条锁");
        if on {
            s.pin = Some(id);
            s.keep = true;
        } else if s.pin == Some(id) {
            s.keep = false;
        }
    }
    update(app);
}

/// 右键贴图：工具条跟随这张贴图并打开「更多」菜单。
pub fn context_menu<R: Runtime>(app: &AppHandle<R>, id: u32) {
    {
        let state = app.state::<ToolsState>();
        let mut s = state.inner.lock().expect("工具条锁");
        s.pin = Some(id);
        s.pin_hover = true;
        s.menu = true;
    }
    update(app);
}

/// 点 (x, y) 在不在矩形 (x, y, 宽, 高) 里。
pub fn inside(r: (i32, i32, u32, u32), x: i32, y: i32) -> bool {
    r.2 > 0 && x >= r.0 && y >= r.1 && x < r.0 + r.2 as i32 && y < r.1 + r.3 as i32
}

/// macOS：后台程序的网页窗口收不到「鼠标进入 / 离开」，SnapMind 几乎总在后台，贴图的工具条
/// 就出不来。这里每 50 ms 读一次指针位置，和记下的贴图 / 工具条外框比对，变化时照常走
/// pin_hover / tools_hover（页面在前台时也会报，状态相同，重复无害）。没有贴图时只读一个锁。
pub fn watch_hover<R: Runtime>(app: &AppHandle<R>) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("pin-hover".into())
        .spawn(move || {
            let (mut pin_now, mut tools_now): (Option<u32>, bool) = (None, false);
            loop {
                std::thread::sleep(Duration::from_millis(50));
                let Some(p) = snapmind_platform::cursor::position() else { continue };
                let hit = pin::under(&app, p);
                if hit.map(|h| h.0) != pin_now {
                    if let Some(old) = pin_now {
                        pin_hover(&app, old, false, 1.0);
                    }
                    if let Some((id, opacity)) = hit {
                        pin_hover(&app, id, true, opacity);
                    }
                    pin_now = hit.map(|h| h.0);
                }
                let (rect, shown) = {
                    let state = app.state::<ToolsState>();
                    let s = state.inner.lock().expect("工具条锁");
                    (s.rect, s.pin.is_some())
                };
                let over = shown && inside(rect, p.0, p.1);
                if over != tools_now {
                    tools_hover(&app, over);
                    tools_now = over;
                }
            }
        })
        .expect("启动贴图悬停检测线程");
}

/// 「更多」菜单打开 / 关闭；菜单打开时工具条不隐藏。
pub fn menu<R: Runtime>(app: &AppHandle<R>, open: bool) {
    app.state::<ToolsState>().inner.lock().expect("工具条锁").menu = open;
    update(app);
}

/// 页面报告内容尺寸（CSS 像素，含菜单展开时的高度）。
pub fn layout<R: Runtime>(app: &AppHandle<R>, width: f64, height: f64) {
    let first = {
        let state = app.state::<ToolsState>();
        let mut s = state.inner.lock().expect("工具条锁");
        let first = s.size.0 <= 0.0;
        s.size = (width, height);
        first
    };
    if first {
        update(app); // 尺寸未知时没显示，现在补上
    } else {
        place(app);
    }
}

/// 贴图的不透明度变了（滚轮），同步给工具条里的滑块。
pub fn opacity_changed<R: Runtime>(app: &AppHandle<R>, id: u32, opacity: f64) {
    let state = app.state::<ToolsState>();
    let mut s = state.inner.lock().expect("工具条锁");
    if s.pin == Some(id) {
        s.opacity = opacity;
    }
}

/// 贴图关闭了：不再跟随它。
pub fn forget<R: Runtime>(app: &AppHandle<R>, id: u32) {
    {
        let state = app.state::<ToolsState>();
        let mut s = state.inner.lock().expect("工具条锁");
        if s.pin != Some(id) {
            return;
        }
        *s = Inner { size: s.size, ..Inner::default() };
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
    }
}

/// 贴图移动或缩放后，工具条跟着走。
pub fn follow<R: Runtime>(app: &AppHandle<R>, id: u32) {
    let current = app.state::<ToolsState>().inner.lock().expect("工具条锁").pin;
    if current == Some(id) {
        place(app);
    }
}

fn update<R: Runtime>(app: &AppHandle<R>) {
    let (active, gen, sized) = {
        let state = app.state::<ToolsState>();
        let mut s = state.inner.lock().expect("工具条锁");
        s.gen += 1;
        (s.pin.is_some() && (s.pin_hover || s.tools_hover || s.menu || s.keep), s.gen, s.size.0 > 0.0)
    };
    let Some(w) = app.get_webview_window(LABEL) else { return };
    if active {
        // 页面还没报告尺寸（刚启动）时先不显示，否则是个 1 像素宽的小条；报告后 layout 会再走一次
        if sized {
            place(app);
            let _ = w.show();
        }
        return;
    }
    // 延迟隐藏：期间又有悬停，gen 会变，就不隐藏
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HIDE_DELAY);
        // 先放锁再隐藏：隐藏要主线程处理，主线程在贴图移动时也要拿这把锁
        let unchanged = {
            let state = app.state::<ToolsState>();
            let mut s = state.inner.lock().expect("工具条锁");
            if s.gen == gen {
                s.rect = (0, 0, 0, 0); // 藏起来了，悬停检测不再把那块地方当工具条
            }
            s.gen == gen
        };
        if unchanged {
            let _ = w.hide();
        }
    });
}

/// 工具条窗口的位置（物理像素）：默认在图片下方右对齐，下方放不下就放上方。
/// `image` 为图片区域 (x, y, w, h)，`bar` 为工具条窗口尺寸（含连接区），`screen` 为显示器 (x, y, w, h)。
pub fn placement(
    image: (i32, i32, u32, u32),
    bar: (u32, u32),
    screen: (i32, i32, u32, u32),
) -> ((i32, i32), bool) {
    let (ix, iy, iw, ih) = image;
    let (bw, bh) = bar;
    let (sx, sy, sw, sh) = screen;
    let x = (ix + iw as i32 - bw as i32).clamp(sx, sx + sw as i32 - bw as i32);
    let below = iy + ih as i32;
    if below + bh as i32 <= sy + sh as i32 {
        ((x, below), true)
    } else {
        ((x, (iy - bh as i32).max(sy)), false)
    }
}

fn place<R: Runtime>(app: &AppHandle<R>) {
    let (id, size, opacity, menu) = {
        let state = app.state::<ToolsState>();
        let s = state.inner.lock().expect("工具条锁");
        let Some(id) = s.pin else { return };
        (id, s.size, s.opacity, s.menu)
    };
    let (Some(tools), Some(pw)) = (app.get_webview_window(LABEL), app.get_webview_window(&pin::label(id))) else {
        return;
    };
    let (Ok(pos), Ok(psize), Ok(scale)) = (pw.outer_position(), pw.inner_size(), pw.scale_factor()) else {
        return;
    };
    let margin = (pin::MARGIN_CSS * scale).round() as i32;
    let image = (pos.x + margin, pos.y + margin, psize.width.saturating_sub(2 * margin as u32), psize.height.saturating_sub(2 * margin as u32));
    let bar = (
        (size.0.max(1.0) * scale).round() as u32,
        ((size.1.max(1.0) + BRIDGE_CSS) * scale).round() as u32,
    );
    let screen = pw
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height))
        .unwrap_or((i32::MIN / 2, i32::MIN / 2, u32::MAX / 2, u32::MAX / 2));
    let ((x, y), below) = placement(image, bar, screen);
    let _ = tools.set_size(PhysicalSize::new(bar.0, bar.1));
    let _ = tools.set_position(PhysicalPosition::new(x, y));
    app.state::<ToolsState>().inner.lock().expect("工具条锁").rect = (x, y, bar.0, bar.1);
    let _ = app.emit_to(LABEL, "tools:target", Target { id, placement: if below { "below" } else { "above" }, opacity, menu });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32, u32, u32) = (0, 0, 1920, 1080);

    #[test]
    fn below_and_right_aligned() {
        let ((x, y), below) = placement((100, 100, 400, 300), (200, 46), SCREEN);
        assert!(below);
        assert_eq!((x, y), (300, 400));
    }

    #[test]
    fn above_when_no_room_below() {
        let ((_, y), below) = placement((100, 900, 400, 160), (200, 46), SCREEN);
        assert!(!below);
        assert_eq!(y, 854);
    }

    #[test]
    fn clamped_to_screen_horizontally() {
        let ((x, _), _) = placement((-50, 100, 100, 100), (200, 46), SCREEN);
        assert_eq!(x, 0);
    }
}
