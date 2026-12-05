#!/usr/bin/env python3
"""
Renders the Creeper Launcher signature Creeper-face icon mark to crisp PNGs.
Features:
- Material 3 gunpowder-charcoal squircle plate with subtle emerald ambient glow and border
- Crisp 8x8 pixelated Creeper face in vibrant emerald greens (#4ADE80 / #22C55E / #16A34A)
- Deep gunpowder-black eyes, nose bridge, and classic Creeper frown (#070B08)
- Full anti-aliasing via signed distance fields (SDF) on the squircle & crisp pixel cells
"""
import math
import struct
import zlib
from pathlib import Path

# 8x8 Creeper face mask: 1 = eye/mouth cutout, 0 = green creeper skin
CREEPER_CUTOUT = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 1, 1, 0],
    [0, 1, 1, 0, 0, 1, 1, 0],
    [0, 0, 0, 1, 1, 0, 0, 0],
    [0, 0, 1, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 0, 0],
    [0, 0, 1, 0, 0, 1, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 0],
]

# Subtle mottled Minecraft Creeper pixel shade variations (top-left brighter, bottom deeper)
CREEPER_SHADE = [
    [1.06, 0.96, 1.04, 1.10, 1.02, 0.94, 1.05, 0.98],
    [0.95, 1.00, 1.00, 1.06, 0.96, 1.00, 1.00, 1.04],
    [1.02, 1.00, 1.00, 0.92, 1.04, 1.00, 1.00, 0.95],
    [1.08, 0.94, 1.04, 1.00, 1.00, 1.06, 0.94, 1.00],
    [0.94, 1.05, 1.00, 1.00, 1.00, 1.00, 1.03, 0.92],
    [0.98, 0.90, 1.00, 1.00, 1.00, 1.00, 0.92, 0.97],
    [0.90, 0.97, 1.00, 0.88, 0.94, 1.00, 0.95, 0.88],
    [0.86, 0.92, 0.89, 0.95, 0.88, 0.93, 0.87, 0.85],
]


def render_creeper_icon(width=1024, height=1024):
    cx = width * 0.5
    cy = height * 0.5

    face_size = width * 0.56
    ox = cx - face_size * 0.5
    oy = cy - face_size * 0.5
    face_r = width * 0.045

    tile_half_w = width * 0.43
    tile_half_h = height * 0.43
    tile_r = width * 0.21

    glow_radius = width * 0.055
    shadow_offset = width * 0.012
    pixels = bytearray(width * height * 4)

    def sd_rounded_box(px, py, hw, hh, r):
        qx = abs(px) - hw + r
        qy = abs(py) - hh + r
        return min(max(qx, qy), 0.0) + math.hypot(max(qx, 0.0), max(qy, 0.0)) - r

    idx = 0
    for y in range(height):
        py = y + 0.5
        dy_center = py - cy
        v_grad = y / height
        for x in range(width):
            px = x + 0.5
            dx_center = px - cx

            d_tile = sd_rounded_box(dx_center, dy_center, tile_half_w, tile_half_h, tile_r)

            alpha_glow = 0.0
            if d_tile > 0.0 and d_tile < glow_radius:
                alpha_glow = ((1.0 - d_tile / glow_radius) ** 2) * 0.42

            tile_alpha = max(0.0, min(1.0, 0.5 - d_tile))
            if tile_alpha <= 0.0 and alpha_glow <= 0.0:
                idx += 4
                continue

            # Gunpowder charcoal dark emerald plate
            pr = int(13 - 4 * v_grad)
            pg = int(22 - 7 * v_grad)
            pb = int(15 - 5 * v_grad)
            pa = int(255 * tile_alpha)

            # Subtle inner emerald pixel border along squircle edge
            stroke_d = abs(d_tile + width * 0.004)
            if stroke_d < width * 0.006:
                s_factor = (1.0 - stroke_d / (width * 0.006)) * 0.65 * tile_alpha
                pr = int(pr * (1 - s_factor) + 52 * s_factor)
                pg = int(pg * (1 - s_factor) + 180 * s_factor)
                pb = int(pb * (1 - s_factor) + 96 * s_factor)

            # Subtle drop shadow behind the Creeper face block
            d_face_shadow = sd_rounded_box(
                dx_center, dy_center - shadow_offset, face_size * 0.5, face_size * 0.5, face_r
            )
            if d_face_shadow < width * 0.03:
                sh_a = ((1.0 - max(0.0, d_face_shadow) / (width * 0.03)) ** 2) * 0.55 * tile_alpha
                pr = int(pr * (1.0 - sh_a))
                pg = int(pg * (1.0 - sh_a))
                pb = int(pb * (1.0 - sh_a))

            # Creeper face square
            d_face = sd_rounded_box(dx_center, dy_center, face_size * 0.5, face_size * 0.5, face_r)
            face_alpha = max(0.0, min(1.0, 0.5 - d_face))
            if face_alpha > 0.0:
                u = max(0.0, min(0.9999, (px - ox) / face_size))
                v = max(0.0, min(0.9999, (py - oy) / face_size))
                gx = min(7, int(u * 8.0))
                gy = min(7, int(v * 8.0))

                if CREEPER_CUTOUT[gy][gx] == 1:
                    # Deep gunpowder-black eye/mouth cutout with subtle inner top shadow
                    cell_v = (v * 8.0) - gy
                    rim = 1.0 if cell_v > 0.14 else 0.7
                    fr = int(7 * rim)
                    fg = int(12 * rim)
                    fb = int(8 * rim)
                else:
                    shade = CREEPER_SHADE[gy][gx]
                    # Vibrant Creeper emerald green gradient top-to-bottom
                    base_r = (68.0 - 24.0 * v) * shade
                    base_g = (224.0 - 46.0 * v) * shade
                    base_b = (118.0 - 32.0 * v) * shade
                    # Slight bright pixel bevel at the very top edge of the face block
                    if v < 0.035:
                        base_r += 26.0
                        base_g += 24.0
                        base_b += 26.0
                    fr = max(0, min(255, int(base_r)))
                    fg = max(0, min(255, int(base_g)))
                    fb = max(0, min(255, int(base_b)))

                f = face_alpha * tile_alpha
                pr = int(pr * (1 - f) + fr * f)
                pg = int(pg * (1 - f) + fg * f)
                pb = int(pb * (1 - f) + fb * f)

            if tile_alpha < 1.0 and alpha_glow > 0.0:
                glow_r, glow_g, glow_b = 74, 222, 128
                ga = alpha_glow * (1.0 - tile_alpha)
                pr = int(pr * tile_alpha + glow_r * ga)
                pg = int(pg * tile_alpha + glow_g * ga)
                pb = int(pb * tile_alpha + glow_b * ga)
                pa = int(pa + 255 * ga)

            pixels[idx] = pr
            pixels[idx + 1] = pg
            pixels[idx + 2] = pb
            pixels[idx + 3] = min(255, pa)
            idx += 4

    raw = bytearray()
    for row in range(height):
        raw.append(0)
        raw.extend(pixels[row * width * 4 : (row + 1) * width * 4])
    compressed = zlib.compress(bytes(raw), 9)

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    header = b"\x89PNG\r\n\x1a\n"
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return header + chunk(b"IHDR", ihdr) + chunk(b"IDAT", compressed) + chunk(b"IEND", b"")


if __name__ == "__main__":
    out_dir = Path("packaging/android/res/drawable-nodpi")
    out_dir.mkdir(parents=True, exist_ok=True)
    out_path = out_dir / "launcher_icon.png"
    png_data = render_creeper_icon(1024, 1024)
    out_path.write_bytes(png_data)
    print(f"Generated {out_path} ({len(png_data)} bytes)")

    for size in (48, 128, 256):
        icon_path = Path(f"packaging/icons/hicolor/{size}x{size}/apps/horizon.png")
        if icon_path.parent.exists():
            icon_path.write_bytes(render_creeper_icon(size, size))
            print(f"Generated {icon_path}")
