//! Can the level be finished? Goes through every place that the player can get to by walking, climbing, falling and jumping.
//!
//! The player moves on whole tiles. A jump follows a parabola that reaches `jump_height_tiles` and is back at the height
//! where it began after `max_gap_tiles` empty tiles; one step of time is the time to cross one tile. In the air the player
//! can steer, stop and turn round at any time, and end the rise early.
//!
//! With `double` it jumps once more in the air, as high as from the ground. With `wall` it jumps away from a solid tile beside
//! it, and not from the same side again before it touched the ground or a wall on the other side.
#![forbid(unsafe_code)]

mod replay;
pub use replay::{Step, inputs, replay};

use pf_core::*;
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, Serialize)]
pub struct Verdict {
    pub map: String,
    /// The goal can be reached from the spawn.
    pub solved: bool,
    pub jumps: usize,
    /// Where the player walks, jumps and lands on one way to the goal.
    pub path: Vec<(i32, i32)>,
    /// Tiles the player can stand on, and how many of them it gets to.
    pub reached: usize,
    pub places: usize,
    /// Which of `drop`, `double` and `wall` the goal cannot be reached without.
    pub needs: Vec<&'static str>,
    pub findings: Vec<Finding>,
    /// Every tile along that way, for a picture.
    #[serde(skip)]
    pub way: Vec<(i32, i32)>,
}

impl Verdict {
    pub fn ok(&self) -> bool {
        self.findings.iter().all(|f| f.level != Level::Error)
    }
}

const FIT: u8 = 1;
/// Touches something that ends the attempt.
const DEAD: u8 = 2;
/// Something below holds the player.
const HELD: u8 = 4;
const LADDER: u8 = 8;
const GOAL: u8 = 16;
/// Only oneway tiles hold the player.
const LOOSE: u8 = 32;
/// Solid tiles right beside the body.
const WALL_LEFT: u8 = 64;
const WALL_RIGHT: u8 = 128;

/// Standing or climbing; higher numbers are steps of a jump, and beyond those the same steps after jumps in the air.
const REST: usize = 0;

struct World {
    w: i32,
    h: i32,
    /// Rows above the map, where the player can jump.
    pad: i32,
    flags: Vec<u8>,
    /// For each step of a jump: how far it rises at most, and how much higher its end is.
    steps: Vec<(i32, i32)>,
    /// The step at which a fall begins.
    fall: usize,
    /// The step after walking over an edge.
    off: usize,
    phases: usize,
    can_jump: bool,
    drop: bool,
    double: bool,
    wall: bool,
}

/// What one move leads to.
#[derive(Default)]
struct Moves<const TELL: bool> {
    to: Vec<(i32, i32, usize)>,
    /// Places it passes, to see what is touched on the way.
    passed: Vec<(i32, i32)>,
    goal: Option<(i32, i32)>,
    dies: bool,
    /// Added to every step in the air: which jumps were used up.
    used: usize,
    /// With `TELL`, which keys lead there: in `keys` for each of `to`, and in `goals`.
    key: u8,
    keys: Vec<u8>,
    goals: Vec<((i32, i32), u8)>,
}

impl<const TELL: bool> Moves<TELL> {
    fn push(&mut self, mut s: (i32, i32, usize), more: u8) {
        if s.2 != REST {
            s.2 += self.used;
        }
        self.to.push(s);
        if TELL {
            self.keys.push(self.key | more);
        }
    }
}

const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const UP: u8 = 4;
const DOWN: u8 = 8;
const JUMP: u8 = 16;
/// Lets go of a ladder, or falls through a oneway tile on purpose.
const DROP: u8 = 32;
/// Lets go of the jump key while still rising. This takes no time.
const RELEASE: u8 = 64;
/// Presses the jump key anew in the air.
const AGAIN: u8 = 128;

impl World {
    fn new(m: &Map) -> Self {
        let q = m.player;
        let (cw, ch) = (q.collider_w as i32, q.collider_h as i32);
        let pad = q.jump_height_tiles as i32 * if q.double { 2 } else { 1 } + ch + 1;
        let (w, h) = (m.w, m.h + pad);
        let kind = |x: i32, y: i32| if y < pad { Kind::Air } else { m.kind(x, y - pad) };
        let mut flags = vec![0u8; (w * h) as usize];
        for y in ch - 1..h {
            for x in 0..=w - cw {
                let mut f = FIT;
                for by in y - ch + 1..=y {
                    for bx in x..x + cw {
                        match kind(bx, by) {
                            Kind::Solid => f &= !FIT,
                            Kind::Hazard => f |= DEAD,
                            Kind::Ladder => f |= LADDER,
                            Kind::Goal => f |= GOAL,
                            _ => {}
                        }
                    }
                }
                if q.wall {
                    let solid = |x: i32| (0..w).contains(&x) && (y - ch + 1..=y).any(|y| kind(x, y) == Kind::Solid);
                    f |= if solid(x - 1) { WALL_LEFT } else { 0 } | if solid(x + cw) { WALL_RIGHT } else { 0 };
                }
                if y + 1 < h {
                    let below: Vec<Kind> = (x..x + cw).map(|x| kind(x, y + 1)).collect();
                    // The upper end of a ladder can be stood on.
                    let top = (x..x + cw).any(|x| kind(x, y + 1) == Kind::Ladder && kind(x, y) != Kind::Ladder);
                    if below.contains(&Kind::Solid) || top {
                        f |= HELD;
                    } else if below.contains(&Kind::Oneway) {
                        f |= HELD | LOOSE;
                    }
                }
                flags[(y * w + x) as usize] = f;
            }
        }
        // The parabola. Half a tile more than the player can climb, and half a step more than the widest hole, so that
        // rounding never decides.
        let top = q.jump_height_tiles as f64 + 0.5;
        let time = (q.max_gap_tiles as f64 + 1.5 - q.collider_w as f64).max(0.5);
        let at = |t: f64| 4.0 * top * (t / time) * (1.0 - t / time);
        let fall = (time / 2.0).ceil() as usize;
        let last = (2.0 * time).ceil() as usize + 1;
        let steps: Vec<(i32, i32)> = (0..=last)
            .map(|t| {
                let (a, b) = (at(t as f64), at(t as f64 + 1.0));
                let peak = if (t as f64) < time / 2.0 && time / 2.0 < t as f64 + 1.0 { top } else { a.max(b) };
                ((peak.floor() - a.floor()) as i32, (b.floor() - a.floor()) as i32)
            })
            .collect();
        let off = steps.len();
        let mut steps = steps;
        // Over an edge the player goes down at once.
        steps.push((0, steps[fall].1.min(-1)));
        let can_jump = q.jump_height_tiles > 0;
        let (double, wall) = (q.double && can_jump, q.wall && can_jump);
        // One set of steps for each way in which jumps can be used up: the second jump, and the side of the last wall.
        let phases = steps.len() * if double { 2 } else { 1 } * if wall { 3 } else { 1 };
        World { w, h, pad, flags, phases, steps, fall, off, can_jump, drop: q.drop, double, wall }
    }

    fn at(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { 0 } else { self.flags[(y * self.w + x) as usize] }
    }

    fn fits(&self, x: i32, y: i32) -> bool {
        self.at(x, y) & FIT != 0
    }

    fn id(&self, (x, y, t): (i32, i32, usize)) -> usize {
        (y * self.w + x) as usize * self.phases + t
    }

    /// Touches a place. False when the way ends here, in death or at the goal.
    fn touch<const TELL: bool>(&self, x: i32, y: i32, m: &mut Moves<TELL>) -> bool {
        let f = self.at(x, y);
        if f & DEAD != 0 {
            m.dies = true;
            return false;
        }
        m.passed.push((x, y));
        if f & GOAL != 0 {
            m.goal.get_or_insert((x, y));
            if TELL {
                m.goals.push(((x, y), m.key));
            }
            return false;
        }
        true
    }

    /// From a height on, down to where this step ends, or to what holds the player before.
    fn sink<const TELL: bool>(&self, x: i32, mut y: i32, end: i32, next: usize, m: &mut Moves<TELL>) {
        loop {
            if self.at(x, y) & HELD != 0 {
                m.push((x, y, REST), 0);
                return;
            }
            if y >= end {
                break;
            }
            y += 1;
            if y >= self.h {
                m.dies = true;
                return;
            }
            if !self.touch(x, y, m) {
                return;
            }
        }
        self.float(x, y, next, m);
    }

    fn float<const TELL: bool>(&self, x: i32, y: i32, next: usize, m: &mut Moves<TELL>) {
        m.push((x, y, next), 0);
        if self.at(x, y) & LADDER != 0 {
            m.push((x, y, REST), UP);
        }
    }

    /// The rest of a step within one column: up to `peak`, then down to `end`. `y` is a place where the player fits.
    fn column<const TELL: bool>(&self, x: i32, mut y: i32, peak: i32, end: i32, next: usize, m: &mut Moves<TELL>) {
        while y > peak {
            if !self.fits(x, y - 1) {
                // A ceiling ends the rise.
                self.float(x, y, self.fall, m);
                return;
            }
            y -= 1;
            if !self.touch(x, y, m) {
                return;
            }
        }
        if peak == end {
            self.float(x, y, next, m);
        } else {
            self.sink(x, y, end, next, m);
        }
    }

    /// The step without what was used up.
    fn phase(&self, t: usize) -> usize {
        t % self.steps.len()
    }

    /// `key` is 0 when a jump goes on, and says how a new one begins. With `only` it has to go to that side at once.
    fn step<const TELL: bool>(&self, (x, y, t): (i32, i32, usize), key: u8, only: i32, m: &mut Moves<TELL>) {
        let (up, dy) = self.steps[t];
        let (peak, end) = (y - up, y - dy);
        let next = if t == self.off { self.fall + 1 } else { (t + 1).min(self.steps.len() - 2) };
        m.key = key;
        if only == 0 {
            self.column(x, y, peak, end, next, m);
        }
        if up > 0 && key == 0 {
            // Lets go of the button.
            m.key = RELEASE;
            self.float(x, y, self.fall, m);
        }
        for side in [x - 1, x + 1] {
            if side == x - only {
                continue;
            }
            m.key = key | if side < x { LEFT } else { RIGHT };
            // Crosses over at every height that the step passes, on the way up and on the way down.
            let mut l = y;
            loop {
                // Who walked over an edge falls before anything else, so even a small hole needs a jump.
                if t != self.off && self.fits(side, l) && self.touch(side, l, m) {
                    self.column(side, l, peak, end, next, m);
                }
                if l <= peak || !self.fits(x, l - 1) {
                    break;
                }
                // Otherwise `column` was here already.
                if only != 0 {
                    self.touch(x, l - 1, m);
                }
                if self.at(x, l - 1) & (DEAD | GOAL) != 0 {
                    break;
                }
                l -= 1;
            }
            if l > peak {
                // Hit a ceiling before the highest point.
                continue;
            }
            while l < end && self.at(x, l) & HELD == 0 {
                if only != 0 {
                    m.dies |= l + 1 >= self.h;
                    if l + 1 < self.h {
                        self.touch(x, l + 1, m);
                    }
                }
                if l + 1 >= self.h || self.at(x, l + 1) & (DEAD | GOAL) != 0 {
                    break;
                }
                l += 1;
                if self.fits(side, l) && self.touch(side, l, m) {
                    self.sink(side, l, end, next, m);
                }
            }
        }
    }

    /// Everything that the player can do next.
    fn moves<const TELL: bool>(&self, s: (i32, i32, usize), m: &mut Moves<TELL>) {
        m.to.clear();
        m.passed.clear();
        m.keys.clear();
        m.goals.clear();
        (m.goal, m.dies, m.used) = (None, false, 0);
        let (x, y, t) = s;
        if t != REST {
            let n = self.steps.len();
            let used = t / n;
            m.used = used * n;
            self.step((x, y, t % n), 0, 0, m);
            // The second jump counts one, and the side of the last wall two or four.
            let (twice, last) = if self.double { (used % 2, used / 2) } else { (0, used) };
            let one = if self.double { 2 } else { 1 };
            if self.double && twice == 0 {
                m.used = (used + 1) * n;
                self.step((x, y, 0), JUMP | AGAIN, 0, m);
            }
            if self.wall {
                for (flag, side, away) in [(WALL_LEFT, 1, 1), (WALL_RIGHT, 2, -1)] {
                    if self.at(x, y) & flag != 0 && last != side {
                        m.used = (twice + one * side) * n;
                        self.step((x, y, 0), JUMP | AGAIN, away, m);
                    }
                }
            }
            return;
        }
        for side in [x - 1, x + 1] {
            m.key = if side < x { LEFT } else { RIGHT };
            if self.fits(side, y) && self.touch(side, y, m) {
                let on = self.at(side, y) & (HELD | LADDER) != 0;
                m.push((side, y, if on { REST } else { self.off }), 0);
            }
        }
        m.key = UP;
        if self.at(x, y) & LADDER != 0 && self.fits(x, y - 1) && self.touch(x, y - 1, m) {
            let on = self.at(x, y - 1) & (HELD | LADDER) != 0;
            m.push((x, y - 1, if on { REST } else { self.fall }), 0);
        }
        m.key = DOWN;
        if self.at(x, y + 1) & LADDER != 0 && self.fits(x, y + 1) && self.touch(x, y + 1, m) {
            m.push((x, y + 1, REST), 0);
        }
        m.key = DROP;
        // Letting go of a ladder, and falling through a tile on purpose.
        if (self.at(x, y) & HELD == 0 || (self.drop && self.at(x, y) & LOOSE != 0))
            && self.fits(x, y + 1)
            && self.touch(x, y + 1, m)
        {
            m.push((x, y + 1, self.fall), 0);
        }
        if self.can_jump {
            self.step((x, y, 0), JUMP, 0, m);
        }
    }

    /// Where the body is at a spawn; further left when there is no room.
    fn start(&self, (x, y): (i32, i32), q: Player) -> Option<(i32, i32)> {
        (0..q.collider_w as i32).map(|d| (x - d, y + self.pad)).find(|p| self.at(p.0, p.1) & (FIT | DEAD) == FIT)
    }

    fn begin(&self, x: i32, y: i32) -> (i32, i32, usize) {
        (x, y, if self.at(x, y) & (HELD | LADDER) != 0 { REST } else { self.fall })
    }

    fn held(&self, x: i32, y: i32) -> bool {
        let f = self.at(x, y);
        f & FIT != 0 && f & DEAD == 0 && f & (HELD | LADDER) != 0
    }
}

/// Which states lead to one that is marked already.
fn backwards(n: usize, edges: &[(u32, u32)], seed: &[bool]) -> Vec<bool> {
    let mut start = vec![0u32; n + 1];
    edges.iter().for_each(|e| start[e.1 as usize + 1] += 1);
    (0..n).for_each(|i| start[i + 1] += start[i]);
    let mut at = start.clone();
    let mut from = vec![0u32; edges.len()];
    for e in edges {
        from[at[e.1 as usize] as usize] = e.0;
        at[e.1 as usize] += 1;
    }
    let mut on = seed.to_vec();
    let mut todo: Vec<usize> = (0..n).filter(|i| on[*i]).collect();
    while let Some(i) = todo.pop() {
        for &f in &from[start[i] as usize..start[i + 1] as usize] {
            if !on[f as usize] {
                on[f as usize] = true;
                todo.push(f as usize);
            }
        }
    }
    on
}

/// The states that were seen, in the order they were found, with small numbers for them.
struct Walk {
    states: Vec<(i32, i32, usize)>,
    parent: Vec<u32>,
    number: Vec<u32>,
    edges: Vec<(u32, u32)>,
    wins: Vec<bool>,
    dies: Vec<bool>,
    /// The state and the place from where the goal was touched first.
    goal: Option<(u32, (i32, i32))>,
    /// Places the body was in, standing or in the air.
    passed: Vec<bool>,
}

const NONE: u32 = u32::MAX;

impl Walk {
    /// The states from the start to this one.
    fn way(&self, mut i: u32) -> Vec<(i32, i32, usize)> {
        let mut states = vec![];
        while i != NONE {
            states.push(self.states[i as usize]);
            i = self.parent[i as usize];
        }
        states.reverse();
        states
    }
}

fn walk(w: &World, starts: &[(i32, i32, usize)]) -> Walk {
    let mut k = Walk {
        states: vec![],
        parent: vec![],
        number: vec![NONE; w.flags.len() * w.phases],
        edges: vec![],
        wins: vec![],
        dies: vec![],
        goal: None,
        passed: vec![false; w.flags.len()],
    };
    let mut todo = VecDeque::new();
    let add = |k: &mut Walk, s: (i32, i32, usize), parent: u32, todo: &mut VecDeque<u32>| {
        let n = &mut k.number[w.id(s)];
        if *n == NONE {
            *n = k.states.len() as u32;
            todo.push_back(*n);
            k.states.push(s);
            k.parent.push(parent);
            k.wins.push(false);
            k.dies.push(false);
        }
        *n
    };
    for s in starts {
        add(&mut k, *s, NONE, &mut todo);
        k.passed[(s.1 * w.w + s.0) as usize] = true;
    }
    let mut m = Moves::<false>::default();
    while let Some(i) = todo.pop_front() {
        w.moves(k.states[i as usize], &mut m);
        for (x, y) in &m.passed {
            k.passed[(y * w.w + x) as usize] = true;
        }
        if let Some(g) = m.goal {
            k.wins[i as usize] = true;
            k.goal.get_or_insert((i, g));
        }
        k.dies[i as usize] = m.dies;
        m.to.sort_unstable();
        m.to.dedup();
        for s in m.to.drain(..) {
            let n = add(&mut k, s, i, &mut todo);
            k.edges.push((i, n));
        }
    }
    k
}

/// Puts places that touch each other together. The order of the groups follows the first place of each.
fn groups(l: &[(i32, i32)]) -> Vec<Vec<(i32, i32)>> {
    let mut left: BTreeMap<(i32, i32), usize> = l.iter().enumerate().map(|(i, q)| (*q, i)).collect();
    let mut out = vec![];
    for q in l {
        if left.remove(q).is_none() {
            continue;
        }
        let mut g = vec![*q];
        let mut i = 0;
        while i < g.len() {
            let (x, y) = g[i];
            for b in y - 1..=y + 1 {
                for a in x - 1..=x + 1 {
                    if left.remove(&(a, b)).is_some() {
                        g.push((a, b));
                    }
                }
            }
            i += 1;
        }
        out.push(g);
    }
    out
}

/// The highest step and the widest hole, with the second jump.
fn reach(q: Player) -> (i32, i32) {
    let n = if q.double { 2 } else { 1 };
    (q.jump_height_tiles as i32 * n, q.max_gap_tiles as i32 * n)
}

/// How wide the hole between two places is, and how much higher the second one is.
fn distance(q: Player, a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    (((b.0 - a.0).abs() + q.collider_w as i32 - 2).max(0), a.1 - b.1)
}

/// The jumps that are missing on the way to the goal that needs the least change: from where, and to where.
fn broken_links(w: &World, q: Player, here: &[(i32, i32)], away: &[(i32, i32)]) -> Vec<((i32, i32), (i32, i32))> {
    /// Farther than this nobody would build one jump.
    const FAR: i32 = 24;
    let all: Vec<_> = away.iter().map(|q| (q.0, q.1, REST)).collect();
    let k = walk(w, &all);
    let n = k.states.len();
    let mut start = vec![0u32; n + 1];
    k.edges.iter().for_each(|e| start[e.0 as usize + 1] += 1);
    (0..n).for_each(|i| start[i + 1] += start[i]);

    // Shortest way over all states, where moves are free and a jump that is too far costs what it is too far.
    let mut cost = vec![(i32::MAX, 0); n];
    let mut from: Vec<Option<((i32, i32), u32)>> = vec![None; n];
    let mut todo = std::collections::BinaryHeap::new();
    let leap = |a: (i32, i32),
                base: (i32, i32),
                me: u32,
                cost: &mut Vec<(i32, i32)>,
                from: &mut Vec<_>,
                todo: &mut std::collections::BinaryHeap<_>| {
        for y in (a.1 - FAR).max(0)..(a.1 + FAR).min(w.h) {
            for x in (a.0 - FAR).max(0)..(a.0 + FAR).min(w.w) {
                let i = k.number[w.id((x, y, REST))];
                if i == NONE {
                    continue;
                }
                let (hole, rise) = distance(q, a, (x, y));
                let (high, wide) = reach(q);
                let over = (hole - wide).max(0) + (rise - high).max(0);
                // Each place that must be changed counts, so that one is better than two.
                let c = (base.0 + 3 + over, base.1 + hole + rise.abs());
                if c < cost[i as usize] {
                    cost[i as usize] = c;
                    from[i as usize] = Some((a, me));
                    todo.push((std::cmp::Reverse(c), i));
                }
            }
        }
    };
    for a in here {
        leap(*a, (0, 0), NONE, &mut cost, &mut from, &mut todo);
    }
    while let Some((std::cmp::Reverse(c), i)) = todo.pop() {
        if c > cost[i as usize] {
            continue;
        }
        if k.wins[i as usize] {
            let (mut out, mut at) = (vec![], i);
            while at != NONE {
                let Some((a, before)) = from[at as usize] else { break };
                let s = k.states[at as usize];
                if a != (s.0, s.1) {
                    out.push((a, (s.0, s.1)));
                }
                at = before;
            }
            out.reverse();
            return out;
        }
        for e in &k.edges[start[i as usize] as usize..start[i as usize + 1] as usize] {
            let t = e.1 as usize;
            if c < cost[t] {
                cost[t] = c;
                let s = k.states[t];
                from[t] = Some(((s.0, s.1), i));
                todo.push((std::cmp::Reverse(c), e.1));
            }
        }
        let s = k.states[i as usize];
        if s.2 == REST {
            leap((s.0, s.1), c, i, &mut cost, &mut from, &mut todo);
        }
    }
    vec![]
}

pub fn verify(m: &Map) -> Verdict {
    let mut w = World::new(m);
    let mut v = Verdict {
        map: m.name.clone(),
        solved: false,
        jumps: 0,
        path: vec![],
        reached: 0,
        places: 0,
        needs: vec![],
        findings: vec![],
        way: vec![],
    };
    let find = |k: Kind| -> Vec<(i32, i32)> {
        (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).filter(|q| m.kind(q.0, q.1) == k).collect()
    };
    let (spawns, goals) = (find(Kind::Spawn), find(Kind::Goal));
    let q = m.player;
    let mut add = |f: Finding, l: Vec<(i32, i32)>| {
        let mut f = f.points(l);
        f.map.clone_from(&m.name);
        v.findings.push(f);
    };
    if goals.is_empty() {
        add(Finding::new("no-goal", Level::Error, "there is no goal in this map", "put a G where the level ends"), vec![]);
    }
    // The player is as wide as the collider; its left side is on the marker, or further left when there is no room.
    let start = spawns.first().and_then(|s| w.start(*s, q));
    match (spawns.len(), start) {
        (0, _) => add(
            Finding::new("no-spawn", Level::Error, "there is no spawn in this map", "put an @ where the player begins"),
            vec![],
        ),
        (_, None) => {
            let m = format!("the player ({}x{} tiles) does not fit at the spawn", q.collider_w, q.collider_h);
            add(Finding::new("no-spawn", Level::Error, m, "make room around it"), vec![spawns[0]]);
        }
        (n, _) if n > 1 => {
            let m = format!("there are {n} spawns; the first one is used");
            add(Finding::new("no-spawn", Level::Warning, m, "keep one"), spawns.clone());
        }
        _ => {}
    }
    let Some((sx, sy)) = start else { return v };
    let k = walk(&w, &[w.begin(sx, sy)]);
    let pad = w.pad;
    let show = |s: (i32, i32)| (s.0, s.1 - pad);
    let (wide, phases) = (w.w, w.phases);
    let rest = |k: &Walk, x: i32, y: i32| k.number[(y * wide + x) as usize * phases + REST];

    // Places to stand on, within the map.
    let places: Vec<(i32, i32)> = (w.pad..w.h).flat_map(|y| (0..w.w).map(move |x| (x, y))).filter(|q| w.held(q.0, q.1)).collect();
    let (here, away): (Vec<_>, Vec<_>) = places.iter().copied().partition(|q| rest(&k, q.0, q.1) != NONE);
    (v.places, v.reached) = (places.len(), here.len());

    let mut add = |f: Finding, l: Vec<(i32, i32)>| {
        let mut f = f.points(l);
        f.map.clone_from(&m.name);
        v.findings.push(f);
    };
    if w.at(sx, sy) & GOAL != 0 || k.goal.is_some() {
        v.solved = true;
        let (last, end) = k.goal.unwrap_or((0, (sx, sy)));
        let states = k.way(last);
        v.way = states.iter().map(|s| (s.0, s.1)).chain([end]).map(show).collect();
        v.way.dedup();
        for (n, s) in states.iter().enumerate() {
            let next = states.get(n + 1).map(|s| s.2);
            let jump = s.2 == REST && next.map_or(k.goal.is_some() && !w.held(end.0, end.1), |t| t != REST && t != w.off);
            // A new jump in the air uses something up.
            let again = states.get(n + 1).is_some_and(|q| q.2 != REST && q.2 / w.steps.len() != s.2 / w.steps.len());
            v.jumps += (jump || again) as usize;
            let lands = n > 0 && states[n - 1].2 != REST;
            if n == 0 || again || (s.2 == REST && (lands || next != Some(REST))) {
                v.path.push(show((s.0, s.1)));
            }
        }
        v.path.push(show(end));
        v.path.dedup();
        for (name, without) in [
            ("drop", Player { drop: false, ..q }),
            ("double", Player { double: false, ..q }),
            ("wall", Player { wall: false, ..q }),
        ] {
            if without != q && w.at(sx, sy) & GOAL == 0 {
                let mut n = m.clone();
                n.player = without;
                let o = World::new(&n);
                // The rows above the map differ.
                let at = o.begin(sx, sy - w.pad + o.pad);
                if walk(&o, &[at]).goal.is_none() {
                    v.needs.push(name);
                }
            }
        }
    } else if !goals.is_empty() {
        let links = broken_links(&w, q, &here, &away);
        add(
            Finding::new(
                "goal-unreachable",
                Level::Error,
                "the player cannot get to the goal",
                if links.is_empty() { "make an opening to it" } else { "correct what the findings below say" },
            ),
            goals.clone(),
        );
        for (r, u) in links {
            let (hole, rise) = distance(q, r, u);
            let (a, b) = (show(r), show(u));
            let way = format!("from ({}, {}) to ({}, {})", a.0, a.1, b.0, b.1);
            let (high, wide) = reach(q);
            let both = if q.double { " with both jumps" } else { "" };
            if rise > high {
                let m = format!("the step {way} is {rise} high, and the player jumps {high}{both}");
                add(Finding::new("too-high", Level::Error, m, "add a step between them, or a ladder"), vec![b]);
            } else if hole > wide {
                let m = format!("the hole {way} is {hole} wide, and the player clears {wide}{both}");
                add(
                    Finding::new("impossible-gap", Level::Error, m, "bring the platforms closer, or add one between them"),
                    vec![b],
                );
            } else {
                let m = format!(
                    "there is no way {way}: something is between them, or the hole and the height are too much for one jump"
                );
                add(Finding::new("impossible-gap", Level::Error, m, "clear the way, or add a platform between them"), vec![b]);
            }
        }
    }

    // Places that the player gets to and never away from. When the goal is out of reach, that is so for all of them.
    if v.solved {
        let n = k.states.len();
        let leads = backwards(n, &k.edges, &k.wins);
        let death = backwards(n, &k.edges, &k.dies);
        let mut stuck: Vec<(u32, (i32, i32))> = here
            .iter()
            .map(|q| (rest(&k, q.0, q.1), *q))
            .filter(|(i, q)| !leads[*i as usize] && w.at(q.0, q.1) & GOAL == 0)
            .collect();
        // Those that the player comes to first come first.
        stuck.sort_unstable();
        for dies in [false, true] {
            let l: Vec<_> = stuck.iter().filter(|(i, _)| death[*i as usize] == dies).map(|s| show(s.1)).collect();
            for g in groups(&l) {
                let at = g[0];
                add(
                    if dies {
                        let m = format!("from ({}, {}) the player can only go on to its death", at.0, at.1);
                        Finding::new("dead-end", Level::Warning, m, "add a way back, or make the fall deadly at once")
                    } else {
                        let m = format!(
                            "the player is locked in at ({}, {}): there is no way to the goal and no way to start again",
                            at.0, at.1
                        );
                        Finding::new(
                            "soft-lock",
                            Level::Error,
                            m,
                            "add a way out, such as steps or a ladder, or put a hazard there",
                        )
                    },
                    g,
                );
            }
        }
    }
    // A thing is taken when any part of the body touches it.
    let lost: Vec<_> = find(Kind::Item)
        .into_iter()
        .filter(|(x, y)| {
            let y = y + w.pad;
            !(y..y + q.collider_h as i32)
                .any(|b| (x - q.collider_w as i32 + 1..=*x).any(|a| a >= 0 && b < w.h && k.passed[(b * w.w + a) as usize]))
        })
        .collect();
    for i in lost {
        add(
            Finding::new("item-unreachable", Level::Error, "the player cannot get this item", "move it, or make a way to it"),
            vec![i],
        );
    }
    // The level ends at the goal, but what lies behind it is not a mistake.
    let mut away = away;
    if v.solved && !away.is_empty() {
        let ends: Vec<_> = (0..w.h)
            .flat_map(|y| (0..w.w).map(move |x| (x, y)))
            .filter(|q| k.passed[(q.1 * w.w + q.0) as usize] && w.at(q.0, q.1) & GOAL != 0)
            .collect();
        w.flags.iter_mut().for_each(|f| *f &= !GOAL);
        let starts: Vec<_> = ends.iter().map(|q| (q.0, q.1, if w.held(q.0, q.1) { REST } else { w.fall })).collect();
        let on = walk(&w, &starts);
        away.retain(|q| rest(&on, q.0, q.1) == NONE);
    }
    let away: Vec<_> = away.into_iter().map(show).collect();
    for g in groups(&away) {
        let n = g.len();
        let (a, b) = g[0];
        let m = format!(
            "the player never gets to this platform at ({a}, {b}), with {n} {} to stand on",
            if n == 1 { "tile" } else { "tiles" }
        );
        add(Finding::new("unreachable-platform", Level::Warning, m, "lower it, add a step, or remove it"), g);
    }
    v.findings.sort_by_key(|f| f.level);
    v
}
