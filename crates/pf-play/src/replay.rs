//! The way through a level as keys that are held, and a player that presses them.

use super::*;
use serde::Deserialize;

/// Keys that are held together, with `again` for a jump key that is pressed anew in the air, and where the player is after each tick of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub hold: Vec<String>,
    pub at: Vec<(i32, i32)>,
}

const NAMES: [(&str, u8); 7] =
    [("left", LEFT), ("right", RIGHT), ("up", UP), ("down", DOWN), ("jump", JUMP), ("drop", DROP), ("again", AGAIN)];

fn teller() -> Moves<true> {
    Moves::default()
}

/// The world and the first state, as `verify` has them.
fn open(m: &Map) -> Result<(World, (i32, i32, usize)), String> {
    let w = World::new(m);
    let spawn = (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).find(|q| m.kind(q.0, q.1) == Kind::Spawn);
    let (x, y) =
        spawn.and_then(|s| w.start(s, m.player)).ok_or_else(|| format!("map {}: the player has no place to begin", m.name))?;
    let s = w.begin(x, y);
    Ok((w, s))
}

/// What to press to get from the spawn to the goal.
pub fn inputs(m: &Map) -> Result<Vec<Step>, String> {
    let (w, start) = open(m)?;
    if w.at(start.0, start.1) & GOAL != 0 {
        return Ok(vec![]);
    }
    let k = walk(&w, &[start]);
    let (last, end) = k.goal.ok_or_else(|| format!("map {}: the goal cannot be reached, so there is nothing to play", m.name))?;
    let states = k.way(last);
    let mut o: Vec<Step> = vec![];
    let mut t = teller();
    let mut before = None;
    for (n, s) in states.iter().enumerate() {
        w.moves(*s, &mut t);
        let keys: Option<(u8, (i32, i32))> = match states.get(n + 1) {
            Some(to) => {
                let l = t.to.iter().zip(&t.keys).filter(|q| q.0 == to);
                l.map(|q| *q.1).min_by_key(|k| (k & RELEASE, k.count_ones())).map(|k| (k, (to.0, to.1)))
            }
            None => t.goals.iter().find(|g| g.0 == end).map(|g| (g.1, end)),
        };
        let (mut key, to) = keys.ok_or("a step of the way has no key")?;
        if key == RELEASE {
            // The next keys do without `jump`, which is all there is to it.
            continue;
        }
        // Going on with a jump needs the key.
        if s.2 != REST && w.phase(s.2) < w.fall && key & RELEASE == 0 {
            key |= JUMP;
        }
        key &= !RELEASE;
        let at = (to.0, to.1 - w.pad);
        if before == Some(key) && !(s.2 == REST && key & JUMP != 0) && key & AGAIN == 0 {
            if let Some(l) = o.last_mut() {
                l.at.push(at);
            }
        } else {
            let hold = NAMES.iter().filter(|n| key & n.1 != 0).map(|n| n.0.to_string()).collect();
            o.push(Step { hold, at: vec![at] });
        }
        before = Some(key);
    }
    Ok(o)
}

/// Presses the keys and looks whether the player is where each tick says. Gives the number of ticks to the goal.
pub fn replay(m: &Map, steps: &[Step]) -> Result<usize, String> {
    let (w, start) = open(m)?;
    if w.at(start.0, start.1) & GOAL != 0 {
        return Ok(0);
    }
    // A player can cross to the next column early or late within a tick, so there may be more than one state in one place.
    let mut now = vec![start];
    let (mut t, mut ticks) = (teller(), 0);
    for (n, s) in steps.iter().enumerate() {
        let mut hold = 0;
        for k in &s.hold {
            hold |= NAMES.iter().find(|q| q.0 == k).ok_or_else(|| format!("step {}: there is no key `{k}`", n + 1))?.1;
        }
        for (i, at) in s.at.iter().enumerate() {
            ticks += 1;
            let here = (at.0, at.1.saturating_add(w.pad));
            let mut next = vec![];
            let mut todo = now.clone();
            while let Some(q) = todo.pop() {
                w.moves(q, &mut t);
                let rest = q.2 == REST;
                let fits = |key: u8| {
                    if hold & AGAIN != 0 {
                        !rest && key == hold && i == 0
                    } else if rest {
                        key == hold && (key & JUMP == 0 || i == 0)
                    } else {
                        key == hold & !JUMP
                    }
                };
                // Without the key a jump does not go on rising.
                let lets_go = hold & JUMP == 0 && t.keys.contains(&RELEASE);
                for (to, key) in t.to.iter().zip(&t.keys) {
                    if key & RELEASE != 0 {
                        if *key == RELEASE && lets_go {
                            todo.push(*to);
                        } else if *key == RELEASE | UP && hold == UP {
                            next.push(*to);
                        }
                    } else if !lets_go && fits(*key) {
                        next.push(*to);
                    }
                }
                if !lets_go && t.goals.iter().any(|g| g.0 == here && fits(g.1)) {
                    return Ok(ticks);
                }
                if rest && hold == 0 {
                    next.push(q);
                }
            }
            next.retain(|q| (q.0, q.1) == here);
            next.sort_unstable();
            next.dedup();
            if next.is_empty() {
                let keys = if s.hold.is_empty() { "no key".into() } else { s.hold.join(" and ") };
                return Err(format!(
                    "step {}, tick {}: with {keys} the player does not get to ({}, {})",
                    n + 1,
                    i + 1,
                    at.0,
                    at.1
                ));
            }
            now = next;
        }
    }
    Err(format!("the player is not at the goal after {ticks} ticks"))
}
