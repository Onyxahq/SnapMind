# SnapMind macOS 计划 v1.0

> 2026-11-25 写成。总计划见 [编程计划.md](编程计划.md)，进度记在 [进度.md](进度.md) 的「Mac」一行和日志里。
> Mac 相关任务编号用 **MAC-x.y**，每做完一个在本文打勾，并在进度日志写一行。

---

## 1. 目标与原则

- **同一份代码，Windows 和 Mac 两个平台都要能用。** Windows 是已有主力平台，Mac 的改动不能让 Windows 退步；反过来，以后给 Windows 加功能也要想清楚 Mac 上怎么做。
- **平台差异只放在 `crates/snapmind-platform`**（以及 `src-tauri` 里少数必须拿窗口句柄的地方，统一走 `wm::native_handle`）。每个模块的写法固定：
  ```rust
  #[cfg(windows)] mod imp { … }                         // Windows
  #[cfg(target_os = "macos")] mod imp { … }             // macOS
  #[cfg(not(any(windows, target_os = "macos")))] mod imp { … } // 其他（Linux 以后做）
  ```
  对外的函数签名两边一致，上层代码不写平台判断。
- **最低 macOS 14**（ScreenCaptureKit 截图接口从 14 开始有）；新系统上有更快的接口就用 `objc2::available!(macos = x.y)` 判断后走快路径，旧系统走兼容路径。
- **先 Apple 芯片（aarch64）**，Intel / Universal 包等有需要再加。
- **Mac 用户习惯**：快捷键里 Ctrl 的地方 Mac 上用 ⌘（判断 `e.ctrlKey || e.metaKey`，界面文字显示 ⌘）；托盘工具不在程序坞显示图标（`ActivationPolicy::Accessory`）。

## 2. Windows ↔ macOS 对照

| 能力 | Windows | macOS | 状态 |
|---|---|---|---|
| 截屏 | GDI BitBlt | ScreenCaptureKit：15.2+ `captureImageInRect`，14 ~ 15.1 按显示器 + `SCScreenshotManager` | ✅ |
| 截屏权限 | 不需要 | 屏幕录制（TCC）：`CGPreflightScreenCaptureAccess` / `CGRequestScreenCaptureAccess`，设置 → 通用 → 系统权限 | ✅ |
| 遮罩 / 贴图窗口 | Win32 扩展样式 | AppKit：`collectionBehavior`、`NSScreenSaverWindowLevel`、`orderFrontRegardless` | ✅ |
| 截屏时排除遮罩（长截图、录屏） | `WDA_EXCLUDEFROMCAPTURE` | ScreenCaptureKit 过滤条件排除本进程第 1000 层窗口（不用 `sharingType`，macOS 26 上会让遮罩整个看不见） | ✅ |
| 坐标 | 物理像素 | tao 约定：显示器位置 = 点 × 该显示器缩放；放窗口用 Logical 坐标 | ✅（混合缩放未测） |
| 剪贴板 文字 / HTML / 图片 / 文件 | Win32 多格式 | arboard（文字、HTML、图片）；录屏文件用 NSPasteboard 放 file URL | ✅（截图复制按系统惯例只放图片） |
| 密钥 | Credential Manager | Keychain（keyring 自带），读到后内存缓存 | ✅（自签名时每次更新每个 Key 问一次，见 MAC-2.2） |
| 系统界面语言 | `GetUserPreferredUILanguages` | `NSLocale.preferredLanguages`（地区：`NSLocale.currentLocale.regionCode`） | ✅ |
| 窗口吸附 | EnumWindows + UI Automation | `CGWindowListCopyWindowInfo` + AXUIElement（辅助功能权限） | ✅ 真机验收 |
| 划词 | UI Automation + 模拟 Ctrl+C | AX `kAXSelectedTextAttribute` + 模拟 ⌘C（CGEvent） | ✅ 真机验收 |
| 鼠标微移 / 位置 / 滚轮 | SendInput | CGEvent / `CGWarpMouseCursorPosition` | ✅ 代码完成，待真机验收 |
| 长截图自动滚动 | 发滚轮消息 | CGEvent 滚轮直接投给目标进程（辅助功能权限） | ✅ 代码完成，待真机验收 |
| 录屏 | 逐帧截 + Media Foundation + WASAPI | SCStream（视频 + 系统声音）+ AVAssetWriter | ✅ 应用内全流程自测通过；截图界面里完整录一段待用户点验 |
| 开机自启 | 注册表（autostart 插件） | LaunchAgent（同一插件） | ✅ |
| 安装包 / 更新 | NSIS + updater（windows-x86_64） | dmg + updater（darwin-aarch64） | 脚本 ✅；密钥 / Developer ID 待用户 |
| 签名 | 无 | 本机自签名「SnapMind Local Signing」；对外发布需 Developer ID + 公证 | 本机 ✅ / 发布待用户 |

## 3. 分期任务

### 一期：能用（✅ 2026-11-24 ~ 25）

- [x] **MAC-1.1** 编译打包：objc2 依赖、`hwnd()` 换成 `wm::native_handle`、ort 链接 `libclang_rt.osx.a`、`macOSPrivateApi`、图标、最低 14.0。
- [x] **MAC-1.2** 截屏 + 遮罩 + 权限引导：ScreenCaptureKit 截屏；遮罩盖住菜单栏、跨桌面、不抢焦点；设置 → 通用 → 系统权限（屏幕录制状态、去授权、重启）；固定签名身份，重编不丢授权；`scripts/mac-build.sh`。
  - 性能：15.2+ 改用 `captureImageInRect`，抓屏 96 ~ 248 ms → 实测 13 ~ 48 ms（应用内基准），真实使用约 100 ms；按键 → 遮罩出现 280 ~ 380 ms → 160 ~ 260 ms。

### 一期收尾：打磨（下一步）

- [x] **MAC-1.3** 显示语言跟随系统：Mac 上用 `NSLocale.preferredLanguages` 取首选语言。验收：从访达启动、系统语言中文时界面是中文。
- [ ] **MAC-1.4** 逐项真机点验已有功能：标注、贴图、复制图片 / 文字 / 表格 HTML、保存、本地 OCR（ONNX Runtime 在 Mac 上实际识别一次）、翻译、开机自启、悬浮球。发现问题当场修。
  - ✅ 本地 OCR：ort 默认在 macOS 挂 CoreML 导致乱码，改为只用 CPU；评测和 Windows 一致，平均 78 ms。
  - ✅ 贴图（2026-11-30 修复：原来在 Mac 上完全看不见）：① 页面等 `requestAnimationFrame` 才回报「画好」，macOS 的 WebKit 对隐藏窗口不出帧，窗口永远不显示——改成等 Svelte `tick`；② 先设位置后改大小，macOS 改大小时左下角不动、顶边移动，贴图下移或甩到屏幕上方——新增 `wm::set_frame` / `wm::resize`，先改大小再放位置；③ 恢复多张贴图时偶发死锁（见进度决策记录）。自动化验证：连贴 5 张位置全对；强制退出 → 重启恢复 10 张，8 轮全部显示、无卡死。
  - ✅ 贴图交互（2026-11-30）：SnapMind 是托盘程序、几乎总在后台，而 macOS 不给后台程序的网页窗口发「鼠标进入」，第一下点击也只用来激活程序——工具条出不来、拖不动、右键只有浏览器自带的「重新载入」。改：贴图 / 工具条 / 悬浮球 / 划词卡片开 `accept_first_mouse`；Rust 每 50 ms 比对指针和贴图 / 工具条外框做悬停；拖动改走平台层 `window::drag`（主线程造按下事件交给 `performWindowDragWithEvent`）；右键贴图 = 打开工具条「更多」菜单。自动化验证（前台是 VS Code）：悬停出工具条、移开隐藏，右键打开菜单，空白处拖动贴图移动 95, 47 且工具条跟随。
  - ✅ 开机自启：`~/Library/LaunchAgents/SnapMind.plist` 指向 `/Applications/SnapMind.app/Contents/MacOS/snapmind --autostart`；`launchctl kickstart gui/501/SnapMind`（和登录时同一路径）启动后常驻。
  - ✅ 录屏保存后放进剪贴板：原来 Mac 上只放了路径文字，改成 file URL，访达 / 聊天软件里粘贴得到文件。
  - 待用户点验（需要截图交互）：标注、贴图、复制、保存、应用内识别、翻译、悬浮球。
- [x] **MAC-1.5** Mac 键盘习惯：默认截图快捷键改成 Mac 上好按的组合（Windows 默认 `Shift+F1` 不变，只改 Mac 默认值）；界面里的快捷键提示显示 ⌘ / ⌥ / ⇧；排查所有只认 Ctrl 的按键处理。
- [x] **MAC-1.6** 遮罩显示提速：按键 → 冻结帧画好里，窗口显示后页面拿到 1920×1080 BMP（约 8 MB）再画出来还要 60 ~ 150 ms。方向：缩小传输（压缩或共享内存）、提前准备好画布。验收：按键 → 遮罩出现 ≤ 150 ms。
  - 已测：本机 5K 屏一帧 59 MB，像素搬运合计 14 ~ 28 ms。
  - ✅ 2026-11-30 屏幕亮着时端到端实测（`.git/mac16-bench.patch`，8 次）：按键 → 遮罩出现 87 ~ 99 ms（首次冷启动 160 ms），已达标，不再改代码。其中抓屏 39 ~ 46 ms、页面解码 7 ~ 8 ms、等两帧上屏约 17 ms。之前测到的 55 ~ 155 ms 推断是锁屏前后显示器状态不稳时的数字（依据：那次测完不久屏幕就锁了，这次同样代码稳定在 50 ms 左右）。
- [ ] **MAC-1.7** 高分屏和多显示器：Retina（缩放 2）、外接 1 倍屏混用时截图位置、清晰度、遮罩覆盖都正确。需要用户有对应显示器环境。

### 二期：和 Windows 功能对齐（交互类）

- [x] **MAC-2.1** 窗口吸附：`CGWindowListCopyWindowInfo` 拍顶层窗口快照（排除本进程），AXUIElement 往里找控件做吸附链。权限页加「辅助功能」一行（`AXIsProcessTrustedWithOptions`）。验收：截图时悬停自动框出窗口和按钮，滚轮切层级。
  - ✅ 第一步：顶层窗口快照（CGWindowListCopyWindowInfo，无需权限），悬停框出整个窗口。
  - ✅ 第二步：AX 控件吸附链 + 权限页「辅助功能」一行。
  - ✅ 2026-11-30 用户授权后应用内验收（截图状态下逐点查吸附链，每次 2 ~ 14 ms）：访达 5 ~ 8 层（到文件行 641×20）；VS Code 8 ~ 11 层（到标签页 96×23）；Safari 到网页里的一行文字（260×18）；Chrome 3 层（空白页）。VS Code 这类 Electron 程序第一次接触时只能框出窗口（无障碍树要现建），之后正常。
- [x] **MAC-2.2** 划词：先用 AX 取选中文字，取不到再模拟 ⌘C（存剪贴板 → 发 ⌘C → 等 `changeCount` 变 → 读 → 还原）。验收：Safari、Chrome、备忘录、VS Code 里划词翻译可用。
  - ✅ 代码完成：AX `AXSelectedText` → 模拟 ⌘C；剪贴板 NSPasteboard 快照 / 还原真机测过。
  - ✅ 2026-11-30 验收：文本编辑、Safari 地址栏走 AX（1 ~ 4 ms）；Safari 网页、Chrome、VS Code 走模拟 ⌘C（74 ~ 86 ms），取词正确、译文写进历史。备忘录没测（要读用户自己的笔记）。
  - ✅ 修复「按 ⌃⌥D 弹钥匙串、放行后没有译文」：钥匙串对话框抢走焦点，划词卡片失去焦点被收起、翻译被取消。改成 Key 读到后在内存缓存，划词时先读 Key 再弹卡片。
- [ ] **MAC-2.3** 鼠标与滚轮：`cursor.rs` 的 nudge / position / 左键状态 / 发滚轮用 CGEvent 实现；长截图自动滚动可用。
  - ✅ 代码完成并真机测过指针移动和滚轮投递。
  - ✅ 2026-11-30 修复「点长截图后界面整个消失、会话卡住」（见进度决策记录）；自动化走一遍真实流程：Safari 长页面里选 800×500，按 L，滚动两次，回车，剪贴板得到 800×5220 的长图，拼接无错位、没有混进遮罩。
  - 待用户：工具条上的「自动滚动」和横向长截图的方向没点验。

### 三期：录屏与发布

- [ ] **MAC-3.1** 录屏：SCStream 取视频帧和系统声音，AVAssetWriter 写 H.264 + AAC 的 MP4；GIF 沿用现有编码。
  - ✅ 第一步：`Mp4Writer`（AVAssetWriter，H.264 + AAC），离线测试用 ffprobe / ffmpeg 核对通过。
  - ✅ 第二步：SCStream 持续取帧（带指针）；应用内自测开流 130 ms、取帧不再花时间。
  - ✅ 第三步：SCStream 音频做 `Loopback`（系统声音）。2026-11-30 应用内全流程自测：3 秒 640×360，81 帧 h264 + AAC 48 kHz 双声道 3.18 s，录到低音量播放的提示音（峰值 0.0148，max_volume -36.5 dB）。
  - 待用户：在截图界面里完整录一段（含停止、保存、粘贴文件）。录屏和长截图共用「透出模式」，原来的遮罩消失问题录屏同样会遇到，2026-11-30 一并修了，但录屏界面没实测。
- [ ] **MAC-3.2** 发布：`scripts/release.mjs` 加 Mac 分支（dmg、`latest.json` 的 `darwin-aarch64`），更新器在 Mac 上能装新版。**需要用户决定**：是否购买 Apple Developer 账号做 Developer ID 签名和公证——不做的话，别人下载后要右键打开或在「隐私与安全性」里放行，且每台机器都要重新授权屏幕录制。
  - ✅ 脚本：`pnpm release` / `pnpm publish-release` 支持 Mac（dmg、darwin-aarch64 更新包、两平台 latest.json 合并）。
  - 待用户：① 生成更新签名密钥对（私钥放 `~/.tauri/snapmind-updater.key`，公钥填 `plugins.updater.pubkey`）——目前 Windows 的自动更新也因此没上线；② 是否购买 Apple Developer 账号做 Developer ID 签名 + 公证。

## 4. 在 Mac 上开发与验证

- **打包安装**：`scripts/mac-build.sh`（构建 → 用「SnapMind Local Signing」签名 → 装到 `/Applications` → 删掉 target 里的 .app → 启动）。本机没有全局 pnpm 时可用 `npx --yes pnpm@10 …` 代替。
- **测试**：`cargo test --workspace`、`pnpm test`、`pnpm check`、`node scripts/i18n.mjs check`。
- **日志**：`~/Library/Application Support/SnapMind/logs/snapmind.log`；截图耗时看 `[capture #n]` 几行。
- **权限**：Claude / 终端进程没有屏幕录制权限，平台层的真截屏测试（`#[ignore]`）在终端里跑会失败。要测真实耗时，临时在 `lib.rs` 的 setup 里加一个读环境变量的基准代码，用 `open -n --env SNAPMIND_BENCH=1 target/release/bundle/macos/SnapMind.app` 启动（应用自己有权限），结果写进日志，测完删掉，不提交。
- **授权失效排查**：`sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "select hex(csreq) from access where service='kTCCServiceScreenCapture' and client='app.snapmind.desktop'"`，用 `csreq -r - -t` 解出要求，和 `codesign -d -r- /Applications/SnapMind.app` 对比。
- **Windows 没法在 Mac 上编译验证**：在 Mac 上动了 Windows 分支或共用代码，汇报时写明「Windows 未编译验证」，下次在 Windows 机器上先编译、跑测试、打包。

## 5. 风险

| 风险 | 对策 |
|---|---|
| 混合缩放（Retina + 1 倍外接屏）坐标错位 | 所有换算集中在 `capture.rs` 的 `scale_at` 和 `overlay.rs` 的 `place`；MAC-1.7 真机验 |
| 系统周期性弹「继续允许录屏」提醒 | 系统行为，无法关闭；提醒不影响截图 |
| 辅助功能权限和屏幕录制一样绑签名 | 继续用固定的本机证书签名；对外发布要 Developer ID |
| 苹果新系统改 / 废弃截屏接口 | 截屏只有一个入口 `capture::capture_rect`，按 `available!` 分路径 |
