use guanyinma::bopomofo::BopomofoSyllable;
use std::time::Instant;
fn keys(q: &str, text: &str) -> String {
    let mut out = String::new();
    for (part, ch) in q.as_bytes().chunks_exact(2).zip(text.chars()) {
        if ch.is_ascii_alphabetic() {
            out.push((part[1] as char).to_ascii_uppercase());
            continue;
        }
        let s = BopomofoSyllable::from_query_key(std::str::from_utf8(part).unwrap()).unwrap();
        for c in s.display_text().chars() {
            let i =
                "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙"
                    .chars()
                    .position(|a| a == c)
                    .unwrap();
            out.push(b"1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347"[i] as char);
        }
        if !s.has_tone_marker() {
            out.push(' ');
        }
    }
    out
}
#[test]
fn isolated_probe() {
    let p = Profile::new();
    let session = || {
        p.session(
            InputMethod::Smart,
            LearningOptions {
                bigrams: true,
                ..overrides()
            },
        )
    };
    let mut cases = Vec::new();
    let data = std::fs::read_to_string(std::env::var("DATA").unwrap()).unwrap();
    for line in data.lines() {
        let f: Vec<_> = line.split('\t').collect();
        let input = keys(f[4], f[1]);
        let at: usize = f[2].parse().unwrap();
        if f[0] == "train" {
            for _ in 0..std::env::var("MODE").unwrap().parse::<usize>().unwrap() {
                let mut s = session();
                feed(&mut s, &input);
                open(&mut s, at);
                select_text(&mut s, f[3]);
                key(&mut s, Key::Return);
            }
        } else {
            cases.push((f, input, at));
        }
    }
    let frozen = session().user_data().unwrap();
    println!(
        "PROFILE {} {}",
        frozen.overrides.len(),
        frozen.bigrams.len()
    );
    for (f, input, at) in cases {
        let mut s = session();
        let start = Instant::now();
        let snap = feed(&mut s, &input);
        let typed = start.elapsed().as_nanos();
        let choices = open(&mut s, at).candidates;
        let elapsed = start.elapsed().as_nanos();
        let rank = choices.iter().position(|x| x == f[3]).map_or(0, |i| i + 1);
        let actual = snap
            .composition
            .chars()
            .skip(at)
            .take(f[3].chars().count())
            .collect::<String>();
        println!(
            "ROW\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            f[0],
            f[1],
            rank,
            actual == f[3],
            snap.composition == f[1],
            typed,
            elapsed,
            input.len(),
            snap.composition,
            choices.first().cloned().unwrap_or_default()
        );
    }
    assert_eq!(frozen, session().user_data().unwrap());
}

fn feed(s: &mut InputSession, keys: &str) -> SessionSnapshot {
    let mut snap = s.snapshot();
    for c in keys.chars() {
        let op = if c.is_ascii_uppercase() {
            InputOperation::Character {
                text: c.to_ascii_lowercase().to_string(),
                modifiers: Modifiers {
                    shift: true,
                    ..Modifiers::default()
                },
            }
        } else {
            InputOperation::character(c)
        };
        snap = s.apply(op).unwrap();
        assert!(snap.effects.commit.is_empty(), "{keys}");
    }
    snap
}
