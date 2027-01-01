//! Finds the angles for poses where parts of the hand touch, by trying:
//! `cargo run --release --example fit`. The answers are in `src/hand.rs`.

use cheyi::flesh::{joint, N};

type P = [f32; N];
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// How close two bones come.
fn between(p: &P, a: usize, b: usize) -> f32 {
    let (a0, a1, b0, b1) = (joint(p, a).0, joint(p, a + 1).0, joint(p, b).0, joint(p, b + 1).0);
    let mut near = 1.0_f32;
    for i in 0..=8 {
        for j in 0..=8 {
            let (s, t) = (i as f32 / 8.0, j as f32 / 8.0);
            near = near.min(len(sub(add(a0, sub(a1, a0), s), add(b0, sub(b1, b0), t))));
        }
    }
    near
}

/// Search the numbered angles, each within its limits, for the least `cost`.
fn search(start: P, free: &[(usize, f32, f32)], cost: impl Fn(&P) -> f32) -> P {
    let (mut best, mut least, mut seed) = (start, f32::MAX, 7_u32);
    let mut chance = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for round in 0..24_000 {
        let mut p = best;
        let wide = if round < 4000 { 1.0 } else { 0.25 * (1.0 - round as f32 / 24_000.0) + 0.01 };
        for (i, lo, hi) in free {
            p[*i] = if round < 4000 { lo + chance() * (hi - lo) } else { (p[*i] + (chance() - 0.5) * (hi - lo) * wide).clamp(*lo, *hi) };
        }
        let c = cost(&p);
        if c < least {
            (best, least) = (p, c);
        }
    }
    println!("  cost {least:.4}");
    best
}

const THUMB: [(usize, f32, f32); 5] = [(12, -10.0, 58.0), (13, -40.0, 35.0), (14, -50.0, 50.0), (15, 0.0, 55.0), (16, 0.0, 75.0)];

fn main() {
    let mut fist = [0.0; N];
    fist[20] = 1.0;
    for k in 0..4 {
        fist[k * 3] = [80.0, 84.0, 86.0, 86.0][k];
        fist[k * 3 + 1] = [98.0, 100.0, 100.0, 98.0][k];
    }
    let clash = |p: &P, others: &[usize]| -> f32 {
        others.iter().flat_map(|o| [(2, *o), (3, *o)]).map(|(t, o)| (0.0178 - between(p, t, o)).max(0.0) * 900.0).sum()
    };
    let ease = |p: &P| (12..17).map(|i| (p[i] / 90.0).powi(2)).sum::<f32>() * 0.25;
    for (name, up) in [("fist", 0), ("one", 1), ("two", 2), ("three", 3), ("four", 4)] {
        let mut start = fist;
        for k in 0..up {
            start[k * 3] = 4.0;
            start[k * 3 + 1] = 6.0;
        }
        let p = search(start, &THUMB, |p| {
            // The thumb's last bone lies on the fingers that are down; with
            // none down, on the palm under the ring finger.
            let on = match up {
                0 => add(joint(p, 12).0, sub(joint(p, 13).0, joint(p, 12).0), 0.45),
                1 => add(joint(p, 12).0, sub(joint(p, 13).0, joint(p, 12).0), 0.8),
                2 => add(joint(p, 17).0, sub(joint(p, 18).0, joint(p, 17).0), 0.5),
                3 => add(joint(p, 22).0, sub(joint(p, 23).0, joint(p, 22).0), 0.4),
                _ => add(joint(p, 16).0, [0.004, -0.030, 0.006], 1.0),
            };
            let on = add(on, [0.0, 0.0, 1.0], 0.0165);
            let (tip, _) = joint(p, 4);
            let (_, pad) = joint(p, 3);
            let lies = 1.0 + pad[2];
            len(sub(tip, on)) * 60.0 + lies * 0.35 + clash(p, &[6, 7, 8, 11, 12, 13, 16, 17, 18, 21, 22, 23, 5, 10]) + ease(p)
        });
        println!("{name}: thumb {:?}", p[12..17].iter().map(|a| a.round()).collect::<Vec<_>>());
    }
    // Super: pads of thumb and first finger together, in a ring.
    let mut start = [0.0; N];
    start[20] = 1.0;
    let mut free = THUMB.to_vec();
    free.extend([(0, 20.0, 75.0), (1, 25.0, 75.0), (2, -14.0, 14.0)]);
    let p = search(start, &free, |p| {
        let pad = |k: usize| {
            let ((tip, n), (low, _)) = (joint(p, k + 1), joint(p, k));
            (add(add(low, sub(tip, low), 0.62), n, 0.0066), n)
        };
        let ((a, na), (b, nb)) = (pad(3), pad(8));
        len(sub(a, b)) * 500.0 + (1.0 + dot(na, nb)) * 0.8 + ease(p) * 0.5 + clash(p, &[7]) * 0.15
    });
    println!("  apart {:.4}", { let pad = |k: usize| { let ((tip, n), (low, _)) = (joint(&p, k + 1), joint(&p, k)); add(add(low, sub(tip, low), 0.62), n, 0.0066) }; len(sub(pad(3), pad(8))) });
    println!("super: first {:?} thumb {:?}", p[0..3].iter().map(|a| a.round()).collect::<Vec<_>>(), p[12..17].iter().map(|a| a.round()).collect::<Vec<_>>());
}
