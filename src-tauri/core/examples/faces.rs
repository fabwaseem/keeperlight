// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! `cargo run -p keeperlight-core --example faces -- photo.jpg ...` lists the faces found and the time it took.
use keeperlight_core::{image, faces};
fn main() {
    for p in std::env::args().skip(1) {
        let b = std::fs::read(&p).expect("file");
        let i = image::decode_bytes(&b, None, false).expect("picture");
        let t = std::time::Instant::now();
        let f = faces::find(&i).expect("faces");
        println!("{p} {}x{} {} faces {} ms", i.w, i.h, f.faces.len(), t.elapsed().as_millis());
        for f in &f.faces {
            println!("   {:.3} {:.3} {:.3} {:.3} sharp {:.1} eyes {:.2?}", f.x, f.y, f.w, f.h, f.sharp, f.eyes);
        }
    }
}
