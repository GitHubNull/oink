<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.png">
    <img alt="Oink — Oink Is Not only a KVM. Your computers, working as one." src=".github/assets/banner-light.png" width="860">
  </picture>
</p>

# Oink — Oink Is Not only a KVM

**English** | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

Oink, short for "Oink Is Not only a KVM", is modern software that builds a peer-to-peer sharing network across Windows, macOS, and Linux computers. Use the keyboard, mouse and trackpad of any device to control any nearby device, with the same native feel everywhere; wire audio and microphone routing visually between computers; share the clipboard and drag and drop between devices; discover devices on the local network automatically; all traffic is encrypted by default.

## Features

- **Any computer can control any other:** Peer-to-peer by design, with no dedicated server. Arrange screens on a canvas, save layouts, map modifier keys per target OS, and tune pointer speed per screen.
- **Visual audio & microphone wiring:** Open **Cable wiring** on the arrangement page and drag cables between device jacks to route any computer's system audio to one computer's speakers or headphones, or share one computer's microphone with the others (received via a virtual microphone on Windows and macOS). Adjust volume and mute per device, cut cables with a click, and see dashed cables when a target goes offline.
- **Clipboard & cross-device drag and drop:** Sync text, images, and files across operating systems, drag them straight into apps such as Chrome, or paste copied text and images as files in Finder, Explorer, or your Linux file manager.
- **Linux desktop support:** Keyboard/mouse control, audio forwarding, clipboard sync, and drag and drop on x86_64 **X11** desktops (PulseAudio or pipewire-pulse), with file manager integration. On X11 sign-in screens (LightDM and MDM), other computers can move the pointer and type before you log in.
- **Private and encrypted by default:** Automatic LAN discovery, 6-digit pairing codes, TLS 1.3 encryption, a device blocklist, and an emergency pause (hold Esc for 5 seconds). Crash reporting is opt-in, and diagnostic bundles stay local until you share them.

## Install

Get installers and matching source from [GitHub Releases](https://github.com/oinkvm/oink/releases). Windows `.msi` and Linux `.deb` builds of the latest fork releases (including 0.4.x) are published on [GitHubNull/oink Releases](https://github.com/GitHubNull/oink/releases).

Supported operating systems and versions:

- **Windows:** x64, Windows 10 version 1809 (build 17763) or later, or Windows 11. Windows 10 versions before 22H2 are untested. Windows 10 LTSC (such as LTSC 2019 / LTSC 2021) does not include the WebView2 Runtime; install the Microsoft Edge WebView2 Runtime (Evergreen) first: https://developer.microsoft.com/microsoft-edge/webview2/
- **Mac:** Apple silicon (arm64), macOS 14.2+; Intel (x64), macOS 14.2+ (untested)
- **Linux:** x86_64 `.deb` package, **X11** session, PulseAudio or pipewire-pulse. Wayland (including XWayland) is not supported. Pre-login control works on X11 display managers (tested on LightDM; MDM supported; GDM untested); Wayland-only display managers are not supported.

If SmartScreen says "Windows protected your PC", use **More info → Run anyway** only if offered. UAC may show an unknown publisher.

### Sponsor

If this project helps you, consider sponsoring some of my AI subscription costs. Those tokens help make Oink better.

<a href="https://ko-fi.com/hachiwii"><img alt="Ko-fi" src="https://ko-fi.com/img/githubbutton_sm.svg" height="36"></a>

## Contributing

This project does not accept pull requests without context, because there is no one to review the code. Please use [Issues](https://github.com/oinkvm/oink/issues) for all bug reports and feature requests. When you report a problem, please include your device environment, diagnostic data, steps to reproduce and your AI-assisted investigation's conclusions. Using Oink in real environments and sending feedback is the biggest contribution to this project.

## FAQ

**Is Oink based on, or compatible with, Deskflow?**\
No. Oink is a project started completely from scratch. It uses its own peer-to-peer (not client–server) protocol and is not compatible with other software KVMs.

**Do I have to designate one device as the controller?**\
No. Oink uses a peer-to-peer design: the keyboard and mouse connected to any device can control the other devices.

**Can I share trackpad gestures?**\
Yes, but trackpads on Windows have not been tested.

**How do I route audio and microphones between computers?**\
Click **Cable wiring** at the top of the display arrangement page. Drag from a computer's **Audio output** jack to another computer's **Audio input** jack to play its sound on that computer's speakers or headphones (one audio receiver at a time). Drag from a **Microphone output** jack to **Microphone input** jacks to share one microphone with multiple computers; receiving a microphone requires a virtual microphone on Windows or macOS. Select a cable and cut it to stop forwarding.

**Does Oink work on Wayland?**\
No. Linux support currently requires an **X11** session: Wayland and XWayland do not provide a global input capture/injection path. On X11 sign-in screens (LightDM and MDM), enabling **Launch at login** lets another computer control the keyboard and pointer before anyone logs in.

**Does it support clipboard sharing and drag and drop across operating systems?**\
Yes. The clipboard is synced across devices automatically, and you can drag text, images and files directly from one device to another — even straight into apps such as Chrome.

**Do I need to buy a license for personal or commercial use?**\
No. Oink is free software released under GPL-3.0-only with additional terms, so you can use it for any personal or commercial purpose without asking for any further license. If you distribute Oink or a modified version of it, you must provide the complete source code under the same license, keep the original author attribution and license notices, and mark your changes; under the additional terms you also may not use the Oink name to promote derived products. Modifying Oink only for your own use, without distributing it, carries none of these obligations.

## License

This project is licensed under [GPL-3.0-only](LICENSE) with [additional terms](LICENSE-ADDITIONAL-TERMS.md).
