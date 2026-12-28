//! One small guard is the style; each test changes one thing about it and has to hear about that, and nothing else.

use pf_api::{Report, What, check, core::Level, style, text};

const COLORS: &str = "palette k=#1a1c2c d=#8a1f2d m=#c83c46 l=#f08a7a w=#f4f4f4 b=#3b5dc9\n";

/// Red, lit from the left, with a dark line around it.
const GUARD: &str = "\
|..kkkkkk..
|.klllmmdk.
|klllmmmddk
|klllmmmddk
|klllmmmddk
|klllmmmddk
|klllmmmddk
|klllmmmddk
|.klllmmdk.
|..kkkkkk..
";

/// The same without the line.
const BARE: &str = "\
|..........
|..llmmdd..
|.lllmmmdd.
|.lllmmmdd.
|.lllmmmdd.
|.lllmmmdd.
|.lllmmmdd.
|.lllmmmdd.
|..llmmdd..
|..........
";

fn sprite(name: &str, rows: &str) -> String {
    format!("{COLORS}sprite {name} 10x10\n{rows}")
}

fn compare(a: &str, like: &str) -> Report {
    let p = text(a).unwrap();
    let mut r = check(&p, What::Sprites);
    r.findings.clear();
    style(&p, &text(like).unwrap(), &mut r).unwrap();
    r
}

fn codes(r: &Report) -> Vec<&str> {
    r.findings.iter().map(|f| f.code).collect()
}

#[test]
fn the_same_sprite_fits() {
    let r = compare(&sprite("a", GUARD), &sprite("b", GUARD));
    assert!(r.ok && r.findings.is_empty(), "{:?}", r.findings);
    assert_eq!(
        r.notes,
        [
            "the style, from 1 sprite: an outline in one colour (#1a1c2c), light from the left, up to 4 colours in a sprite, figures 10 pixels tall"
        ]
    );
}

#[test]
fn outline() {
    let r = compare(&sprite("a", BARE), &sprite("b", GUARD));
    assert_eq!(codes(&r), ["style-outline"]);
    assert_eq!((r.ok, r.findings[0].x, r.findings[0].y), (false, 2, 1));
    assert_eq!(r.findings[0].message, "this has no outline; the style has an outline in one colour (#1a1c2c)");
    // The dark colour is in the palette of the style, although nothing uses it there.
    let r = compare(&sprite("a", GUARD), &sprite("b", BARE));
    assert_eq!(codes(&r), ["style-outline"]);
    // A white line instead of a dark one.
    let r = compare(&sprite("a", &GUARD.replace('k', "w")), &sprite("b", GUARD));
    assert_eq!(codes(&r), ["style-outline"]);
    assert!(r.findings[0].message.contains("(#f4f4f4)"));
}

#[test]
fn light_from_the_other_side() {
    let r = compare(&(sprite("a", GUARD) + "a | flip x\n"), &sprite("b", GUARD));
    assert_eq!(codes(&r), ["style-light"]);
    assert_eq!(r.findings[0].message, "the light comes from the right; in the style it comes from the left");
}

#[test]
fn dark_trousers_are_not_a_shadow() {
    // Light shirt above, dark trousers below, and the other way round: neither says where the light is.
    let two = |a: &str, b: &str| {
        let row = |c: &str| format!("|{}\n", c.repeat(10));
        sprite("a", &(row(a).repeat(5) + &row(b).repeat(5)))
    };
    let r = compare(&two("w", "b"), &two("b", "w"));
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert!(r.notes.iter().any(|n| n.contains("neither left nor right")));
}

#[test]
fn colors() {
    // Three steps of 255 away look the same; green is far from everything.
    let near = sprite("a", GUARD).replace("#c83c46", "#c53f46");
    assert!(compare(&near, &sprite("b", GUARD)).findings.is_empty());
    let other = sprite("a", GUARD).replace("#c83c46", "#00e436");
    let r = compare(&other, &sprite("b", GUARD));
    assert_eq!(codes(&r), ["style-color"]);
    assert_eq!((r.findings[0].x, r.findings[0].y), (5, 1));
    assert!(r.findings[0].message.starts_with("1 colour is not in the style; the nearest there: `m` #00e436 -> #"));
}

#[test]
fn size_is_only_a_hint() {
    let big: String = GUARD
        .lines()
        .flat_map(|l| [l, l])
        .map(|l| {
            let wide: String = l[1..].chars().flat_map(|c| [c, c]).collect();
            format!("|{wide}\n")
        })
        .collect();
    let big = format!("{COLORS}sprite a 20x20\n{big}");
    let r = compare(&big, &sprite("b", GUARD));
    assert_eq!(codes(&r), ["style-size"]);
    assert!(r.ok && r.findings[0].level == Level::Info);
    assert_eq!(r.findings[0].message, "the figure is 20 pixels tall, those of the style 10");
}

#[test]
fn too_many_colors() {
    // The style has 1 colour, so up to 1.6 + 2 fit: 3 do, 4 do not.
    let like = sprite("b", &GUARD.replace(['k', 'l', 'm', 'd'], "b"));
    let with = |rows: String| compare(&sprite("a", &rows), &like).findings.iter().any(|f| f.code == "style-count");
    assert!(!with(GUARD.replace('l', "m")));
    assert!(with(GUARD.into()));
}

#[test]
fn two_of_three_make_the_style() {
    let rows = |n: &str, r: &str| format!("sprite {n} 10x10\n{r}");
    let two = format!("{COLORS}{}{}{}", rows("a", GUARD), rows("b", GUARD), rows("c", BARE));
    // A file against itself: the odd one out is found.
    let r = compare(&two, &two);
    assert_eq!(r.findings.iter().map(|f| (f.code, f.sprite.as_str())).collect::<Vec<_>>(), [("style-outline", "c")]);
    let half = format!("{COLORS}{}{}", rows("a", GUARD), rows("c", BARE));
    let r = compare(&half, &half);
    assert!(r.findings.is_empty() && r.notes[1].contains("differs between its sprites"), "{r:?}");
}

#[test]
fn nothing_to_compare_with() {
    let p = text(&sprite("a", GUARD)).unwrap();
    let like = text("map m tile 16\n|@.G\n|###").unwrap();
    assert!(style(&p, &like, &mut Report::default()).is_err());
}
