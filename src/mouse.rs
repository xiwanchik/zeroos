//! Standard three-byte PS/2 relative pointer. No wheel or USB yet.
use crate::serial;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet { pub dx: i16, pub dy: i16, pub buttons: u8 }
pub struct Decoder { bytes: [u8;3], len: usize }
impl Decoder {
    pub const fn new() -> Self { Self { bytes: [0;3], len: 0 } }
    pub fn reset(&mut self) { self.len = 0; }
    pub fn feed(&mut self, byte: u8) -> Option<Packet> {
        if self.len == 0 && byte & 8 == 0 { return None; }
        self.bytes[self.len] = byte; self.len += 1;
        if self.len != 3 { return None; }
        self.len = 0;
        let [flags, x, y] = self.bytes;
        if flags & 0xc0 != 0 { return None; }
        let dx = x as i16 - if flags & 0x10 != 0 { 256 } else { 0 };
        let dy = y as i16 - if flags & 0x20 != 0 { 256 } else { 0 };
        Some(Packet { dx, dy, buttons: flags & 7 })
    }
}
pub struct Pointer { pub x: usize, pub y: usize, pub buttons: u8, width: usize, height: usize }
impl Pointer {
    pub fn new(width: usize, height: usize) -> Self {
        let width = width.max(1); let height = height.max(1);
        Self { x: width/2, y: height/2, buttons: 0, width, height }
    }
    pub fn apply(&mut self, p: Packet) { self.apply_scaled(p,1); }
    pub fn apply_scaled(&mut self, p: Packet, speed:u8) {
        let scale=i64::from(speed.clamp(1,2));
        self.x = (self.x as i64 + p.dx as i64*scale).clamp(0, self.width as i64 - 1) as usize;
        self.y = (self.y as i64 - p.dy as i64*scale).clamp(0, self.height as i64 - 1) as usize;
        self.buttons = p.buttons;
    }
}
pub fn self_test() -> bool {
    let mut d = Decoder::new();
    if d.feed(0).is_some() || d.feed(0x29).is_some() || d.feed(25).is_some()
        || d.feed(241) != Some(Packet { dx: 25, dy: -15, buttons: 1 }) { return false; }
    if d.feed(0x18).is_some() || d.feed(0).is_some()
        || d.feed(255) != Some(Packet { dx: -256, dy: 255, buttons: 0 }) { return false; }
    if d.feed(0xc8).is_some() || d.feed(0).is_some() || d.feed(0).is_some() { return false; }
    let _ = d.feed(8); d.reset();
    if d.feed(0).is_some() || d.feed(0x0a).is_some() || d.feed(0).is_some()
        || d.feed(0) != Some(Packet { dx: 0, dy: 0, buttons: 2 }) { return false; }
    serial::line("MOUSE_PACKET_SELF_TEST_OK");
    let mut p = Pointer::new(100, 80);
    p.apply(Packet { dx: 255, dy: -255, buttons: 1 });
    if (p.x,p.y,p.buttons) != (99,79,1) { return false; }
    p.apply(Packet { dx: -256, dy: 255, buttons: 0 });
    if (p.x,p.y,p.buttons) != (0,0,0) { return false; }
    serial::line("MOUSE_BOUNDS_SELF_TEST_OK");
    true
}
