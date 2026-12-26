//! The queue. Tells the engine what comes next early enough for gapless joins.
use ao_library::TrackId;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Repeat { #[default] Off, All, One }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Entry { pub token: u64, pub id: TrackId }

#[derive(Default)]
pub struct Queue { pub items: Vec<Entry>, pub at: usize, pub shuffle: bool, pub repeat: Repeat, original: Vec<Entry>, next_token: u64, seed: u64 }

impl Queue {
    fn entry(&mut self, id: TrackId) -> Entry { self.next_token += 1; Entry { token: self.next_token, id } }
    fn rnd(&mut self, n: usize) -> usize {
        if self.seed == 0 { self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1; }
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed % n.max(1) as u64) as usize
    }
    fn mix(&mut self, from: usize) { for i in (from + 1..self.items.len()).rev() { let j = from + self.rnd(i - from + 1); self.items.swap(i, j); } }

    pub fn set(&mut self, ids: &[TrackId], at: usize) {
        self.items = ids.iter().map(|i| self.entry(*i)).collect();
        self.original = self.items.clone();
        self.at = at.min(self.items.len().saturating_sub(1));
        if self.shuffle && !self.items.is_empty() { self.items.swap(0, self.at); self.at = 0; self.mix(1); }
    }
    pub fn current(&self) -> Option<Entry> { self.items.get(self.at).copied() }
    /// What plays when the current track ends by itself.
    pub fn upcoming(&self) -> Option<Entry> {
        match self.repeat {
            Repeat::One => self.current(),
            _ if self.at + 1 < self.items.len() => Some(self.items[self.at + 1]),
            Repeat::All => self.items.first().copied(),
            Repeat::Off => None,
        }
    }
    /// The engine reports a track became audible.
    pub fn arrived(&mut self, token: u64) { if let Some(i) = self.items.iter().position(|e| e.token == token) { self.at = i; } }
    pub fn skip(&mut self, by: i32) -> Option<Entry> {
        if self.items.is_empty() { return None; }
        let n = self.items.len() as i32;
        let t = self.at as i32 + by;
        self.at = if (0..n).contains(&t) { t } else if self.repeat == Repeat::All { t.rem_euclid(n) } else if t < 0 { 0 } else { return None } as usize;
        self.current()
    }
    pub fn play_next(&mut self, id: TrackId) { let e = self.entry(id); let p = (self.at + 1).min(self.items.len()); self.items.insert(p, e); self.original.push(e); }
    pub fn add(&mut self, id: TrackId) { let e = self.entry(id); self.items.push(e); self.original.push(e); }
    pub fn remove(&mut self, i: usize) {
        if i == self.at || i >= self.items.len() { return; }
        let e = self.items.remove(i);
        self.original.retain(|o| o.token != e.token);
        if i < self.at { self.at -= 1; }
    }
    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        let Some(cur) = self.current() else { return };
        if on { self.items.swap(0, self.at); self.at = 0; self.mix(1); }
        else { self.items = self.original.clone(); self.at = self.items.iter().position(|e| e.token == cur.token).unwrap_or(0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shuffle_keeps_current_and_restores_order() {
        let mut q = Queue::default();
        q.set(&(0..50).collect::<Vec<_>>(), 20);
        q.set_shuffle(true);
        assert_eq!((q.current().unwrap().id, q.at), (20, 0));
        let mut s: Vec<_> = q.items.iter().map(|e| e.id).collect(); s.sort();
        assert_eq!(s, (0..50).collect::<Vec<_>>());
        q.set_shuffle(false);
        assert_eq!((q.at, q.items[21].id), (20, 21));
    }
    #[test]
    fn ends_and_repeats() {
        let mut q = Queue::default();
        q.set(&[1, 2], 1);
        assert_eq!(q.upcoming(), None);
        q.repeat = Repeat::All; assert_eq!(q.upcoming().unwrap().id, 1);
        q.repeat = Repeat::One; assert_eq!(q.upcoming().unwrap().id, 2);
        q.repeat = Repeat::Off; q.play_next(9); assert_eq!(q.upcoming().unwrap().id, 9);
        q.remove(0); assert_eq!(q.current().unwrap().id, 2);
    }
}
