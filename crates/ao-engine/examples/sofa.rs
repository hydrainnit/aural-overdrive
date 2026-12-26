//! `cargo run --example sofa -- file.sofa`: is a head profile usable, and does it put left on the left?
use ao_engine::{room::{check_sofa, Room}, Head, Space};
fn main() {
    for p in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let ok = check_sofa(&p.clone().into());
        let c = Space { headphones: true, room: 0.0, head: Head::Sofa(p.clone().into()), ..Default::default() };
        for rate in [48000, 44100] {
            let mut r = Room::new(6, 2, rate, &c);
            let mut e = [0f32; 2];
            let (mut o, mut w) = (vec![], vec![]);
            let mut x = vec![0f32; 6 * 4096]; x[4] = 1.0; // surround left
            r.process(&x, &mut o, &mut w); r.flush(&mut o);
            for f in o.chunks(2) { e[0] += f[0] * f[0]; e[1] += f[1] * f[1]; }
            println!("{p} {ok:?} {rate} left {:.3} right {:.3} {:?} {:?}", e[0], e[1], r.note, t.elapsed());
        }
    }
}
