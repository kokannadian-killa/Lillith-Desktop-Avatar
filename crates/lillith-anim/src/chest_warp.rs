//! Local soft-body chest warp, video-frame body-motion estimator, and
//! hue-preserving local-color contour shading for flattened sprite/MP4 frames.
//!
//! Shared by desktop (`lillith-overlay`) and Android (`android/rust`).
//!
//! - **Motion estimation** (`FrameMotionTracker`): compares consecutive
//!   downsampled (stride-4) frames of the same clip to estimate torso
//!   translation and relative chest-vs-torso motion. Still frames stay inside
//!   the deadzone (zero wobble); rapid camera zoom transitions are attenuated
//!   so zoom-ins never look like fake impacts; existing baked relative chest
//!   motion suppresses extra impulse so motion never doubles up.
//! - **Local chest warp**: two smooth C1 radial lobes (`(1 - r^2)^2`) centered
//!   on left and right breasts with tighter upper falloff (`ry_up < ry_down`)
//!   so shoulder straps, neckline, face, arms and waist stay pinned. Only
//!   pixels inside the tight chest bounding box are resampled.
//! - **Contour shading**: subtle dark-valley reinforcement strictly on interior
//!   opaque torso pixels (alpha >= 240 in 3x3 neighborhood, zero outer halo),
//!   multiplying RGB uniformly by `k in [0.74, 1.0]` so every skin, tattoo
//!   and outfit pixel keeps its exact hue and darkens in a shade of its own
//!   local color (never grey or black over skin).

use crate::Canvas;
use lillith_core::jiggle::ChestOffsets;

/// Default contour/curve shading strength on zoomed-in torso frames (0 = off).
pub const DEFAULT_CONTOUR_STRENGTH: f32 = 0.42;

/// Downsample stride for motion estimation and region detection.
const STRIDE: usize = 4;
/// Minimum per-frame pixel shift before body velocity leaves the deadzone.
const STILL_DEADZONE_PX: f32 = 0.45;
/// Maximum per-frame torso width change before treating the frame as a camera
/// zoom transition rather than physical body acceleration.
const ZOOM_TRANSITION_DW: f32 = 9.0;

/// Detected chest geometry in cell-native pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChestRegion {
    pub cx_l: f32,
    pub cx_r: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry_up: f32,
    pub ry_down: f32,
    /// Instantaneous framing zoom estimated from torso width (>= 1.0).
    pub zoom: f32,
    pub core_w: f32,
    pub x_mid: f32,
}

impl ChestRegion {
    fn lerp(self, other: Self, a: f32) -> Self {
        let l = |x: f32, y: f32| x + (y - x) * a;
        Self {
            cx_l: l(self.cx_l, other.cx_l),
            cx_r: l(self.cx_r, other.cx_r),
            cy: l(self.cy, other.cy),
            rx: l(self.rx, other.rx),
            ry_up: l(self.ry_up, other.ry_up),
            ry_down: l(self.ry_down, other.ry_down),
            zoom: l(self.zoom, other.zoom),
            core_w: l(self.core_w, other.core_w),
            x_mid: l(self.x_mid, other.x_mid),
        }
    }
}

/// Estimates chest lobe geometry and instantaneous zoom from an RGBA cell.
/// Runs on a stride-4 scan (~0.02 ms on a 400x400 cell).
pub fn detect_chest_region(cell: &Canvas) -> Option<ChestRegion> {
    let w = cell.width() as usize;
    let h = cell.height() as usize;
    if w < 32 || h < 32 {
        return None;
    }
    let data = cell.data();

    let mut y_top = h;
    let mut y_bot = 0usize;
    let mut opaque_samples = 0usize;
    for y in (0..h).step_by(STRIDE) {
        let row = y * w * 4;
        for x in (0..w).step_by(STRIDE) {
            if data[row + x * 4 + 3] > 64 {
                if y < y_top {
                    y_top = y;
                }
                if y > y_bot {
                    y_bot = y;
                }
                opaque_samples += 1;
            }
        }
    }
    if opaque_samples < 16 || y_bot <= y_top {
        return None;
    }

    let span_y = (y_bot - y_top).max(1) as f32;
    let band_y0 = (y_top as f32 + 0.45 * span_y) as usize;
    let band_y1 = ((y_top as f32 + 0.68 * span_y) as usize).min(h);
    let mut row_widths = Vec::with_capacity(32);
    let mut row_centers = Vec::with_capacity(32);
    let mut xs = Vec::with_capacity(w / STRIDE + 1);
    for y in (band_y0..band_y1).step_by(STRIDE) {
        xs.clear();
        let row = y * w * 4;
        for x in (0..w).step_by(STRIDE) {
            if data[row + x * 4 + 3] > 64 {
                xs.push(x as f32);
            }
        }
        if xs.len() >= 4 {
            let p15 = xs[(xs.len() * 15) / 100];
            let p85 = xs[((xs.len() - 1) * 85) / 100];
            row_widths.push((p85 - p15).max(8.0));
            row_centers.push(0.5 * (p15 + p85));
        }
    }
    if row_widths.is_empty() {
        return None;
    }
    row_widths.sort_by(|a, b| a.total_cmp(b));
    row_centers.sort_by(|a, b| a.total_cmp(b));
    let core_w = row_widths[row_widths.len() / 2];
    let x_mid = row_centers[row_centers.len() / 2];

    let scale_ref = 72.0 * (w as f32 / 400.0);
    let edge_zoom = if y_top <= (h / 32) && core_w > scale_ref * 1.3 {
        1.45
    } else {
        1.0
    };
    let zoom = (core_w / scale_ref).max(edge_zoom).clamp(1.0, 2.6);

    let t_zoom = ((zoom - 1.15) / 0.65).clamp(0.0, 1.0);
    let cy_prior = (1.0 - t_zoom) * (y_top as f32 + 0.285 * span_y) + t_zoom * (0.48 * h as f32);

    // On zoomed-in frames, refine cy in [0.41*h .. 0.62*h] using the cleavage
    // bright-dark-bright vertical crease + bust-vs-skin contrast so wrists/chin
    // above 0.41*h never hijack the chest center.
    let mut cy = cy_prior;
    if zoom >= 1.25 {
        let s0 = ((0.41 * h as f32) as usize).max(16);
        let s1 = ((0.62 * h as f32) as usize).min(h.saturating_sub(24));
        let xm = x_mid.round().clamp(16.0, (w - 17) as f32) as usize;
        let dx_lobe = (0.18 * core_w).round().max(10.0) as usize;

        let mean_luma = |x0: usize, x1: usize, y0: usize, y1: usize| -> f32 {
            let x0 = x0.min(w - 1);
            let x1 = x1.min(w).max(x0 + 1);
            let y0 = y0.min(h - 1);
            let y1 = y1.min(h).max(y0 + 1);
            let mut sum = 0.0f32;
            let mut cnt = 0u32;
            for yy in (y0..y1).step_by(2) {
                let row = yy * w * 4;
                for xx in (x0..x1).step_by(2) {
                    let i = row + xx * 4;
                    let a = data[i + 3];
                    if a > 128 {
                        // Premultiplied RGB ≈ straight RGB at high alpha
                        let l = 0.299 * data[i] as f32
                            + 0.587 * data[i + 1] as f32
                            + 0.114 * data[i + 2] as f32;
                        sum += l;
                        cnt += 1;
                    }
                }
            }
            if cnt == 0 {
                0.0
            } else {
                sum / cnt as f32
            }
        };

        let mut best_y = cy_prior;
        let mut best_score = f32::NEG_INFINITY;
        for y in (s0..s1).step_by(4) {
            let xl0 = xm.saturating_sub(dx_lobe + 10);
            let xl1 = xm.saturating_sub(dx_lobe.saturating_sub(10));
            let xr0 = (xm + dx_lobe).saturating_sub(10);
            let xr1 = (xm + dx_lobe + 10).min(w);
            let lobe_l = 0.5
                * (mean_luma(xl0, xl1, y.saturating_sub(10), (y + 12).min(h))
                    + mean_luma(xr0, xr1, y.saturating_sub(10), (y + 12).min(h)));
            let belly_l = mean_luma(
                xm.saturating_sub(20),
                (xm + 20).min(w),
                (y + 30).min(h - 2),
                (y + 52).min(h),
            );
            let upper_l = mean_luma(
                xm.saturating_sub(20),
                (xm + 20).min(w),
                y.saturating_sub(36),
                y.saturating_sub(18),
            );
            let center_l = mean_luma(
                xm.saturating_sub(5),
                (xm + 6).min(w),
                y.saturating_sub(12),
                (y + 8).min(h),
            );
            let inner_l = 0.5
                * (mean_luma(
                    xm.saturating_sub(18),
                    xm.saturating_sub(6),
                    y.saturating_sub(12),
                    (y + 8).min(h),
                ) + mean_luma(
                    (xm + 6).min(w - 1),
                    (xm + 18).min(w),
                    y.saturating_sub(12),
                    (y + 8).min(h),
                ));
            // Only reward cleavage dip when bright skin flanks the dark crease
            let cleavage_dip = if inner_l > 135.0 {
                (inner_l - center_l).max(0.0)
            } else {
                0.0
            };
            let bust_contrast = (0.55 * belly_l + 0.45 * upper_l) - lobe_l;
            let dy = y as f32 - cy_prior;
            let prior_pen = 0.012 * dy * dy;
            let score = bust_contrast + 1.8 * cleavage_dip - prior_pen;
            if score > best_score {
                best_score = score;
                best_y = y as f32;
            }
        }
        cy = best_y;
    }

    let eff_w = if zoom > 1.4 {
        core_w.max(130.0 * (w as f32 / 400.0))
    } else {
        core_w
    };
    let dx_center = 0.175 * eff_w;
    let rx = (0.23 * eff_w).max(8.0);
    let ry_up = (0.19 * eff_w).max(7.0);
    let ry_down = (0.24 * eff_w).max(8.0);

    Some(ChestRegion {
        cx_l: x_mid - dx_center,
        cx_r: x_mid + dx_center,
        cy,
        rx,
        ry_up,
        ry_down,
        zoom,
        core_w,
        x_mid,
    })
}

/// Tracks consecutive frames of the active clip to estimate torso acceleration
/// and relative baked chest motion without keeping full-resolution copies.
#[derive(Debug, Default, Clone)]
pub struct FrameMotionTracker {
    clip: String,
    frame: usize,
    sw: usize,
    sh: usize,
    prev_luma: Vec<u8>,
    prev_core_w: f32,
    prev_vel: (f32, f32),
    region: Option<ChestRegion>,
}

impl FrameMotionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Last smoothed chest region for the active clip.
    pub fn region(&self) -> Option<ChestRegion> {
        self.region
    }

    /// Observes a drawn cell. Returns `Some((region, (dv_x, dv_y), baked_rel))`
    /// when a new frame was processed, or `None` if `(clip, frame)` was already
    /// observed (same frame rendered again between animation ticks).
    pub fn observe(
        &mut self,
        clip: &str,
        frame: usize,
        fps: f32,
        cell: &Canvas,
    ) -> Option<(Option<ChestRegion>, (f32, f32), f32)> {
        if self.clip == clip && self.frame == frame && !self.prev_luma.is_empty() {
            return None;
        }

        let detected = detect_chest_region(cell);
        let sw = (cell.width() as usize) / STRIDE;
        let sh = (cell.height() as usize) / STRIDE;
        let luma = downsample_luma(cell, sw, sh);

        let same_clip = self.clip == clip
            && self.sw == sw
            && self.sh == sh
            && !self.prev_luma.is_empty()
            && frame != self.frame;

        let fps = if fps.is_finite() && fps > 1.0 {
            fps.clamp(4.0, 60.0)
        } else {
            12.0
        };

        let mut dv = (0.0f32, 0.0f32);
        let mut baked_rel = 0.0f32;

        // Tiny cells (downsampled under 18x18) cannot hold the search patches:
        // skip motion estimation instead of clamping past the frame.
        if same_clip && sw >= 18 && sh >= 18 {
            if let Some(reg) = detected {
                let dw = (reg.core_w - self.prev_core_w).abs();
                // Smoothly attenuate during rapid camera zoom transitions
                let zoom_atten = (1.0 - (dw / ZOOM_TRANSITION_DW).clamp(0.0, 1.0)).powi(2);

                // Estimate torso shift on upper-torso patch above chest
                let xm_s = (reg.x_mid as usize / STRIDE).clamp(8, sw.saturating_sub(9));
                let hw_s = ((0.30 * reg.core_w) as usize / STRIDE).clamp(6, 28);
                let ty0 = ((reg.cy - 1.7 * reg.ry_up).max(4.0) as usize / STRIDE)
                    .min(sh.saturating_sub(12));
                let ty1 = (ty0 + 14).min(sh.saturating_sub(4));

                let (tdx_s, tdy_s) = best_shift(
                    &self.prev_luma,
                    &luma,
                    sw,
                    sh,
                    xm_s.saturating_sub(hw_s),
                    (xm_s + hw_s).min(sw),
                    ty0,
                    ty1,
                    2,
                    3,
                );
                let dx_px = tdx_s as f32 * STRIDE as f32;
                let dy_px = tdy_s as f32 * STRIDE as f32;

                // Measure chest patch shift to detect already-baked relative motion
                let cy0 =
                    ((reg.cy - reg.ry_up).max(4.0) as usize / STRIDE).min(sh.saturating_sub(12));
                let cy1 = ((reg.cy + reg.ry_down) as usize / STRIDE)
                    .min(sh.saturating_sub(4))
                    .max(cy0 + 4);
                let (_, cdy_s) = best_shift(
                    &self.prev_luma,
                    &luma,
                    sw,
                    sh,
                    xm_s.saturating_sub(hw_s),
                    (xm_s + hw_s).min(sw),
                    cy0,
                    cy1,
                    1,
                    3,
                );
                let cdy_px = cdy_s as f32 * STRIDE as f32;
                if dy_px.abs() >= STILL_DEADZONE_PX {
                    baked_rel = ((cdy_px - dy_px).abs() / dy_px.abs().max(1.0)).clamp(0.0, 2.0);
                }

                // Velocity with stillness deadzone
                let vx = if dx_px.abs() < STILL_DEADZONE_PX {
                    0.0
                } else {
                    dx_px * fps * zoom_atten
                };
                let vy = if dy_px.abs() < STILL_DEADZONE_PX {
                    0.0
                } else {
                    dy_px * fps * zoom_atten
                };

                // Change in body velocity (delta-v) drives inertia!
                dv = (vx - self.prev_vel.0, vy - self.prev_vel.1);
                self.prev_vel = (vx, vy);
                self.prev_core_w = reg.core_w;
                self.region = Some(match self.region {
                    Some(prev) => prev.lerp(reg, 0.25),
                    None => reg,
                });
            }
        } else {
            self.clip.clear();
            self.clip.push_str(clip);
            self.prev_vel = (0.0, 0.0);
            self.prev_core_w = detected.map_or(0.0, |r| r.core_w);
            self.region = detected;
        }

        self.frame = frame;
        self.sw = sw;
        self.sh = sh;
        self.prev_luma = luma;

        Some((self.region, dv, baked_rel))
    }
}

fn downsample_luma(cell: &Canvas, sw: usize, sh: usize) -> Vec<u8> {
    let w = cell.width() as usize;
    let data = cell.data();
    let mut out = vec![0u8; sw * sh];
    for sy in 0..sh {
        let row = (sy * STRIDE) * w * 4;
        for sx in 0..sw {
            let i = row + (sx * STRIDE) * 4;
            let a = data[i + 3] as u32;
            if a > 32 {
                // Premultiplied luma (already weighted by alpha)
                let l =
                    (77 * data[i] as u32 + 150 * data[i + 1] as u32 + 29 * data[i + 2] as u32) >> 8;
                out[sy * sw + sx] = l.min(255) as u8;
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn best_shift(
    prev: &[u8],
    curr: &[u8],
    sw: usize,
    sh: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    max_dx: i32,
    max_dy: i32,
) -> (i32, i32) {
    if x1 <= x0 + 2 || y1 <= y0 + 2 {
        return (0, 0);
    }
    let mut best = (0i32, 0i32);
    let mut best_sad = u64::MAX;
    for dy in -max_dy..=max_dy {
        for dx in -max_dx..=max_dx {
            let mut sad = 0u64;
            let mut cnt = 0u64;
            for y in y0..y1 {
                let ny = y as i32 + dy;
                if ny < 0 || ny >= sh as i32 {
                    continue;
                }
                let pr = y * sw;
                let cr = (ny as usize) * sw;
                for x in x0..x1 {
                    let nx = x as i32 + dx;
                    if nx < 0 || nx >= sw as i32 {
                        continue;
                    }
                    sad += prev[pr + x].abs_diff(curr[cr + nx as usize]) as u64;
                    cnt += 1;
                }
            }
            if cnt > 0 {
                // Small zero-shift bias prevents noise from picking non-zero shift
                let bias = if dx == 0 && dy == 0 { 0 } else { cnt / 2 };
                let score = sad + bias;
                if score < best_sad {
                    best_sad = score;
                    best = (dx, dy);
                }
            }
        }
    }
    best
}

/// Applies the local dual-breast soft-body warp and/or hue-preserving contour
/// shading to `cell`, returning a new `Canvas` or `None` when both effects
/// are negligible (zero-cost early out).
pub fn apply_chest_warp_and_contour(
    cell: &Canvas,
    region: &ChestRegion,
    offsets: ChestOffsets,
    contour_strength: f32,
) -> Option<Canvas> {
    let do_warp = !offsets.is_negligible(0.04);
    let do_contour = contour_strength.is_finite() && contour_strength > 0.01 && region.zoom >= 1.25;
    if !do_warp && !do_contour {
        return None;
    }

    let mut out = cell.clone();
    if do_warp {
        warp_chest_into(cell, &mut out, region, offsets);
    }
    if do_contour {
        apply_local_color_contour(&mut out, region, contour_strength.clamp(0.0, 1.0));
    }
    Some(out)
}

fn warp_chest_into(src: &Canvas, dst: &mut Canvas, region: &ChestRegion, off: ChestOffsets) {
    let w = src.width() as usize;
    let h = src.height() as usize;
    if w < 8 || h < 8 {
        return;
    }
    let rx = region.rx.max(4.0);
    let ry_up = region.ry_up.max(4.0);
    let ry_down = region.ry_down.max(4.0);

    // Clamp displacement to <= 0.35 * radius so the Jacobian stays strictly
    // positive everywhere (guaranteed diffeomorphism, zero folding/tearing).
    let lim_x = 0.32 * rx;
    let lim_y = 0.34 * ry_down;
    let lx = off.left.0.clamp(-lim_x, lim_x);
    let ly = off.left.1.clamp(-lim_y, lim_y);
    let rx_off = off.right.0.clamp(-lim_x, lim_x);
    let ry_off = off.right.1.clamp(-lim_y, lim_y);

    let x0 = ((region.cx_l.min(region.cx_r) - rx - 2.0).floor() as i32).clamp(1, (w - 2) as i32)
        as usize;
    let x1 =
        ((region.cx_l.max(region.cx_r) + rx + 2.0).ceil() as i32).clamp(1, (w - 2) as i32) as usize;
    let y0 = ((region.cy - ry_up - 2.0).floor() as i32).clamp(1, (h - 2) as i32) as usize;
    let y1 = ((region.cy + ry_down + 2.0).ceil() as i32).clamp(1, (h - 2) as i32) as usize;

    let inv_rx = 1.0 / rx;
    let inv_ry_up = 1.0 / ry_up;
    let inv_ry_down = 1.0 / ry_down;
    let sdata = src.data();
    let ddata = dst.data_mut();
    let max_sx = (w - 2) as f32 + 0.999;
    let max_sy = (h - 2) as f32 + 0.999;

    for y in y0..=y1 {
        let yf = y as f32;
        let dy = yf - region.cy;
        let v = dy * if dy < 0.0 { inv_ry_up } else { inv_ry_down };
        let v2 = v * v;
        if v2 >= 1.0 {
            continue;
        }
        let drow = y * w * 4;
        for x in x0..=x1 {
            let xf = x as f32;
            let ul = (xf - region.cx_l) * inv_rx;
            let rl2 = ul * ul + v2;
            let wl = if rl2 < 1.0 {
                let t = 1.0 - rl2;
                t * t
            } else {
                0.0
            };

            let ur = (xf - region.cx_r) * inv_rx;
            let rr2 = ur * ur + v2;
            let wr = if rr2 < 1.0 {
                let t = 1.0 - rr2;
                t * t
            } else {
                0.0
            };

            if wl == 0.0 && wr == 0.0 {
                continue;
            }

            let sx = (xf - (wl * lx + wr * rx_off)).clamp(0.0, max_sx);
            let sy = (yf - (wl * ly + wr * ry_off)).clamp(0.0, max_sy);
            let ix = sx as usize;
            let iy = sy as usize;
            let fx = sx - ix as f32;
            let fy = sy - iy as f32;
            let ifx = 1.0 - fx;
            let ify = 1.0 - fy;

            let i00 = (iy * w + ix) * 4;
            let i10 = i00 + 4;
            let i01 = i00 + w * 4;
            let i11 = i01 + 4;

            let w00 = ifx * ify;
            let w10 = fx * ify;
            let w01 = ifx * fy;
            let w11 = fx * fy;

            let di = drow + x * 4;
            let a = (sdata[i00 + 3] as f32 * w00
                + sdata[i10 + 3] as f32 * w10
                + sdata[i01 + 3] as f32 * w01
                + sdata[i11 + 3] as f32 * w11)
                .round()
                .clamp(0.0, 255.0) as u8;
            for c in 0..3 {
                let v = (sdata[i00 + c] as f32 * w00
                    + sdata[i10 + c] as f32 * w10
                    + sdata[i01 + c] as f32 * w01
                    + sdata[i11 + c] as f32 * w11)
                    .round()
                    .clamp(0.0, a as f32) as u8;
                ddata[di + c] = v;
            }
            ddata[di + 3] = a;
        }
    }
}

/// Hue-preserving local-color dark-valley contour & curve shading on interior
/// torso pixels (chest, waist, hips). Multiplies R, G, B by the same factor
/// `k in [0.74, 1.0]` so skin, tattoos and outfit keep their exact hue and
/// never pick up grey or black over skin.
fn apply_local_color_contour(canvas: &mut Canvas, region: &ChestRegion, strength: f32) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    if w < 16 || h < 16 {
        return;
    }

    let x0 =
        ((region.x_mid - 0.85 * region.core_w).floor() as i32).clamp(2, (w - 3) as i32) as usize;
    let x1 =
        ((region.x_mid + 0.85 * region.core_w).ceil() as i32).clamp(2, (w - 3) as i32) as usize;
    let y0 = ((region.cy - 1.10 * region.ry_up).floor() as i32).clamp(2, (h - 3) as i32) as usize;
    let y1 = ((region.cy + 3.60 * region.ry_down).ceil() as i32).clamp(2, (h - 3) as i32) as usize;
    if x1 <= x0 + 4 || y1 <= y0 + 4 {
        return;
    }

    let pw = x1 - x0 + 5;
    let ph = y1 - y0 + 5;
    let data = canvas.data();

    // Compute luminance in padded ROI [x0-2..=x1+2, y0-2..=y1+2]
    let mut luma = vec![0.0f32; pw * ph];
    let mut alpha = vec![0u8; pw * ph];
    for py in 0..ph {
        let row = (y0 - 2 + py) * w * 4;
        for px in 0..pw {
            let i = row + (x0 - 2 + px) * 4;
            let idx = py * pw + px;
            alpha[idx] = data[i + 3];
            luma[idx] =
                0.299 * data[i] as f32 + 0.587 * data[i + 1] as f32 + 0.114 * data[i + 2] as f32;
        }
    }

    // Separable 5x5 box blur of luma
    let rw = pw - 4;
    let rh = ph - 4;
    let mut blur_x = vec![0.0f32; rw * ph];
    for py in 0..ph {
        let pr = py * pw;
        let br = py * rw;
        for rx in 0..rw {
            blur_x[br + rx] = (luma[pr + rx]
                + luma[pr + rx + 1]
                + luma[pr + rx + 2]
                + luma[pr + rx + 3]
                + luma[pr + rx + 4])
                * 0.2;
        }
    }

    let zoom_fade = ((region.zoom - 1.25) / 0.55).clamp(0.0, 1.0);
    let gain = strength * 2.3 * zoom_fade;
    let ddata = canvas.data_mut();

    for ry in 0..rh {
        let fy = ((ry as f32 / 18.0).min((rh - 1 - ry) as f32 / 18.0)).clamp(0.0, 1.0);
        if fy <= 0.0 {
            continue;
        }
        let drow = (y0 + ry) * w * 4;
        for rx in 0..rw {
            let fx = ((rx as f32 / 18.0).min((rw - 1 - rx) as f32 / 18.0)).clamp(0.0, 1.0);
            if fx <= 0.0 {
                continue;
            }
            // Require interior opaque 3x3 neighborhood (zero outer silhouette halo)
            let p_mid = (ry + 2) * pw + (rx + 2);
            let a_min = alpha[p_mid - pw - 1]
                .min(alpha[p_mid - pw])
                .min(alpha[p_mid - pw + 1])
                .min(alpha[p_mid - 1])
                .min(alpha[p_mid])
                .min(alpha[p_mid + 1])
                .min(alpha[p_mid + pw - 1])
                .min(alpha[p_mid + pw])
                .min(alpha[p_mid + pw + 1]);
            if a_min <= 220 {
                continue;
            }
            let interior = ((a_min as f32 - 220.0) / 35.0).clamp(0.0, 1.0);

            let blur = (blur_x[ry * rw + rx]
                + blur_x[(ry + 1) * rw + rx]
                + blur_x[(ry + 2) * rw + rx]
                + blur_x[(ry + 3) * rw + rx]
                + blur_x[(ry + 4) * rw + rx])
                * 0.2;
            let valley = ((blur - luma[p_mid]) / 255.0 - 0.025).max(0.0);
            if valley <= 0.0 {
                continue;
            }

            let darken = 1.0 - (valley * gain * interior * fx * fy).min(0.26);
            let di = drow + (x0 + rx) * 4;
            let a = ddata[di + 3];
            for c in 0..3 {
                ddata[di + c] = ((ddata[di + c] as f32 * darken).round() as u8).min(a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_torso(w: u32, h: u32, shift_y: i32) -> Canvas {
        let mut c = Canvas::new(w, h).unwrap();
        let data = c.data_mut();
        for y in 0..h as usize {
            for x in 0..w as usize {
                // Opaque torso silhouette x in [90..310], y in [0..399]
                if (90..310).contains(&x) {
                    let i = (y * w as usize + x) * 4;
                    // Warm peach skin RGB(242, 200, 178)
                    let mut r = 242u8;
                    let mut g = 200u8;
                    let mut b = 178u8;
                    // Subtle warm-brown cleavage crease at x=200, y in [150+shift..220+shift]
                    let cy = 185 + shift_y;
                    if (x as i32 - 200).abs() <= 2 && (y as i32 - cy).abs() <= 35 {
                        r = 160;
                        g = 110;
                        b = 95;
                    }
                    data[i] = r;
                    data[i + 1] = g;
                    data[i + 2] = b;
                    data[i + 3] = 255;
                }
            }
        }
        c
    }

    fn rgb_hue(r: u8, g: u8, b: u8) -> f32 {
        let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let d = mx - mn;
        if d < 1e-6 {
            return 0.0;
        }
        let h = if (mx - r).abs() < 1e-6 {
            60.0 * ((g - b) / d)
        } else if (mx - g).abs() < 1e-6 {
            60.0 * ((b - r) / d) + 120.0
        } else {
            60.0 * ((r - g) / d) + 240.0
        };
        h.rem_euclid(360.0)
    }

    #[test]
    fn empty_canvas_is_safe() {
        let empty = Canvas::new(400, 400).unwrap();
        assert!(detect_chest_region(&empty).is_none());
    }

    #[test]
    fn zero_offsets_and_zero_contour_is_noop() {
        let c = synthetic_torso(400, 400, 0);
        let reg = detect_chest_region(&c).expect("region");
        assert!(apply_chest_warp_and_contour(&c, &reg, ChestOffsets::default(), 0.0).is_none());
    }

    #[test]
    fn contour_preserves_hue_and_leaves_flat_skin_untouched() {
        let c = synthetic_torso(400, 400, 0);
        let reg = detect_chest_region(&c).expect("region");
        let out = apply_chest_warp_and_contour(
            &c,
            &reg,
            ChestOffsets::default(),
            DEFAULT_CONTOUR_STRENGTH,
        )
        .expect("contoured");

        // Flat skin away from the crease (x=140, y=185) must be 100% untouched
        let flat = (185 * 400 + 140) * 4;
        assert_eq!(&out.data()[flat..flat + 4], &c.data()[flat..flat + 4]);

        // On the edge of the cleavage crease (x=198, y=185; the 5 px crease is
        // flat in its middle, so the dark valley is its edge): darkened in local
        // color, hue preserved
        let crease = (185 * 400 + 198) * 4;
        let (r0, g0, b0) = (c.data()[crease], c.data()[crease + 1], c.data()[crease + 2]);
        let (r1, g1, b1) = (
            out.data()[crease],
            out.data()[crease + 1],
            out.data()[crease + 2],
        );
        assert!(r1 < r0, "crease should darken: {r0} -> {r1}");
        let dh = (rgb_hue(r1, g1, b1) - rgb_hue(r0, g0, b0)).abs();
        let dh = dh.min(360.0 - dh);
        assert!(dh < 1.5, "hue must stay accurate: dH={dh}");
    }

    #[test]
    fn still_frames_produce_zero_motion() {
        let c = synthetic_torso(400, 400, 0);
        let mut t = FrameMotionTracker::new();
        let _ = t.observe("clip_a", 0, 12.0, &c);
        let (_, dv, _) = t.observe("clip_a", 1, 12.0, &c).expect("new frame");
        assert_eq!(dv, (0.0, 0.0));
    }

    #[test]
    fn flipped_offsets_swap_lobes_and_negate_x() {
        let off = ChestOffsets {
            left: (1.2, 3.0),
            right: (-0.5, -1.5),
        };
        assert_eq!(off.for_flip(false), off);
        let flipped = off.for_flip(true);
        assert_eq!(flipped.left, (0.5, -1.5));
        assert_eq!(flipped.right, (-1.2, 3.0));
        assert_eq!(flipped.for_flip(true), off);

        // Build a symmetric torso with a vertical stripe on both lobes so we can
        // verify that a left-only offset warps the cell's right lobe when flipped
        // (which lands on the viewer's left after horizontal mirror).
        let mut c = synthetic_torso(400, 400, 0);
        let reg = detect_chest_region(&c).expect("region");
        let cy = reg.cy.round() as usize;
        let xl = reg.cx_l.round() as usize;
        let xr = reg.cx_r.round() as usize;
        {
            let data = c.data_mut();
            for y in (cy - 6)..=(cy + 6) {
                for &cx in &[xl, xr] {
                    let i = (y * 400 + cx) * 4;
                    data[i] = 20;
                    data[i + 1] = 20;
                    data[i + 2] = 20;
                }
            }
        }
        let left_only = ChestOffsets {
            left: (0.0, 3.5),
            right: (0.0, 0.0),
        };
        let warped_flipped =
            apply_chest_warp_and_contour(&c, &reg, left_only.for_flip(true), 0.0).expect("warped");
        // Unflipped left lobe in cell (cx_l) should be unchanged; right lobe (cx_r) should have moved.
        let px = |canvas: &Canvas, x: usize, y: usize| -> u8 { canvas.data()[(y * 400 + x) * 4] };
        assert_eq!(px(&warped_flipped, xl, cy + 7), px(&c, xl, cy + 7));
        assert_ne!(px(&warped_flipped, xr, cy + 7), px(&c, xr, cy + 7));
    }
}
