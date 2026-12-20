<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-zh-CN-dark.png">
    <img alt="Oink — Oink Is Not only a KVM。你的电脑，合而为一" src=".github/assets/banner-zh-CN-light.png" width="860">
  </picture>
</p>

# Oink — Oink Is Not only a KVM

[English](README.md) | **简体中文** | [日本語](README.ja.md) | [한국어](README.ko.md)

Oink 是 Oink Is Not only a KVM 的缩写，是一款在 Windows、macOS 和 Linux 设备间建立对等共享网络的现代软件。使用任何设备的键盘、鼠标、触摸板操控任意邻近设备，保持统一、原生的操作手感；通过可视化连线在电脑之间配置音频和麦克风路由；支持剪贴板共享和跨设备拖拽；支持局域网设备自动发现；默认加密传输。

## 功能特性

- **任意设备互为控制端**：采用对等（P2P）设计，无需指定专用服务端。在画布上排列屏幕、保存布局方案、按目标系统映射修饰键，并可按屏幕调节远程指针速度。
- **可视化音频与麦克风连线**：在排列页打开 **接口连线**，在设备插孔之间拖拽连接线，即可把任意电脑的系统音频送到一台电脑的扬声器或耳机播放，或把一台电脑的麦克风共享给其他电脑（在 Windows 和 macOS 上通过虚拟麦克风接收）。支持逐设备调节音量与静音、点击剪断连线；对端离线时，悬空连线会以虚线显示。
- **剪贴板与跨设备拖拽**：跨操作系统同步文字、图片和文件，可直接拖进 Chrome 等应用内，也可在 Finder、资源管理器或 Linux 文件管理器中把复制的文字和图片“粘贴为文件”。
- **支持 Linux 桌面**：在 x86_64 **X11** 桌面（PulseAudio 或 pipewire-pulse）上提供键鼠控制、音频转发、剪贴板同步、跨设备拖拽和文件管理器集成。在 X11 登录界面（LightDM 和 MDM）上，其他电脑可在本机登录前移动指针、输入密码。
- **默认加密与隐私保护**：局域网自动发现、6 位配对码、TLS 1.3 加密传输、设备屏蔽名单，以及长按 Esc 5 秒紧急暂停共享。崩溃上报默认关闭，诊断包仅保存在本机，由你决定是否分享。

## 安装

从 [GitHub Releases](https://github.com/oinkvm/oink/releases) 下载安装包和对应的源码。最新 fork 版本（含 0.4.x）的 Windows `.msi` 和 Linux `.deb` 安装包发布在 [GitHubNull/oink Releases](https://github.com/GitHubNull/oink/releases)。

支持的操作系统和版本：

- **Windows**：x64，Windows 10 1809（build 17763）及以上，或 Windows 11。22H2 之前的 Windows 10 版本未经测试。Windows 10 LTSC（如 LTSC 2019 / LTSC 2021）不自带 WebView2 Runtime，请先安装 Microsoft Edge WebView2 Runtime（Evergreen）：https://developer.microsoft.com/microsoft-edge/webview2/
- **Mac**：Apple 芯片（arm64），macOS 14.2 及以上；Intel（x64），macOS 14.2 及以上（未经测试）
- **Linux**：x86_64 `.deb` 安装包，**X11** 会话，PulseAudio 或 pipewire-pulse。不支持 Wayland（含 XWayland）。登录前控制支持 X11 显示管理器（LightDM 已实测；支持 MDM；GDM 未经测试），不支持纯 Wayland 显示管理器。

如果 SmartScreen 提示“Windows 已保护你的电脑”，仅在出现相应选项时点击 **更多信息 → 仍要运行**。UAC 可能显示发布者未知。

### 赞助

如果这个项目帮助到了你，可以考虑赞助我一些 AI 订阅费用。这些 Token 会让 Oink 发展得更好。

<a href="https://ko-fi.com/hachiwii"><img alt="Ko-fi" src="https://ko-fi.com/img/githubbutton_sm.svg" height="36"></a>

## 贡献

本项目不接受没有上下文的 PR，因为没有人能对代码进行 Review。欢迎通过 [Issues](https://github.com/oinkvm/oink/issues) 提交一切问题反馈和功能请求，在反馈问题时，最好能带上你的设备环境、诊断数据、复现流程和 AI 排查结论。在真实环境中使用和反馈是对该项目的最大贡献。

## 常见问题

**Oink 是基于 Deskflow 或兼容 Deskflow 的吗？**\
不是。Oink 是完全从零开始的项目，使用自研的对等（非客户端-服务端）协议，不兼容其他软件 KVM。

**必须指定一台设备为控制端吗？**\
不必须。Oink 采用对等网络设计，连接在任何设备上的键鼠都可以用来控制其他设备。

**支持共享触摸板手势吗？**\
支持，但 Windows 触摸板未经过测试。

**如何在电脑之间配置音频和麦克风路由？**\
点击“显示器排列”页面顶部的 **接口连线**。从一台电脑的 **音频输出** 插孔拖线到另一台电脑的 **音频输入** 插孔，即可让声音在对方的扬声器或耳机上播放（同一时间只有一台音频接收端）。从 **麦克风输出** 插孔拖线到一个或多个 **麦克风输入** 插孔，即可把一支麦克风共享给多台电脑；接收麦克风需要 Windows 或 macOS 的虚拟麦克风。选中连线并剪断即可停止转发。

**支持 Wayland 吗？**\
不支持。目前 Linux 版需要运行在 **X11** 会话中：Wayland 和 XWayland 无法提供全局输入捕获与注入通路。在 X11 登录界面（LightDM 和 MDM）上，开启 **开机启动** 后，其他电脑可在任何人登录前控制键盘和指针。

**支持跨操作系统的剪贴板共享和跨设备拖拽吗？**\
支持。剪贴板会在设备间自动同步，也可以直接将文字、图片、文件从一台设备拖拽到另一台设备，甚至直接拖进 Chrome 等应用内。

**个人或商业使用 Oink 需要购买许可吗？**\
不需要。Oink 是以 GPL-3.0-only（附带附加条款）发布的自由软件，可以用于任何个人或商业用途，无需申请额外许可。如果分发 Oink 或基于它修改的版本，必须以同一许可证提供完整源码，保留原作者署名和许可声明，并标明所做的修改；按附加条款，也不得以 Oink 的名义推广衍生产品。仅供自己使用的修改、不对外分发时，没有这些义务。

## 许可证

本项目以 [GPL-3.0-only](LICENSE) 许可证发布，并附有[附加条款](LICENSE-ADDITIONAL-TERMS.md)。
