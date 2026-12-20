#!/usr/bin/env python3
"""Render the localized README hero banners (1720x560) from a single vector layout."""

from functools import lru_cache
from pathlib import Path
import re
import subprocess
import tempfile
from xml.sax.saxutils import escape

from PIL import ImageFont

ROOT = Path(__file__).resolve().parents[1]
OUT_DIR = ROOT / ".github" / "assets"
WIDTH, HEIGHT, RADIUS = 1720, 560, 40
FONT_DIR = Path("/usr/share/fonts")
LATIN_REGULAR = FONT_DIR / "truetype/noto/NotoSans-Regular.ttf"
LATIN_BOLD = FONT_DIR / "truetype/noto/NotoSans-Bold.ttf"
CJK_REGULAR = FONT_DIR / "opentype/noto/NotoSansCJK-Regular.ttc"
CJK_BOLD = FONT_DIR / "opentype/noto/NotoSansCJK-Bold.ttc"
CJK_RE = re.compile(r"[　-〿぀-ヿ㐀-䶿一-鿿豈-﫿가-힯]")

THEMES = {
    "light": {
        "bg": "#F5F6F8",
        "ink": "#171A21",
        "sub": "#5D6370",
        "muted": "#7D8492",
        "card": "#FFFFFF",
        "well": "#EFF1F5",
        "border": "rgba(27,28,34,0.10)",
        "grid": "rgba(27,28,34,0.09)",
        "cursor": "#1B1E28",
        "audio": "#F24F7C",
        "audio_soft": "rgba(242,79,124,0.14)",
        "mic": "#2F76E8",
        "mic_soft": "rgba(47,118,232,0.13)",
        "shadow": "rgba(23,26,33,0.07)",
    },
    "dark": {
        "bg": "#1C1F27",
        "ink": "#F3F5F9",
        "sub": "#A3A9B6",
        "muted": "#7E8594",
        "card": "#262A35",
        "well": "#20232D",
        "border": "rgba(255,255,255,0.10)",
        "grid": "rgba(255,255,255,0.08)",
        "cursor": "#F4F5F8",
        "audio": "#FF6B8E",
        "audio_soft": "rgba(255,107,142,0.16)",
        "mic": "#5B95FF",
        "mic_soft": "rgba(91,149,255,0.16)",
        "shadow": "rgba(0,0,0,0.28)",
    },
}

COPY = {
    "": {
        "suffix": "",
        "tagline": ("Your computers,", "working as one."),
        "badges": ["Native feel", "Clipboard", "Drag & drop", "Linux desktop", "Audio & mic wiring", "P2P · Encrypted"],
        "ports": {"audio_out": "Audio output", "audio_in": "Audio input", "mic_out": "Microphone output", "mic_in": "Microphone input"},
        "alt": "Oink — Oink Is Not only a KVM. Your computers, working as one.",
    },
    "zh-CN": {
        "suffix": "-zh-CN",
        "tagline": ("你的电脑，", "合而为一。"),
        "badges": ["原生手感", "剪贴板共享", "跨设备拖拽", "支持 Linux 桌面", "音频/麦克风连线", "P2P 加密传输"],
        "ports": {"audio_out": "音频输出", "audio_in": "音频输入", "mic_out": "麦克风输出", "mic_in": "麦克风输入"},
        "alt": "Oink — Oink Is Not only a KVM。你的电脑，合而为一",
    },
    "ja": {
        "suffix": "-ja",
        "tagline": ("あなたのパソコンを、", "ひとつに。"),
        "badges": ["ネイティブ操作感", "クリップボード", "ドラッグ＆ドロップ", "Linux デスクトップ", "音声・マイク配線", "P2P・暗号化"],
        "ports": {"audio_out": "オーディオ出力", "audio_in": "オーディオ入力", "mic_out": "マイク出力", "mic_in": "マイク入力"},
        "alt": "Oink — Oink Is Not only a KVM。あなたのパソコンを、ひとつに。",
    },
    "ko": {
        "suffix": "-ko",
        "tagline": ("당신의 컴퓨터를,", "하나로."),
        "badges": ["네이티브 조작감", "클립보드 공유", "드래그 앤 드롭", "Linux 데스크톱", "오디오·마이크 연결", "P2P · 암호화"],
        "ports": {"audio_out": "오디오 출력", "audio_in": "오디오 입력", "mic_out": "마이크 출력", "mic_in": "마이크 입력"},
        "alt": "Oink — Oink Is Not only a KVM. 당신의 컴퓨터를, 하나로.",
    },
}

FONT_STACK = "'Noto Sans','Noto Sans CJK SC','Noto Sans CJK JP','Noto Sans CJK KR',sans-serif"


@lru_cache(maxsize=None)
def _font(size: int, bold: bool, cjk: bool) -> ImageFont.FreeTypeFont:
    path = (CJK_BOLD if bold else CJK_REGULAR) if cjk else (LATIN_BOLD if bold else LATIN_REGULAR)
    return ImageFont.truetype(str(path), size)


def text_width(text: str, size: int, bold: bool = False) -> float:
    total = 0.0
    for part in re.split(f"({CJK_RE.pattern}+)", text):
        if part:
            total += _font(size, bold, bool(CJK_RE.search(part))).getlength(part)
    return total


def fit_size(text: str, base: int, max_width: float, bold: bool = False) -> int:
    size = base
    while size > 15 and text_width(text, size, bold) > max_width:
        size -= 1
    return size


def font_family(text: str) -> str:
    return "'Noto Sans CJK SC','Noto Sans CJK JP','Noto Sans CJK KR','Noto Sans',sans-serif" if CJK_RE.search(text) else FONT_STACK


def logo_mark(x: float, y: float, scale: float, cursor_color: str) -> str:
    return (
        f'<g transform="translate({x} {y}) scale({scale})">'
        '<path d="M20.5 32C20.5 46 31 54.5 45 54.5A9.5 9.5 0 1 0 36.3 41.2" fill="none" stroke="#FF6F91" stroke-width="5.5" stroke-linecap="round"/>'
        f'<path d="M9 6V39L33.5 29.5Q23.5 15.5 9 6Z" fill="{cursor_color}" stroke="{cursor_color}" stroke-width="5" stroke-linejoin="round"/>'
        "</g>"
    )


BADGE_ICONS = {
    "keyboard": '<rect x="2.5" y="6" width="19" height="12" rx="2.4"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7.5 14h9"/>',
    "clipboard": '<path d="M8.5 5H6.8A2.3 2.3 0 0 0 4.5 7.3v11.4A2.3 2.3 0 0 0 6.8 21h10.4a2.3 2.3 0 0 0 2.3-2.3V7.3A2.3 2.3 0 0 0 17.2 5h-1.7"/><rect x="8.5" y="3" width="7" height="4" rx="1.4"/>',
    "drag": '<rect x="3" y="3" width="13" height="13" rx="2" stroke-dasharray="3.2 2.6"/><path d="M13.5 12.5v8.5l2.3-2.3 1.8 3 1.5-.9-1.8-2.9h3.2z" fill="currentColor" stroke="none"/>',
    "linux": '<path d="M12 3.2c-2.7 0-4.2 2.1-4.3 5.2-.1 2-1 3.2-1.7 4.6-.4.8.2 1.5 1.1 1.3l1.2-.3c.5 1.7 1.8 2.8 3.7 2.8s3.2-1.1 3.7-2.8l1.2.3c.9.2 1.5-.5 1.1-1.3-.7-1.4-1.6-2.6-1.7-4.6-.1-3.1-1.6-5.2-4.3-5.2z"/><path d="M9.8 11.2c.6.9 1.3 1.4 2.2 1.4s1.6-.5 2.2-1.4"/><circle cx="10.2" cy="8.4" r=".65" fill="currentColor" stroke="none"/><circle cx="13.8" cy="8.4" r=".65" fill="currentColor" stroke="none"/><path d="M11.3 9.4h1.4l-.7.8z" fill="currentColor" stroke="none"/><path d="M8.6 18.6c1-.5 1.9-.6 2.8-.4M15.4 18.6c-1-.5-1.9-.6-2.8-.4"/>',
    "cable": '<path d="M4.8 15.2c5.2 0 5.2-10.4 10.4-10.4"/><circle cx="4.8" cy="15.2" r="2.2"/><circle cx="15.2" cy="4.8" r="2.2"/>',
    "lock": '<rect x="5" y="10.5" width="14" height="10" rx="2.4"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3M12 14.5v2.5"/>',
}

OS_ICONS = {
    "win": ('0 0 88 88', '<path d="M0 12.4 35.7 7.5v34.4L0 42.2zM35.7 45.9v34.5L0 75.5V45.7zM40 6.9 87.3 0v41.5L40 41.9zM87.3 46.3v41.3L40 80.9V46.2z" fill="currentColor"/>'),
    "mac": ('0 0 24 24', '<path d="M15.6 1.5c.1 1.3-.4 2.6-1.2 3.5-.8.9-2 1.6-3.1 1.5-.1-1.3.5-2.6 1.2-3.4.8-.9 2.1-1.5 3.1-1.6zM19.6 17c-.5 1.2-.8 1.7-1.5 2.8-1 1.5-2.3 3.3-4 3.3-1.5 0-1.9-1-3.9-1s-2.5 1-4 1c-1.7 0-2.9-1.7-3.9-3.1C-.4 15.9-.6 11.1 1 8.6c1.2-1.8 3-2.8 4.8-2.8s2.9 1 4.4 1c1.4 0 2.3-1 4.4-1 1.6 0 3.2.9 4.4 2.3-3.9 2.1-3.3 7.6.6 8.9z" fill="currentColor"/>'),
    "linux": ('0 0 24 24', '<rect x="2.2" y="3.2" width="19.6" height="13.6" rx="2.2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M8 21h8M12 16.8V21" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>'),
}

SPEAKER = '<path d="M1.5 5.8h2.3L7.2 3v10L3.8 10.2H1.5z" fill="currentColor"/><path d="M9.2 5.6a3.4 3.4 0 0 1 0 4.8M11.6 3.8a6.6 6.6 0 0 1 0 8.4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>'
MIC = '<rect x="5.7" y="1.7" width="4.6" height="8" rx="2.3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M4.2 7.4v.7a3.8 3.8 0 0 0 7.6 0v-.7M8 11.9v2.4M5.9 14.3h4.2" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>'


def jack(cx: float, cy: float, color: str, soft: str) -> str:
    return (
        f'<circle cx="{cx}" cy="{cy}" r="13" fill="{soft}"/>'
        f'<circle cx="{cx}" cy="{cy}" r="8.5" fill="{color}"/>'
        f'<circle cx="{cx}" cy="{cy}" r="3.2" fill="#FFFFFF" fill-opacity="0.92"/>'
    )


def slider(x: float, y: float, w: float, ratio: float, color: str, well: str) -> str:
    fill_w = round(w * ratio, 1)
    return (
        f'<rect x="{x}" y="{y}" width="{w}" height="6" rx="3" fill="{well}"/>'
        f'<rect x="{x}" y="{y}" width="{fill_w}" height="6" rx="3" fill="{color}"/>'
        f'<circle cx="{x + fill_w}" cy="{y + 3}" r="5.5" fill="{color}"/>'
    )


def wire_path(sx: float, sy: float, tx: float, ty: float) -> str:
    dx = abs(tx - sx)
    c = min(150, max(42, dx * 0.5))
    sag = min(40, max(8, (dx + abs(ty - sy)) * 0.10))
    ex, ey = tx - 11, ty
    return f"M{sx} {sy}C{sx + c} {sy + sag} {tx - c} {ty + sag} {ex} {ey}"


def wire(sx: float, sy: float, tx: float, ty: float, color: str, marker: str) -> str:
    d = wire_path(sx + 6, sy, tx - 3, ty)
    return (
        f'<path d="{d}" fill="none" stroke="{color}" stroke-width="3.4" stroke-linecap="round" marker-end="url(#{marker})"/>'
        f'<path d="{d}" fill="none" stroke="#FFFFFF" stroke-opacity="0.55" stroke-width="4.6" stroke-linecap="round" stroke-dasharray="2.5 12"/>'
    )


def check_port_fit(label: str, pct: str, card_w: int) -> None:
    if 50 + text_width(label, 19) + 12 + text_width(pct, 17) > card_w - 22:
        raise ValueError(f"port label {label!r} collides with {pct!r} on a {card_w}px card")


def card_shell(x: int, y: int, w: int, h: int, os_key: str, title: str, theme: dict) -> tuple[str, int]:
    vb, icon = OS_ICONS[os_key]
    icon_size = 24 if os_key == "win" else 26
    icon_y = y + 18 + (26 - icon_size) / 2
    header = (
        f'<g transform="translate({x + 20} {icon_y})">'
        f'<svg width="{icon_size}" height="{icon_size}" viewBox="{vb}" style="color:{theme["sub"]}">{icon}</svg></g>'
        f'<text x="{x + 54}" y="{y + 38}" font-family="{FONT_STACK}" font-size="23" font-weight="700" fill="{theme["ink"]}">{title}</text>'
        f'<circle cx="{x + w - 22}" cy="{y + 30}" r="4.5" fill="#2FBF71"/>'
        f'<line x1="{x + 1}" y1="{y + 58}" x2="{x + w - 1}" y2="{y + 58}" stroke="{theme["border"]}" stroke-width="1.5"/>'
    )
    rect = (
        f'<rect x="{x}" y="{y + 5}" width="{w}" height="{h}" rx="20" fill="{theme["shadow"]}"/>'
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="20" fill="{theme["card"]}" stroke="{theme["border"]}" stroke-width="1.6"/>'
    )
    return rect + header, y + 58


def build_svg(lang: str, mode: str) -> str:
    copy = COPY[lang]
    t = THEMES[mode]
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}">',
        "<defs>",
        f'<clipPath id="frame"><rect width="{WIDTH}" height="{HEIGHT}" rx="{RADIUS}"/></clipPath>',
        f'<pattern id="dots" width="24" height="24" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r="1.6" fill="{t["grid"]}"/></pattern>',
        f'<marker id="arrow-audio" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto"><path d="M0 0L10 5L0 10z" fill="{t["audio"]}"/></marker>',
        f'<marker id="arrow-mic" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto"><path d="M0 0L10 5L0 10z" fill="{t["mic"]}"/></marker>',
        "</defs>",
        f'<rect width="{WIDTH}" height="{HEIGHT}" rx="{RADIUS}" fill="{t["bg"]}"/>',
        '<g clip-path="url(#frame)">',
        '<rect x="896" y="48" width="760" height="464" rx="28" fill="url(#dots)"/>',
        f'<rect x="896" y="48" width="760" height="464" rx="28" fill="none" stroke="{t["border"]}" stroke-width="1.4"/>',
    ]

    parts.append(logo_mark(104, 108, 2.0, t["cursor"]))
    wordmark_w = text_width("Oink", 96, bold=True) - 8
    tag_x = max(464, 228 + wordmark_w + 22)
    parts.append(f'<text x="228" y="216" font-family="{FONT_STACK}" font-size="96" font-weight="700" letter-spacing="-2" fill="{t["ink"]}">Oink</text>')

    line1, line2 = copy["tagline"]
    tag_size = fit_size(line1, 40, 884 - tag_x - 28, bold=True)
    tag_family = font_family(line1)
    parts.append(f'<text x="{tag_x}" y="180" font-family="{tag_family}" font-size="{tag_size}" font-weight="700" fill="{t["ink"]}">{escape(line1)}</text>')
    parts.append(f'<text x="{tag_x}" y="236" font-family="{tag_family}" font-size="{tag_size}" font-weight="700" fill="{t["ink"]}">{escape(line2)}</text>')

    kinds = ["keyboard", "clipboard", "drag", "linux", "cable", "lock"]
    badge_size = min(fit_size(label, 22, 182) for label in copy["badges"])
    for i, (kind, label) in enumerate(zip(kinds, copy["badges"])):
        col, row = i % 3, i // 3
        bx, by = 108 + col * 260, 316 + row * 86
        right_edge = bx + 52 + text_width(label, badge_size)
        limit = (108 + (col + 1) * 260 - 16) if col < 2 else (896 - 24)
        if right_edge > limit:
            raise ValueError(f"badge {label!r} overflows into next column: {right_edge} > {limit}")
        icon_color = t["audio"] if kind == "cable" else ("#3B82F6" if kind == "linux" and mode == "light" else ("#6B9BFF" if kind == "linux" else t["sub"]))
        parts.append(f'<rect x="{bx}" y="{by}" width="44" height="44" rx="12" fill="{t["well"]}" stroke="{t["border"]}"/>')
        parts.append(f'<g transform="translate({bx + 10} {by + 10})" style="color:{icon_color}"><svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{BADGE_ICONS[kind]}</svg></g>')
        parts.append(f'<text x="{bx + 52}" y="{by + 29}" font-family="{font_family(label)}" font-size="{badge_size}" font-weight="500" fill="{t["sub"]}">{escape(label)}</text>')

    # Card 1: Linux (audio source)
    lx, ly, lw, lh = 918, 102, 272, 128
    shell, port_top = card_shell(lx, ly, lw, lh, "linux", "Linux", t)
    parts.append(shell)
    ay = port_top + 36
    check_port_fit(copy["ports"]["audio_out"], "100%", lw)
    parts.append(f'<g transform="translate({lx + 20} {ay - 10})"><svg width="20" height="20" viewBox="0 0 16 16" style="color:{t["sub"]}">{SPEAKER}</svg></g>')
    parts.append(f'<text x="{lx + 50}" y="{ay + 6}" font-family="{font_family(copy["ports"]["audio_out"])}" font-size="19" fill="{t["sub"]}">{escape(copy["ports"]["audio_out"])}</text>')
    parts.append(f'<text x="{lx + lw - 22}" y="{ay + 6}" text-anchor="end" font-family="{FONT_STACK}" font-size="17" fill="{t["muted"]}">100%</text>')

    # Card 2: Windows (audio + mic receiver)
    wx, wy, ww, wh = 1378, 78, 252, 202
    shell, w_top = card_shell(wx, wy, ww, wh, "win", "Windows", t)
    parts.append(shell)
    win_ay, win_my = w_top + 32, w_top + 96
    for py, key, glyph, color in [(win_ay, "audio_in", SPEAKER, t["audio"]), (win_my, "mic_in", MIC, t["mic"])]:
        if 50 + text_width(copy["ports"][key], 19) > ww - 22:
            raise ValueError(f"port label {copy['ports'][key]!r} overflows the Windows card")
        parts.append(f'<g transform="translate({wx + 20} {py - 10})"><svg width="20" height="20" viewBox="0 0 16 16" style="color:{t["sub"]}">{glyph}</svg></g>')
        parts.append(f'<text x="{wx + 50}" y="{py + 6}" font-family="{font_family(copy["ports"][key])}" font-size="19" fill="{t["sub"]}">{escape(copy["ports"][key])}</text>')
        parts.append(slider(wx + 50, py + 18, ww - 74, 0.68 if key == "audio_in" else 0.8, color, t["well"]))

    # Card 3: macOS (microphone source)
    mx, my, mw, mh = 956, 336, 296, 128
    shell, m_top = card_shell(mx, my, mw, mh, "mac", "macOS", t)
    parts.append(shell)
    my_port = m_top + 36
    check_port_fit(copy["ports"]["mic_out"], "80%", mw)
    parts.append(f'<g transform="translate({mx + 20} {my_port - 10})"><svg width="20" height="20" viewBox="0 0 16 16" style="color:{t["sub"]}">{MIC}</svg></g>')
    parts.append(f'<text x="{mx + 50}" y="{my_port + 6}" font-family="{font_family(copy["ports"]["mic_out"])}" font-size="19" fill="{t["sub"]}">{escape(copy["ports"]["mic_out"])}</text>')
    parts.append(f'<text x="{mx + mw - 22}" y="{my_port + 6}" text-anchor="end" font-family="{FONT_STACK}" font-size="17" fill="{t["muted"]}">80%</text>')

    parts.append(wire(lx + lw, ay, wx, win_ay, t["audio"], "arrow-audio"))
    parts.append(wire(mx + mw, my_port, wx, win_my, t["mic"], "arrow-mic"))

    parts.append(jack(lx + lw, ay, t["audio"], t["audio_soft"]))
    parts.append(jack(wx, win_ay, t["audio"], t["audio_soft"]))
    parts.append(jack(wx, win_my, t["mic"], t["mic_soft"]))
    parts.append(jack(mx + mw, my_port, t["mic"], t["mic_soft"]))

    parts.append("</g></svg>")
    return "".join(parts)


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="oink-banners-") as tmp:
        for lang, copy in COPY.items():
            for mode in ("light", "dark"):
                svg_path = Path(tmp) / f"banner{copy['suffix']}-{mode}.svg"
                png_path = OUT_DIR / f"banner{copy['suffix']}-{mode}.png"
                svg_path.write_text(build_svg(lang, mode), encoding="utf-8")
                subprocess.run(["rsvg-convert", "-w", str(WIDTH), "-h", str(HEIGHT), "-o", str(png_path), str(svg_path)], check=True)
                print(f"wrote {png_path.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
