//! The solver against a second one that is slow and written another way, on random levels, and the numbers that people
//! give: a jump of 3 climbs 3 tiles, and a gap of 4 crosses 4.

use pf_core::*;
use pf_play::{Step, inputs, replay, verify};
use std::collections::{BTreeMap, BTreeSet};

fn map(rows: &[&str], player: Player) -> Map {
    let tiles = Map::default_tiles();
    let cells = rows.iter().flat_map(|r| r.chars()).map(|c| tiles.iter().position(|t| t.key == c).unwrap() as u8).collect();
    Map { name: "m".into(), w: rows[0].chars().count() as i32, h: rows.len() as i32, tile: 16, cells, tiles, player, line: 0 }
}

fn player(w: u8, h: u8, jump: u8, gap: u8) -> Player {
    Player { collider_w: w, collider_h: h, jump_height_tiles: jump, max_gap_tiles: gap, ..Player::default() }
}

#[test]
fn a_gap_is_as_wide_as_it_says() {
    for body in 1..=3u8 {
        for most in 0..=8u8 {
            for hole in 1..=10usize {
                let side = body as usize + 1;
                let air = ".".repeat(2 * side + hole);
                let floor = format!("{}{}{}", "#".repeat(side), ".".repeat(hole), "#".repeat(side));
                let mut top = air.clone();
                top.replace_range(0..1, "@");
                top.replace_range(air.len() - 1.., "G");
                let v = verify(&map(&[&air, &air, &air, &top, &floor], player(body, 1, 3, most)));
                // A body that is wider than the hole walks over it.
                let want = hole <= most as usize || hole < body as usize;
                assert_eq!(v.solved, want, "body {body}, gap {most}, hole {hole}");
            }
        }
    }
}

#[test]
fn a_step_is_as_high_as_it_says() {
    for tall in 1..=3u8 {
        for jump in 0..=6u8 {
            for step in 1..=8usize {
                let mut rows: Vec<String> = vec![".....".into(); 3];
                rows.push("....G".into());
                rows.extend(vec!["...##".to_string(); step - 1]);
                rows.push("@..##".into());
                rows.push("#####".into());
                let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
                let v = verify(&map(&rows, player(1, tall, jump, 4)));
                assert_eq!(v.solved, step <= jump as usize, "tall {tall}, jump {jump}, step {step}");
            }
        }
    }
}

/// Place, time, whether the second jump is used up, and the side of the last wall.
type State = (i32, i32, i32, bool, i32);

/// Written from the rules in words, with every way through a step tried one tile at a time.
struct Slow<'a> {
    m: &'a Map,
    top: f64,
    time: f64,
    fall: i32,
    last: i32,
}

/// -1 stands, -2 has just walked over an edge, everything else is the time since the start of a jump.
const STAND: i32 = -1;
const EDGE: i32 = -2;

impl Slow<'_> {
    fn new(m: &Map) -> Slow<'_> {
        let q = m.player;
        let time = (q.max_gap_tiles as f64 + 1.5 - q.collider_w as f64).max(0.5);
        Slow {
            m,
            top: q.jump_height_tiles as f64 + 0.5,
            time,
            fall: (time / 2.0).ceil() as i32,
            last: (2.0 * time).ceil() as i32 + 1,
        }
    }

    fn kind(&self, x: i32, y: i32) -> Kind {
        if x < 0 || x >= self.m.w {
            Kind::Solid
        } else if y < 0 || y >= self.m.h {
            Kind::Air
        } else {
            self.m.kind(x, y)
        }
    }

    fn body(&self, x: i32, y: i32) -> Vec<Kind> {
        let q = self.m.player;
        (0..q.collider_h as i32)
            .flat_map(|b| (0..q.collider_w as i32).map(move |a| (a, b)))
            .map(|(a, b)| self.kind(x + a, y - b))
            .collect()
    }

    fn free(&self, x: i32, y: i32) -> bool {
        y < self.m.h && !self.body(x, y).contains(&Kind::Solid)
    }

    fn holds(&self, x: i32, y: i32) -> bool {
        (0..self.m.player.collider_w as i32).any(|a| {
            let below = self.kind(x + a, y + 1);
            y + 1 < self.m.h
                && (matches!(below, Kind::Solid | Kind::Oneway) || (below == Kind::Ladder && self.kind(x + a, y) != Kind::Ladder))
        })
    }

    fn climbs(&self, x: i32, y: i32) -> bool {
        self.body(x, y).contains(&Kind::Ladder)
    }

    fn height(&self, t: f64) -> f64 {
        4.0 * self.top * (t / self.time) * (1.0 - t / self.time)
    }

    /// Goes one tile on. None when the way ends there.
    fn go(&self, x: i32, y: i32, o: &mut Out) -> bool {
        if y >= self.m.h || self.body(x, y).contains(&Kind::Hazard) {
            o.dies = true;
            return false;
        }
        if self.body(x, y).contains(&Kind::Goal) {
            o.wins = true;
            return false;
        }
        true
    }

    fn next(&self, (x, y, t, used, wall): State) -> Out {
        let mut o = Out::default();
        if t == STAND {
            for a in [x - 1, x + 1] {
                if self.free(a, y) && self.go(a, y, &mut o) {
                    o.to.insert((a, y, if self.holds(a, y) || self.climbs(a, y) { STAND } else { EDGE }, false, 0));
                }
            }
            if self.climbs(x, y) && self.free(x, y - 1) && self.go(x, y - 1, &mut o) {
                o.to.insert((x, y - 1, if self.holds(x, y - 1) || self.climbs(x, y - 1) { STAND } else { self.fall }, false, 0));
            }
            if self.climbs(x, y + 1) && self.free(x, y + 1) && self.go(x, y + 1, &mut o) {
                o.to.insert((x, y + 1, STAND, false, 0));
            }
            let hard = (0..self.m.player.collider_w as i32).any(|a| self.kind(x + a, y + 1) == Kind::Solid)
                || (0..self.m.player.collider_w as i32)
                    .any(|a| self.kind(x + a, y + 1) == Kind::Ladder && self.kind(x + a, y) != Kind::Ladder);
            if (!self.holds(x, y) || (self.m.player.drop && !hard)) && self.free(x, y + 1) && self.go(x, y + 1, &mut o) {
                o.to.insert((x, y + 1, self.fall, false, 0));
            }
            if self.m.player.jump_height_tiles > 0 {
                self.air((x, y, 0, false, 0), &[-1, 0, 1], &mut o);
            }
        } else {
            self.air((x, y, t, used, wall), &[-1, 0, 1], &mut o);
            let q = self.m.player;
            if q.jump_height_tiles > 0 {
                if q.double && !used {
                    self.air((x, y, 0, true, wall), &[-1, 0, 1], &mut o);
                }
                for side in [-1, 1] {
                    let beside = if side < 0 { x - 1 } else { x + q.collider_w as i32 };
                    let touches = beside >= 0
                        && beside < self.m.w
                        && (0..q.collider_h as i32).any(|b| self.kind(beside, y - b) == Kind::Solid);
                    if q.wall && wall != side && touches {
                        self.air((x, y, 0, used, side), &[-side], &mut o);
                    }
                }
            }
        }
        o
    }

    fn air(&self, (x, y, t, used, wall): State, sides: &[i32], o: &mut Out) {
        let at = if t == EDGE { self.fall } else { t };
        let (a, b) = (self.height(at as f64), self.height(at as f64 + 1.0));
        let half = self.time / 2.0;
        let peak = if (at as f64) < half && half < at as f64 + 1.0 { self.top } else { a.max(b) };
        let mut up = peak.floor() as i32 - a.floor() as i32;
        let mut dy = b.floor() as i32 - a.floor() as i32;
        if t == EDGE {
            up = 0;
            dy = dy.min(-1);
        }
        let then = (at + 1).min(self.last);
        if up > 0 && t != 0 {
            o.to.insert((x, y, self.fall, used, wall));
            if self.climbs(x, y) {
                o.to.insert((x, y, STAND, false, 0));
            }
        }
        // All ways through this step: rise, fall, and one move to a side somewhere between.
        for &side in sides {
            for cross in (t == EDGE) as i32..=(up + (up - dy)) {
                self.way((x, y, then, used, wall), up, dy, side, cross, o);
                if side == 0 {
                    break;
                }
            }
        }
    }

    fn way(&self, (x, y, then, used, wall): State, up: i32, dy: i32, side: i32, cross: i32, o: &mut Out) {
        let (mut x, mut y, mut crossed) = (x, y, side == 0);
        let end = |x: i32, y: i32, t: i32, o: &mut Out| {
            o.to.insert((x, y, t, used, wall));
            if self.climbs(x, y) {
                o.to.insert((x, y, STAND, false, 0));
            }
        };
        for i in 0..=(up + (up - dy)) {
            if !crossed && i == cross {
                if !self.free(x + side, y) || !self.go(x + side, y, o) {
                    return;
                }
                x += side;
                crossed = true;
            }
            if i < up {
                if !self.free(x, y - 1) {
                    // Without a move to the side this way would be another one.
                    if crossed {
                        end(x, y, self.fall, o);
                    }
                    return;
                }
                y -= 1;
            } else {
                // At rest on something: after the rise, or on the way down.
                if up != dy && self.holds(x, y) {
                    if crossed {
                        o.to.insert((x, y, STAND, false, 0));
                    }
                    return;
                }
                if i == up + (up - dy) {
                    break;
                }
                y += 1;
            }
            if !self.go(x, y, o) {
                return;
            }
        }
        if crossed {
            end(x, y, then, o);
        }
    }
}

#[derive(Default)]
struct Out {
    to: BTreeSet<State>,
    wins: bool,
    dies: bool,
}

/// Follows the places of a replay, and looks whether the keys say what happens there.
fn walks(s: &Slow, first: State, steps: &[Step]) -> Result<(), String> {
    let mut now = BTreeSet::from([first]);
    let (mut at, mut wins) = ((first.0, first.1), s.body(first.0, first.1).contains(&Kind::Goal));
    for q in steps {
        let has = |k: &str| q.hold.iter().any(|h| h == k);
        for to in &q.at {
            // Off a wall the goal can be touched on the way up, before the body is over to the side.
            let early = has("again") && to.0 == at.0 && s.body(to.0, to.1).contains(&Kind::Goal);
            if !early && has("left") as i32 - has("right") as i32 != at.0 - to.0 {
                return Err(format!("{:?} from {at:?} to {to:?}", q.hold));
            }
            if to.1 < at.1 && !has("jump") && !has("up") {
                return Err(format!("rises from {at:?} to {to:?} without a key"));
            }
            // Letting go of the jump takes no time.
            let mut all = now.clone();
            for q in &now {
                all.extend(s.next(*q).to.into_iter().filter(|t| (t.0, t.1, t.2) == (q.0, q.1, s.fall)));
            }
            let outs: Vec<Out> = all.iter().map(|q| s.next(*q)).collect();
            wins = outs.iter().any(|o| o.wins);
            now = outs.into_iter().flat_map(|o| o.to).filter(|t| (t.0, t.1) == *to).collect();
            at = *to;
            if now.is_empty() && !wins {
                return Err(format!("nobody gets to {to:?}"));
            }
        }
    }
    if wins { Ok(()) } else { Err("the goal is not where the keys end".into()) }
}

#[test]
fn wrong_inputs_are_refused() {
    let m = map(&["......", "@....G", "##..##"], player(1, 1, 3, 4));
    let good = inputs(&m).unwrap();
    assert_eq!(replay(&m, &good), Ok(good.iter().map(|s| s.at.len()).sum()));
    let mut l = good.clone();
    l.iter_mut().for_each(|s| s.hold.retain(|k| k != "jump"));
    assert!(replay(&m, &l).is_err(), "without the jump");
    assert!(replay(&m, &good[..good.len() - 1]).is_err(), "stops early");
    l = good.clone();
    l[0].hold.push("fly".into());
    assert!(replay(&m, &l).unwrap_err().contains("no key `fly`"));
    l = good.clone();
    l[0].at[0].0 += 1;
    assert!(replay(&m, &l).unwrap_err().starts_with("step 1, tick 1"));
    // Far away is wrong, and not a crash.
    l[0].at[0] = (i32::MAX, i32::MIN);
    assert!(replay(&m, &l).is_err());
    assert!(inputs(&map(&["@.G", "#.#", "..."], player(1, 1, 0, 0))).is_err());
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as u32 % n
    }
}

fn everywhere(s: &Slow, first: State) -> BTreeMap<State, Out> {
    let mut all: BTreeMap<State, Out> = BTreeMap::new();
    let mut todo = vec![first];
    while let Some(q) = todo.pop() {
        all.entry(q).or_insert_with(|| {
            let o = s.next(q);
            todo.extend(&o.to);
            o
        });
    }
    all
}

#[test]
fn more_jumps_reach_further() {
    let with = |rows: &[&str], double: bool, wall: bool| {
        let m = map(rows, Player { double, wall, ..player(1, 1, 3, 4) });
        let v = verify(&m);
        if v.solved {
            let keys = inputs(&m).unwrap();
            replay(&m, &keys).unwrap();
            assert_eq!(keys.iter().any(|s| s.hold.contains(&"again".to_string())), !v.needs.is_empty());
        }
        (v.solved, v.needs)
    };
    // Six high: twice three. Seven is too much.
    let six = ["....", "...G", "..##", "..##", "..##", "..##", "..##", "@.##", "####"];
    assert_eq!(with(&six, false, false), (false, vec![]));
    assert_eq!(with(&six, true, false), (true, vec!["double"]));
    // A wall on one side helps one time.
    assert_eq!(with(&six, false, true), (true, vec!["wall"]));
    let seven = ["....", "...G", "..##", "..##", "..##", "..##", "..##", "..##", "@.##", "####"];
    assert_eq!(with(&seven, true, false), (false, vec![]));
    assert_eq!(with(&seven, false, true), (false, vec![]));
    // Between two walls the player goes up from one to the other.
    let shaft = ["......", ".....G", "#...##", "#...##", "#...##", "#...##", "#...##", "#...##", "#...##", "#@..##", "######"];
    assert_eq!(with(&shaft, false, true), (true, vec!["wall"]));
    assert_eq!(with(&shaft, false, false), (false, vec![]));
    // The edge of the map is no wall.
    let edge = [".....", "....G", "...##", "...##", "...##", "...##", "...##", "...##", "...##", "@..##", "#####"];
    assert_eq!(with(&edge, false, true), (false, vec![]));
}

#[test]
fn agrees_with_the_slow_one() {
    let rounds: u32 = std::env::var("ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(2000);
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    let (mut solved, mut stuck, mut played) = (0, 0, 0);
    for round in 0..rounds {
        let (w, h) = (3 + r.below(12) as i32, 3 + r.below(8) as i32);
        let mut p = player(1 + r.below(2) as u8, 1 + r.below(2) as u8, r.below(5) as u8, r.below(6) as u8);
        p.drop = r.below(3) == 0;
        // Half of the levels are for the plain player.
        let more = r.below(6);
        (p.double, p.wall) = (more == 1 || more == 2, more == 2 || more == 3);
        let full = 5 + r.below(35);
        let mut rows: Vec<Vec<char>> = (0..h)
            .map(|y| {
                (0..w)
                    .map(|_| match r.below(100) {
                        n if n < full => '#',
                        n if n < full + 8 => '=',
                        n if n < full + 12 => '^',
                        n if n < full + 18 => 'H',
                        _ if y == h - 1 && r.below(2) == 0 => '#',
                        _ => '.',
                    })
                    .collect()
            })
            .collect();
        let mut put = |c: char| rows[r.below(h as u32) as usize][r.below(w as u32) as usize] = c;
        put('*');
        put('G');
        put('@');
        let rows: Vec<String> = rows.iter().map(|r| r.iter().collect()).collect();
        let m = map(&rows.iter().map(String::as_str).collect::<Vec<_>>(), p);
        let v = verify(&m);
        let show = || format!("round {round}, {p:?}\n{}", rows.join("\n"));

        let s = Slow::new(&m);
        let spawn = m.tiles.iter().position(|t| t.kind == Kind::Spawn).unwrap();
        let at = m.cells.iter().position(|c| *c as usize == spawn).unwrap() as i32;
        let Some(x) = (0..p.collider_w as i32)
            .map(|d| at % w - d)
            .find(|x| s.free(*x, at / w) && !s.body(*x, at / w).contains(&Kind::Hazard))
        else {
            assert!(v.findings.iter().any(|f| f.code == "no-spawn"), "{}", show());
            continue;
        };
        played += 1;
        let first = (x, at / w, if s.holds(x, at / w) || s.climbs(x, at / w) { STAND } else { s.fall }, false, 0);
        let all = everywhere(&s, first);
        // What the level needs is what it cannot be finished without.
        for (name, without) in [
            ("drop", Player { drop: false, ..p }),
            ("double", Player { double: false, ..p }),
            ("wall", Player { wall: false, ..p }),
        ] {
            let mut m = m.clone();
            m.player = without;
            let s = Slow::new(&m);
            let lost =
                v.solved && !s.body(first.0, first.1).contains(&Kind::Goal) && !everywhere(&s, first).values().any(|o| o.wins);
            assert_eq!(v.needs.contains(&name), lost, "needs {name}, {first:?}, way {:?}: {}", v.way, show());
        }
        let wins = all.values().any(|o| o.wins) || s.body(x, at / w).contains(&Kind::Goal);
        assert_eq!(v.solved, wins, "solved: {}", show());
        let ok = |q: &State| q.2 == STAND && q.1 >= 0 && (s.holds(q.0, q.1) || s.climbs(q.0, q.1));
        assert_eq!(v.reached, all.keys().filter(|q| ok(q)).count(), "reached: {}", show());
        if !wins {
            continue;
        }
        solved += 1;
        // The keys lead to the goal, here and by the rules of the slow one.
        let steps = inputs(&m).unwrap_or_else(|e| panic!("{e}: {}", show()));
        replay(&m, &steps).unwrap_or_else(|e| panic!("{e}: {steps:?} {}", show()));
        walks(&s, first, &steps).unwrap_or_else(|e| panic!("{e}: {steps:?} {}", show()));
        // Everything from where neither the goal nor death can be reached, by going over all states until nothing changes.
        let mut good: BTreeSet<State> = all.iter().filter(|(_, o)| o.wins || o.dies).map(|q| *q.0).collect();
        loop {
            let more: Vec<State> =
                all.iter().filter(|(q, o)| !good.contains(q) && o.to.iter().any(|t| good.contains(t))).map(|q| *q.0).collect();
            if more.is_empty() {
                break;
            }
            good.extend(more);
        }
        let locked: BTreeSet<(i32, i32)> = all
            .keys()
            .filter(|q| ok(q) && !good.contains(q) && !s.body(q.0, q.1).contains(&Kind::Goal))
            .map(|q| (q.0, q.1))
            .collect();
        let found: BTreeSet<(i32, i32)> = v
            .findings
            .iter()
            .filter(|f| f.code == "soft-lock")
            .flat_map(|f| if f.at.is_empty() { vec![(f.x, f.y)] } else { f.at.clone() })
            .collect();
        assert_eq!(found, locked, "locked in: {}", show());
        stuck += !locked.is_empty() as u32;
        // The way that is shown exists.
        for q in v.way.windows(2) {
            assert!((q[0].0 - q[1].0).abs() <= 1 && s.free(q[1].0, q[1].1), "way {:?}: {}", v.way, show());
        }
    }
    println!("{played} levels, {solved} can be finished, {stuck} of them can lock the player in");
    assert!(solved > rounds / 8 && stuck > 5);
}
